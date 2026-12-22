//! User accounts: registration, sign-in, synced app state and game history.
//!
//! Passwords are hashed with Argon2id. A session is a random token in an
//! `HttpOnly`, `SameSite=Lax` cookie; the database holds only its SHA-256.
//! Errors are JSON objects with a stable `error` code the web app translates.

use crate::db::{Db, GameRecord, User};
use crate::{AppState, MAX_MOVES};
use argon2::password_hash::{PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Argon2, PasswordHash};
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, State};
use axum::http::{HeaderMap, StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chess_core::{Game, START_FEN};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COOKIE: &str = "chess_session";
const SESSION_SECS: i64 = 30 * 24 * 3600;
const MAX_BODY: usize = 64 * 1024;
const LISTED_GAMES: u32 = 100;
/// Wrong passwords allowed per user name before sign-in pauses.
const MAX_FAILURES: u32 = 10;
const FAILURE_WINDOW: Duration = Duration::from_secs(10 * 60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/me", get(me))
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/state", get(get_state).put(put_state))
        .route("/api/games", get(list_games))
        .route("/api/games/{id}", put(save_game))
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

pub enum ApiError {
    /// Status and a stable code.
    Code(StatusCode, &'static str),
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            ApiError::Code(s, c) => (s, c),
            ApiError::Internal(e) => {
                eprintln!("account error: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        };
        (status, Json(serde_json::json!({ "error": code }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::Internal(e.to_string())
    }
}

type ApiResult<T> = Result<T, ApiError>;

const fn bad(code: &'static str) -> ApiError {
    ApiError::Code(StatusCode::BAD_REQUEST, code)
}

/// Runs database or hashing work off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> ApiResult<T> + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|e| Err(ApiError::Internal(e.to_string())))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn random<const N: usize>() -> ApiResult<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(b)
}

// ------------------------------------------------------------- passwords

fn hash_password(password: &str) -> ApiResult<String> {
    let err = |e: argon2::password_hash::Error| ApiError::Internal(e.to_string());
    let salt = SaltString::encode_b64(&random::<16>()?).map_err(err)?;
    Ok(Argon2::default().hash_password(password.as_bytes(), &salt).map_err(err)?.to_string())
}

/// Checks a password. Without a stored hash it does the same work and fails, so
/// the response time does not reveal which user names exist.
fn verify_password(password: &str, stored: Option<&str>) -> ApiResult<bool> {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let hash = match (stored, DUMMY.get()) {
        (Some(h), _) => h,
        (None, Some(d)) => d,
        (None, None) => {
            let d = hash_password("no such user")?;
            DUMMY.get_or_init(|| d)
        }
    };
    let parsed = PasswordHash::new(hash).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok() && stored.is_some())
}

/// Counts recent wrong passwords per user name.
#[derive(Default)]
pub struct Throttle(Mutex<HashMap<String, (u32, Instant)>>);

impl Throttle {
    /// Counts an attempt before it is checked, so parallel guesses cannot slip past the limit.
    fn attempt(&self, name: &str) -> bool {
        let mut map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, (_, since)| since.elapsed() < FAILURE_WINDOW);
        let entry = map.entry(name.to_ascii_lowercase()).or_insert((0, Instant::now()));
        entry.0 += 1;
        entry.0 <= MAX_FAILURES
    }

    fn clear(&self, name: &str) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&name.to_ascii_lowercase());
    }
}

// -------------------------------------------------------------- sessions

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn cookie(token: &str, max_age: i64, headers: &HeaderMap) -> String {
    // Behind an HTTPS proxy the cookie must never travel over plain HTTP.
    let https = headers.get("x-forwarded-proto").is_some_and(|v| v.as_bytes().starts_with(b"https"));
    let secure = if https { "; Secure" } else { "" };
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

async fn current_user(db: &Db, headers: &HeaderMap) -> ApiResult<Option<User>> {
    let Some(hash) = session_token(headers).map(token_hash) else { return Ok(None) };
    let db = db.clone();
    blocking(move || Ok(db.session_user(&hash, now())?)).await
}

/// Handlers taking a `User` answer 401 unless someone is signed in.
impl FromRequestParts<AppState> for User {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<User> {
        current_user(&state.db, &parts.headers).await?.ok_or(ApiError::Code(StatusCode::UNAUTHORIZED, "signed-out"))
    }
}

#[derive(Serialize)]
struct UserJson {
    username: String,
}

async fn sign_in(state: &AppState, headers: &HeaderMap, user: User, status: StatusCode) -> ApiResult<Response> {
    let token: String = random::<32>()?.iter().map(|b| format!("{b:02x}")).collect();
    let hash = token_hash(&token);
    let db = state.db.clone();
    let id = user.id;
    blocking(move || Ok(db.create_session(&hash, id, now(), now() + SESSION_SECS)?)).await?;
    let set = [(header::SET_COOKIE, cookie(&token, SESSION_SECS, headers))];
    Ok((status, set, Json(UserJson { username: user.username })).into_response())
}

// -------------------------------------------------------------- handlers

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

fn check_new(c: &Credentials) -> ApiResult<()> {
    let name = c.username.as_bytes();
    let ok = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    if !(3..=24).contains(&name.len()) || !name.iter().all(ok) {
        return Err(bad("bad-username"));
    }
    if c.password.chars().count() < 8 {
        return Err(bad("short-password"));
    }
    if c.password.len() > 256 {
        return Err(bad("long-password"));
    }
    Ok(())
}

/// Always 200, with `user: null` when signed out. The web app also uses it to
/// find out whether this host has accounts at all.
async fn me(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let user = current_user(&state.db, &headers).await?.map(|u| UserJson { username: u.username });
    Ok(Json(serde_json::json!({ "user": user })).into_response())
}

async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(c): Json<Credentials>,
) -> ApiResult<Response> {
    check_new(&c)?;
    let db = state.db.clone();
    let _permit = state.hashing.acquire().await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let user = blocking(move || {
        let taken = ApiError::Code(StatusCode::CONFLICT, "username-taken");
        if db.find_user(&c.username)?.is_some() {
            return Err(taken);
        }
        let hash = hash_password(&c.password)?;
        db.create_user(&c.username, &hash, now())?.ok_or(taken)
    })
    .await?;
    sign_in(&state, &headers, user, StatusCode::CREATED).await
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(c): Json<Credentials>) -> ApiResult<Response> {
    let wrong = ApiError::Code(StatusCode::UNAUTHORIZED, "wrong-credentials");
    if c.username.len() > 24 || c.password.len() > 256 {
        return Err(wrong);
    }
    if !state.throttle.attempt(&c.username) {
        return Err(ApiError::Code(StatusCode::TOO_MANY_REQUESTS, "too-many-attempts"));
    }
    let db = state.db.clone();
    let name = c.username.clone();
    let user = {
        let _permit = state.hashing.acquire().await.map_err(|e| ApiError::Internal(e.to_string()))?;
        blocking(move || {
            let found = db.find_user(&c.username)?;
            let ok = verify_password(&c.password, found.as_ref().map(|(_, h)| h.as_str()))?;
            Ok(found.filter(|_| ok).map(|(u, _)| u))
        })
        .await?
        .ok_or(wrong)?
    };
    state.throttle.clear(&name);
    sign_in(&state, &headers, user, StatusCode::OK).await
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(hash) = session_token(&headers).map(token_hash) {
        let db = state.db.clone();
        blocking(move || Ok(db.delete_session(&hash)?)).await?;
    }
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie("", 0, &headers))]).into_response())
}

