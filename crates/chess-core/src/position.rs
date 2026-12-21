//! Board representation (bitboards + mailbox), FEN and move making.

use crate::bitboard::*;
use crate::types::*;
use crate::zobrist;
use core::fmt;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

pub mod castle {
    pub const WK: u8 = 1;
    pub const WQ: u8 = 2;
    pub const BK: u8 = 4;
    pub const BQ: u8 = 8;
}

/// Castling rights kept after a move touches a square (king/rook moves or captures).
const fn castle_mask_table() -> [u8; 64] {
    let mut t = [15u8; 64];
    t[0] = 15 & !castle::WQ; // a1
    t[7] = 15 & !castle::WK; // h1
    t[4] = 15 & !(castle::WK | castle::WQ); // e1
    t[56] = 15 & !castle::BQ; // a8
    t[63] = 15 & !castle::BK; // h8
    t[60] = 15 & !(castle::BK | castle::BQ); // e8
    t
}
const CASTLE_MASK: [u8; 64] = castle_mask_table();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FenError {
    Fields,
    Board(String),
    Side,
    Castling,
    EnPassant,
    Counters,
    Kings,
    PawnsOnBackRank,
    OpponentInCheck,
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FenError::Fields => write!(f, "FEN must have at least 4 fields"),
            FenError::Board(s) => write!(f, "invalid piece placement: {s}"),
            FenError::Side => write!(f, "side to move must be 'w' or 'b'"),
            FenError::Castling => write!(f, "invalid castling field"),
            FenError::EnPassant => write!(f, "invalid en passant square"),
            FenError::Counters => write!(f, "invalid move counters"),
            FenError::Kings => write!(f, "each side must have exactly one king"),
            FenError::PawnsOnBackRank => write!(f, "pawns cannot stand on the first or last rank"),
            FenError::OpponentInCheck => write!(f, "the side not to move is in check"),
        }
    }
}

impl std::error::Error for FenError {}

#[derive(Clone, PartialEq, Eq)]
pub struct Position {
    pieces: [[Bitboard; 6]; 2],
    occ: [Bitboard; 2],
    board: [Option<Piece>; 64],
    side: Color,
    castling: u8,
    ep: Option<Square>,
    halfmove: u16,
    fullmove: u16,
    hash: u64,
}

impl Default for Position {
    fn default() -> Self {
        Position::startpos()
    }
}

impl Position {
    fn empty() -> Position {
        Position {
            pieces: [[0; 6]; 2],
            occ: [0; 2],
            board: [None; 64],
            side: Color::White,
            castling: 0,
            ep: None,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
        }
    }

    pub fn startpos() -> Position {
        Position::from_fen(START_FEN).expect("valid start FEN")
    }

    // ----- accessors -------------------------------------------------------

    #[inline]
    pub fn side_to_move(&self) -> Color {
        self.side
    }
    #[inline]
    pub fn castling_rights(&self) -> u8 {
        self.castling
    }
    #[inline]
    pub fn ep_square(&self) -> Option<Square> {
        self.ep
    }
    #[inline]
    pub fn halfmove_clock(&self) -> u16 {
        self.halfmove
    }
    #[inline]
    pub fn fullmove_number(&self) -> u16 {
        self.fullmove
    }
    #[inline]
    pub fn hash(&self) -> u64 {
        self.hash
    }
    #[inline]
    pub fn piece_at(&self, sq: Square) -> Option<Piece> {
        self.board[sq as usize]
    }
    #[inline]
    pub fn pieces(&self, color: Color, kind: PieceKind) -> Bitboard {
        self.pieces[color.idx()][kind.idx()]
    }
    #[inline]
    pub fn color_bb(&self, color: Color) -> Bitboard {
        self.occ[color.idx()]
    }
    #[inline]
    pub fn occupied(&self) -> Bitboard {
        self.occ[0] | self.occ[1]
    }
    #[inline]
    pub fn kind_bb(&self, kind: PieceKind) -> Bitboard {
        self.pieces[0][kind.idx()] | self.pieces[1][kind.idx()]
    }
    #[inline]
    pub fn king_square(&self, color: Color) -> Square {
        lsb(self.pieces[color.idx()][PieceKind::King.idx()])
    }

    /// True if `color` has any knight, bishop, rook or queen.
    pub fn has_non_pawn_material(&self, color: Color) -> bool {
        let p = &self.pieces[color.idx()];
        (p[1] | p[2] | p[3] | p[4]) != 0
    }

    // ----- low-level board edits ----------------------------------------

    #[inline]
    fn put(&mut self, sq: Square, piece: Piece) {
        let b = bit(sq);
        self.pieces[piece.color.idx()][piece.kind.idx()] |= b;
        self.occ[piece.color.idx()] |= b;
        self.board[sq as usize] = Some(piece);
        self.hash ^= zobrist::piece(piece.color.idx(), piece.kind.idx(), sq as usize);
    }

