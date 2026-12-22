use axum::body::Body;
use axum::http::{Request, StatusCode};
use chess_server::db::Db;
use chess_server::{AppState, BestMoveResponse, router};
use http_body_util::BodyExt;
use std::path::PathBuf;
use std::sync::OnceLock;
use tower::ServiceExt;

/// Written once: the tests run in parallel, and rewriting a file another test is
/// reading makes it briefly empty.
fn dist() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(create_dist).clone()
}

fn create_dist() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chess-dist-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>Chess test page</title>").unwrap();
    std::fs::write(dir.join("assets/app-123.js"), "console.log(1)").unwrap();
    dir
}

async fn call(req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
    let app = router(AppState::new(2, Db::in_memory().unwrap()), dist());
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

fn post(json: &str) -> Request<Body> {
    Request::post("/api/bestmove")
        .header("content-type", "application/json")
        .body(Body::from(json.to_string()))
        .unwrap()
}

#[tokio::test]
async fn health() {
    let (s, _, body) = call(Request::get("/healthz").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn bestmove_finds_mate() {
    let (s, _, body) = call(post(r#"{"fen":"6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1","depth":4}"#)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let r: BestMoveResponse = serde_json::from_str(&body).unwrap();
    assert_eq!(r.bestmove.as_deref(), Some("a1a8"));
    assert_eq!(r.san.as_deref(), Some("Ra8#"));
    assert_eq!(r.mate, Some(1));
}

#[tokio::test]
async fn bestmove_after_moves_and_levels() {
    let (s, _, body) = call(post(r#"{"moves":["e2e4","e7e5"],"level":2,"seed":3}"#)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let r: BestMoveResponse = serde_json::from_str(&body).unwrap();
    assert!(r.bestmove.is_some());
    assert_eq!(r.outcome, "ongoing");
}

#[tokio::test]
async fn finished_game_has_no_move() {
    let (_, _, body) = call(post(r#"{"moves":["f2f3","e7e5","g2g4","d8h4"]}"#)).await;
    let r: BestMoveResponse = serde_json::from_str(&body).unwrap();
    assert_eq!(r.bestmove, None);
    assert_eq!(r.outcome, "checkmate");
}

#[tokio::test]
async fn rejects_bad_input() {
    let (s, _, _) = call(post(r#"{"fen":"not a fen"}"#)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = call(post(r#"{"moves":["e2e5"]}"#)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = call(post(r#"{"unknown":1}"#)).await;
    assert!(s.is_client_error());
}

#[tokio::test]
async fn serves_static_files_with_cache_headers() {
    let (s, h, body) = call(Request::get("/").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("Chess test page"));
    assert_eq!(h["cache-control"], "no-cache");
    assert!(h.contains_key("content-security-policy"));

    let (s, h, _) = call(Request::get("/assets/app-123.js").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(h["cache-control"].to_str().unwrap().contains("immutable"));

    // Unknown paths fall back to the app shell.
    let (s, _, body) = call(Request::get("/some/route").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("Chess test page"));
}
