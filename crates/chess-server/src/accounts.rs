//! User accounts: registration, sign-in, synced app state and game history.
//!
//! Passwords are hashed with Argon2id. A session is a random token in an
//! `HttpOnly`, `SameSite=Lax` cookie; the database holds only its SHA-256.
//! Errors are JSON objects with a stable `error` code the web app translates.

use crate::db::{Db, GameRecord, User};
use crate::{AppState, MAX_MOVES};
use argon2::password_hash::{PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Argon2, PasswordHash};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, State};
use axum::http::{Extensions, HeaderMap, StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chess_core::{Game, START_FEN};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const COOKIE: &str = "chess_session";
const SESSION_SECS: i64 = 30 * 24 * 3600;
const MAX_BODY: usize = 64 * 1024;
const LISTED_GAMES: u32 = 100;
const MAX_PASSWORD: usize = 256;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/me", get(me))
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/password", post(change_password))
        .route("/api/auth/recover", post(recover))
        .route("/api/auth/recovery-code", post(replace_recovery_code))
        .route("/api/auth/delete", post(delete_account))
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

/// Like `blocking`, for password hashing: only a few at once, the rest wait.
async fn hashing<T: Send + 'static>(
    state: &AppState,
    f: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let _permit = state.hashing.acquire().await.map_err(|e| ApiError::Internal(e.to_string()))?;
    blocking(f).await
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

/// Counts recent attempts per key, such as a user name or an address.
struct Throttle {
    max: u32,
    window: Duration,
    recent: Mutex<HashMap<String, (u32, Instant)>>,
}

impl Throttle {
    fn new(max: u32, minutes: u64) -> Throttle {
        Throttle { max, window: Duration::from_secs(minutes * 60), recent: Mutex::default() }
    }

    /// Counts an attempt before it is checked, so parallel guesses cannot slip past the limit.
    fn attempt(&self, key: &str) -> bool {
        let mut map = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, (_, since)| since.elapsed() < self.window);
        let entry = map.entry(key.to_ascii_lowercase()).or_insert((0, Instant::now()));
        entry.0 += 1;
        entry.0 <= self.max
    }

    fn clear(&self, key: &str) {
        self.recent.lock().unwrap_or_else(PoisonError::into_inner).remove(&key.to_ascii_lowercase());
    }
}

pub struct Limits {
    /// Wrong passwords per user name.
    login: Throttle,
    /// Wrong passwords of signed-in users. Apart from `login`, so that strangers
    /// failing to sign in cannot keep the owner from changing the password.
    confirm: Throttle,
    /// Wrong recovery codes per user name.
    recover: Throttle,
    /// New accounts per address.
    register: Throttle,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            login: Throttle::new(10, 10),
            confirm: Throttle::new(10, 10),
            recover: Throttle::new(10, 10),
            register: Throttle::new(10, 60),
        }
    }
}

const TOO_MANY: ApiError = ApiError::Code(StatusCode::TOO_MANY_REQUESTS, "too-many-attempts");

/// Whose address a registration counts against. An IPv6 network counts as one address.
fn client_key(state: &AppState, headers: &HeaderMap, ext: &Extensions) -> String {
    let passed_on = state.client_ip_header.as_ref().and_then(|name| {
        // The last entry is the one our own proxy added; earlier ones can be made up.
        headers.get_all(name).iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim().parse::<IpAddr>().ok()
    });
    let ip = passed_on.or_else(|| ext.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()));
    match ip.map(|ip| ip.to_canonical()) {
        Some(IpAddr::V6(ip)) => format!("{:x?}", &ip.segments()[..4]),
        Some(ip) => ip.to_string(),
        None => "unknown".into(),
    }
}

// -------------------------------------------------------- recovery codes

