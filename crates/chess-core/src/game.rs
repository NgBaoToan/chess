//! A game: start position, move history, result detection and PGN.

use crate::movegen::{has_legal_move, legal_moves};
use crate::notation::{parse_san, parse_uci, to_san};
use crate::position::{FenError, Position, START_FEN};
use crate::types::*;
use core::fmt;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ongoing,
    Checkmate { winner: Color },
    Stalemate,
    FiftyMoveRule,
    ThreefoldRepetition,
    InsufficientMaterial,
}

impl Outcome {
    pub fn is_over(self) -> bool {
        self != Outcome::Ongoing
    }

    /// PGN result token.
    pub fn result_token(self) -> &'static str {
        match self {
            Outcome::Ongoing => "*",
            Outcome::Checkmate { winner: Color::White } => "1-0",
            Outcome::Checkmate { winner: Color::Black } => "0-1",
            _ => "1/2-1/2",
        }
    }

    /// Stable machine-readable name.
    pub fn code(self) -> &'static str {
        match self {
            Outcome::Ongoing => "ongoing",
            Outcome::Checkmate { .. } => "checkmate",
            Outcome::Stalemate => "stalemate",
            Outcome::FiftyMoveRule => "fifty-move",
            Outcome::ThreefoldRepetition => "threefold",
            Outcome::InsufficientMaterial => "insufficient-material",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    Fen(FenError),
    IllegalMove(String),
    GameOver,
    Pgn(String),
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GameError::Fen(e) => write!(f, "invalid FEN: {e}"),
            GameError::IllegalMove(m) => write!(f, "illegal move: {m}"),
            GameError::GameOver => write!(f, "the game is already over"),
            GameError::Pgn(e) => write!(f, "invalid PGN: {e}"),
        }
    }
}

impl std::error::Error for GameError {}

impl From<FenError> for GameError {
    fn from(e: FenError) -> Self {
        GameError::Fen(e)
    }
}

#[derive(Clone, Debug)]
pub struct PlayedMove {
    pub mv: Move,
    pub san: String,
    pub captured: Option<PieceKind>,
}

#[derive(Clone, Debug)]
pub struct Game {
    start_fen: String,
    positions: Vec<Position>,
    moves: Vec<PlayedMove>,
    /// PGN tag pairs (in insertion order), excluding FEN/SetUp/Result which are derived.
    pub tags: Vec<(String, String)>,
}

impl Default for Game {
    fn default() -> Self {
        Game::new()
    }
}

impl Game {
    pub fn new() -> Game {
        Game::from_fen(START_FEN).expect("start position")
    }

    pub fn from_fen(fen: &str) -> Result<Game, GameError> {
        let pos = Position::from_fen(fen)?;
        Ok(Game { start_fen: pos.to_fen(), positions: vec![pos], moves: Vec::new(), tags: Vec::new() })
    }

    /// Builds a game from a start FEN and UCI moves.
    pub fn from_uci_moves(fen: &str, moves: &[&str]) -> Result<Game, GameError> {
        let mut g = Game::from_fen(fen)?;
        for m in moves {
            g.play_uci(m)?;
        }
        Ok(g)
    }

    pub fn start_fen(&self) -> &str {
        &self.start_fen
    }

    pub fn position(&self) -> &Position {
        self.positions.last().expect("at least one position")
    }

    pub fn positions(&self) -> &[Position] {
        &self.positions
    }

    pub fn moves(&self) -> &[PlayedMove] {
        &self.moves
    }

    /// Hashes of all positions so far (for repetition detection in the search).
    pub fn hash_history(&self) -> Vec<u64> {
        self.positions.iter().map(|p| p.hash()).collect()
    }

    pub fn legal_moves(&self) -> MoveList {
        if self.outcome().is_over() { MoveList::new() } else { legal_moves(self.position()) }
    }