/// The app's settings and unfinished game: an opaque JSON object, or `null`.
async fn get_state(State(state): State<AppState>, user: User) -> ApiResult<Response> {
    let text = blocking(move || Ok(state.db.state(user.id)?)).await?;
    Ok(([(header::CONTENT_TYPE, "application/json")], text.unwrap_or_else(|| "null".into())).into_response())
}

async fn put_state(
    State(state): State<AppState>,
    user: User,
    Json(v): Json<serde_json::Map<String, serde_json::Value>>,
) -> ApiResult<StatusCode> {
    let text = serde_json::Value::Object(v).to_string();
    blocking(move || Ok(state.db.set_state(user.id, &text, now())?)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_games(State(state): State<AppState>, user: User) -> ApiResult<Json<Vec<GameRecord>>> {
    blocking(move || Ok(Json(state.db.games(user.id, LISTED_GAMES)?))).await
}

#[derive(Deserialize)]
struct FinishedGame {
    mode: String,
    human: String,
    level: u8,
    #[serde(default)]
    start_fen: String,
    moves: Vec<String>,
    /// Needed only when the game ended off the board (resignation, time, agreement).
    code: String,
    result: String,
}

/// Replays the game, so that only legal, finished games are stored.
fn check_game(id: String, g: FinishedGame) -> ApiResult<GameRecord> {
    let id_ok = (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let setup_ok = matches!(&*g.mode, "ai" | "pvp") && matches!(&*g.human, "w" | "b") && (1..=10).contains(&g.level);
    if !id_ok || !setup_ok || g.moves.is_empty() || g.moves.len() > MAX_MOVES {
        return Err(bad("bad-game"));
    }
    let start = if g.start_fen.is_empty() { START_FEN } else { &g.start_fen };
    let mut game = Game::from_fen(start).map_err(|_| bad("bad-game"))?;
    for m in &g.moves {
        game.play_uci(m).map_err(|_| bad("bad-game"))?;
    }
    let outcome = game.outcome();
    let (code, result) = if outcome.is_over() {
        (outcome.code().to_string(), outcome.result_token().to_string())
    } else {
        let valid = match &*g.code {
            "resign" => matches!(&*g.result, "1-0" | "0-1"),
            "timeout" => matches!(&*g.result, "1-0" | "0-1" | "1/2-1/2"),
            "agreement" => g.result == "1/2-1/2",
            _ => false,
        };
        if !valid {
            return Err(bad("bad-game"));
        }
        (g.code, g.result)
    };
    Ok(GameRecord {
        id,
        mode: g.mode,
        human: g.human,
        level: g.level,
        start_fen: g.start_fen,
        moves: g.moves,
        code,
        result,
        finished_at: now(),
    })
}

async fn save_game(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<String>,
    Json(g): Json<FinishedGame>,
) -> ApiResult<StatusCode> {
    blocking(move || {
        let record = check_game(id, g)?;
        Ok(state.db.add_game(user.id, &record)?)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