/// 32 characters without I, L, O and U, which are easy to misread.
const CODE_CHARS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A new code of 100 random bits, such as `7K2M-...`. Too many to guess, so a fast hash is enough.
fn new_recovery_code() -> ApiResult<String> {
    let chars: Vec<char> = random::<20>()?.iter().map(|b| CODE_CHARS[usize::from(b % 32)] as char).collect();
    Ok(chars.chunks(4).map(String::from_iter).collect::<Vec<_>>().join("-"))
}

/// Hashes a code as typed: case, spaces and dashes do not matter.
fn recovery_hash(code: &str) -> Vec<u8> {
    let plain: String = code
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    token_hash(&plain)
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
    /// Shown to the user once, whenever a new code replaces the old one.
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery_code: Option<String>,
}

async fn sign_in(
    state: &AppState,
    headers: &HeaderMap,
    user: User,
    recovery_code: Option<String>,
) -> ApiResult<Response> {
    let token: String = random::<32>()?.iter().map(|b| format!("{b:02x}")).collect();
    let hash = token_hash(&token);
    let db = state.db.clone();
    let id = user.id;
    blocking(move || Ok(db.create_session(&hash, id, now(), now() + SESSION_SECS)?)).await?;
    let set = [(header::SET_COOKIE, cookie(&token, SESSION_SECS, headers))];
    Ok((set, Json(UserJson { username: user.username, recovery_code })).into_response())
}

// -------------------------------------------------------------- handlers

#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
}

fn check_username(name: &str) -> ApiResult<()> {
    let name = name.as_bytes();
    let ok = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    if !(3..=24).contains(&name.len()) || !name.iter().all(ok) {
        return Err(bad("bad-username"));
    }
    Ok(())
}

fn check_new_password(password: &str) -> ApiResult<()> {
    if password.chars().count() < 8 {
        return Err(bad("short-password"));
    }
    if password.len() > MAX_PASSWORD {
        return Err(bad("long-password"));
    }
    Ok(())
}

/// Always 200, with `user: null` when signed out. The web app also uses it to
/// find out whether this host has accounts at all.
async fn me(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    let user = current_user(&state.db, &headers).await?.map(|u| UserJson { username: u.username, recovery_code: None });
    Ok(Json(serde_json::json!({ "user": user })).into_response())
}

async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    ext: Extensions,
    Json(c): Json<Credentials>,
) -> ApiResult<Response> {
    check_username(&c.username)?;
    check_new_password(&c.password)?;
    let taken = || ApiError::Code(StatusCode::CONFLICT, "username-taken");
    let (db, name) = (state.db.clone(), c.username.clone());
    if blocking(move || Ok(db.find_user(&name)?)).await?.is_some() {
        return Err(taken());
    }
    if !state.limits.register.attempt(&client_key(&state, &headers, &ext)) {
        return Err(ApiError::Code(StatusCode::TOO_MANY_REQUESTS, "too-many-accounts"));
    }
    let code = new_recovery_code()?;
    let recovery = recovery_hash(&code);
    let db = state.db.clone();
    let user = hashing(&state, move || {
        let hash = hash_password(&c.password)?;
        db.create_user(&c.username, &hash, &recovery, now())?.ok_or_else(taken)
    })
    .await?;
    let res = sign_in(&state, &headers, user, Some(code)).await?;
    Ok((StatusCode::CREATED, res).into_response())
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(c): Json<Credentials>) -> ApiResult<Response> {
    let wrong = ApiError::Code(StatusCode::UNAUTHORIZED, "wrong-credentials");
    if c.username.len() > 24 || c.password.len() > MAX_PASSWORD {
        return Err(wrong);
    }
    if !state.limits.login.attempt(&c.username) {
        return Err(TOO_MANY);
    }
    let user = verify_user(&state, c).await?.ok_or(wrong)?;
    state.limits.login.clear(&user.username);
    sign_in(&state, &headers, user, None).await
}