    pub fn play(&mut self, m: Move) -> Result<&PlayedMove, GameError> {
        if self.outcome().is_over() {
            return Err(GameError::GameOver);
        }
        let pos = self.position();
        if !legal_moves(pos).contains(m) {
            return Err(GameError::IllegalMove(m.to_uci()));
        }
        let san = to_san(pos, m);
        let captured = if m.is_en_passant() {
            Some(PieceKind::Pawn)
        } else if m.is_capture() {
            pos.piece_at(m.to()).map(|p| p.kind)
        } else {
            None
        };
        let next = pos.make_move(m);
        self.positions.push(next);
        self.moves.push(PlayedMove { mv: m, san, captured });
        Ok(self.moves.last().expect("just pushed"))
    }

    pub fn play_uci(&mut self, uci: &str) -> Result<&PlayedMove, GameError> {
        let m = parse_uci(self.position(), uci).ok_or_else(|| GameError::IllegalMove(uci.to_string()))?;
        self.play(m)
    }

    pub fn play_san(&mut self, san: &str) -> Result<&PlayedMove, GameError> {
        let m = parse_san(self.position(), san).ok_or_else(|| GameError::IllegalMove(san.to_string()))?;
        self.play(m)
    }

    /// Takes back the last move. Returns it, or `None` at the start.
    pub fn undo(&mut self) -> Option<PlayedMove> {
        if self.moves.is_empty() {
            return None;
        }
        self.positions.pop();
        self.moves.pop()
    }

    /// How many times the current position has occurred (same side, rights, e.p.).
    pub fn repetition_count(&self) -> usize {
        let cur = self.position();
        let h = cur.hash();
        let window = cur.halfmove_clock() as usize;
        self.positions.iter().rev().take(window + 1).filter(|p| p.hash() == h).count()
    }

    pub fn outcome(&self) -> Outcome {
        let pos = self.position();
        if !has_legal_move(pos) {
            return if pos.in_check() {
                Outcome::Checkmate { winner: pos.side_to_move().flip() }
            } else {
                Outcome::Stalemate
            };
        }
        if pos.is_insufficient_material() {
            return Outcome::InsufficientMaterial;
        }
        if pos.halfmove_clock() >= 100 {
            return Outcome::FiftyMoveRule;
        }
        if self.repetition_count() >= 3 {
            return Outcome::ThreefoldRepetition;
        }
        Outcome::Ongoing
    }

