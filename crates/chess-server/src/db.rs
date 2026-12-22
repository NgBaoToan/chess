//! SQLite storage: users, sessions, synced app state and finished games.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Finished games kept per user; the oldest are dropped beyond this.
pub const MAX_GAMES: i64 = 1_000;

/// Applied in order; `PRAGMA user_version` records how many have run.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE users (
        id            INTEGER PRIMARY KEY,
        username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT NOT NULL,
        created_at    INTEGER NOT NULL
    );
    CREATE TABLE sessions (
        token_hash BLOB PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        expires_at INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE INDEX sessions_expiry ON sessions(expires_at);
    CREATE TABLE user_state (
        user_id    INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
        state      TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE games (
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        id          TEXT NOT NULL,
        mode        TEXT NOT NULL,
        human       TEXT NOT NULL,
        level       INTEGER NOT NULL,
        start_fen   TEXT NOT NULL,
        moves       TEXT NOT NULL,
        code        TEXT NOT NULL,
        result      TEXT NOT NULL,
        finished_at INTEGER NOT NULL,
        PRIMARY KEY (user_id, id)
    );
    CREATE INDEX games_recent ON games(user_id, finished_at DESC);
"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub username: String,
}

/// A finished game as stored and as sent to its owner.
#[derive(Clone, Debug, Serialize)]
pub struct GameRecord {
    pub id: String,
    pub mode: String,
    /// Colour the user played against the computer, `w` or `b`.
    pub human: String,
    pub level: u8,
    pub start_fen: String,
    pub moves: Vec<String>,
    /// How the game ended, e.g. `checkmate` or `resign`.
    pub code: String,
    pub result: String,
    /// Unix time in seconds.
    pub finished_at: i64,
}

pub type Result<T> = rusqlite::Result<T>;

/// Cheap to clone; all clones share one connection. Calls block, so run them
/// on a blocking thread.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Db::prepare(conn)
    }

    pub fn in_memory() -> Result<Db> {
        Db::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Db> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let done: usize = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i + 1)?;
            tx.commit()?;
        }
        Ok(Db(Arc::new(Mutex::new(conn))))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Creates a user; `None` if the name is taken (ignoring case).
    pub fn create_user(&self, username: &str, password_hash: &str, now: i64) -> Result<Option<User>> {
        let conn = self.conn();
        let added = conn.execute(
            "INSERT INTO users (username, password_hash, created_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            params![username, password_hash, now],
        )?;
        Ok((added == 1).then(|| User { id: conn.last_insert_rowid(), username: username.to_string() }))
    }

    pub fn find_user(&self, username: &str) -> Result<Option<(User, String)>> {
        self.conn()
            .query_row("SELECT id, username, password_hash FROM users WHERE username = ?1", [username], |r| {
                Ok((User { id: r.get(0)?, username: r.get(1)? }, r.get(2)?))
            })
            .optional()
    }

    pub fn create_session(&self, token_hash: &[u8], user_id: i64, now: i64, expires_at: i64) -> Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
            params![token_hash, user_id, expires_at],
        )?;
        Ok(())
    }

    pub fn session_user(&self, token_hash: &[u8], now: i64) -> Result<Option<User>> {
        self.conn()
            .query_row(
                "SELECT u.id, u.username FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                params![token_hash, now],
                |r| Ok(User { id: r.get(0)?, username: r.get(1)? }),
            )
            .optional()
    }

    pub fn delete_session(&self, token_hash: &[u8]) -> Result<()> {
        self.conn().execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash])?;
        Ok(())
    }

    pub fn state(&self, user_id: i64) -> Result<Option<String>> {
        self.conn().query_row("SELECT state FROM user_state WHERE user_id = ?1", [user_id], |r| r.get(0)).optional()
    }

    pub fn set_state(&self, user_id: i64, state: &str, now: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO user_state (user_id, state, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (user_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
            params![user_id, state, now],
        )?;
        Ok(())
    }

    /// Stores a finished game. Saving the same id again changes nothing, so clients can retry.
    pub fn add_game(&self, user_id: i64, g: &GameRecord) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO games (user_id, id, mode, human, level, start_fen, moves, code, result, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) ON CONFLICT DO NOTHING",
            params![
                user_id,
                g.id,
                g.mode,
                g.human,
                g.level,
                g.start_fen,
                g.moves.join(" "),
                g.code,
                g.result,
                g.finished_at
            ],
        )?;
        tx.execute(
            "DELETE FROM games WHERE user_id = ?1 AND id IN
             (SELECT id FROM games WHERE user_id = ?1 ORDER BY finished_at DESC, rowid DESC LIMIT -1 OFFSET ?2)",
            params![user_id, MAX_GAMES],
        )?;
        tx.commit()
    }

    /// The user's most recent games, newest first.
    pub fn games(&self, user_id: i64, limit: u32) -> Result<Vec<GameRecord>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, mode, human, level, start_fen, moves, code, result, finished_at FROM games
             WHERE user_id = ?1 ORDER BY finished_at DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![user_id, limit], |r| {
            Ok(GameRecord {
                id: r.get(0)?,
                mode: r.get(1)?,
                human: r.get(2)?,
                level: r.get(3)?,
                start_fen: r.get(4)?,
                moves: r.get::<_, String>(5)?.split_whitespace().map(String::from).collect(),
                code: r.get(6)?,
                result: r.get(7)?,
                finished_at: r.get(8)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_keeps_data_and_does_not_migrate_twice() {
        let path = std::env::temp_dir().join(format!("chess-db-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Db::open(&path).unwrap().create_user("alice", "h", 1).unwrap().unwrap();
        let db = Db::open(&path).unwrap();
        assert_eq!(db.find_user("ALICE").unwrap().unwrap().0.username, "alice");
        drop(db);
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
        }
    }

    #[test]
    fn sessions_expire() {
        let db = Db::in_memory().unwrap();
        let u = db.create_user("alice", "h", 1).unwrap().unwrap();
        db.create_session(b"t", u.id, 10, 20).unwrap();
        assert_eq!(db.session_user(b"t", 19).unwrap(), Some(u));
        assert_eq!(db.session_user(b"t", 20).unwrap(), None);
    }
}
