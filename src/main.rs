use chess::{api, db, engine, p2p, puzzles};

use clap::Parser;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::info;

#[derive(Parser, Debug)]
#[command(
    name = "chess",
    about = "Chess Mate — Chess Pattern Recognition Trainer & Iroh P2P Multiplayer"
)]
struct Args {
    /// Local HTTP port for the web interface
    #[arg(long, env = "CHESS_PORT", default_value_t = 4200)]
    port: u16,

    /// Bind host address (127.0.0.1 for local-only)
    #[arg(long, env = "CHESS_HOST", default_value = "127.0.0.1")]
    host: String,

    /// Directory for SQLite database and P2P identity
    #[arg(long, env = "CHESS_DATA_DIR", default_value = ".data")]
    data_dir: PathBuf,

    /// Path to web static assets directory
    #[arg(long, env = "CHESS_WEB_DIR", default_value = "web")]
    web_dir: PathBuf,

    /// Optional explicit path to Stockfish binary
    #[arg(long, env = "CHESS_STOCKFISH_PATH")]
    stockfish: Option<PathBuf>,

    /// Optional initial display name for P2P invites
    #[arg(long, env = "CHESS_PLAYER_NAME")]
    name: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "chess=info,tower_http=warn".into()),
        )
        .init();

    let args = Args::parse();

    let pool = db::init_db(&args.data_dir)
        .await
        .expect("Failed initializing SQLite database");

    let seeded = puzzles::seed_opening_puzzles(&pool)
        .await
        .expect("Failed seeding bundled opening puzzles");
    if seeded > 0 {
        info!("Seeded {} opening pattern puzzles into SQLite", seeded);
    }

    let engine = engine::StockfishManager::new(args.stockfish).await;
    let p2p = p2p::P2pManager::new(pool.clone(), args.name)
        .await
        .expect("Failed initializing Iroh P2P manager");

    let state = Arc::new(api::AppState { pool, engine, p2p });
    let app = api::build_router(state, args.web_dir);

    let addr: SocketAddr = format!("{}:{}", args.host, args.port)
        .parse()
        .expect("Invalid bind address");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed binding HTTP listener");

    info!("Chess Mate running at http://{}", addr);
    axum::serve(listener, app).await.expect("HTTP server error");
}