    #[inline]
    fn remove(&mut self, sq: Square) -> Option<Piece> {
        let piece = self.board[sq as usize]?;
        let b = bit(sq);
        self.pieces[piece.color.idx()][piece.kind.idx()] &= !b;
        self.occ[piece.color.idx()] &= !b;
        self.board[sq as usize] = None;
        self.hash ^= zobrist::piece(piece.color.idx(), piece.kind.idx(), sq as usize);
        Some(piece)
    }

    // ----- attacks ---------------------------------------------------------

    /// Is `sq` attacked by any piece of colour `by`?
    pub fn is_attacked(&self, sq: Square, by: Color) -> bool {
        self.is_attacked_occ(sq, by, self.occupied())
    }

    fn is_attacked_occ(&self, sq: Square, by: Color, occ: Bitboard) -> bool {
        let p = &self.pieces[by.idx()];
        let s = sq as usize;
        if PAWN_ATTACKS[by.flip().idx()][s] & p[0] != 0 {
            return true;
        }
        if KNIGHT_ATTACKS[s] & p[1] != 0 {
            return true;
        }
        if KING_ATTACKS[s] & p[5] != 0 {
            return true;
        }
        if bishop_attacks(sq, occ) & (p[2] | p[4]) != 0 {
            return true;
        }
        rook_attacks(sq, occ) & (p[3] | p[4]) != 0
    }

    /// All pieces (of both colours) attacking `sq` given occupancy `occ`.
    pub fn attackers_to(&self, sq: Square, occ: Bitboard) -> Bitboard {
        let s = sq as usize;
        let w = &self.pieces[0];
        let b = &self.pieces[1];
        (PAWN_ATTACKS[1][s] & w[0])
            | (PAWN_ATTACKS[0][s] & b[0])
            | (KNIGHT_ATTACKS[s] & (w[1] | b[1]))
            | (KING_ATTACKS[s] & (w[5] | b[5]))
            | (bishop_attacks(sq, occ) & (w[2] | b[2] | w[4] | b[4]))
            | (rook_attacks(sq, occ) & (w[3] | b[3] | w[4] | b[4]))
    }

    /// Is the side to move in check?
    #[inline]
    pub fn in_check(&self) -> bool {
        self.is_attacked(self.king_square(self.side), self.side.flip())
    }

    /// After a pseudo-legal move was made: is the side that just moved in check (illegal)?
    #[inline]
    pub fn mover_in_check(&self) -> bool {
        let mover = self.side.flip();
        self.is_attacked(self.king_square(mover), self.side)
    }

    // ----- making moves ----------------------------------------------------

    /// Returns the position after the (pseudo-legal) move `m`. The result may
    /// leave the mover's king in check; use [`Position::mover_in_check`] to test.
    pub fn make_move(&self, m: Move) -> Position {
        let mut p = self.clone();
        let us = self.side;
        let them = us.flip();
        let from = m.from();
        let to = m.to();
        let moving = self.board[from as usize].expect("make_move: no piece on from-square");

        p.hash ^= zobrist::castling(p.castling);
        if let Some(ep) = p.ep.take() {
            p.hash ^= zobrist::ep_file(file_of(ep));
        }
        p.halfmove += 1;

        if m.is_en_passant() {
            let cap = if us == Color::White { to - 8 } else { to + 8 };
            p.remove(cap);
            p.halfmove = 0;
        } else if m.is_capture() {
            p.remove(to);
            p.halfmove = 0;
        }

        p.remove(from);
        match m.promotion() {
            Some(kind) => p.put(to, Piece::new(us, kind)),
            None => p.put(to, moving),
        }

        if moving.kind == PieceKind::Pawn {
            p.halfmove = 0;
            if m.flags() == flag::DOUBLE_PUSH {
                let ep = (from + to) / 2;
                // Only record the e.p. square if an enemy pawn can actually capture
                // there: keeps hashes (and repetition detection) exact.
                if PAWN_ATTACKS[us.idx()][ep as usize] & p.pieces[them.idx()][0] != 0 {
                    p.ep = Some(ep);
                    p.hash ^= zobrist::ep_file(file_of(ep));
                }
            }
        } else if m.is_castle() {
            let (rf, rt) = match (us, m.flags()) {
                (Color::White, flag::KING_CASTLE) => (7, 5),
                (Color::White, _) => (0, 3),
                (Color::Black, flag::KING_CASTLE) => (63, 61),
                (Color::Black, _) => (56, 59),
            };
            let rook = p.remove(rf).expect("castling rook");
            p.put(rt, rook);
        }

        p.castling &= CASTLE_MASK[from as usize] & CASTLE_MASK[to as usize];
        p.hash ^= zobrist::castling(p.castling);

        p.side = them;
        p.hash ^= zobrist::side();
        if us == Color::Black {
            p.fullmove += 1;
        }
        p
    }