    pub fn set_tag(&mut self, key: &str, value: &str) {
        if let Some(t) = self.tags.iter_mut().find(|(k, _)| k == key) {
            t.1 = value.to_string();
        } else {
            self.tags.push((key.to_string(), value.to_string()));
        }
    }

    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Movetext only, e.g. `1. e4 e5 2. Nf3`.
    pub fn san_movetext(&self) -> String {
        let start = &self.positions[0];
        let mut num = start.fullmove_number();
        let mut white = start.side_to_move() == Color::White;
        let mut out = String::new();
        for (i, pm) in self.moves.iter().enumerate() {
            if white {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&format!("{num}. {}", pm.san));
            } else {
                if i == 0 {
                    out.push_str(&format!("{num}... {}", pm.san));
                } else {
                    out.push(' ');
                    out.push_str(&pm.san);
                }
                num += 1;
            }
            white = !white;
        }
        out
    }

    /// Full PGN export (Seven Tag Roster + extra tags + movetext).
    pub fn to_pgn(&self) -> String {
        // A result decided off the board (resignation, time) can be given as a tag.
        let result = match (self.outcome(), self.tag("Result")) {
            (Outcome::Ongoing, Some(r)) if matches!(r, "1-0" | "0-1" | "1/2-1/2") => r,
            (o, _) => o.result_token(),
        };
        let mut out = String::new();
        let roster = ["Event", "Site", "Date", "Round", "White", "Black"];
        let defaults = ["Casual game", "Rust Chess", "????.??.??", "-", "?", "?"];
        for (k, d) in roster.iter().zip(defaults) {
            out.push_str(&format!("[{k} \"{}\"]\n", escape(self.tag(k).unwrap_or(d))));
        }
        out.push_str(&format!("[Result \"{result}\"]\n"));
        if self.start_fen != START_FEN {
            out.push_str("[SetUp \"1\"]\n");
            out.push_str(&format!("[FEN \"{}\"]\n", self.start_fen));
        }
        for (k, v) in &self.tags {
            if !roster.contains(&k.as_str()) && !matches!(k.as_str(), "Result" | "SetUp" | "FEN") {
                out.push_str(&format!("[{k} \"{}\"]\n", escape(v)));
            }
        }
        out.push('\n');
        let text = format!("{} {result}", self.san_movetext());
        out.push_str(&wrap(text.trim(), 80));
        out.push('\n');
        out
    }

    /// Parses the first game of a PGN text (comments, NAGs and variations are skipped).
    pub fn from_pgn(pgn: &str) -> Result<Game, GameError> {
        let mut tags: Vec<(String, String)> = Vec::new();
        let mut movetext = String::new();
        let mut in_moves = false;
        for line in pgn.lines() {
            let t = line.trim();
            if t.starts_with('%') {
                continue;
            }
            if !in_moves && t.starts_with('[') {
                if let Some((k, v)) = parse_tag(t) {
                    tags.push((k, v));
                    continue;
                }
                return Err(GameError::Pgn(format!("bad tag line: {t}")));
            }
            if !t.is_empty() {
                in_moves = true;
            }
            if in_moves && t.starts_with('[') {
                break; // next game begins
            }
            movetext.push_str(line);
            movetext.push('\n');
        }

        let fen = tags.iter().find(|(k, _)| k == "FEN").map(|(_, v)| v.clone());
        let mut game = Game::from_fen(fen.as_deref().unwrap_or(START_FEN))?;
        for (k, v) in tags {
            if !matches!(k.as_str(), "FEN" | "SetUp" | "Result") {
                game.tags.push((k, v));
            }
        }

        for token in tokenize_movetext(&movetext)? {
            if matches!(token.as_str(), "1-0" | "0-1" | "1/2-1/2" | "*") {
                break;
            }
            let ply = game.moves.len() + 1;
            game.play_san(&token)
                .map_err(|_| GameError::Pgn(format!("illegal move '{token}' at ply {ply}")))?;
        }
        Ok(game)
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn parse_tag(line: &str) -> Option<(String, String)> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?.trim();
    let (key, rest) = inner.split_once(char::is_whitespace)?;
    let rest = rest.trim();
    let val = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some((key.to_string(), val.replace("\\\"", "\"").replace("\\\\", "\\")))
}

fn tokenize_movetext(text: &str) -> Result<Vec<String>, GameError> {
    let mut tokens = Vec::new();
    let mut depth_var = 0usize;
    let mut chars = text.chars().peekable();
    let mut cur = String::new();
    let flush = |cur: &mut String, tokens: &mut Vec<String>, depth_var: usize| {
        if !cur.is_empty() {
            if depth_var == 0 {
                tokens.push(core::mem::take(cur));
            } else {
                cur.clear();
            }
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                flush(&mut cur, &mut tokens, depth_var);
                for d in chars.by_ref() {
                    if d == '}' {
                        break;
                    }
                }
            }
            ';' => {
                flush(&mut cur, &mut tokens, depth_var);
                for d in chars.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
            }
            '(' => {
                flush(&mut cur, &mut tokens, depth_var);
                depth_var += 1;
            }
            ')' => {
                flush(&mut cur, &mut tokens, depth_var);
                depth_var = depth_var.checked_sub(1).ok_or_else(|| GameError::Pgn("unbalanced ')'".into()))?;
            }
            c if c.is_whitespace() => flush(&mut cur, &mut tokens, depth_var),
            _ => cur.push(c),
        }
    }
    flush(&mut cur, &mut tokens, depth_var);

    // Strip move numbers ("12." / "12..." / "12...e5") and NAGs ("$1").
    let mut out = Vec::new();
    for t in tokens {
        if t.starts_with('$') {
            continue;
        }
        let stripped = t.trim_start_matches(|c: char| c.is_ascii_digit());
        let rest = if stripped.len() != t.len() && stripped.starts_with('.') {
            stripped.trim_start_matches('.')
        } else {
            t.as_str()
        };
        if !rest.is_empty() {
            out.push(rest.to_string());
        }
    }
    Ok(out)
}

