//! A small opening catalogue: names popular openings (ECO code + name) and
//! doubles as a tiny opening book so the engine varies its first moves.

use crate::position::START_FEN;

/// `(eco, name, moves in SAN separated by spaces)`
pub const OPENINGS: &[(&str, &str, &str)] = &[
    ("B00", "King's Pawn Opening", "e4"),
    ("A40", "Queen's Pawn Opening", "d4"),
    ("A10", "English Opening", "c4"),
    ("A04", "Réti Opening", "Nf3"),
    ("A01", "Nimzowitsch–Larsen Attack", "b3"),
    ("A00", "King's Fianchetto Opening", "g3"),
    ("A02", "Bird's Opening", "f4"),
    ("C20", "Open Game", "e4 e5"),
    ("C40", "King's Knight Opening", "e4 e5 Nf3"),
    ("C44", "King's Knight Opening: Normal Variation", "e4 e5 Nf3 Nc6"),
    ("C60", "Ruy López", "e4 e5 Nf3 Nc6 Bb5"),
    ("C70", "Ruy López: Morphy Defense", "e4 e5 Nf3 Nc6 Bb5 a6"),
    ("C78", "Ruy López: Morphy Defense", "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6"),
    ("C84", "Ruy López: Closed", "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7"),
    ("C68", "Ruy López: Exchange Variation", "e4 e5 Nf3 Nc6 Bb5 a6 Bxc6"),
    ("C65", "Ruy López: Berlin Defense", "e4 e5 Nf3 Nc6 Bb5 Nf6"),
    ("C50", "Italian Game", "e4 e5 Nf3 Nc6 Bc4"),
    ("C50", "Italian Game: Giuoco Piano", "e4 e5 Nf3 Nc6 Bc4 Bc5"),
    ("C53", "Italian Game: Giuoco Piano, Main Line", "e4 e5 Nf3 Nc6 Bc4 Bc5 c3"),
    ("C51", "Italian Game: Evans Gambit", "e4 e5 Nf3 Nc6 Bc4 Bc5 b4"),
    ("C55", "Italian Game: Two Knights Defense", "e4 e5 Nf3 Nc6 Bc4 Nf6"),
    ("C45", "Scotch Game", "e4 e5 Nf3 Nc6 d4"),
    ("C45", "Scotch Game", "e4 e5 Nf3 Nc6 d4 exd4 Nxd4"),
    ("C47", "Four Knights Game", "e4 e5 Nf3 Nc6 Nc3 Nf6"),
    ("C42", "Petrov's Defense", "e4 e5 Nf3 Nf6"),
    ("C41", "Philidor Defense", "e4 e5 Nf3 d6"),
    ("C30", "King's Gambit", "e4 e5 f4"),
    ("C33", "King's Gambit Accepted", "e4 e5 f4 exf4"),
    ("C25", "Vienna Game", "e4 e5 Nc3"),
    ("C23", "Bishop's Opening", "e4 e5 Bc4"),
    ("C21", "Center Game", "e4 e5 d4 exd4"),
    ("B20", "Sicilian Defense", "e4 c5"),
    ("B27", "Sicilian Defense", "e4 c5 Nf3"),
    ("B50", "Sicilian Defense", "e4 c5 Nf3 d6"),
    ("B54", "Sicilian Defense: Open", "e4 c5 Nf3 d6 d4 cxd4 Nxd4"),
    ("B56", "Sicilian Defense: Open", "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3"),
    ("B90", "Sicilian Defense: Najdorf Variation", "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6"),
    ("B70", "Sicilian Defense: Dragon Variation", "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 g6"),
    ("B30", "Sicilian Defense: Old Sicilian", "e4 c5 Nf3 Nc6"),
    ("B40", "Sicilian Defense: French Variation", "e4 c5 Nf3 e6"),
    ("B23", "Sicilian Defense: Closed", "e4 c5 Nc3"),
    ("B22", "Sicilian Defense: Alapin Variation", "e4 c5 c3"),
    ("B21", "Sicilian Defense: Smith–Morra Gambit", "e4 c5 d4 cxd4 c3"),
    ("C00", "French Defense", "e4 e6"),
    ("C00", "French Defense", "e4 e6 d4 d5"),
    ("C02", "French Defense: Advance Variation", "e4 e6 d4 d5 e5"),
    ("C01", "French Defense: Exchange Variation", "e4 e6 d4 d5 exd5"),
    ("C03", "French Defense: Tarrasch Variation", "e4 e6 d4 d5 Nd2"),
    ("C15", "French Defense: Winawer Variation", "e4 e6 d4 d5 Nc3 Bb4"),
    ("C11", "French Defense: Classical Variation", "e4 e6 d4 d5 Nc3 Nf6"),
    ("B10", "Caro–Kann Defense", "e4 c6"),
    ("B12", "Caro–Kann Defense", "e4 c6 d4 d5"),
    ("B12", "Caro–Kann Defense: Advance Variation", "e4 c6 d4 d5 e5"),
    ("B13", "Caro–Kann Defense: Exchange Variation", "e4 c6 d4 d5 exd5 cxd5"),
    ("B15", "Caro–Kann Defense", "e4 c6 d4 d5 Nc3"),
    ("B01", "Scandinavian Defense", "e4 d5"),
    ("B01", "Scandinavian Defense: Main Line", "e4 d5 exd5 Qxd5 Nc3"),
    ("B02", "Alekhine's Defense", "e4 Nf6"),
    ("B07", "Pirc Defense", "e4 d6"),
    ("B07", "Pirc Defense", "e4 d6 d4 Nf6 Nc3"),
    ("B06", "Modern Defense", "e4 g6"),
    ("D00", "Queen's Pawn Game", "d4 d5"),
    ("D02", "Queen's Pawn Game: London System", "d4 d5 Bf4"),
    ("D02", "Queen's Pawn Game", "d4 d5 Nf3"),
    ("D06", "Queen's Gambit", "d4 d5 c4"),
    ("D20", "Queen's Gambit Accepted", "d4 d5 c4 dxc4"),
    ("D30", "Queen's Gambit Declined", "d4 d5 c4 e6"),
    ("D35", "Queen's Gambit Declined", "d4 d5 c4 e6 Nc3 Nf6"),
    ("D10", "Slav Defense", "d4 d5 c4 c6"),
    ("D43", "Semi-Slav Defense", "d4 d5 c4 c6 Nf3 Nf6 Nc3 e6"),
    ("A45", "Indian Defense", "d4 Nf6"),
    ("A46", "Indian Defense: London System", "d4 Nf6 Bf4"),
    ("A46", "Indian Defense", "d4 Nf6 Nf3"),
    ("A50", "Indian Defense", "d4 Nf6 c4"),
    ("E60", "King's Indian Defense", "d4 Nf6 c4 g6"),
    ("E61", "King's Indian Defense", "d4 Nf6 c4 g6 Nc3 Bg7"),
    ("E90", "King's Indian Defense: Normal Variation", "d4 Nf6 c4 g6 Nc3 Bg7 e4 d6 Nf3"),
    ("D80", "Grünfeld Defense", "d4 Nf6 c4 g6 Nc3 d5"),
    ("E00", "Indian Defense: East Indian", "d4 Nf6 c4 e6"),
    ("E20", "Nimzo-Indian Defense", "d4 Nf6 c4 e6 Nc3 Bb4"),
    ("E12", "Queen's Indian Defense", "d4 Nf6 c4 e6 Nf3 b6"),
    ("E01", "Catalan Opening", "d4 Nf6 c4 e6 g3"),
    ("A56", "Benoni Defense", "d4 Nf6 c4 c5"),
    ("A57", "Benko Gambit", "d4 Nf6 c4 c5 d5 b5"),
    ("A80", "Dutch Defense", "d4 f5"),
    ("A20", "English Opening: King's English Variation", "c4 e5"),
    ("A30", "English Opening: Symmetrical Variation", "c4 c5"),
    ("A15", "English Opening: Anglo-Indian Defense", "c4 Nf6"),
    ("A09", "Réti Opening", "Nf3 d5 c4"),
    ("A06", "Réti Opening", "Nf3 d5"),
];