    /// Passes the turn (used by null-move pruning). Must not be called in check.
    pub fn make_null_move(&self) -> Position {
        let mut p = self.clone();
        if let Some(ep) = p.ep.take() {
            p.hash ^= zobrist::ep_file(file_of(ep));
        }
        p.side = p.side.flip();
        p.hash ^= zobrist::side();
        p.halfmove += 1;
        p
    }

    // ----- FEN -------------------------------------------------------------

    pub fn from_fen(fen: &str) -> Result<Position, FenError> {
        let fields: Vec<&str> = fen.split_whitespace().collect();
        if fields.len() < 4 {
            return Err(FenError::Fields);
        }
        let mut p = Position::empty();

        let ranks: Vec<&str> = fields[0].split('/').collect();
        if ranks.len() != 8 {
            return Err(FenError::Board("expected 8 ranks".into()));
        }
        for (i, row) in ranks.iter().enumerate() {
            let rank = 7 - i as u8;
            let mut file: u8 = 0;
            for c in row.chars() {
                if let Some(d) = c.to_digit(10) {
                    if !(1..=8).contains(&d) {
                        return Err(FenError::Board(format!("bad digit '{c}'")));
                    }
                    file += d as u8;
                } else {
                    let piece = Piece::from_char(c).ok_or_else(|| FenError::Board(format!("bad piece '{c}'")))?;
                    if file >= 8 {
                        return Err(FenError::Board(format!("rank {} too long", rank + 1)));
                    }
                    p.put(make_square(file, rank), piece);
                    file += 1;
                }
                if file > 8 {
                    return Err(FenError::Board(format!("rank {} too long", rank + 1)));
                }
            }
            if file != 8 {
                return Err(FenError::Board(format!("rank {} has {} squares", rank + 1, file)));
            }
        }

        p.side = match fields[1] {
            "w" | "W" => Color::White,
            "b" | "B" => Color::Black,
            _ => return Err(FenError::Side),
        };

        if fields[2] != "-" {
            for c in fields[2].chars() {
                p.castling |= match c {
                    'K' => castle::WK,
                    'Q' => castle::WQ,
                    'k' => castle::BK,
                    'q' => castle::BQ,
                    _ => return Err(FenError::Castling),
                };
            }
        }
        // Drop rights that cannot exist (king or rook not on its home square).
        let has = |p: &Position, sq: Square, c: Color, k: PieceKind| p.board[sq as usize] == Some(Piece::new(c, k));
        if !has(&p, 4, Color::White, PieceKind::King) {
            p.castling &= !(castle::WK | castle::WQ);
        }
        if !has(&p, 7, Color::White, PieceKind::Rook) {
            p.castling &= !castle::WK;
        }
        if !has(&p, 0, Color::White, PieceKind::Rook) {
            p.castling &= !castle::WQ;
        }
        if !has(&p, 60, Color::Black, PieceKind::King) {
            p.castling &= !(castle::BK | castle::BQ);
        }
        if !has(&p, 63, Color::Black, PieceKind::Rook) {
            p.castling &= !castle::BK;
        }
        if !has(&p, 56, Color::Black, PieceKind::Rook) {
            p.castling &= !castle::BQ;
        }

        if fields[3] != "-" {
            let sq = parse_square(fields[3]).ok_or(FenError::EnPassant)?;
            let expected_rank = if p.side == Color::White { 5 } else { 2 };
            if rank_of(sq) != expected_rank {
                return Err(FenError::EnPassant);
            }
            let us = p.side;
            if PAWN_ATTACKS[us.flip().idx()][sq as usize] & p.pieces[us.idx()][0] != 0 {
                p.ep = Some(sq);
            }
        }

        if fields.len() >= 5 {
            p.halfmove = fields[4].parse().map_err(|_| FenError::Counters)?;
        }
        if fields.len() >= 6 {
            p.fullmove = fields[5].parse().map_err(|_| FenError::Counters)?;
            if p.fullmove == 0 {
                p.fullmove = 1;
            }
        }

        if p.pieces[0][5].count_ones() != 1 || p.pieces[1][5].count_ones() != 1 {
            return Err(FenError::Kings);
        }
        if p.kind_bb(PieceKind::Pawn) & (RANK_1 | RANK_8) != 0 {
            return Err(FenError::PawnsOnBackRank);
        }
        if p.mover_in_check() {
            return Err(FenError::OpponentInCheck);
        }

        p.hash = p.compute_hash();
        Ok(p)
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(90);
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match self.board[make_square(file, rank) as usize] {
                    Some(pc) => {
                        if empty > 0 {
                            s.push(char::from(b'0' + empty));
                            empty = 0;
                        }
                        s.push(pc.to_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                s.push(char::from(b'0' + empty));
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.side == Color::White { 'w' } else { 'b' });
        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        } else {
            if self.castling & castle::WK != 0 {
                s.push('K');
            }
            if self.castling & castle::WQ != 0 {
                s.push('Q');
            }
            if self.castling & castle::BK != 0 {
                s.push('k');
            }
            if self.castling & castle::BQ != 0 {
                s.push('q');
            }
        }
        s.push(' ');
        match self.ep {
            Some(sq) => s.push_str(&square_name(sq)),
            None => s.push('-'),
        }
        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    /// Recomputes the Zobrist hash from scratch (used by FEN parsing and tests).
    pub fn compute_hash(&self) -> u64 {
        let mut h = 0u64;
        for sq in 0..64u8 {
            if let Some(pc) = self.board[sq as usize] {
                h ^= zobrist::piece(pc.color.idx(), pc.kind.idx(), sq as usize);
            }
        }
        h ^= zobrist::castling(self.castling);
        if let Some(ep) = self.ep {
            h ^= zobrist::ep_file(file_of(ep));
        }
        if self.side == Color::Black {
            h ^= zobrist::side();
        }
        h
    }

    /// Neither side can possibly deliver mate (FIDE dead-position subset).
    pub fn is_insufficient_material(&self) -> bool {
        let heavy = self.kind_bb(PieceKind::Pawn) | self.kind_bb(PieceKind::Rook) | self.kind_bb(PieceKind::Queen);
        if heavy != 0 {
            return false;
        }
        let knights = self.kind_bb(PieceKind::Knight);
        let bishops = self.kind_bb(PieceKind::Bishop);
        let minors = (knights | bishops).count_ones();
        if minors <= 1 {
            return true;
        }
        // Only bishops, all on squares of the same colour.
        knights == 0 && (bishops & LIGHT_SQUARES == 0 || bishops & DARK_SQUARES == 0)
    }

    /// ASCII diagram (for debugging and the UCI `d` command).
    pub fn pretty(&self) -> String {
        let mut s = String::new();
        for rank in (0..8).rev() {
            s.push_str(&format!(" {} ", rank + 1));
            for file in 0..8 {
                let c = self.board[make_square(file, rank) as usize].map_or('.', |p| p.to_char());
                s.push(' ');
                s.push(c);
            }
            s.push('\n');
        }
        s.push_str("    a b c d e f g h\n");
        s.push_str(&format!("FEN: {}\nKey: {:016x}\n", self.to_fen(), self.hash));
        s
    }
}

impl fmt::Debug for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Position({})", self.to_fen())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fen_roundtrip() {
        for fen in [
            START_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        ] {
            assert_eq!(Position::from_fen(fen).unwrap().to_fen(), fen);
        }
    }