async fn verify_user(state: &AppState, c: Credentials) -> ApiResult<Option<User>> {
    let db = state.db.clone();
    hashing(state, move || {
        let found = db.find_user(&c.username)?;
        let ok = verify_password(&c.password, found.as_ref().map(|(_, h)| h.as_str()))?;
        Ok(found.filter(|_| ok).map(|(u, _)| u))
    })
    .await
}

/// Asks a signed-in user for the password again before a change to the account.
/// 403 rather than 401: the session itself is fine.
async fn confirm_password(state: &AppState, user: &User, password: String) -> ApiResult<()> {
    let wrong = ApiError::Code(StatusCode::FORBIDDEN, "wrong-password");
    if password.len() > MAX_PASSWORD {
        return Err(wrong);
    }
    if !state.limits.confirm.attempt(&user.username) {
        return Err(TOO_MANY);
    }
    verify_user(state, Credentials { username: user.username.clone(), password }).await?.ok_or(wrong)?;
    state.limits.confirm.clear(&user.username);
    Ok(())
}

#[derive(Deserialize)]
struct Confirmation {
    password: String,
}

#[derive(Deserialize)]
struct PasswordChange {
    password: String,
    new_password: String,
}

/// Changes the password and signs out every other device.
async fn change_password(
    State(state): State<AppState>,
    user: User,
    headers: HeaderMap,
    Json(c): Json<PasswordChange>,
) -> ApiResult<Response> {
    check_new_password(&c.new_password)?;
    confirm_password(&state, &user, c.password).await?;
    let (db, id) = (state.db.clone(), user.id);
    hashing(&state, move || Ok(db.set_password(id, &hash_password(&c.new_password)?)?)).await?;
    sign_in(&state, &headers, user, None).await
}

#[derive(Deserialize)]
struct Recovery {
    username: String,
    code: String,
    new_password: String,
}

/// Sets a new password with the recovery code, which is then replaced by a new one.
async fn recover(State(state): State<AppState>, headers: HeaderMap, Json(c): Json<Recovery>) -> ApiResult<Response> {
    check_new_password(&c.new_password)?;
    // Unknown names, accounts without a code and wrong codes all look the same.
    let wrong = || ApiError::Code(StatusCode::UNAUTHORIZED, "wrong-recovery");
    if c.username.len() > 24 || c.code.len() > 64 {
        return Err(wrong());
    }
    if !state.limits.recover.attempt(&c.username) {
        return Err(TOO_MANY);
    }
    let old = recovery_hash(&c.code);
    let (db, name, hash) = (state.db.clone(), c.username, old.clone());
    let user = blocking(move || Ok(db.find_by_recovery(&name, &hash)?)).await?.ok_or_else(wrong)?;
    let code = new_recovery_code()?;
    let new = recovery_hash(&code);
    let (db, id) = (state.db.clone(), user.id);
    let done = hashing(&state, move || Ok(db.recover(id, &old, &hash_password(&c.new_password)?, &new)?)).await?;
    if !done {
        return Err(wrong());
    }
    state.limits.recover.clear(&user.username);
    state.limits.login.clear(&user.username);
    sign_in(&state, &headers, user, Some(code)).await
}

async fn replace_recovery_code(
    State(state): State<AppState>,
    user: User,
    Json(c): Json<Confirmation>,
) -> ApiResult<Json<UserJson>> {
    confirm_password(&state, &user, c.password).await?;
    let code = new_recovery_code()?;
    let hash = recovery_hash(&code);
    blocking(move || Ok(state.db.set_recovery(user.id, &hash)?)).await?;
    Ok(Json(UserJson { username: user.username, recovery_code: Some(code) }))
}

async fn delete_account(
    State(state): State<AppState>,
    user: User,
    headers: HeaderMap,
    Json(c): Json<Confirmation>,
) -> ApiResult<Response> {
    confirm_password(&state, &user, c.password).await?;
    blocking(move || Ok(state.db.delete_user(user.id)?)).await?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie("", 0, &headers))]).into_response())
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
