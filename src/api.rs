use crate::chess_rules::{apply_uci_move, inspect_position, parse_pgn_games, position_to_fen};
use crate::engine::{CoachMoveFeedback, StockfishManager};
use crate::importers::{
    import_from_chesscom, import_from_lichess, import_lichess_puzzle_csv, import_pgn_games,
    mine_and_store_game_puzzles, ImportedGameRow,
};
use crate::levels::get_progression_overview;
use crate::openings::core_opening_guides;
use crate::p2p::P2pManager;
use crate::puzzles::{
    get_active_woodpecker, get_next_puzzle, get_opening_progress_list, get_puzzle_by_id,
    get_theme_counts, next_woodpecker_cycle, record_puzzle_completion, start_woodpecker_session,
    PuzzleQuery,
};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use shakmaty::{Color, Position};
use sqlx::{Row, SqlitePool};
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub engine: StockfishManager,
    pub p2p: P2pManager,
}

pub fn build_router(state: Arc<AppState>, web_dir: std::path::PathBuf) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/profile", get(get_profile).post(update_profile))
        .route("/progression", get(get_progression))
        .route("/openings", get(get_openings))
        .route("/puzzles/next", get(next_puzzle))
        .route("/puzzles/themes", get(puzzle_themes))
        .route("/puzzles/{id}", get(get_puzzle))
        .route("/puzzles/{id}/check-move", post(check_puzzle_move))
        .route("/puzzles/{id}/complete", post(complete_puzzle))
        .route("/woodpecker/active", get(active_woodpecker))
        .route("/woodpecker/start", post(start_woodpecker))
        .route("/woodpecker/{id}/next-cycle", post(advance_woodpecker_cycle))
        .route("/engine/analyze", post(analyze_position))
        .route("/board/inspect", post(inspect_board))
        .route("/board/apply-move", post(apply_board_move))
        .route("/games", get(list_games))
        .route("/games/{id}/mine", post(mine_game))
        .route("/import/pgn", post(api_import_pgn))
        .route("/import/lichess", post(api_import_lichess))
        .route("/import/chesscom", post(api_import_chesscom))
        .route("/import/lichess-puzzles-csv", post(api_import_lichess_csv))
        .route("/p2p/status", get(p2p_status))
        .route("/p2p/hosting", post(p2p_set_hosting))
        .route("/p2p/rotate-invite", post(p2p_rotate_invite))
        .route("/p2p/profile", post(p2p_set_name))
        .route("/p2p/friends", get(p2p_list_friends).post(p2p_add_friend))
        .route("/p2p/friends/{id}", delete(p2p_delete_friend))
        .route("/p2p/friends/{id}/ping", post(p2p_ping_friend))
        .route("/p2p/challenge", post(p2p_challenge))
        .route("/p2p/challenge/{id}/respond", post(p2p_respond_challenge))
        .route("/p2p/match/active", get(p2p_active_match))
        .route("/p2p/match/{id}/move", post(p2p_match_move))
        .route("/p2p/match/{id}/chat", post(p2p_match_chat))
        .route("/p2p/match/{id}/action", post(p2p_match_action));

    Router::new()
        .nest("/api", api)
        .route("/ws/p2p", get(p2p_ws))
        .fallback_service(ServeDir::new(web_dir).append_index_html_on_directories(true))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": msg.into() })))
}

async fn health(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (sf_ok, sf_name, sf_path) = st.engine.status().await;
    let total_puzzles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM puzzles")
        .fetch_one(&st.pool)
        .await
        .unwrap_or(0);
    let total_games: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imported_games")
        .fetch_one(&st.pool)
        .await
        .unwrap_or(0);

    Json(json!({
        "ok": true,
        "stockfish": {
            "available": sf_ok,
            "name": sf_name,
            "path": sf_path,
        },
        "p2p": {
            "endpoint_id": st.p2p.endpoint_id(),
        },
        "counts": {
            "puzzles": total_puzzles,
            "games": total_games,
        }
    }))
}