    #[test]
    fn rejects_bad_fens() {
        assert!(Position::from_fen("").is_err());
        assert!(Position::from_fen("8/8/8/8/8/8/8/8 w - - 0 1").is_err());
        assert!(Position::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN w KQkq - 0 1").is_err());
        assert!(Position::from_fen("rnbqkbnr/pppppppp/9/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").is_err());
        assert!(Position::from_fen("Pnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").is_err());
        // Black to move but white king is in check from the queen → invalid.
        assert_eq!(Position::from_fen("4k3/8/8/8/8/8/4q3/4K3 b - - 0 1").unwrap_err(), FenError::OpponentInCheck);
    }

    #[test]
    fn ep_square_only_when_capturable() {
        let p = Position::startpos();
        let e4 = p.make_move(Move::new(12, 28, flag::DOUBLE_PUSH));
        assert_eq!(e4.ep_square(), None);
        assert_eq!(e4.to_fen(), "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
        assert_eq!(e4.hash(), e4.compute_hash());
    }

    #[test]
    fn insufficient_material() {
        let im = |f| Position::from_fen(f).unwrap().is_insufficient_material();
        assert!(im("8/8/4k3/8/8/3K4/8/8 w - - 0 1"));
        assert!(im("8/8/4k3/8/8/3KN3/8/8 w - - 0 1"));
        assert!(im("8/8/4kb2/8/8/3KB3/8/8 w - - 0 1")); // same-coloured bishops (f6, e3 dark)
        assert!(!im("8/8/4k1b1/8/8/3KB3/8/8 w - - 0 1")); // opposite colours
        assert!(!im("8/8/4k3/8/8/3KNN2/8/8 w - - 0 1"));
        assert!(!im("8/8/4k3/8/8/3K4/4P3/8 w - - 0 1"));
    }
}
