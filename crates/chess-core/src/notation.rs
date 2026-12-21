//! Standard Algebraic Notation (SAN) and UCI move parsing/formatting.

use crate::movegen::{has_legal_move, legal_moves};
use crate::position::Position;
use crate::types::*;

/// Formats a legal move in SAN, including `+` / `#` suffixes.
pub fn to_san(pos: &Position, m: Move) -> String {
    let mut s = san_without_suffix(pos, m);
    let child = pos.make_move(m);
    if child.in_check() {
        s.push(if has_legal_move(&child) { '+' } else { '#' });
    }
    s
}

fn san_without_suffix(pos: &Position, m: Move) -> String {
    if m.flags() == flag::KING_CASTLE {
        return "O-O".into();
    }
    if m.flags() == flag::QUEEN_CASTLE {
        return "O-O-O".into();
    }
    let piece = pos.piece_at(m.from()).expect("piece on from-square");
    let mut s = String::with_capacity(8);
    if piece.kind == PieceKind::Pawn {
        if m.is_capture() {
            s.push((b'a' + file_of(m.from())) as char);
            s.push('x');
        }
        s.push_str(&square_name(m.to()));
        if let Some(p) = m.promotion() {
            s.push('=');
            s.push(p.letter().to_ascii_uppercase());
        }
        return s;
    }
    s.push(piece.kind.letter().to_ascii_uppercase());
    // Disambiguation among other pieces of the same kind reaching the same square.
    let others: Vec<Move> = legal_moves(pos)
        .iter()
        .filter(|o| o.to() == m.to() && o.from() != m.from() && pos.piece_at(o.from()) == Some(piece))
        .collect();
    if !others.is_empty() {
        let same_file = others.iter().any(|o| file_of(o.from()) == file_of(m.from()));
        let same_rank = others.iter().any(|o| rank_of(o.from()) == rank_of(m.from()));
        if !same_file {
            s.push((b'a' + file_of(m.from())) as char);
        } else if !same_rank {
            s.push((b'1' + rank_of(m.from())) as char);
        } else {
            s.push_str(&square_name(m.from()));
        }
    }
    if m.is_capture() {
        s.push('x');
    }
    s.push_str(&square_name(m.to()));
    s
}

/// Finds the legal move matching a UCI string such as `e2e4` or `e7e8q`.
/// Castling may also be given as king-takes-rook (`e1h1`), as some GUIs do.
pub fn parse_uci(pos: &Position, uci: &str) -> Option<Move> {
    let uci = uci.trim();
    if uci.len() < 4 || uci.len() > 5 || !uci.is_ascii() {
        return None;
    }
    let from = parse_square(&uci[0..2])?;
    let mut to = parse_square(&uci[2..4])?;
    let promo = match uci.as_bytes().get(4) {
        Some(&c) => Some(PieceKind::from_letter(c as char)?),
        None => None,
    };
    if let Some(pc) = pos.piece_at(from) {
        if pc.kind == PieceKind::King && pos.piece_at(to) == Some(Piece::new(pc.color, PieceKind::Rook)) {
            to = if to > from { from + 2 } else { from - 2 };
        }
    }
    legal_moves(pos).iter().find(|m| m.from() == from && m.to() == to && m.promotion() == promo)
}

fn normalize_san(s: &str) -> String {
    let mut t: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, '+' | '#' | '!' | '?'))
        .collect();
    t = t.replace('0', "O");
    if t.ends_with("e.p.") {
        t.truncate(t.len() - 4);
    }
    t
}

/// Parses SAN (tolerant: ignores check marks and annotations, accepts `0-0`,
/// promotions written without `=`, and redundant disambiguation).
pub fn parse_san(pos: &Position, san: &str) -> Option<Move> {
    let want = normalize_san(san);
    if want.is_empty() {
        return None;
    }
    let legal = legal_moves(pos);
    // Exact match first.
    for m in legal.iter() {
        if san_without_suffix(pos, m) == want {
            return Some(m);
        }
    }
    // Promotion without '=' (e8Q) and lower-case promotion piece.
    let alt = {
        let bytes = want.as_bytes();
        let n = bytes.len();
        if n >= 3 && (bytes[n - 1] as char).is_ascii_alphabetic() && (bytes[n - 2] as char).is_ascii_digit() {
            format!("{}={}", &want[..n - 1], want[n - 1..].to_ascii_uppercase())
        } else {
            want.replace("=q", "=Q").replace("=r", "=R").replace("=b", "=B").replace("=n", "=N")
        }
    };
    for m in legal.iter() {
        if san_without_suffix(pos, m) == alt {
            return Some(m);
        }
    }
    // Over-disambiguated moves such as "Ng1f3" or "Nb1xc3": match piece + from + to.
    let b = want.as_bytes();
    if b.len() >= 5 && b"NBRQK".contains(&b[0]) {
        let kind = PieceKind::from_letter(b[0] as char)?;
        let rest: String = want[1..].chars().filter(|&c| c != 'x').collect();
        if rest.len() == 4 {
            let from = parse_square(&rest[0..2])?;
            let to = parse_square(&rest[2..4])?;
            return legal
                .iter()
                .find(|m| m.from() == from && m.to() == to && pos.piece_at(from).map(|p| p.kind) == Some(kind));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(fen: &str, uci: &str) -> String {
        let p = Position::from_fen(fen).unwrap();
        let m = parse_uci(&p, uci).unwrap();
        to_san(&p, m)
    }

    #[test]
    fn basic_san() {
        let s = crate::position::START_FEN;
        assert_eq!(play(s, "e2e4"), "e4");
        assert_eq!(play(s, "g1f3"), "Nf3");
    }

    #[test]
    fn disambiguation_and_checks() {
        // Two knights can reach d2.
        assert_eq!(play("4k3/8/8/8/8/8/8/1N2KN2 w - - 0 1", "b1d2"), "Nbd2");
        // Two rooks on the same file.
        assert_eq!(play("4k3/8/8/R7/8/8/8/R3K3 w - - 0 1", "a1a3"), "R1a3");
        // Castling.
        assert_eq!(play("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "e1g1"), "O-O");
        assert_eq!(play("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "e1c1"), "O-O-O");
        // Mate.
        assert_eq!(play("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", "a1a8"), "Ra8#");
        // Promotion with check.
        assert_eq!(play("8/P7/8/8/8/8/8/k5K1 w - - 0 1", "a7a8q"), "a8=Q+");
    }

    #[test]
    fn parse_san_variants() {
        let p = Position::startpos();
        assert_eq!(parse_san(&p, "Nf3").unwrap().to_uci(), "g1f3");
        assert_eq!(parse_san(&p, "Ng1f3").unwrap().to_uci(), "g1f3");
        assert_eq!(parse_san(&p, "e4!?").unwrap().to_uci(), "e2e4");
        assert!(parse_san(&p, "e5").is_none());
        let c = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        assert_eq!(parse_san(&c, "0-0").unwrap().to_uci(), "e1g1");
        let pr = Position::from_fen("8/P7/8/8/8/8/8/k5K1 w - - 0 1").unwrap();
        assert_eq!(parse_san(&pr, "a8Q").unwrap().to_uci(), "a7a8q");
        assert_eq!(parse_san(&pr, "a8=N").unwrap().to_uci(), "a7a8n");
    }

    #[test]
    fn uci_castling_as_king_takes_rook() {
        let c = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        assert_eq!(parse_uci(&c, "e1h1").unwrap().to_uci(), "e1g1");
    }
}
