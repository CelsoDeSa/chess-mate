use crate::chess_rules::{apply_uci_move, inspect_position, position_to_fen, PositionState};
use crate::levels::{
    level_def, level_for_rating, record_level_and_skill_progress, skill_def, skill_level_from_xp,
    ProgressionDelta,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

const SEED_PUZZLES_JSON: &str = include_str!("../data/opening_puzzles.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SeedPuzzle {
    id: String,
    opening_slug: String,
    opening_name: String,
    variant_name: String,
    source: String,
    fen: String,
    setup_move_uci: String,
    solution_uci: Vec<String>,
    rating: i32,
    themes: Vec<String>,
    title: String,
    concept_summary: String,
    explanation: String,
    hint_text: String,
    eval_cp: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleView {
    pub id: String,
    pub opening_slug: String,
    pub opening_name: String,
    pub variant_name: String,
    pub source: String,
    /// FEN *before* opponent's setup move (so the UI can animate setup_move_uci!)
    pub fen_before_setup: String,
    pub setup_move_uci: String,
    /// FEN *after* opponent's setup move (where user begins solving)
    pub fen_start: String,
    pub solver_color: String,
    pub solution_uci: Vec<String>,
    pub rating: i32,
    pub level_num: u8,
    pub level_name: String,
    pub themes: Vec<String>,
    pub title: String,
    pub concept_summary: String,
    pub explanation: String,
    pub hint_text: String,
    pub eval_cp: i32,
    pub position_start: PositionState,
    pub streak: i64,
    pub repetitions: i64,
    pub is_due_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningProgressView {
    pub opening_slug: String,
    pub rating: i64,
    pub mastery_tier: String,
    pub solved_count: i64,
    pub attempt_count: i64,
    pub accuracy_pct: i64,
    pub current_streak: i64,
    pub best_streak: i64,
    pub total_puzzles: i64,
    pub my_games_puzzles: i64,
    pub due_reviews: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeCount {
    pub theme: String,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzleCompletionResult {
    pub puzzle_id: String,
    pub solved: bool,
    pub rating_before: i64,
    pub rating_after: i64,
    pub rating_delta: i64,
    pub overall_rating: i64,
    pub mastery_tier: String,
    pub next_review_in_hours: f64,
    pub current_streak: i64,
    pub woodpecker: Option<WoodpeckerSessionView>,
    pub progression: Option<ProgressionDelta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CycleHistoryEntry {
    pub cycle: i64,
    pub solved: i64,
    pub failed: i64,
    pub elapsed_ms: i64,
    pub accuracy_pct: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WoodpeckerSessionView {
    pub id: String,
    pub opening_slug: String,
    pub source_filter: String,
    pub cycle_number: i64,
    pub puzzle_ids: Vec<String>,
    pub current_index: usize,
    pub total_puzzles: usize,
    pub solved_count: i64,
    pub failed_count: i64,
    pub elapsed_ms: i64,
    pub target_ms: i64,
    pub completed: bool,
    pub cycle_history: Vec<CycleHistoryEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PuzzleQuery {
    pub opening: Option<String>,
    pub source: Option<String>, // "all" | "opening" | "my_games"
    pub theme: Option<String>,
    pub skill: Option<String>,  // e.g. "forks", "mate_in_1", "mate_in_2", "mate_in_3_plus"
    pub level: Option<u8>,      // Campaign level 1..=6
    pub difficulty: Option<String>, // "adaptive" | "easier" | "harder" | "any"
    pub min_rating: Option<i32>,
    pub max_rating: Option<i32>,
    pub exclude_id: Option<String>,
}

pub fn mastery_tier_for_rating(rating: i64) -> &'static str {
    match rating {
        ..=1099 => "Apprentice",
        1100..=1349 => "Club Builder",
        1350..=1599 => "Pattern Tactician",
        1600..=1849 => "Repertoire Specialist",
        1850..=2099 => "Candidate Master",
        _ => "Opening Grandmaster",
    }
}

pub fn theme_label(theme: &str) -> String {
    match theme {
        "mateIn1" => "Mate in 1",
        "mateIn2" => "Mate in 2",
        "mateIn3" => "Mate in 3",
        "mateIn4" => "Mate in 4",
        "mateIn5" => "Mate in 5",
        "fork" => "Fork",
        "pin" => "Pin",
        "skewer" => "Skewer",
        "discoveredAttack" => "Discovered Attack",
        "deflection" => "Deflection",
        "sacrifice" => "Sacrifice",
        "greekGift" => "Greek Gift",
        "kingsideAttack" => "Kingside Attack",
        "backRankMate" => "Back-Rank Mate",
        "trappedPiece" => "Trapped Piece",
        "endgame" => "Endgame",
        "middlegame" => "Middlegame",
        "capturingDefender" => "Remove Defender",
        "attraction" => "Attraction",
        "clearance" => "Clearance",
        "exposedKing" => "Exposed King",
        "hangingPiece" => "Hanging Piece",
        other => return other.to_string(),
    }
    .to_string()
}

pub async fn seed_opening_puzzles(pool: &SqlitePool) -> Result<usize, String> {
    let items: Vec<SeedPuzzle> = serde_json::from_str(SEED_PUZZLES_JSON)
        .map_err(|e| format!("Failed parsing bundled opening puzzles JSON: {e}"))?;

    let mut inserted = 0usize;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for p in items {
        let sol_json = serde_json::to_string(&p.solution_uci).unwrap_or_else(|_| "[]".into());
        let themes_json = serde_json::to_string(&p.themes).unwrap_or_else(|_| "[]".into());
        let r = sqlx::query(
            r#"INSERT INTO puzzles
               (id, opening_slug, opening_name, variant_name, source, fen, setup_move_uci, solution_uci_json, rating, themes_json, title, concept_summary, explanation, hint_text, eval_cp)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT(id) DO UPDATE SET
                   variant_name = excluded.variant_name,
                   themes_json = excluded.themes_json,
                   title = excluded.title,
                   concept_summary = excluded.concept_summary,
                   explanation = excluded.explanation,
                   hint_text = excluded.hint_text"#,
        )
        .bind(&p.id)
        .bind(&p.opening_slug)
        .bind(&p.opening_name)
        .bind(&p.variant_name)
        .bind(&p.source)
        .bind(&p.fen)
        .bind(&p.setup_move_uci)
        .bind(&sol_json)
        .bind(p.rating)
        .bind(&themes_json)
        .bind(&p.title)
        .bind(&p.concept_summary)
        .bind(&p.explanation)
        .bind(&p.hint_text)
        .bind(p.eval_cp)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Seed insert failed: {e}"))?;
        if r.rows_affected() > 0 {
            inserted += 1;
        }
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(inserted)
}

pub async fn get_opening_progress_list(pool: &SqlitePool) -> Result<Vec<OpeningProgressView>, String> {
    let rows = sqlx::query(
        r#"
        SELECT
            op.opening_slug,
            op.rating,
            op.solved_count,
            op.attempt_count,
            op.current_streak,
            op.best_streak,
            (SELECT COUNT(*) FROM puzzles p WHERE p.opening_slug = op.opening_slug) AS total_puzzles,
            (SELECT COUNT(*) FROM puzzles p WHERE p.opening_slug = op.opening_slug AND p.source = 'my_games') AS my_games_puzzles,
            (SELECT COUNT(*) FROM puzzles p
             JOIN puzzle_progress pp ON pp.puzzle_id = p.id
             WHERE p.opening_slug = op.opening_slug AND pp.next_review_at <= datetime('now')) AS due_reviews
        FROM opening_progress op
        ORDER BY
            CASE op.opening_slug
                WHEN 'london_system' THEN 1
                WHEN 'ruy_lopez' THEN 2
                WHEN 'kings_indian_defense' THEN 3
                WHEN 'caro_kann_defense' THEN 4
                ELSE 5
            END,
            total_puzzles DESC
        "#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let rating: i64 = r.get("rating");
            let solved: i64 = r.get("solved_count");
            let attempts: i64 = r.get("attempt_count");
            let acc = if attempts > 0 {
                (solved * 100) / attempts
            } else {
                0
            };
            OpeningProgressView {
                opening_slug: r.get("opening_slug"),
                rating,
                mastery_tier: mastery_tier_for_rating(rating).to_string(),
                solved_count: solved,
                attempt_count: attempts,
                accuracy_pct: acc,
                current_streak: r.get("current_streak"),
                best_streak: r.get("best_streak"),
                total_puzzles: r.get("total_puzzles"),
                my_games_puzzles: r.get("my_games_puzzles"),
                due_reviews: r.get("due_reviews"),
            }
        })
        .collect())
}

pub async fn get_theme_counts(
    pool: &SqlitePool,
    opening: Option<&str>,
    source: Option<&str>,
) -> Result<Vec<ThemeCount>, String> {
    let rows = sqlx::query("SELECT opening_slug, source, themes_json FROM puzzles")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;

    let mut counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for r in rows {
        let op: String = r.get("opening_slug");
        let src: String = r.get("source");
        if let Some(filter_op) = opening {
            if filter_op != "all" && !filter_op.is_empty() && op != filter_op {
                continue;
            }
        }
        if !matches_source(&src, source) {
            continue;
        }
        let tj: String = r.get("themes_json");
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&tj) {
            for t in list {
                *counts.entry(t).or_default() += 1;
            }
        }
    }

    let priority_order = [
        "mateIn1",
        "mateIn2",
        "mateIn3",
        "mateIn4",
        "mateIn5",
        "fork",
        "pin",
        "skewer",
        "discoveredAttack",
        "deflection",
        "sacrifice",
        "greekGift",
        "kingsideAttack",
        "backRankMate",
        "trappedPiece",
        "endgame",
        "middlegame",
    ];

    let mut out = Vec::new();
    for t in priority_order {
        if let Some(&c) = counts.get(t) {
            if c > 0 {
                out.push(ThemeCount {
                    theme: t.to_string(),
                    label: theme_label(t),
                    count: c,
                });
            }
        }
    }
    Ok(out)
}

fn matches_source(puzzle_source: &str, filter: Option<&str>) -> bool {
    match filter.unwrap_or("all") {
        "opening" => puzzle_source == "opening_curated" || puzzle_source == "lichess",
        "my_games" => puzzle_source == "my_games",
        _ => true,
    }
}

pub async fn get_puzzle_by_id(pool: &SqlitePool, id: &str) -> Result<Option<PuzzleView>, String> {
    let row = sqlx::query(
        r#"SELECT p.*, COALESCE(pp.streak, 0) AS streak, COALESCE(pp.repetitions, 0) AS repetitions,
                  CASE WHEN pp.next_review_at IS NOT NULL AND pp.next_review_at <= datetime('now') THEN 1 ELSE 0 END AS is_due
           FROM puzzles p
           LEFT JOIN puzzle_progress pp ON pp.puzzle_id = p.id
           WHERE p.id = ?"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    match row {
        Some(r) => Ok(Some(row_to_puzzle_view(&r)?)),
        None => Ok(None),
    }
}

pub async fn get_next_puzzle(
    pool: &SqlitePool,
    q: &PuzzleQuery,
) -> Result<Option<PuzzleView>, String> {
    // Determine target adaptive rating for the chosen opening (or overall)
    let target_rating: i32 = if let Some(ref op) = q.opening {
        if op != "all" && !op.is_empty() {
            sqlx::query_scalar::<_, i64>(
                "SELECT rating FROM opening_progress WHERE opening_slug = ?",
            )
            .bind(op)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(1200) as i32
        } else {
            sqlx::query_scalar::<_, i64>("SELECT overall_rating FROM user_profile WHERE id = 1")
                .fetch_optional(pool)
                .await
                .ok()
                .flatten()
                .unwrap_or(1200) as i32
        }
    } else {
        sqlx::query_scalar::<_, i64>("SELECT overall_rating FROM user_profile WHERE id = 1")
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(1200) as i32
    };

    // If a specific Tactical Skill Track is selected, adapt puzzle rating to that skill's current Lv 1..5!
    let skill_filter = q.skill.as_deref().and_then(skill_def);
    let level_band = q.level.and_then(level_def);

    let adjusted_target = if let Some(sk) = skill_filter {
        let s_xp: i64 = sqlx::query_scalar("SELECT xp FROM skill_progress WHERE skill_slug = ?")
            .bind(sk.slug)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(0);
        let (_, _, _, _, sk_target) = skill_level_from_xp(s_xp);
        match q.difficulty.as_deref() {
            Some("easier") => (sk_target - 220).max(650),
            Some("harder") => (sk_target + 260).min(2400),
            _ => sk_target,
        }
    } else if let Some(lv) = level_band {
        // Inside a Campaign Level, gently ramp from easier to harder within the band!
        (lv.min_rating + lv.max_rating.min(2500)) / 2
    } else {
        match q.difficulty.as_deref() {
            Some("easier") => (target_rating - 250).max(700),
            Some("harder") => (target_rating + 280).min(2400),
            _ => target_rating,
        }
    };

    let rows = sqlx::query(
        r#"SELECT p.*, COALESCE(pp.streak, 0) AS streak, COALESCE(pp.repetitions, 0) AS repetitions,
                  pp.last_solved_at AS last_solved_at,
                  CASE WHEN pp.next_review_at IS NOT NULL AND pp.next_review_at <= datetime('now') THEN 1 ELSE 0 END AS is_due
           FROM puzzles p
           LEFT JOIN puzzle_progress pp ON pp.puzzle_id = p.id"#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut candidates: Vec<(i32, sqlx::sqlite::SqliteRow)> = Vec::new();
    for r in rows {
        let id: String = r.get("id");
        if q.exclude_id.as_deref() == Some(id.as_str()) {
            continue;
        }
        let op: String = r.get("opening_slug");
        if let Some(ref filter_op) = q.opening {
            if filter_op != "all" && !filter_op.is_empty() && &op != filter_op {
                continue;
            }
        }
        let src: String = r.get("source");
        if !matches_source(&src, q.source.as_deref()) {
            continue;
        }
        let rating: i32 = r.get("rating");
        if let Some(lv) = level_band {
            if rating < lv.min_rating || rating > lv.max_rating {
                continue;
            }
        }
        if let Some(min_r) = q.min_rating {
            if rating < min_r {
                continue;
            }
        }
        if let Some(max_r) = q.max_rating {
            if rating > max_r {
                continue;
            }
        }
        if let Some(sk) = skill_filter {
            let tj: String = r.get("themes_json");
            let list: Vec<String> = serde_json::from_str(&tj).unwrap_or_default();
            if !sk.tags.iter().any(|tag| list.iter().any(|t| t == tag)) {
                continue;
            }
        } else if let Some(ref theme) = q.theme {
            if !theme.is_empty() && theme != "all" {
                let tj: String = r.get("themes_json");
                let list: Vec<String> = serde_json::from_str(&tj).unwrap_or_default();
                if !list.iter().any(|t| t == theme) {
                    continue;
                }
            }
        }

        // Priority scoring (lower score = picked first):
        // Inside a Campaign Level, serve unseen puzzles sorted gently from easier -> harder!
        let is_due: i64 = r.get("is_due");
        let reps: i64 = r.get("repetitions");
        let score = if level_band.is_some() {
            let tier_penalty = if reps == 0 {
                0
            } else if is_due == 1 {
                600
            } else {
                1800 + (reps as i32 * 100)
            };
            tier_penalty + rating
        } else {
            let dist = (rating - adjusted_target).abs();
            let tier_penalty = if is_due == 1 {
                0
            } else if reps == 0 {
                300
            } else {
                1500 + (reps as i32 * 80)
            };
            tier_penalty + dist
        };
        candidates.push((score, r));
    }

    candidates.sort_by_key(|(s, _)| *s);
    if let Some((_, best_row)) = candidates.into_iter().next() {
        return Ok(Some(row_to_puzzle_view(&best_row)?));
    }

    // If exclude_id was the only matching puzzle, allow returning it
    if q.exclude_id.is_some() {
        let mut relaxed = q.clone();
        relaxed.exclude_id = None;
        return Box::pin(get_next_puzzle(pool, &relaxed)).await;
    }

    Ok(None)
}

pub async fn record_puzzle_completion(
    pool: &SqlitePool,
    puzzle_id: &str,
    solved_cleanly: bool,
    mistakes: u32,
    used_hint: bool,
    elapsed_ms: i64,
    woodpecker_id: Option<&str>,
) -> Result<PuzzleCompletionResult, String> {
    let row = sqlx::query("SELECT opening_slug, rating, themes_json FROM puzzles WHERE id = ?")
        .bind(puzzle_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Puzzle not found".to_string())?;

    let opening_slug: String = row.get("opening_slug");
    let puzzle_rating: i64 = row.get("rating");
    let themes_json: String = row.get("themes_json");
    let themes_list: Vec<String> = serde_json::from_str(&themes_json).unwrap_or_default();

    sqlx::query("INSERT OR IGNORE INTO opening_progress (opening_slug, rating) VALUES (?, 1200)")
        .bind(&opening_slug)
        .execute(pool)
        .await
        .ok();

    let op_row = sqlx::query(
        "SELECT rating, solved_count, attempt_count, current_streak, best_streak FROM opening_progress WHERE opening_slug = ?",
    )
    .bind(&opening_slug)
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;

    let rating_before: i64 = op_row.get("rating");
    let solved_count: i64 = op_row.get("solved_count");
    let attempt_count: i64 = op_row.get("attempt_count");
    let current_streak: i64 = op_row.get("current_streak");
    let best_streak: i64 = op_row.get("best_streak");

    // Elo update: clean solve = 1.0, messy/hint solve = 0.55, failed = 0.0
    let actual_score: f64 = if !solved_cleanly {
        0.0
    } else if mistakes == 0 && !used_hint {
        1.0
    } else {
        0.55
    };
    let expected = 1.0 / (1.0 + 10.0_f64.powf((puzzle_rating - rating_before) as f64 / 400.0));
    let k_factor = 36.0;
    let delta = (k_factor * (actual_score - expected)).round() as i64;
    let delta = if solved_cleanly && mistakes == 0 && !used_hint && delta < 4 {
        4
    } else if !solved_cleanly && delta > -4 {
        -4
    } else {
        delta
    };
    let rating_after = (rating_before + delta).clamp(600, 2800);

    let new_solved = solved_count + if solved_cleanly { 1 } else { 0 };
    let new_attempts = attempt_count + 1;
    let new_streak = if solved_cleanly && mistakes == 0 && !used_hint {
        current_streak + 1
    } else if solved_cleanly {
        current_streak
    } else {
        0
    };
    let new_best_streak = best_streak.max(new_streak);

    sqlx::query(
        r#"UPDATE opening_progress
           SET rating = ?, solved_count = ?, attempt_count = ?, current_streak = ?, best_streak = ?, updated_at = datetime('now')
           WHERE opening_slug = ?"#,
    )
    .bind(rating_after)
    .bind(new_solved)
    .bind(new_attempts)
    .bind(new_streak)
    .bind(new_best_streak)
    .bind(&opening_slug)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    // Update overall user rating (blend of opening rating delta)
    let overall_before: i64 =
        sqlx::query_scalar("SELECT overall_rating FROM user_profile WHERE id = 1")
            .fetch_one(pool)
            .await
            .unwrap_or(1200);
    let overall_after = (overall_before + (delta / 2)).clamp(600, 2800);
    sqlx::query("UPDATE user_profile SET overall_rating = ? WHERE id = 1")
        .bind(overall_after)
        .execute(pool)
        .await
        .ok();

    // Update SM-2 Spaced Repetition for this puzzle
    let quality: i32 = if !solved_cleanly {
        1
    } else if mistakes == 0 && !used_hint {
        5
    } else if mistakes <= 1 {
        4
    } else {
        3
    };

    let existing_pp = sqlx::query(
        "SELECT ease_factor, interval_days, repetitions, streak, lapses, best_time_ms FROM puzzle_progress WHERE puzzle_id = ?",
    )
    .bind(puzzle_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    let (mut ease, mut interval_days, mut reps, mut p_streak, mut lapses, mut best_time) =
        if let Some(r) = existing_pp {
            (
                r.get::<f64, _>("ease_factor"),
                r.get::<f64, _>("interval_days"),
                r.get::<i64, _>("repetitions"),
                r.get::<i64, _>("streak"),
                r.get::<i64, _>("lapses"),
                r.get::<Option<i64>, _>("best_time_ms"),
            )
        } else {
            (2.5, 0.0, 0, 0, 0, None)
        };

    if quality >= 3 {
        reps += 1;
        p_streak += 1;
        interval_days = match reps {
            1 => 1.0,
            2 => 4.0,
            _ => (interval_days * ease).clamp(4.0, 90.0),
        };
        let qf = quality as f64;
        ease = (ease + (0.1 - (5.0 - qf) * (0.08 + (5.0 - qf) * 0.02))).clamp(1.3, 2.8);
        if elapsed_ms > 0 {
            best_time = Some(match best_time {
                Some(bt) => bt.min(elapsed_ms),
                None => elapsed_ms,
            });
        }
    } else {
        reps = 0;
        p_streak = 0;
        lapses += 1;
        interval_days = 0.01; // ~15 minutes: resurface missed pattern quickly!
        ease = (ease - 0.2).max(1.3);
    }

    let next_review_mins = (interval_days * 24.0 * 60.0).round() as i64;
    sqlx::query(
        r#"INSERT INTO puzzle_progress
           (puzzle_id, ease_factor, interval_days, repetitions, streak, lapses, next_review_at, last_solved_at, best_time_ms)
           VALUES (?, ?, ?, ?, ?, ?, datetime('now', '+' || ? || ' minutes'), datetime('now'), ?)
           ON CONFLICT(puzzle_id) DO UPDATE SET
               ease_factor = excluded.ease_factor,
               interval_days = excluded.interval_days,
               repetitions = excluded.repetitions,
               streak = excluded.streak,
               lapses = excluded.lapses,
               next_review_at = excluded.next_review_at,
               last_solved_at = excluded.last_solved_at,
               best_time_ms = excluded.best_time_ms"#,
    )
    .bind(puzzle_id)
    .bind(ease)
    .bind(interval_days)
    .bind(reps)
    .bind(p_streak)
    .bind(lapses)
    .bind(next_review_mins)
    .bind(best_time)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    let woodpecker = if let Some(wp_id) = woodpecker_id {
        advance_woodpecker_session(pool, wp_id, solved_cleanly && mistakes == 0, elapsed_ms)
            .await
            .ok()
    } else {
        None
    };

    let clean_solve = solved_cleanly && mistakes == 0 && !used_hint;
    let progression = record_level_and_skill_progress(
        pool,
        &opening_slug,
        puzzle_rating as i32,
        &themes_list,
        solved_cleanly,
        clean_solve,
    )
    .await
    .ok();

    Ok(PuzzleCompletionResult {
        puzzle_id: puzzle_id.to_string(),
        solved: solved_cleanly,
        rating_before,
        rating_after,
        rating_delta: rating_after - rating_before,
        overall_rating: overall_after,
        mastery_tier: mastery_tier_for_rating(rating_after).to_string(),
        next_review_in_hours: (interval_days * 24.0 * 10.0).round() / 10.0,
        current_streak: new_streak,
        woodpecker,
        progression,
    })
}

pub async fn start_woodpecker_session(
    pool: &SqlitePool,
    opening_slug: &str,
    source_filter: &str,
    theme_filter: Option<&str>,
    set_size: usize,
) -> Result<WoodpeckerSessionView, String> {
    let target_rating: i32 = if opening_slug != "all" {
        sqlx::query_scalar::<_, i64>("SELECT rating FROM opening_progress WHERE opening_slug = ?")
            .bind(opening_slug)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()
            .unwrap_or(1200) as i32
    } else {
        1200
    };

    let rows = sqlx::query("SELECT id, opening_slug, source, rating, themes_json FROM puzzles")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;

    let mut matching: Vec<(i32, i32, String)> = Vec::new();
    for r in rows {
        let op: String = r.get("opening_slug");
        if opening_slug != "all" && op != opening_slug {
            continue;
        }
        let src: String = r.get("source");
        if !matches_source(&src, Some(source_filter)) {
            continue;
        }
        if let Some(t) = theme_filter {
            if !t.is_empty() && t != "all" {
                let tj: String = r.get("themes_json");
                let themes: Vec<String> = serde_json::from_str(&tj).unwrap_or_default();
                if !themes.iter().any(|x| x == t) {
                    continue;
                }
            }
        }
        let rating: i32 = r.get("rating");
        let dist = (rating - target_rating).abs();
        matching.push((dist, rating, r.get("id")));
    }

    if matching.is_empty() {
        return Err("No puzzles match those filters for a Woodpecker set.".to_string());
    }

    // Pick closest N puzzles to user's rating, then order them from easier -> harder inside the set!
    matching.sort_by_key(|(dist, _, _)| *dist);
    let mut chosen: Vec<(i32, String)> = matching
        .into_iter()
        .take(set_size.clamp(4, 30))
        .map(|(_, rating, id)| (rating, id))
        .collect();
    chosen.sort_by_key(|(r, _)| *r);
    let puzzle_ids: Vec<String> = chosen.into_iter().map(|(_, id)| id).collect();

    // Mark previous sessions inactive
    sqlx::query("UPDATE woodpecker_sessions SET active = 0 WHERE active = 1")
        .execute(pool)
        .await
        .ok();

    let id = Uuid::new_v4().to_string();
    let target_ms = (puzzle_ids.len() as i64) * 25_000; // 25s per puzzle baseline for Cycle 1
    let ids_json = serde_json::to_string(&puzzle_ids).unwrap_or_else(|_| "[]".into());

    sqlx::query(
        r#"INSERT INTO woodpecker_sessions
           (id, opening_slug, source_filter, cycle_number, puzzle_ids_json, current_index, solved_count, failed_count, elapsed_ms, target_ms, active)
           VALUES (?, ?, ?, 1, ?, 0, 0, 0, 0, ?, 1)"#,
    )
    .bind(&id)
    .bind(opening_slug)
    .bind(source_filter)
    .bind(&ids_json)
    .bind(target_ms)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    get_woodpecker_by_id(pool, &id)
        .await?
        .ok_or_else(|| "Failed creating Woodpecker session".into())
}

pub async fn get_active_woodpecker(pool: &SqlitePool) -> Result<Option<WoodpeckerSessionView>, String> {
    let id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM woodpecker_sessions WHERE active = 1 ORDER BY started_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    match id {
        Some(i) => get_woodpecker_by_id(pool, &i).await,
        None => Ok(None),
    }
}

pub async fn get_woodpecker_by_id(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<WoodpeckerSessionView>, String> {
    let row = sqlx::query("SELECT * FROM woodpecker_sessions WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    let Some(r) = row else {
        return Ok(None);
    };

    let puzzle_ids: Vec<String> =
        serde_json::from_str(&r.get::<String, _>("puzzle_ids_json")).unwrap_or_default();
    let cycle_history: Vec<CycleHistoryEntry> =
        serde_json::from_str(&r.get::<String, _>("cycle_history_json")).unwrap_or_default();
    let current_index = r.get::<i64, _>("current_index") as usize;
    let total_puzzles = puzzle_ids.len();

    Ok(Some(WoodpeckerSessionView {
        id: r.get("id"),
        opening_slug: r.get("opening_slug"),
        source_filter: r.get("source_filter"),
        cycle_number: r.get("cycle_number"),
        puzzle_ids,
        current_index,
        total_puzzles,
        solved_count: r.get("solved_count"),
        failed_count: r.get("failed_count"),
        elapsed_ms: r.get("elapsed_ms"),
        target_ms: r.get("target_ms"),
        completed: current_index >= total_puzzles,
        cycle_history,
    }))
}

pub async fn advance_woodpecker_session(
    pool: &SqlitePool,
    id: &str,
    solved_clean: bool,
    puzzle_elapsed_ms: i64,
) -> Result<WoodpeckerSessionView, String> {
    let Some(mut sess) = get_woodpecker_by_id(pool, id).await? else {
        return Err("Woodpecker session not found".into());
    };
    if sess.completed {
        return Ok(sess);
    }
    sess.current_index += 1;
    if solved_clean {
        sess.solved_count += 1;
    } else {
        sess.failed_count += 1;
    }
    sess.elapsed_ms += puzzle_elapsed_ms.max(500);
    sess.completed = sess.current_index >= sess.total_puzzles;

    sqlx::query(
        r#"UPDATE woodpecker_sessions
           SET current_index = ?, solved_count = ?, failed_count = ?, elapsed_ms = ?,
               completed_at = CASE WHEN ? THEN datetime('now') ELSE NULL END
           WHERE id = ?"#,
    )
    .bind(sess.current_index as i64)
    .bind(sess.solved_count)
    .bind(sess.failed_count)
    .bind(sess.elapsed_ms)
    .bind(if sess.completed { 1 } else { 0 })
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(sess)
}

pub async fn next_woodpecker_cycle(
    pool: &SqlitePool,
    id: &str,
) -> Result<WoodpeckerSessionView, String> {
    let Some(mut sess) = get_woodpecker_by_id(pool, id).await? else {
        return Err("Woodpecker session not found".into());
    };
    let total = (sess.solved_count + sess.failed_count).max(1);
    let acc = (sess.solved_count * 100) / total;
    sess.cycle_history.push(CycleHistoryEntry {
        cycle: sess.cycle_number,
        solved: sess.solved_count,
        failed: sess.failed_count,
        elapsed_ms: sess.elapsed_ms,
        accuracy_pct: acc,
    });

    let next_cycle = sess.cycle_number + 1;
    // Shrink target time by 35% each Woodpecker cycle (or beat previous cycle time!)
    let prev_ref = if sess.elapsed_ms > 0 {
        sess.elapsed_ms.min(sess.target_ms)
    } else {
        sess.target_ms
    };
    let next_target = ((prev_ref as f64) * 0.65).round().max(15_000.0) as i64;
    let hist_json = serde_json::to_string(&sess.cycle_history).unwrap_or_else(|_| "[]".into());

    sqlx::query(
        r#"UPDATE woodpecker_sessions
           SET cycle_number = ?, current_index = 0, solved_count = 0, failed_count = 0,
               elapsed_ms = 0, target_ms = ?, cycle_history_json = ?, completed_at = NULL
           WHERE id = ?"#,
    )
    .bind(next_cycle)
    .bind(next_target)
    .bind(&hist_json)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    get_woodpecker_by_id(pool, id)
        .await?
        .ok_or_else(|| "Woodpecker session vanished".into())
}

fn row_to_puzzle_view(r: &sqlx::sqlite::SqliteRow) -> Result<PuzzleView, String> {
    let fen_before: String = r.get("fen");
    let setup_move: String = r.get("setup_move_uci");
    let solution_uci: Vec<String> =
        serde_json::from_str(&r.get::<String, _>("solution_uci_json")).unwrap_or_default();
    let themes: Vec<String> =
        serde_json::from_str(&r.get::<String, _>("themes_json")).unwrap_or_default();

    let fen_start = if !setup_move.is_empty() {
        let (pos_after, _, _) = apply_uci_move(&fen_before, &setup_move)
            .map_err(|e| format!("Invalid puzzle setup move {}: {e}", setup_move))?;
        position_to_fen(&pos_after)
    } else {
        fen_before.clone()
    };

    let position_start = inspect_position(&fen_start).map_err(|e| e.to_string())?;
    let solver_color = position_start.turn.clone();
    let rating: i32 = r.get("rating");
    let lv_num = level_for_rating(rating);
    let lv_name = level_def(lv_num).map(|d| d.name).unwrap_or("Foundations").to_string();

    Ok(PuzzleView {
        id: r.get("id"),
        opening_slug: r.get("opening_slug"),
        opening_name: r.get("opening_name"),
        variant_name: r.get("variant_name"),
        source: r.get("source"),
        fen_before_setup: fen_before,
        setup_move_uci: setup_move,
        fen_start,
        solver_color,
        solution_uci,
        rating,
        level_num: lv_num,
        level_name: lv_name,
        themes,
        title: r.get("title"),
        concept_summary: r.get("concept_summary"),
        explanation: r.get("explanation"),
        hint_text: r.get("hint_text"),
        eval_cp: r.get("eval_cp"),
        position_start,
        streak: r.get("streak"),
        repetitions: r.get("repetitions"),
        is_due_review: r.get::<i64, _>("is_due") != 0,
    })
}
