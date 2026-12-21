//! WebAssembly bindings for `chess-core`, consumed by the web front end.
//!
//! The rules API (`ChessGame`) runs on the main thread; `think` is meant to be
//! called from a Web Worker because it blocks for the duration of the search.
//! Complex values cross the boundary as JSON strings.

use chess_core::eval::evaluate_white;
use chess_core::opening;
use chess_core::search::{Clock, SearchInfo, Searcher, mate_in};
use chess_core::skill::{choose_move, level};
use chess_core::{Color, Game, Move, Outcome, Position, START_FEN, to_san};
use serde::Serialize;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

struct JsClock;
impl Clock for JsClock {
    fn now_ms(&self) -> f64 {
        js_sys::Date::now()
    }
}

thread_local! {
    static SEARCHER: RefCell<Option<Searcher>> = const { RefCell::new(None) };
}

const TT_MB: usize = 32;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MoveJson {
    uci: String,
    san: String,
    from: String,
    to: String,
    promotion: Option<String>,
    capture: bool,
    castle: bool,
    en_passant: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryJson {
    uci: String,
    san: String,
    from: String,
    to: String,
    color: &'static str,
    captured: Option<String>,
    fen: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OutcomeJson {
    code: &'static str,
    winner: Option<&'static str>,
    result: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpeningJson {
    eco: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateJson {
    fen: String,
    start_fen: String,
    turn: &'static str,
    in_check: bool,
    check_square: Option<String>,
    outcome: OutcomeJson,
    legal: Vec<MoveJson>,
    history: Vec<HistoryJson>,
    opening: Option<OpeningJson>,
    halfmove_clock: u16,
    fullmove_number: u16,
    repetitions: usize,
}

fn sq(s: u8) -> String {
    chess_core::types::square_name(s)
}

fn move_json(pos: &Position, m: Move) -> MoveJson {
    MoveJson {
        uci: m.to_uci(),
        san: to_san(pos, m),
        from: sq(m.from()),
        to: sq(m.to()),
        promotion: m.promotion().map(|p| p.letter().to_string()),
        capture: m.is_capture(),
        castle: m.is_castle(),
        en_passant: m.is_en_passant(),
    }
}

fn outcome_json(o: Outcome) -> OutcomeJson {
    OutcomeJson {
        code: o.code(),
        winner: match o {
            Outcome::Checkmate { winner } => Some(winner.name()),
            _ => None,
        },
        result: o.result_token(),
    }
}

/// Rules-only game object for the UI thread.
#[wasm_bindgen]
pub struct ChessGame {
    game: Game,
}

impl Default for ChessGame {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl ChessGame {
    #[wasm_bindgen(constructor)]
    pub fn new() -> ChessGame {
        ChessGame { game: Game::new() }
    }

    #[wasm_bindgen(js_name = fromFen)]
    pub fn from_fen(fen: &str) -> Result<ChessGame, JsError> {
        Ok(ChessGame { game: Game::from_fen(fen).map_err(err)? })
    }

    #[wasm_bindgen(js_name = fromPgn)]
    pub fn from_pgn(pgn: &str) -> Result<ChessGame, JsError> {
        Ok(ChessGame { game: Game::from_pgn(pgn).map_err(err)? })
    }

    /// Rebuilds a game from a start FEN and a list of UCI moves.
    #[wasm_bindgen(js_name = fromUciMoves)]
    pub fn from_uci_moves(fen: &str, moves: Vec<String>) -> Result<ChessGame, JsError> {
        let mut game = Game::from_fen(if fen.is_empty() { START_FEN } else { fen }).map_err(err)?;
        for m in &moves {
            game.play_uci(m).map_err(err)?;
        }
        Ok(ChessGame { game })
    }

    /// Plays a UCI move; returns its SAN.
    pub fn play(&mut self, uci: &str) -> Result<String, JsError> {
        Ok(self.game.play_uci(uci).map_err(err)?.san.clone())
    }

    /// Plays a SAN move; returns its UCI form.
    #[wasm_bindgen(js_name = playSan)]
    pub fn play_san(&mut self, san: &str) -> Result<String, JsError> {
        Ok(self.game.play_san(san).map_err(err)?.mv.to_uci())
    }

    /// Takes back the last move; returns its UCI form.
    pub fn undo(&mut self) -> Option<String> {
        self.game.undo().map(|m| m.mv.to_uci())
    }

    pub fn fen(&self) -> String {
        self.game.position().to_fen()
    }

    #[wasm_bindgen(js_name = moveCount)]
    pub fn move_count(&self) -> usize {
        self.game.moves().len()
    }

    /// UCI moves played so far.
    #[wasm_bindgen(js_name = uciMoves)]
    pub fn uci_moves(&self) -> Vec<String> {
        self.game.moves().iter().map(|m| m.mv.to_uci()).collect()
    }

    /// Full snapshot of the game as JSON (see `StateJson`).
    pub fn state(&self) -> String {
        let pos = self.game.position();
        let outcome = self.game.outcome();
        let legal = if outcome.is_over() {
            Vec::new()
        } else {
            self.game.legal_moves().iter().map(|m| move_json(pos, m)).collect()
        };
        let positions = self.game.positions();
        let history = self
            .game
            .moves()
            .iter()
            .enumerate()
            .map(|(i, pm)| HistoryJson {
                uci: pm.mv.to_uci(),
                san: pm.san.clone(),
                from: sq(pm.mv.from()),
                to: sq(pm.mv.to()),
                color: positions[i].side_to_move().name(),
                captured: pm.captured.map(|k| k.letter().to_string()),
                fen: positions[i + 1].to_fen(),
            })
            .collect();
        let sans: Vec<&str> = self.game.moves().iter().map(|m| m.san.as_str()).collect();
        let in_check = pos.in_check();
        let state = StateJson {
            fen: pos.to_fen(),
            start_fen: self.game.start_fen().to_string(),
            turn: if pos.side_to_move() == Color::White { "w" } else { "b" },
            in_check,
            check_square: in_check.then(|| sq(pos.king_square(pos.side_to_move()))),
            outcome: outcome_json(outcome),
            legal,
            history,
            opening: opening::identify(self.game.start_fen(), &sans).map(|(eco, name)| OpeningJson { eco, name }),
            halfmove_clock: pos.halfmove_clock(),
            fullmove_number: pos.fullmove_number(),
            repetitions: self.game.repetition_count(),
        };
        json(&state)
    }

    /// PGN text. `tags_json` is an object of extra tags, e.g. `{"White":"Me"}`.
    pub fn pgn(&self, tags_json: &str) -> String {
        let mut g = self.game.clone();
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(tags_json) {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    g.set_tag(&k, s);
                }
            }
        }
        g.to_pgn()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InfoJson {
    depth: i32,
    seldepth: i32,
    /// Centipawns from White's point of view.
    score: i32,
    /// Moves to mate from White's point of view (negative: Black mates).
    mate: Option<i32>,
    nodes: u64,
    nps: u64,
    time_ms: u64,
    pv: Vec<String>,
    pv_san: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ThinkJson {
    best: Option<String>,
    san: Option<String>,
    ponder: Option<String>,
    score: i32,
    mate: Option<i32>,
    depth: i32,
    nodes: u64,
    time_ms: u64,
    pv: Vec<String>,
    pv_san: Vec<String>,
    book: bool,
}

fn pv_to_san(pos: &Position, pv: &[Move]) -> Vec<String> {
    let mut p = pos.clone();
    let mut out = Vec::new();
    for &m in pv {
        if !chess_core::legal_moves(&p).contains(m) {
            break;
        }
        out.push(to_san(&p, m));
        p = p.make_move(m);
    }
    out
}

fn info_json(pos: &Position, info: &SearchInfo) -> InfoJson {
    let sign = pos.side_to_move().sign();
    InfoJson {
        depth: info.depth,
        seldepth: info.seldepth,
        score: info.score * sign,
        mate: mate_in(info.score).map(|m| m * sign),
        nodes: info.nodes,
        nps: info.nps,
        time_ms: info.time_ms,
        pv: info.pv.iter().map(|m| m.to_uci()).collect(),
        pv_san: pv_to_san(pos, &info.pv),
    }
}

/// Searches the position reached by `moves` from `start_fen` and returns the
/// engine's choice as JSON. `level` is 1–10; `movetime_ms` > 0 overrides the
/// level's time budget (used for hints and analysis at full strength).
/// `on_info` (optional) receives JSON progress reports.
#[wasm_bindgen]
pub fn think(
    start_fen: &str,
    moves: Vec<String>,
    level_number: u8,
    movetime_ms: u32,
    seed: f64,
    use_book: bool,
    on_info: Option<js_sys::Function>,
) -> Result<String, JsError> {
    let mut game = Game::from_fen(if start_fen.is_empty() { START_FEN } else { start_fen }).map_err(err)?;
    for m in &moves {
        game.play_uci(m).map_err(err)?;
    }
    let pos = game.position().clone();
    let sign = pos.side_to_move().sign();
    let mut rng = chess_core::search::Rng::new(seed as u64);

    if game.outcome().is_over() {
        return Ok(json(&ThinkJson {
            best: None,
            san: None,
            ponder: None,
            score: 0,
            mate: None,
            depth: 0,
            nodes: 0,
            time_ms: 0,
            pv: vec![],
            pv_san: vec![],
            book: false,
        }));
    }

    if use_book {
        let sans: Vec<&str> = game.moves().iter().map(|m| m.san.as_str()).collect();
        let book = opening::book_moves(game.start_fen(), &sans);
        if !book.is_empty() {
            let pick = book[(rng.next_u64() % book.len() as u64) as usize];
            if let Some(m) = chess_core::parse_san(&pos, pick) {
                return Ok(json(&ThinkJson {
                    best: Some(m.to_uci()),
                    san: Some(pick.to_string()),
                    ponder: None,
                    score: 0,
                    mate: None,
                    depth: 0,
                    nodes: 0,
                    time_ms: 0,
                    pv: vec![m.to_uci()],
                    pv_san: vec![pick.to_string()],
                    book: true,
                }));
            }
        }
    }

    let history = game.hash_history();
    let mut lvl = level(level_number);
    if movetime_ms > 0 {
        lvl.noisy_depth = 0;
        lvl.movetime_ms = movetime_ms as u64;
    }
    let result = SEARCHER.with(|cell| {
        let mut slot = cell.borrow_mut();
        let searcher = slot.get_or_insert_with(|| Searcher::with_clock(TT_MB, Box::new(JsClock)));
        let mut report = |info: &SearchInfo| {
            if let Some(f) = &on_info {
                let s = json(&info_json(&pos, info));
                let _ = f.call1(&JsValue::NULL, &JsValue::from_str(&s));
            }
        };
        choose_move(searcher, &pos, &history, lvl, rng.next_u64(), &mut report)
    });

    let best = (!result.best_move.is_null()).then_some(result.best_move);
    Ok(json(&ThinkJson {
        best: best.map(|m| m.to_uci()),
        san: best.map(|m| to_san(&pos, m)),
        ponder: result.ponder.map(|m| m.to_uci()),
        score: result.score * sign,
        mate: mate_in(result.score).map(|m| m * sign),
        depth: result.depth,
        nodes: result.nodes,
        time_ms: result.time_ms,
        pv: result.pv.iter().map(|m| m.to_uci()).collect(),
        pv_san: pv_to_san(&pos, &result.pv),
        book: false,
    }))
}

/// Clears the engine's hash table and history (new game).
#[wasm_bindgen(js_name = resetEngine)]
pub fn reset_engine() {
    SEARCHER.with(|cell| {
        if let Some(s) = cell.borrow_mut().as_mut() {
            s.clear();
        }
    });
}

/// Static evaluation breakdown (White's point of view) as JSON.
#[wasm_bindgen]
pub fn evaluate(fen: &str) -> Result<String, JsError> {
    let pos = Position::from_fen(fen).map_err(err)?;
    let b = evaluate_white(&pos);
    Ok(format!(
        r#"{{"total":{},"materialPsqt":{},"pawns":{},"pieces":{},"king":{},"mopUp":{},"phase":{}}}"#,
        b.total, b.material_psqt, b.pawns, b.pieces, b.king, b.mop_up, b.phase
    ))
}

/// Checks a FEN string; returns an error message or an empty string.
#[wasm_bindgen(js_name = validateFen)]
pub fn validate_fen(fen: &str) -> String {
    match Position::from_fen(fen) {
        Ok(_) => String::new(),
        Err(e) => e.to_string(),
    }
}

#[wasm_bindgen]
pub fn perft(fen: &str, depth: u32) -> Result<f64, JsError> {
    let pos = Position::from_fen(fen).map_err(err)?;
    Ok(chess_core::perft(&pos, depth) as f64)
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_json_shape() {
        let mut g = ChessGame::new();
        g.play("e2e4").unwrap_or_else(|_| panic!("legal"));
        let s: serde_json::Value = serde_json::from_str(&g.state()).unwrap();
        assert_eq!(s["turn"], "b");
        assert_eq!(s["legal"].as_array().unwrap().len(), 20);
        assert_eq!(s["history"][0]["san"], "e4");
        assert_eq!(s["opening"]["name"], "King's Pawn Opening");
        assert_eq!(s["outcome"]["code"], "ongoing");
    }

    #[test]
    fn pgn_tags() {
        let g = ChessGame::new();
        let p = g.pgn(r#"{"White":"Alice","Black":"RustChess"}"#);
        assert!(p.contains("[White \"Alice\"]"));
        assert!(p.contains("[Black \"RustChess\"]"));
    }
}
