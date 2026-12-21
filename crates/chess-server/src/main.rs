//! `chess-server`: serves the RustChess web app and engine API.
//!
//! Environment variables: `HOST` (default 127.0.0.1), `PORT` (default 8080),
//! `DIST_DIR` (default `web/dist`), `ENGINE_CONCURRENCY` (default: CPU count).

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

    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid HOST/PORT");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind address");
    println!("RustChess server listening on http://{addr} (static files: {})", dist.display());
    axum::serve(listener, router(AppState::new(concurrency), dist))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server error");
}