fn wrap(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut line_len = 0;
    for word in text.split(' ') {
        if line_len > 0 && line_len + 1 + word.len() > width {
            out.push('\n');
            line_len = 0;
        } else if line_len > 0 {
            out.push(' ');
            line_len += 1;
        }
        out.push_str(word);
        line_len += word.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fools_mate() {
        let g = Game::from_uci_moves(START_FEN, &["f2f3", "e7e5", "g2g4", "d8h4"]).unwrap();
        assert_eq!(g.outcome(), Outcome::Checkmate { winner: Color::Black });
        assert_eq!(g.moves().last().unwrap().san, "Qh4#");
        assert!(g.legal_moves().is_empty());
    }

    #[test]
    fn threefold_by_knight_shuffle() {
        let mut g = Game::new();
        for _ in 0..2 {
            for m in ["g1f3", "g8f6", "f3g1", "f6g8"] {
                assert_eq!(g.outcome(), Outcome::Ongoing);
                g.play_uci(m).unwrap();
            }
        }
        assert_eq!(g.outcome(), Outcome::ThreefoldRepetition);
    }

    #[test]
    fn stalemate_and_fifty() {
        let g = Game::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
        assert_eq!(g.outcome(), Outcome::Stalemate);
        let g = Game::from_fen("7k/8/6K1/8/8/8/8/R7 w - - 100 80").unwrap();
        assert_eq!(g.outcome(), Outcome::FiftyMoveRule);
    }

    #[test]
    fn undo_and_illegal() {
        let mut g = Game::new();
        assert!(g.play_uci("e2e5").is_err());
        g.play_uci("e2e4").unwrap();
        assert_eq!(g.undo().unwrap().san, "e4");
        assert_eq!(g.position().to_fen(), START_FEN);
        assert!(g.undo().is_none());
    }

    #[test]
    fn pgn_roundtrip_with_comments_and_variations() {
        let pgn = r#"[Event "Test"]
[White "Alice"]
[Black "Bob"]

1. e4 {best by test} e5 2. Nf3 (2. f4 exf4) Nc6 $1 3. Bb5 a6 4.Ba4 Nf6 5. O-O Be7 *"#;
        let g = Game::from_pgn(pgn).unwrap();
        assert_eq!(g.moves().len(), 10);
        assert_eq!(g.tag("White"), Some("Alice"));
        let out = g.to_pgn();
        assert!(out.contains("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *"));
        let again = Game::from_pgn(&out).unwrap();
        assert_eq!(again.position(), g.position());
    }

    #[test]
    fn pgn_from_fen_black_to_move() {
        let mut g = Game::from_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 12").unwrap();
        g.play_uci("e8d7").unwrap();
        g.play_uci("e2e4").unwrap();
        assert_eq!(g.san_movetext(), "12... Kd7 13. e4");
        let back = Game::from_pgn(&g.to_pgn()).unwrap();
        assert_eq!(back.position(), g.position());
    }

    #[test]
    fn pgn_result_override_for_resignation() {
        let mut g = Game::from_uci_moves(START_FEN, &["e2e4"]).unwrap();
        g.set_tag("Result", "0-1");
        let pgn = g.to_pgn();
        assert!(pgn.contains("[Result \"0-1\"]"));
        assert!(pgn.trim_end().ends_with("1. e4 0-1"));
    }

    #[test]
    fn pgn_rejects_illegal() {
        assert!(Game::from_pgn("1. e4 e4 *").is_err());
    }
}
