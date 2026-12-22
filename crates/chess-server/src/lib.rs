//! HTTP layer: static hosting of the web app, user accounts and a small JSON engine API.
//!
//! * `GET  /healthz`       → `ok`
//! * `GET  /api/version`   → engine name and version
//! * `POST /api/bestmove`  → best move for a position (bounded time, bounded concurrency)
//! * `/api/auth/*`, `/api/state`, `/api/games` → accounts, see [`accounts`]
//! * everything else       → files from the built web app (`web/dist`), with an
//!   `index.html` fallback.

pub mod accounts;
pub mod db;

use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use chess_core::search::{Limits, mate_in};
use chess_core::skill::{choose_move, level};
use chess_core::{Game, START_FEN, Searcher, to_san};
use db::Db;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

pub const MAX_MOVETIME_MS: u64 = 3_000;
pub const MAX_DEPTH: i32 = 20;
pub const MAX_MOVES: usize = 1_000;

#[derive(Clone)]
pub struct AppState {
    permits: Arc<Semaphore>,
    db: Db,
    /// Password hashing is deliberately expensive: this many at once, the rest wait.
    hashing: Arc<Semaphore>,
    limits: Arc<accounts::Limits>,
    client_ip_header: Option<HeaderName>,
}

impl AppState {
    pub fn new(concurrency: usize, db: Db) -> AppState {
        AppState {
            permits: Arc::new(Semaphore::new(concurrency.max(1))),
            db,
            hashing: Arc::new(Semaphore::new(2)),
            limits: Arc::default(),
            client_ip_header: None,
        }
    }

    /// Header in which the reverse proxy passes on the visitor's address, such as `x-real-ip`.
    /// Set it only if the proxy always overwrites or appends to that header.
    pub fn client_ip_header(mut self, name: HeaderName) -> AppState {
        self.client_ip_header = Some(name);
        self
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BestMoveRequest {
    /// Start position (defaults to the standard start).
    pub fen: Option<String>,
    /// Moves in UCI notation played from `fen`.
    #[serde(default)]
    pub moves: Vec<String>,
    /// Search time in milliseconds (default 500, max 3000).
    pub movetime_ms: Option<u64>,
    /// Fixed depth instead of time (max 20).
    pub depth: Option<i32>,
    /// Skill level 1–10; when given, the level decides the search.
    pub level: Option<u8>,
    /// Seed for the randomness of weak levels.
    pub seed: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct BestMoveResponse {
    pub bestmove: Option<String>,
    pub san: Option<String>,
    /// Centipawns from White's point of view.
    pub score_cp: i32,
    /// Moves to mate from White's point of view.
    pub mate: Option<i32>,
    pub depth: i32,
    pub nodes: u64,
    pub time_ms: u64,
    pub pv: Vec<String>,
    pub fen: String,
    pub outcome: String,
}

fn bad_request(msg: impl ToString) -> Response {
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": msg.to_string() }))).into_response()
}

async fn bestmove(State(state): State<AppState>, Json(req): Json<BestMoveRequest>) -> Response {
    if req.moves.len() > MAX_MOVES {
        return bad_request(format!("at most {MAX_MOVES} moves"));
    }
    let fen = req.fen.clone().unwrap_or_else(|| START_FEN.to_string());
    let mut game = match Game::from_fen(&fen) {
        Ok(g) => g,
        Err(e) => return bad_request(e),
    };
    for m in &req.moves {
        if let Err(e) = game.play_uci(m) {
            return bad_request(e);
        }
    }
    let Ok(permit) = state.permits.clone().try_acquire_owned() else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({ "error": "engine busy, retry shortly" })))
            .into_response();
    };
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        compute(&game, &req)
    })
    .await;
    match result {
        Ok(r) => Json(r).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "search failed").into_response(),
    }
}

/// Runs the search synchronously (also used directly by tests).
pub fn compute(game: &Game, req: &BestMoveRequest) -> BestMoveResponse {
    let pos = game.position().clone();
    let outcome = game.outcome();
    let sign = pos.side_to_move().sign();
    if outcome.is_over() {
        return BestMoveResponse {
            bestmove: None,
            san: None,
            score_cp: 0,
            mate: None,
            depth: 0,
            nodes: 0,
            time_ms: 0,
            pv: vec![],
            fen: pos.to_fen(),
            outcome: outcome.code().to_string(),
        };
    }
    let mut searcher = Searcher::new(16);
    let history = game.hash_history();
    let r = if let Some(n) = req.level {
        let mut lvl = level(n);
        lvl.movetime_ms = lvl.movetime_ms.min(MAX_MOVETIME_MS);
        choose_move(&mut searcher, &pos, &history, lvl, req.seed.unwrap_or(0), &mut |_| {})
    } else {
        let limits = match req.depth {
            Some(d) => {
                Limits { depth: Some(d.clamp(1, MAX_DEPTH)), movetime_ms: Some(MAX_MOVETIME_MS), ..Default::default() }
            }
            None => Limits::movetime(req.movetime_ms.unwrap_or(500).clamp(10, MAX_MOVETIME_MS)),
        };
        searcher.search(&pos, &history, &limits, &mut |_| {})
    };
    let best = (!r.best_move.is_null()).then_some(r.best_move);
    BestMoveResponse {
        bestmove: best.map(|m| m.to_uci()),
        san: best.map(|m| to_san(&pos, m)),
        score_cp: r.score * sign,
        mate: mate_in(r.score).map(|m| m * sign),
        depth: r.depth,
        nodes: r.nodes,
        time_ms: r.time_ms,
        pv: r.pv.iter().map(|m| m.to_uci()).collect(),
        fen: pos.to_fen(),
        outcome: outcome.code().to_string(),
    }
}

async fn version() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "name": "Chess", "version": env!("CARGO_PKG_VERSION") }))
}

/// Long-lived caching for content-hashed assets, revalidation for everything
/// else, plus a strict set of security headers.
async fn headers(req: Request, next: Next) -> Response {
    let immutable = req.uri().path().starts_with("/assets/");
    let api = req.uri().path().starts_with("/api/");
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else if api {
        "no-store"
    } else {
        "no-cache"
    };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
             img-src 'self' data: blob:; worker-src 'self'; connect-src 'self'; base-uri 'self'; \
             form-action 'self'; frame-ancestors 'none'",
        ),
    );
    res
}

pub fn router(state: AppState, dist: PathBuf) -> Router {
    let index = dist.join("index.html");
    let static_files = ServeDir::new(&dist).append_index_html_on_directories(true).fallback(ServeFile::new(index));
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/version", get(version))
        .route("/api/bestmove", post(bestmove))
        .merge(accounts::routes())
        .route(
            "/api/{*rest}",
            any(|| async { (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "not-found" }))) }),
        )
        .fallback_service(static_files)
        .layer(middleware::from_fn(headers))
        .layer(CompressionLayer::new())
        .with_state(state)
}
