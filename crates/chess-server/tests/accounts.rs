use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use chess_server::db::Db;
use chess_server::{AppState, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const GAME: &str = "/api/games/0b5c1f0e-aaaa";

fn app() -> Router {
    router(AppState::new(1, Db::in_memory().unwrap()), std::env::temp_dir().join("chess-no-dist"))
}

async fn call(app: &Router, method: Method, path: &str, cookie: &str, body: Value) -> (StatusCode, HeaderMap, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("cookie", cookie)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn cookie_of(h: &HeaderMap) -> String {
    h["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string()
}

async fn register(app: &Router, name: &str) -> String {
    let body = json!({"username": name, "password": "correct horse"});
    let (s, h, _) = call(app, Method::POST, "/api/auth/register", "", body).await;
    assert_eq!(s, StatusCode::CREATED);
    cookie_of(&h)
}

#[tokio::test]
async fn register_login_logout() {
    let app = app();
    let (s, h, v) = call(&app, Method::GET, "/api/auth/me", "", Value::Null).await;
    assert_eq!((s, &v["user"]), (StatusCode::OK, &Value::Null));
    assert_eq!(h["cache-control"], "no-store");

    let first = register(&app, "Alice").await;
    let (_, _, v) = call(&app, Method::GET, "/api/auth/me", &first, Value::Null).await;
    assert_eq!(v["user"]["username"], "Alice");

    let (s, h, _) = call(&app, Method::POST, "/api/auth/logout", &first, Value::Null).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(h["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    let (s, _, _) = call(&app, Method::GET, "/api/state", &first, Value::Null).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "a signed-out token must stop working");

    // User names ignore case; passwords do not.
    let creds = json!({"username": "alice", "password": "correct horse"});
    let (s, h, v) = call(&app, Method::POST, "/api/auth/login", "", creds).await;
    assert_eq!((s, &v["username"]), (StatusCode::OK, &json!("Alice")));
    let set = h["set-cookie"].to_str().unwrap();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Lax"));
    assert_ne!(cookie_of(&h), first);
}

#[tokio::test]
async fn rejects_bad_credentials() {
    let app = app();
    register(&app, "alice").await;
    for (name, pass, status, code) in [
        ("ALICE", "another password", StatusCode::CONFLICT, "username-taken"),
        ("al", "another password", StatusCode::BAD_REQUEST, "bad-username"),
        ("a b c", "another password", StatusCode::BAD_REQUEST, "bad-username"),
        ("bob", "short", StatusCode::BAD_REQUEST, "short-password"),
    ] {
        let body = json!({"username": name, "password": pass});
        let (s, _, v) = call(&app, Method::POST, "/api/auth/register", "", body).await;
        assert_eq!((s, &v["error"]), (status, &json!(code)));
    }
    // A wrong password and an unknown user look the same.
    for name in ["alice", "nobody"] {
        let body = json!({"username": name, "password": "wrong password"});
        let (s, h, v) = call(&app, Method::POST, "/api/auth/login", "", body).await;
        assert_eq!((s, &v["error"]), (StatusCode::UNAUTHORIZED, &json!("wrong-credentials")));
        assert!(!h.contains_key("set-cookie"));
    }
}

#[tokio::test]
async fn pauses_password_guessing() {
    let app = app();
    register(&app, "alice").await;
    let wrong = json!({"username": "alice", "password": "wrong password"});
    for _ in 0..10 {
        let (s, _, _) = call(&app, Method::POST, "/api/auth/login", "", wrong.clone()).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
    let right = json!({"username": "Alice", "password": "correct horse"});
    let (s, _, _) = call(&app, Method::POST, "/api/auth/login", "", right).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn state_and_games_belong_to_their_user() {
    let app = app();
    let (alice, bob) = (register(&app, "alice").await, register(&app, "bob").await);
    for path in ["/api/state", "/api/games"] {
        let (s, _, _) = call(&app, Method::GET, path, "", Value::Null).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }

    let state = json!({"settings": {"lang": "vi"}});
    let (s, _, _) = call(&app, Method::PUT, "/api/state", &alice, state.clone()).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, Method::GET, "/api/state", &alice, Value::Null).await.2, state);
    assert_eq!(call(&app, Method::GET, "/api/state", &bob, Value::Null).await.2, Value::Null);

    // The server works out the result of a mate itself; repeating a save adds nothing.
    let mate = json!({"mode": "ai", "human": "b", "level": 3, "moves": ["f2f3", "e7e5", "g2g4", "d8h4"],
                      "code": "resign", "result": "1-0"});
    for _ in 0..2 {
        let (s, _, _) = call(&app, Method::PUT, GAME, &alice, mate.clone()).await;
        assert_eq!(s, StatusCode::NO_CONTENT);
    }
    let (_, _, games) = call(&app, Method::GET, "/api/games", &alice, Value::Null).await;
    assert_eq!(games.as_array().unwrap().len(), 1);
    assert_eq!((&games[0]["code"], &games[0]["result"]), (&json!("checkmate"), &json!("0-1")));
    assert_eq!(call(&app, Method::GET, "/api/games", &bob, Value::Null).await.2, json!([]));
}

#[tokio::test]
async fn rejects_illegal_and_unfinished_games() {
    let app = app();
    let alice = register(&app, "alice").await;
    let game = |moves: Value, code: &str, result: &str| json!({"mode": "pvp", "human": "w", "level": 1, "moves": moves, "code": code, "result": result});
    for bad in [
        game(json!(["e2e5"]), "resign", "1-0"),
        game(json!(["e2e4"]), "checkmate", "1-0"),
        game(json!(["e2e4"]), "agreement", "1-0"),
        game(json!([]), "resign", "1-0"),
    ] {
        let (s, _, v) = call(&app, Method::PUT, GAME, &alice, bad).await;
        assert_eq!((s, &v["error"]), (StatusCode::BAD_REQUEST, &json!("bad-game")));
    }
    let (s, _, _) = call(&app, Method::PUT, GAME, &alice, game(json!(["e2e4"]), "resign", "1-0")).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn unknown_api_paths_are_not_the_app() {
    let (s, _, v) = call(&app(), Method::GET, "/api/nope", "", Value::Null).await;
    assert_eq!((s, &v["error"]), (StatusCode::NOT_FOUND, &json!("not-found")));
}

const PASSWORD: &str = "correct horse";

async fn post(app: &Router, path: &str, cookie: &str, body: Value) -> (StatusCode, HeaderMap, Value) {
    call(app, Method::POST, path, cookie, body).await
}

async fn signed_in(app: &Router, cookie: &str) -> bool {
    call(app, Method::GET, "/api/state", cookie, Value::Null).await.0 == StatusCode::OK
}

#[tokio::test]
async fn changing_the_password_signs_out_other_devices() {
    let app = app();
    let here = register(&app, "alice").await;
    let login = |p: &str| json!({"username": "alice", "password": p});
    let there = cookie_of(&post(&app, "/api/auth/login", "", login(PASSWORD)).await.1);
    let change = |old: &str, new: &str| json!({"password": old, "new_password": new});

    let (s, _, v) = post(&app, "/api/auth/password", &here, change("wrong password", "battery staple")).await;
    assert_eq!((s, &v["error"]), (StatusCode::FORBIDDEN, &json!("wrong-password")));
    let (s, _, v) = post(&app, "/api/auth/password", &here, change(PASSWORD, "short")).await;
    assert_eq!((s, &v["error"]), (StatusCode::BAD_REQUEST, &json!("short-password")));
    let (s, _, _) = post(&app, "/api/auth/password", "", change(PASSWORD, "battery staple")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert!(signed_in(&app, &there).await);

    let (s, h, _) = post(&app, "/api/auth/password", &here, change(PASSWORD, "battery staple")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(signed_in(&app, &cookie_of(&h)).await);
    assert!(!signed_in(&app, &here).await && !signed_in(&app, &there).await);
    assert_eq!(post(&app, "/api/auth/login", "", login(PASSWORD)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/api/auth/login", "", login("battery staple")).await.0, StatusCode::OK);
}

#[tokio::test]
async fn recovery_code_works_once() {
    let app = app();
    let (_, h, v) = post(&app, "/api/auth/register", "", json!({"username": "alice", "password": PASSWORD})).await;
    let old_session = cookie_of(&h);
    let code = v["recovery_code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 24);
    let recover = |name: &str, code: &str| json!({"username": name, "code": code, "new_password": "battery staple"});

    for (name, code) in [("alice", "0000-0000-0000-0000-0000"), ("alice", ""), ("nobody", code.as_str())] {
        let (s, _, v) = post(&app, "/api/auth/recover", "", recover(name, code)).await;
        assert_eq!((s, &v["error"]), (StatusCode::UNAUTHORIZED, &json!("wrong-recovery")));
    }
    // Case and dashes do not matter.
    let typed = code.to_lowercase().replace('-', " ");
    let (s, h, v) = post(&app, "/api/auth/recover", "", recover("Alice", &typed)).await;
    assert_eq!(s, StatusCode::OK);
    assert!(signed_in(&app, &cookie_of(&h)).await && !signed_in(&app, &old_session).await);
    let next = v["recovery_code"].as_str().unwrap().to_string();
    assert_ne!(next, code);
    assert_eq!(post(&app, "/api/auth/recover", "", recover("alice", &code)).await.0, StatusCode::UNAUTHORIZED);

    // A replacement needs the password and cancels the code before it.
    let session = cookie_of(&h);
    let (s, _, _) = post(&app, "/api/auth/recovery-code", &session, json!({"password": PASSWORD})).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _, v) = post(&app, "/api/auth/recovery-code", &session, json!({"password": "battery staple"})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(post(&app, "/api/auth/recover", "", recover("alice", &next)).await.0, StatusCode::UNAUTHORIZED);
    let newest = v["recovery_code"].as_str().unwrap();
    assert_eq!(post(&app, "/api/auth/recover", "", recover("alice", newest)).await.0, StatusCode::OK);
}

#[tokio::test]
async fn deleting_an_account_removes_its_data() {
    let app = app();
    let (alice, bob) = (register(&app, "alice").await, register(&app, "bob").await);
    for who in [&alice, &bob] {
        call(&app, Method::PUT, "/api/state", who, json!({"settings": {}})).await;
        let game =
            json!({"mode": "ai", "human": "w", "level": 1, "moves": ["e2e4"], "code": "resign", "result": "0-1"});
        assert_eq!(call(&app, Method::PUT, GAME, who, game).await.0, StatusCode::NO_CONTENT);
    }
    let (s, _, _) = post(&app, "/api/auth/delete", &alice, json!({"password": "wrong password"})).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _, _) = post(&app, "/api/auth/delete", &alice, json!({"password": PASSWORD})).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(!signed_in(&app, &alice).await && signed_in(&app, &bob).await);

    // The name is free again, and nothing is left behind for its next owner.
    let again = register(&app, "alice").await;
    assert_eq!(call(&app, Method::GET, "/api/state", &again, Value::Null).await.2, Value::Null);
    assert_eq!(call(&app, Method::GET, "/api/games", &again, Value::Null).await.2, json!([]));
    assert_eq!(call(&app, Method::GET, "/api/games", &bob, Value::Null).await.2.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn limits_new_accounts_per_address() {
    let state = AppState::new(1, Db::in_memory().unwrap()).client_ip_header("x-forwarded-for".parse().unwrap());
    let app = router(state, std::env::temp_dir().join("chess-no-dist"));
    let register = async |name: String, from: &str| {
        let req = Request::post("/api/auth/register")
            .header("content-type", "application/json")
            .header("x-forwarded-for", from)
            .body(Body::from(json!({"username": name, "password": PASSWORD}).to_string()))
            .unwrap();
        app.clone().oneshot(req).await.unwrap().status()
    };
    for i in 0..10 {
        // Only the last address comes from the proxy; the rest is up to the visitor.
        assert_eq!(register(format!("user{i}"), &format!("10.0.0.{i}, 203.0.113.7")).await, StatusCode::CREATED);
    }
    assert_eq!(register("user10".into(), "10.0.0.99, 203.0.113.7").await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(register("user10".into(), "203.0.113.8").await, StatusCode::CREATED);
}