/// Name of the deepest catalogued opening matching the game so far.
pub fn identify(start_fen: &str, sans: &[&str]) -> Option<(&'static str, &'static str)> {
    if start_fen != START_FEN || sans.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &'static str, &'static str)> = None;
    for &(eco, name, line) in OPENINGS {
        let moves: Vec<&str> = line.split(' ').collect();
        if moves.len() <= sans.len() && moves.iter().zip(sans).all(|(a, b)| a == b) {
            if best.is_none_or(|(n, _, _)| moves.len() > n) {
                best = Some((moves.len(), eco, name));
            }
        }
    }
    best.map(|(_, e, n)| (e, n))
}

/// Book continuations (SAN) for the game so far, without duplicates.
pub fn book_moves(start_fen: &str, sans: &[&str]) -> Vec<&'static str> {
    if start_fen != START_FEN {
        return Vec::new();
    }
    let mut out: Vec<&'static str> = Vec::new();
    for &(_, _, line) in OPENINGS {
        let moves: Vec<&'static str> = line.split(' ').collect();
        if moves.len() > sans.len() && moves.iter().zip(sans).all(|(a, b)| a == b) {
            let next = moves[sans.len()];
            if !out.contains(&next) {
                out.push(next);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn all_lines_are_legal() {
        for &(_, name, line) in OPENINGS {
            let mut g = Game::new();
            for san in line.split(' ') {
                g.play_san(san).unwrap_or_else(|e| panic!("{name}: {san}: {e}"));
                // SAN in the table must be exactly what the engine prints.
                assert_eq!(g.moves().last().unwrap().san, san, "{name}");
            }
        }
    }

    #[test]
    fn identify_deepest() {
        let id = identify(START_FEN, &["e4", "c5", "Nf3", "d6", "d4", "cxd4", "Nxd4", "Nf6", "Nc3", "a6", "Be3"]);
        assert_eq!(id, Some(("B90", "Sicilian Defense: Najdorf Variation")));
        assert_eq!(identify(START_FEN, &["a3"]), None);
    }

    #[test]
    fn book_has_choices_at_start() {
        let b = book_moves(START_FEN, &[]);
        assert!(b.contains(&"e4") && b.contains(&"d4"));
        assert!(book_moves(START_FEN, &["e4", "e5", "Nf3", "Nc6", "Bb5", "Nf6", "O-O"]).is_empty());
    }
}
