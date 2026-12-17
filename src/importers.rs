use crate::chess_rules::{apply_uci_move, parse_pgn_games, ParsedGame};
use crate::engine::StockfishManager;
use crate::openings::{classify_opening, opening_slug_from_lichess_tags};
use serde::{Deserialize, Serialize};
use shakmaty::Color;
use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportSummary {
    pub games_imported: usize,
    pub puzzles_mined: usize,
    pub detected_openings: Vec<(String, String, usize)>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedGameRow {
    pub id: String,
    pub source: String,
    pub white_name: String,
    pub black_name: String,
    pub player_color: String,
    pub result: String,
    pub opening_slug: String,
    pub opening_name: String,
    pub eco: String,
    pub played_at: String,
    pub mined_puzzles_count: i64,
}

pub async fn import_pgn_games(
    pool: &SqlitePool,
    engine: &StockfishManager,
    pgn_text: &str,
    source: &str,
    player_username: Option<&str>,
    auto_mine: bool,
    max_puzzles_per_game: usize,
) -> Result<ImportSummary, String> {
    let parsed = parse_pgn_games(pgn_text);
    if parsed.is_empty() {
        return Err("No valid chess games found in PGN text".to_string());
    }

    let mut games_imported = 0usize;
    let mut puzzles_mined = 0usize;
    let mut opening_counts: std::collections::BTreeMap<(String, String), usize> =
        std::collections::BTreeMap::new();

    for game in parsed.into_iter().take(25) {
        let (gid, opening_slug, opening_name, player_color_enum) =
            store_parsed_game(pool, &game, source, player_username).await?;
        games_imported += 1;
        *opening_counts
            .entry((opening_slug.clone(), opening_name.clone()))
            .or_default() += 1;

        if auto_mine {
            let mined_count = mine_and_store_game_puzzles(
                pool,
                engine,
                &gid,
                &game.moves_uci,
                Some(player_color_enum),
                &opening_slug,
                &opening_name,
                max_puzzles_per_game,
            )
            .await
            .unwrap_or(0);
            puzzles_mined += mined_count;
        }
    }

    let mut detected_openings: Vec<(String, String, usize)> = opening_counts
        .into_iter()
        .map(|((s, n), c)| (s, n, c))
        .collect();
    detected_openings.sort_by(|a, b| b.2.cmp(&a.2));

    Ok(ImportSummary {
        games_imported,
        puzzles_mined,
        detected_openings,
        message: format!(
            "Imported {} game(s) and mined {} tactical puzzle(s) with Stockfish.",
            games_imported, puzzles_mined
        ),
    })
}

async fn store_parsed_game(
    pool: &SqlitePool,
    game: &ParsedGame,
    source: &str,
    player_username: Option<&str>,
) -> Result<(String, String, String, Color), String> {
    let white = game
        .headers
        .get("White")
        .cloned()
        .unwrap_or_else(|| "White".to_string());
    let black = game
        .headers
        .get("Black")
        .cloned()
        .unwrap_or_else(|| "Black".to_string());

    let (opening_slug, opening_name, eco) = classify_opening(
        &game.moves_san,
        game.headers.get("Opening").map(|s| s.as_str()),
        game.headers.get("ECO").map(|s| s.as_str()),
    );

    let player_color_enum = if let Some(u) = player_username {
        let ul = u.trim().to_lowercase();
        if black.to_lowercase() == ul && white.to_lowercase() != ul {
            Color::Black
        } else {
            Color::White
        }
    } else if opening_slug == "kings_indian_defense" {
        Color::Black
    } else {
        Color::White
    };

    let player_color_str = match player_color_enum {
        Color::White => "white",
        Color::Black => "black",
    };

    let game_id = Uuid::new_v4().to_string();
    let external_id = game.headers.get("Site").cloned();
    let played_at = game
        .headers
        .get("UTCDate")
        .or_else(|| game.headers.get("Date"))
        .cloned()
        .unwrap_or_else(|| chrono::Utc::now().format("%Y.%m.%d").to_string());

    sqlx::query(
        r#"INSERT INTO imported_games
           (id, source, external_id, white_name, black_name, player_color, result, opening_slug, opening_name, eco, pgn, played_at)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
    )
    .bind(&game_id)
    .bind(source)
    .bind(&external_id)
    .bind(&white)
    .bind(&black)
    .bind(player_color_str)
    .bind(&game.result)
    .bind(&opening_slug)
    .bind(&opening_name)
    .bind(&eco)
    .bind(&game.raw_pgn)
    .bind(&played_at)
    .execute(pool)
    .await
    .map_err(|e| format!("DB error storing game: {e}"))?;

    // Ensure opening_progress row exists for any frequently played opening
    sqlx::query("INSERT OR IGNORE INTO opening_progress (opening_slug, rating) VALUES (?, 1200)")
        .bind(&opening_slug)
        .execute(pool)
        .await
        .ok();

    Ok((game_id, opening_slug, opening_name, player_color_enum))
}

#[allow(clippy::too_many_arguments)]
pub async fn mine_and_store_game_puzzles(
    pool: &SqlitePool,
    engine: &StockfishManager,
    game_id: &str,
    moves_uci: &[String],
    player_color: Option<Color>,
    opening_slug: &str,
    opening_name: &str,
    max_puzzles: usize,
) -> Result<usize, String> {
    let mined = engine
        .mine_puzzles_from_moves(moves_uci, player_color, opening_name, max_puzzles)
        .await?;

    let mut inserted = 0usize;
    for p in mined {
        let pid = format!("game_{}", Uuid::new_v4().simple());
        let sol_json = serde_json::to_string(&p.solution_uci).unwrap_or_else(|_| "[]".to_string());
        let themes_json = serde_json::to_string(&p.themes).unwrap_or_else(|_| "[]".to_string());
        let hint = p
            .solution_uci
            .first()
            .map(|u| format!("Look closely at the piece on {}", &u[0..2]))
            .unwrap_or_else(|| "Look for a forcing check, capture, or threat.".to_string());

        sqlx::query(
            r#"INSERT INTO puzzles
               (id, opening_slug, opening_name, variant_name, source, fen, setup_move_uci, solution_uci_json, rating, themes_json, title, concept_summary, explanation, hint_text, eval_cp, game_id)
               VALUES (?, ?, ?, 'From Your Game', 'my_games', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(&pid)
        .bind(opening_slug)
        .bind(opening_name)
        .bind(&p.fen)
        .bind(&p.setup_move_uci)
        .bind(&sol_json)
        .bind(p.rating)
        .bind(&themes_json)
        .bind(&p.title)
        .bind(&p.concept_summary)
        .bind(&p.explanation)
        .bind(&hint)
        .bind(p.eval_cp)
        .bind(game_id)
        .execute(pool)
        .await
        .map_err(|e| format!("DB error inserting mined puzzle: {e}"))?;

        inserted += 1;
    }

    if inserted > 0 {
        sqlx::query(
            "UPDATE imported_games SET mined_puzzles_count = mined_puzzles_count + ? WHERE id = ?",
        )
        .bind(inserted as i64)
        .bind(game_id)
        .execute(pool)
        .await
        .ok();
    }

    Ok(inserted)
}

pub async fn import_from_lichess(
    pool: &SqlitePool,
    engine: &StockfishManager,
    username: &str,
    max_games: usize,
    auto_mine: bool,
) -> Result<ImportSummary, String> {
    let clean_user = username.trim();
    if clean_user.is_empty() {
        return Err("Lichess username cannot be empty".to_string());
    }
    let url = format!(
        "https://lichess.org/api/games/user/{}?max={}&opening=true&pgnInJson=false",
        clean_user,
        max_games.clamp(1, 20)
    );
    let client = reqwest::Client::builder()
        .user_agent("dubrovnik-chess-trainer/0.1")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(&url)
        .header("Accept", "application/x-chess-pgn")
        .send()
        .await
        .map_err(|e| format!("Failed contacting Lichess API: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Lichess returned HTTP {} for user '{}'",
            resp.status(),
            clean_user
        ));
    }

    let pgn_text = resp.text().await.map_err(|e| e.to_string())?;
    import_pgn_games(pool, engine, &pgn_text, "lichess", Some(clean_user), auto_mine, 2).await
}

#[derive(Deserialize)]
struct ChessComArchives {
    archives: Vec<String>,
}

#[derive(Deserialize)]
struct ChessComGamesResp {
    games: Vec<ChessComGame>,
}

#[derive(Deserialize)]
struct ChessComGame {
    pgn: Option<String>,
}

pub async fn import_from_chesscom(
    pool: &SqlitePool,
    engine: &StockfishManager,
    username: &str,
    max_games: usize,
    auto_mine: bool,
) -> Result<ImportSummary, String> {
    let clean_user = username.trim().to_lowercase();
    if clean_user.is_empty() {
        return Err("Chess.com username cannot be empty".to_string());
    }
    let client = reqwest::Client::builder()
        .user_agent("dubrovnik-chess-trainer/0.1 (contact: local-app)")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let archives_url = format!(
        "https://api.chess.com/pub/player/{}/games/archives",
        clean_user
    );
    let archives_resp = client
        .get(&archives_url)
        .send()
        .await
        .map_err(|e| format!("Failed contacting Chess.com API: {e}"))?;

    if !archives_resp.status().is_success() {
        return Err(format!(
            "Chess.com returned HTTP {} for user '{}'",
            archives_resp.status(),
            clean_user
        ));
    }

    let archives: ChessComArchives = archives_resp
        .json()
        .await
        .map_err(|e| format!("Invalid Chess.com archive response: {e}"))?;

    let latest_url = archives
        .archives
        .last()
        .ok_or_else(|| format!("No game archives found for Chess.com user '{}'", clean_user))?;

    let games_resp = client
        .get(latest_url)
        .send()
        .await
        .map_err(|e| format!("Failed fetching Chess.com games: {e}"))?;

    let payload: ChessComGamesResp = games_resp
        .json()
        .await
        .map_err(|e| format!("Invalid Chess.com games JSON: {e}"))?;

    let combined_pgn: String = payload
        .games
        .into_iter()
        .rev()
        .filter_map(|g| g.pgn)
        .take(max_games.clamp(1, 20))
        .collect::<Vec<_>>()
        .join("\n\n");

    if combined_pgn.trim().is_empty() {
        return Err(format!("No PGN games found in latest archive for '{}'", clean_user));
    }

    import_pgn_games(
        pool,
        engine,
        &combined_pgn,
        "chesscom",
        Some(&clean_user),
        auto_mine,
        2,
    )
    .await
}

/// Imports puzzles from a Lichess CC0 CSV snippet/file (`PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,GameUrl,OpeningTags`).
pub async fn import_lichess_puzzle_csv(
    pool: &SqlitePool,
    csv_text: &str,
    only_repertoire: bool,
) -> Result<usize, String> {
    let mut imported = 0usize;
    for line in csv_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("PuzzleId,") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(',').collect();
        if cols.len() < 10 {
            continue;
        }
        let puzzle_id = cols[0].trim();
        let fen = cols[1].trim();
        let moves: Vec<String> = cols[2]
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let rating: i32 = cols[3].trim().parse().unwrap_or(1400);
        let themes: Vec<String> = cols[7]
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let opening_tags = cols[9].trim();

        if moves.len() < 2 {
            continue;
        }

        let mapped = opening_slug_from_lichess_tags(opening_tags);
        if only_repertoire && mapped.is_none() {
            continue;
        }
        let (opening_slug, opening_name) = mapped.unwrap_or(("other_opening", "Lichess Pattern"));

        // Validate setup move + first solution move with shakmaty
        let setup_move = &moves[0];
        let solution = moves[1..].to_vec();
        let Ok((after_setup, _, _)) = apply_uci_move(fen, setup_move) else {
            continue;
        };
        let after_setup_fen = crate::chess_rules::position_to_fen(&after_setup);
        if apply_uci_move(&after_setup_fen, &solution[0]).is_err() {
            continue;
        }

        let db_id = format!("lichess_{}", puzzle_id);
        let sol_json = serde_json::to_string(&solution).unwrap_or_else(|_| "[]".into());
        let themes_json = serde_json::to_string(&themes).unwrap_or_else(|_| "[]".into());
        let variant_name = opening_tags
            .split_whitespace()
            .last()
            .unwrap_or("Lichess Opening Line")
            .replace('_', " ");

        let res = sqlx::query(
            r#"INSERT OR IGNORE INTO puzzles
               (id, opening_slug, opening_name, variant_name, source, fen, setup_move_uci, solution_uci_json, rating, themes_json, title, concept_summary, explanation, hint_text, eval_cp)
               VALUES (?, ?, ?, ?, 'lichess', ?, ?, ?, ?, ?, ?, ?, ?, ?, 350)"#,
        )
        .bind(&db_id)
        .bind(opening_slug)
        .bind(opening_name)
        .bind(&variant_name)
        .bind(fen)
        .bind(setup_move)
        .bind(&sol_json)
        .bind(rating)
        .bind(&themes_json)
        .bind(format!("{} Pattern ({})", opening_name, puzzle_id))
        .bind(format!(
            "Lichess {} pattern featuring {}.",
            opening_name,
            themes.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
        ))
        .bind(format!(
            "Imported from Lichess opening database ({}). Focus on the recurring {} motifs: {}.",
            variant_name,
            opening_name,
            themes.join(", ")
        ))
        .bind(format!(
            "Check the candidate moves for your piece on {}.",
            &solution[0][0..2]
        ))
        .execute(pool)
        .await;

        if let Ok(r) = res {
            if r.rows_affected() > 0 {
                imported += 1;
            }
        }
    }

    Ok(imported)
}
