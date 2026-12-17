use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::path::Path;
use std::str::FromStr;

pub async fn init_db(data_dir: &Path) -> Result<SqlitePool, sqlx::Error> {
    std::fs::create_dir_all(data_dir).ok();
    let db_path = data_dir.join("chess.db");
    let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePool::connect_with(opts).await?;
    run_migrations(&pool).await?;
    Ok(pool)
}

async fn run_migrations(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let schema = r#"
    CREATE TABLE IF NOT EXISTS user_profile (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        display_name TEXT NOT NULL DEFAULT 'Player',
        overall_rating INTEGER NOT NULL DEFAULT 1200,
        xp INTEGER NOT NULL DEFAULT 0,
        daily_goal INTEGER NOT NULL DEFAULT 5,
        daily_solved INTEGER NOT NULL DEFAULT 0,
        daily_date TEXT NOT NULL DEFAULT (date('now')),
        board_theme TEXT NOT NULL DEFAULT 'walnut',
        sound_enabled INTEGER NOT NULL DEFAULT 1,
        show_eval_bar INTEGER NOT NULL DEFAULT 0,
        unlock_all_levels INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE IF NOT EXISTS level_progress (
        opening_slug TEXT NOT NULL,
        level_num INTEGER NOT NULL,
        solved_count INTEGER NOT NULL DEFAULT 0,
        clean_count INTEGER NOT NULL DEFAULT 0,
        attempt_count INTEGER NOT NULL DEFAULT 0,
        stars INTEGER NOT NULL DEFAULT 0,
        cleared_at TEXT,
        updated_at TEXT NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (opening_slug, level_num)
    );

    CREATE TABLE IF NOT EXISTS skill_progress (
        skill_slug TEXT PRIMARY KEY,
        xp INTEGER NOT NULL DEFAULT 0,
        solved_count INTEGER NOT NULL DEFAULT 0,
        clean_count INTEGER NOT NULL DEFAULT 0,
        attempt_count INTEGER NOT NULL DEFAULT 0,
        current_streak INTEGER NOT NULL DEFAULT 0,
        best_rating_solved INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE IF NOT EXISTS opening_progress (
        opening_slug TEXT PRIMARY KEY,
        rating INTEGER NOT NULL DEFAULT 1200,
        solved_count INTEGER NOT NULL DEFAULT 0,
        attempt_count INTEGER NOT NULL DEFAULT 0,
        current_streak INTEGER NOT NULL DEFAULT 0,
        best_streak INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE IF NOT EXISTS puzzles (
        id TEXT PRIMARY KEY,
        opening_slug TEXT NOT NULL,
        opening_name TEXT NOT NULL,
        variant_name TEXT NOT NULL DEFAULT 'Main Line',
        source TEXT NOT NULL DEFAULT 'opening_curated',
        fen TEXT NOT NULL,
        setup_move_uci TEXT NOT NULL DEFAULT '',
        solution_uci_json TEXT NOT NULL,
        rating INTEGER NOT NULL DEFAULT 1200,
        themes_json TEXT NOT NULL DEFAULT '[]',
        title TEXT NOT NULL,
        concept_summary TEXT NOT NULL,
        explanation TEXT NOT NULL,
        hint_text TEXT NOT NULL DEFAULT '',
        eval_cp INTEGER NOT NULL DEFAULT 300,
        game_id TEXT,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE INDEX IF NOT EXISTS idx_puzzles_opening ON puzzles(opening_slug);
    CREATE INDEX IF NOT EXISTS idx_puzzles_source ON puzzles(source);
    CREATE INDEX IF NOT EXISTS idx_puzzles_rating ON puzzles(rating);

    CREATE TABLE IF NOT EXISTS puzzle_progress (
        puzzle_id TEXT PRIMARY KEY REFERENCES puzzles(id) ON DELETE CASCADE,
        ease_factor REAL NOT NULL DEFAULT 2.5,
        interval_days REAL NOT NULL DEFAULT 0.0,
        repetitions INTEGER NOT NULL DEFAULT 0,
        streak INTEGER NOT NULL DEFAULT 0,
        lapses INTEGER NOT NULL DEFAULT 0,
        next_review_at TEXT NOT NULL DEFAULT (datetime('now')),
        last_solved_at TEXT,
        best_time_ms INTEGER
    );

    CREATE TABLE IF NOT EXISTS woodpecker_sessions (
        id TEXT PRIMARY KEY,
        opening_slug TEXT NOT NULL,
        source_filter TEXT NOT NULL DEFAULT 'all',
        cycle_number INTEGER NOT NULL DEFAULT 1,
        puzzle_ids_json TEXT NOT NULL,
        current_index INTEGER NOT NULL DEFAULT 0,
        solved_count INTEGER NOT NULL DEFAULT 0,
        failed_count INTEGER NOT NULL DEFAULT 0,
        elapsed_ms INTEGER NOT NULL DEFAULT 0,
        target_ms INTEGER NOT NULL DEFAULT 300000,
        cycle_history_json TEXT NOT NULL DEFAULT '[]',
        active INTEGER NOT NULL DEFAULT 1,
        started_at TEXT NOT NULL DEFAULT (datetime('now')),
        completed_at TEXT
    );

    CREATE TABLE IF NOT EXISTS imported_games (
        id TEXT PRIMARY KEY,
        source TEXT NOT NULL,
        external_id TEXT,
        white_name TEXT NOT NULL,
        black_name TEXT NOT NULL,
        player_color TEXT NOT NULL DEFAULT 'white',
        result TEXT NOT NULL DEFAULT '*',
        opening_slug TEXT NOT NULL,
        opening_name TEXT NOT NULL,
        eco TEXT NOT NULL DEFAULT '',
        pgn TEXT NOT NULL,
        played_at TEXT NOT NULL DEFAULT (datetime('now')),
        mined_puzzles_count INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE INDEX IF NOT EXISTS idx_imported_games_opening ON imported_games(opening_slug);

    CREATE TABLE IF NOT EXISTS p2p_identity (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        secret_key_hex TEXT NOT NULL,
        invite_token TEXT NOT NULL,
        hosting_open INTEGER NOT NULL DEFAULT 1,
        display_name TEXT NOT NULL DEFAULT 'Player'
    );

    CREATE TABLE IF NOT EXISTS p2p_friends (
        id TEXT PRIMARY KEY,
        alias TEXT NOT NULL,
        endpoint_id TEXT NOT NULL UNIQUE,
        invite_address TEXT NOT NULL,
        last_seen_at TEXT,
        created_at TEXT NOT NULL DEFAULT (datetime('now'))
    );

    CREATE TABLE IF NOT EXISTS p2p_matches (
        id TEXT PRIMARY KEY,
        peer_endpoint_id TEXT NOT NULL,
        peer_name TEXT NOT NULL,
        local_color TEXT NOT NULL,
        time_control_secs INTEGER NOT NULL DEFAULT 600,
        increment_secs INTEGER NOT NULL DEFAULT 0,
        white_ms INTEGER NOT NULL DEFAULT 600000,
        black_ms INTEGER NOT NULL DEFAULT 600000,
        status TEXT NOT NULL DEFAULT 'active',
        result TEXT NOT NULL DEFAULT '*',
        fen TEXT NOT NULL,
        moves_uci_json TEXT NOT NULL DEFAULT '[]',
        moves_san_json TEXT NOT NULL DEFAULT '[]',
        pgn TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );
    "#;

    for stmt in schema.split(';') {
        let s = stmt.trim();
        if !s.is_empty() {
            sqlx::query(s).execute(pool).await?;
        }
    }

    // Idempotent column migrations for existing local databases
    for alter in [
        "ALTER TABLE user_profile ADD COLUMN xp INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE user_profile ADD COLUMN daily_goal INTEGER NOT NULL DEFAULT 5",
        "ALTER TABLE user_profile ADD COLUMN daily_solved INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE user_profile ADD COLUMN daily_date TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE user_profile ADD COLUMN unlock_all_levels INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = sqlx::query(alter).execute(pool).await;
    }

    sqlx::query(
        "INSERT OR IGNORE INTO user_profile (id, display_name, overall_rating) VALUES (1, 'Player', 1200)",
    )
    .execute(pool)
    .await?;

    for slug in [
        "london_system",
        "ruy_lopez",
        "kings_indian_defense",
        "caro_kann_defense",
    ] {
        sqlx::query("INSERT OR IGNORE INTO opening_progress (opening_slug, rating) VALUES (?, 1200)")
            .bind(slug)
            .execute(pool)
            .await?;
    }

    Ok(())
}
