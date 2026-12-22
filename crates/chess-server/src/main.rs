//! `chess-server`: serves the chess web app and engine API.
//!
//! Environment variables: `HOST` (default 127.0.0.1), `PORT` (default 8080),
//! `DIST_DIR` (default `web/dist`), `ENGINE_CONCURRENCY` (default: CPU count),
//! `DATABASE_PATH` (default `data/chess.db`).

use chess_server::db::Db;
use chess_server::{AppState, router};
use std::net::SocketAddr;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let dist = PathBuf::from(std::env::var("DIST_DIR").unwrap_or_else(|_| "web/dist".into()));
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2);
    let concurrency = std::env::var("ENGINE_CONCURRENCY").ok().and_then(|v| v.parse().ok()).unwrap_or(cpus);

    if !dist.join("index.html").is_file() {
        eprintln!("warning: {} has no index.html; build the web app with `npm run build` in web/", dist.display());
    }

    let db_path = PathBuf::from(std::env::var("DATABASE_PATH").unwrap_or_else(|_| "data/chess.db".into()));
    if let Some(dir) = db_path.parent() {
        std::fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    }
    let db = Db::open(&db_path).unwrap_or_else(|e| panic!("cannot open database {}: {e}", db_path.display()));

    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid HOST/PORT");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind address");
    println!(
        "Chess server listening on http://{addr} (static files: {}, database: {})",
        dist.display(),
        db_path.display()
    );
    axum::serve(listener, router(AppState::new(concurrency, db), dist))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server error");
}
