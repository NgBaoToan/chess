//! Plays matches between skill levels to check that higher levels are stronger.
//!
//! ```text
//! cargo run --release -p chess-core --example levels -- 3 5 10
//! ```
//! arguments: level A, level B, number of games (colours alternate; each pair
//! of games starts from the same random book opening).

use chess_core::opening::book_moves;
use chess_core::search::{Rng, Searcher};
use chess_core::skill::{choose_move, level};
use chess_core::{Color, Game, Outcome, START_FEN};

fn random_opening(rng: &mut Rng, plies: usize) -> Vec<String> {
    let mut sans: Vec<String> = Vec::new();
    for _ in 0..plies {
        let refs: Vec<&str> = sans.iter().map(|s| s.as_str()).collect();
        let book = book_moves(START_FEN, &refs);
        if book.is_empty() {
            break;
        }
        sans.push(book[(rng.next_u64() % book.len() as u64) as usize].to_string());
    }
    sans
}

/// Returns +1 if `a` won, -1 if `b` won, 0 for a draw.
fn play(a: u8, b: u8, a_is_white: bool, opening: &[String], seed: u64) -> (i32, String) {
    let mut g = Game::new();
    for san in opening {
        g.play_san(san).expect("book move");
    }
    let mut sa = Searcher::new(16);
    let mut sb = Searcher::new(16);
    let mut rng = Rng::new(seed);
    while !g.outcome().is_over() && g.moves().len() < 300 {
        let white_to_move = g.position().side_to_move() == Color::White;
        let (lvl, s) = if white_to_move == a_is_white { (a, &mut sa) } else { (b, &mut sb) };
        let r = choose_move(s, g.position(), &g.hash_history(), level(lvl), rng.next_u64(), &mut |_| {});
        g.play(r.best_move).expect("legal engine move");
    }
    let o = g.outcome();
    let white_result = match o {
        Outcome::Checkmate { winner: Color::White } => 1,
        Outcome::Checkmate { winner: Color::Black } => -1,
        _ => 0,
    };
    let a_result = if a_is_white { white_result } else { -white_result };
    (a_result, format!("{} after {} plies", o.code(), g.moves().len()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: u8 = args.first().and_then(|v| v.parse().ok()).unwrap_or(3);
    let b: u8 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(5);
    let games: usize = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(10);
    let mut rng = Rng::new(2026);
    let (mut wins, mut draws, mut losses) = (0, 0, 0);
    let mut opening = Vec::new();
    for i in 0..games {
        if i % 2 == 0 {
            opening = random_opening(&mut rng, 4);
        }
        let (r, how) = play(a, b, i % 2 == 0, &opening, rng.next_u64());
        match r {
            1 => wins += 1,
            -1 => losses += 1,
            _ => draws += 1,
        }
        println!(
            "game {:>2}: level {a} as {} → {:+} ({how}) [{}]",
            i + 1,
            if i % 2 == 0 { "white" } else { "black" },
            r,
            opening.join(" ")
        );
    }
    let score = wins as f64 + draws as f64 / 2.0;
    println!("level {a} vs level {b}: +{wins} ={draws} -{losses}  ({score}/{games})");
}