async fn get_profile(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let row = sqlx::query(
        "SELECT display_name, overall_rating, xp, daily_goal, daily_solved, board_theme, sound_enabled, show_eval_bar, unlock_all_levels FROM user_profile WHERE id = 1",
    )
    .fetch_one(&st.pool)
    .await;

    match row {
        Ok(r) => Json(json!({
            "display_name": r.get::<String, _>("display_name"),
            "overall_rating": r.get::<i64, _>("overall_rating"),
            "xp": r.get::<i64, _>("xp"),
            "daily_goal": r.get::<i64, _>("daily_goal"),
            "daily_solved": r.get::<i64, _>("daily_solved"),
            "board_theme": r.get::<String, _>("board_theme"),
            "sound_enabled": r.get::<i64, _>("sound_enabled") != 0,
            "show_eval_bar": r.get::<i64, _>("show_eval_bar") != 0,
            "unlock_all_levels": r.get::<i64, _>("unlock_all_levels") != 0,
        }))
        .into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct UpdateProfileReq {
    display_name: Option<String>,
    board_theme: Option<String>,
    sound_enabled: Option<bool>,
    show_eval_bar: Option<bool>,
    unlock_all_levels: Option<bool>,
    daily_goal: Option<i64>,
}

async fn update_profile(
    State(st): State<Arc<AppState>>,
    Json(req): Json<UpdateProfileReq>,
) -> impl IntoResponse {
    if let Some(ref name) = req.display_name {
        let _ = st.p2p.set_display_name(name).await;
    }
    if let Some(ref theme) = req.board_theme {
        sqlx::query("UPDATE user_profile SET board_theme = ? WHERE id = 1")
            .bind(theme)
            .execute(&st.pool)
            .await
            .ok();
    }
    if let Some(sound) = req.sound_enabled {
        sqlx::query("UPDATE user_profile SET sound_enabled = ? WHERE id = 1")
            .bind(if sound { 1 } else { 0 })
            .execute(&st.pool)
            .await
            .ok();
    }
    if let Some(eval_bar) = req.show_eval_bar {
        sqlx::query("UPDATE user_profile SET show_eval_bar = ? WHERE id = 1")
            .bind(if eval_bar { 1 } else { 0 })
            .execute(&st.pool)
            .await
            .ok();
    }
    if let Some(unlock_all) = req.unlock_all_levels {
        sqlx::query("UPDATE user_profile SET unlock_all_levels = ? WHERE id = 1")
            .bind(if unlock_all { 1 } else { 0 })
            .execute(&st.pool)
            .await
            .ok();
    }
    if let Some(goal) = req.daily_goal {
        sqlx::query("UPDATE user_profile SET daily_goal = ? WHERE id = 1")
            .bind(goal.clamp(1, 50))
            .execute(&st.pool)
            .await
            .ok();
    }
    get_profile(State(st)).await
}

#[derive(Deserialize)]
struct ProgressionQuery {
    opening: Option<String>,
    source: Option<String>,
}

async fn get_progression(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ProgressionQuery>,
) -> impl IntoResponse {
    let op = q.opening.as_deref().unwrap_or("all");
    let src = q.source.as_deref().unwrap_or("all");
    match get_progression_overview(&st.pool, op, src).await {
        Ok(overview) => Json(overview).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn get_openings(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let guides = core_opening_guides();
    let progress = get_opening_progress_list(&st.pool).await.unwrap_or_default();

    // Also summarize frequently played openings detected from user's imported games
    let freq_rows = sqlx::query(
        r#"SELECT opening_slug, opening_name, COUNT(*) AS game_count, SUM(mined_puzzles_count) AS mined_count
           FROM imported_games
           GROUP BY opening_slug, opening_name
           ORDER BY game_count DESC"#,
    )
    .fetch_all(&st.pool)
    .await
    .unwrap_or_default();

    let frequent_openings: Vec<Value> = freq_rows
        .into_iter()
        .map(|r| {
            json!({
                "opening_slug": r.get::<String, _>("opening_slug"),
                "opening_name": r.get::<String, _>("opening_name"),
                "game_count": r.get::<i64, _>("game_count"),
                "mined_count": r.get::<Option<i64>, _>("mined_count").unwrap_or(0),
            })
        })
        .collect();

    Json(json!({
        "guides": guides,
        "progress": progress,
        "frequent_openings": frequent_openings,
    }))
}

async fn next_puzzle(
    State(st): State<Arc<AppState>>,
    Query(q): Query<PuzzleQuery>,
) -> impl IntoResponse {
    match get_next_puzzle(&st.pool, &q).await {
        Ok(Some(p)) => Json(json!({ "puzzle": p })).into_response(),
        Ok(None) => Json(json!({
            "puzzle": null,
            "message": "No puzzles match your current filters. Try switching source to 'Both' or clearing the theme filter."
        }))
        .into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ThemesQuery {
    opening: Option<String>,
    source: Option<String>,
}

async fn puzzle_themes(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ThemesQuery>,
) -> impl IntoResponse {
    match get_theme_counts(&st.pool, q.opening.as_deref(), q.source.as_deref()).await {
        Ok(themes) => Json(json!({ "themes": themes })).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn get_puzzle(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match get_puzzle_by_id(&st.pool, &id).await {
        Ok(Some(p)) => Json(json!({ "puzzle": p })).into_response(),
        Ok(None) => err_resp(StatusCode::NOT_FOUND, "Puzzle not found").into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct CheckMoveReq {
    fen: String,
    step_index: usize,
    played_uci: String,
}

async fn check_puzzle_move(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<CheckMoveReq>,
) -> impl IntoResponse {
    let puzzle = match get_puzzle_by_id(&st.pool, &id).await {
        Ok(Some(p)) => p,
        Ok(None) => return err_resp(StatusCode::NOT_FOUND, "Puzzle not found").into_response(),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    };

    let Some(expected_uci) = puzzle.solution_uci.get(req.step_index) else {
        return err_resp(StatusCode::BAD_REQUEST, "Invalid puzzle step index").into_response();
    };

    let feedback = match st
        .engine
        .evaluate_puzzle_move(&req.fen, expected_uci, &req.played_uci)
        .await
    {
        Ok(fb) => fb,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    };

    let mut next_fen = req.fen.clone();
    let mut opponent_reply_uci: Option<String> = None;
    let mut next_step_index = req.step_index;
    let mut puzzle_solved = false;

    if matches!(feedback, CoachMoveFeedback::BestMove { .. }) {
        if let Ok((after_user, _, _)) = apply_uci_move(&req.fen, &req.played_uci) {
            next_fen = position_to_fen(&after_user);
            next_step_index = req.step_index + 1;

            if next_step_index >= puzzle.solution_uci.len() || after_user.is_checkmate() {
                puzzle_solved = true;
            } else if let Some(opp_uci) = puzzle.solution_uci.get(next_step_index) {
                opponent_reply_uci = Some(opp_uci.clone());
                if let Ok((after_opp, _, _)) = apply_uci_move(&next_fen, opp_uci) {
                    next_fen = position_to_fen(&after_opp);
                    next_step_index += 1;
                    if next_step_index >= puzzle.solution_uci.len() {
                        puzzle_solved = true;
                    }
                }
            }
        }
    }

    let next_position = inspect_position(&next_fen).ok();

    Json(json!({
        "feedback": feedback,
        "next_fen": next_fen,
        "opponent_reply_uci": opponent_reply_uci,
        "next_step_index": next_step_index,
        "puzzle_solved": puzzle_solved,
        "next_position": next_position,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct CompletePuzzleReq {
    solved: bool,
    mistakes: u32,
    used_hint: bool,
    elapsed_ms: i64,
    woodpecker_id: Option<String>,
}

async fn complete_puzzle(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<CompletePuzzleReq>,
) -> impl IntoResponse {
    match record_puzzle_completion(
        &st.pool,
        &id,
        req.solved,
        req.mistakes,
        req.used_hint,
        req.elapsed_ms,
        req.woodpecker_id.as_deref(),
    )
    .await
    {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn active_woodpecker(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    match get_active_woodpecker(&st.pool).await {
        Ok(sess) => Json(json!({ "session": sess })).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct StartWoodpeckerReq {
    opening: Option<String>,
    source: Option<String>,
    theme: Option<String>,
    set_size: Option<usize>,
}

async fn start_woodpecker(
    State(st): State<Arc<AppState>>,
    Json(req): Json<StartWoodpeckerReq>,
) -> impl IntoResponse {
    let opening = req.opening.as_deref().unwrap_or("all");
    let source = req.source.as_deref().unwrap_or("all");
    let size = req.set_size.unwrap_or(10);
    match start_woodpecker_session(&st.pool, opening, source, req.theme.as_deref(), size).await {
        Ok(sess) => Json(json!({ "session": sess })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn advance_woodpecker_cycle(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match next_woodpecker_cycle(&st.pool, &id).await {
        Ok(sess) => Json(json!({ "session": sess })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct AnalyzeReq {
    fen: String,
    depth: Option<u8>,
    multipv: Option<u8>,
}

async fn analyze_position(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AnalyzeReq>,
) -> impl IntoResponse {
    match st
        .engine
        .analyze(&req.fen, req.depth.unwrap_or(14), req.multipv.unwrap_or(3))
        .await
    {
        Ok(analysis) => Json(analysis).into_response(),
        Err(e) => err_resp(StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
    }
}

#[derive(Deserialize)]
struct InspectBoardReq {
    fen: String,
}

async fn inspect_board(Json(req): Json<InspectBoardReq>) -> impl IntoResponse {
    match inspect_position(&req.fen) {
        Ok(pos) => Json(pos).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct ApplyBoardMoveReq {
    fen: String,
    uci: String,
}

async fn apply_board_move(Json(req): Json<ApplyBoardMoveReq>) -> impl IntoResponse {
    match apply_uci_move(&req.fen, &req.uci) {
        Ok((pos, _, san)) => {
            let next_fen = position_to_fen(&pos);
            let state = inspect_position(&next_fen).ok();
            Json(json!({ "fen": next_fen, "san": san, "position": state })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn list_games(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let rows = sqlx::query(
        r#"SELECT id, source, white_name, black_name, player_color, result, opening_slug, opening_name, eco, played_at, mined_puzzles_count
           FROM imported_games ORDER BY created_at DESC LIMIT 60"#,
    )
    .fetch_all(&st.pool)
    .await;

    match rows {
        Ok(list) => {
            let games: Vec<ImportedGameRow> = list
                .into_iter()
                .map(|r| ImportedGameRow {
                    id: r.get("id"),
                    source: r.get("source"),
                    white_name: r.get("white_name"),
                    black_name: r.get("black_name"),
                    player_color: r.get("player_color"),
                    result: r.get("result"),
                    opening_slug: r.get("opening_slug"),
                    opening_name: r.get("opening_name"),
                    eco: r.get("eco"),
                    played_at: r.get("played_at"),
                    mined_puzzles_count: r.get("mined_puzzles_count"),
                })
                .collect();
            Json(json!({ "games": games })).into_response()
        }
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn mine_game(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let row = sqlx::query(
        "SELECT pgn, player_color, opening_slug, opening_name FROM imported_games WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&st.pool)
    .await;

    let Ok(Some(r)) = row else {
        return err_resp(StatusCode::NOT_FOUND, "Game not found").into_response();
    };
    let pgn: String = r.get("pgn");
    let player_color_str: String = r.get("player_color");
    let opening_slug: String = r.get("opening_slug");
    let opening_name: String = r.get("opening_name");
    let color = if player_color_str == "black" {
        Color::Black
    } else {
        Color::White
    };

    let parsed = parse_pgn_games(&pgn);
    let Some(game) = parsed.first() else {
        return err_resp(StatusCode::BAD_REQUEST, "Stored PGN has no moves").into_response();
    };

    match mine_and_store_game_puzzles(
        &st.pool,
        &st.engine,
        &id,
        &game.moves_uci,
        Some(color),
        &opening_slug,
        &opening_name,
        4,
    )
    .await
    {
        Ok(mined) => Json(json!({
            "game_id": id,
            "puzzles_mined": mined,
            "message": format!("Mined {} tactical puzzle(s) from this {} game.", mined, opening_name)
        }))
        .into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ImportPgnReq {
    pgn: String,
    username: Option<String>,
    auto_mine: Option<bool>,
}

async fn api_import_pgn(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ImportPgnReq>,
) -> impl IntoResponse {
    match import_pgn_games(
        &st.pool,
        &st.engine,
        &req.pgn,
        "pgn",
        req.username.as_deref(),
        req.auto_mine.unwrap_or(true),
        3,
    )
    .await
    {
        Ok(summary) => Json(summary).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ImportUserGamesReq {
    username: String,
    max_games: Option<usize>,
    auto_mine: Option<bool>,
}

async fn api_import_lichess(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ImportUserGamesReq>,
) -> impl IntoResponse {
    match import_from_lichess(
        &st.pool,
        &st.engine,
        &req.username,
        req.max_games.unwrap_or(6),
        req.auto_mine.unwrap_or(true),
    )
    .await
    {
        Ok(summary) => Json(summary).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn api_import_chesscom(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ImportUserGamesReq>,
) -> impl IntoResponse {
    match import_from_chesscom(
        &st.pool,
        &st.engine,
        &req.username,
        req.max_games.unwrap_or(6),
        req.auto_mine.unwrap_or(true),
    )
    .await
    {
        Ok(summary) => Json(summary).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ImportCsvReq {
    csv: String,
    only_repertoire: Option<bool>,
}

async fn api_import_lichess_csv(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ImportCsvReq>,
) -> impl IntoResponse {
    match import_lichess_puzzle_csv(&st.pool, &req.csv, req.only_repertoire.unwrap_or(true)).await {
        Ok(count) => Json(json!({
            "imported": count,
            "message": format!("Imported {} Lichess puzzle(s) into your local library.", count)
        }))
        .into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

// === P2P Endpoints ===

async fn p2p_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    Json(st.p2p.status().await)
}

#[derive(Deserialize)]
struct HostingReq {
    open: bool,
}

async fn p2p_set_hosting(
    State(st): State<Arc<AppState>>,
    Json(req): Json<HostingReq>,
) -> impl IntoResponse {
    match st.p2p.set_hosting_open(req.open).await {
        Ok(status) => Json(status).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn p2p_rotate_invite(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    match st.p2p.rotate_invite_token().await {
        Ok(status) => Json(status).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct P2pNameReq {
    display_name: String,
}

async fn p2p_set_name(
    State(st): State<Arc<AppState>>,
    Json(req): Json<P2pNameReq>,
) -> impl IntoResponse {
    match st.p2p.set_display_name(&req.display_name).await {
        Ok(status) => Json(status).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn p2p_list_friends(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    match st.p2p.list_friends().await {
        Ok(friends) => Json(json!({ "friends": friends })).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct AddFriendReq {
    alias: Option<String>,
    invite_address: String,
}

async fn p2p_add_friend(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AddFriendReq>,
) -> impl IntoResponse {
    match st.p2p.add_friend(req.alias, &req.invite_address).await {
        Ok(friend) => Json(json!({ "friend": friend })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn p2p_delete_friend(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match st.p2p.delete_friend(&id).await {
        Ok(()) => Json(json!({ "deleted": true })).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn p2p_ping_friend(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    match st.p2p.ping_friend_by_id(&id).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct ChallengeReq {
    invite_address: Option<String>,
    friend_id: Option<String>,
    color: Option<String>,
    time_control_secs: Option<u64>,
    increment_secs: Option<u64>,
}

async fn p2p_challenge(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ChallengeReq>,
) -> impl IntoResponse {
    let invite = if let Some(addr) = req.invite_address {
        addr
    } else if let Some(fid) = req.friend_id {
        match sqlx::query_scalar::<_, String>(
            "SELECT invite_address FROM p2p_friends WHERE id = ?",
        )
        .bind(&fid)
        .fetch_optional(&st.pool)
        .await
        {
            Ok(Some(a)) => a,
            _ => return err_resp(StatusCode::NOT_FOUND, "Friend not found").into_response(),
        }
    } else {
        return err_resp(
            StatusCode::BAD_REQUEST,
            "Provide invite_address or friend_id",
        )
        .into_response();
    };

    match st
        .p2p
        .send_challenge(
            &invite,
            req.color.as_deref().unwrap_or("random"),
            req.time_control_secs.unwrap_or(600),
            req.increment_secs.unwrap_or(0),
        )
        .await
    {
        Ok(outgoing) => Json(json!({ "challenge": outgoing })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct RespondChallengeReq {
    accept: bool,
}

async fn p2p_respond_challenge(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<RespondChallengeReq>,
) -> impl IntoResponse {
    match st.p2p.respond_to_challenge(&id, req.accept).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn p2p_active_match(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    Json(json!({ "match_view": st.p2p.active_match_view().await }))
}

#[derive(Deserialize)]
struct P2pMoveReq {
    uci: String,
    expected_ply: Option<usize>,
}

async fn p2p_match_move(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<P2pMoveReq>,
) -> impl IntoResponse {
    match st
        .p2p
        .submit_local_move(&id, &req.uci, req.expected_ply)
        .await
    {
        Ok(mv) => Json(json!({ "match_view": mv })).into_response(),
        Err(e) if e.starts_with("CONFLICT:") => {
            err_resp(StatusCode::CONFLICT, e).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct P2pChatReq {
    text: String,
}

async fn p2p_match_chat(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<P2pChatReq>,
) -> impl IntoResponse {
    match st.p2p.send_chat(&id, &req.text).await {
        Ok(msg) => Json(json!({ "message": msg })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Deserialize)]
struct P2pActionReq {
    action: String,
}

async fn p2p_match_action(
    State(st): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<P2pActionReq>,
) -> impl IntoResponse {
    match st.p2p.perform_match_action(&id, &req.action).await {
        Ok(mv) => Json(json!({ "match_view": mv })).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn p2p_ws(ws: WebSocketUpgrade, State(st): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, st))
}

async fn handle_ws(socket: WebSocket, st: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = st.p2p.subscribe();

    // Send initial snapshot right on connect
    let initial = st.p2p.status().await;
    if let Ok(txt) = serde_json::to_string(&json!({ "event": "snapshot", "status": initial })) {
        let _ = sender.send(Message::Text(txt.into())).await;
    }

    let send_task = tokio::spawn(async move {
        while let Ok(evt) = rx.recv().await {
            if let Ok(txt) = serde_json::to_string(&evt) {
                if sender.send(Message::Text(txt.into())).await.is_err() {
                    break;
                }
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }
    send_task.abort();
}
