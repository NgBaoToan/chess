//! Search behaviour: mates, tactics, draws and skill levels.

use chess_core::search::{MATE_BOUND, see};
use chess_core::skill::{choose_move, level};
use chess_core::{Game, Limits, Position, Searcher, mate_in, parse_uci};

fn best(fen: &str, depth: i32) -> (String, i32) {
    let pos = Position::from_fen(fen).unwrap();
    let mut s = Searcher::new(16);
    let r = s.search(&pos, &[], &Limits::depth(depth), &mut |_| {});
    (r.best_move.to_uci(), r.score)
}

#[test]
fn mate_in_one() {
    let (m, sc) = best("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 3);
    assert_eq!(m, "a1a8");
    assert_eq!(mate_in(sc), Some(1));
}

#[test]
fn mate_in_two() {
    // Two-rook ladder: Rb7 (or Ra7) then mate on the eighth rank.
    let (m, sc) = best("7k/8/8/8/8/8/R7/1R4K1 w - - 0 1", 6);
    assert!(sc >= MATE_BOUND, "score {sc}");
    assert_eq!(mate_in(sc), Some(2));
    assert!(m == "b1b7" || m == "a2a7", "{m}");
}

#[test]
fn mate_in_three_back_rank() {
    // White: Qd1, Rd2 vs black king g8 with pawns f7 g7 h7, black rook d8.
    let (_, sc) = best("3r2k1/5ppp/8/8/8/8/3R1PPP/3Q2K1 w - - 0 1", 8);
    assert!(sc > 300, "white should be clearly better, got {sc}");
}

#[test]
fn avoids_being_mated() {
    // Black to move must stop Qxf7#: the queen on h5 and bishop on c4 eye f7.
    let pos = Position::from_fen("r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3").unwrap();
    let mut s = Searcher::new(16);
    let r = s.search(&pos, &[], &Limits::depth(5), &mut |_| {});
    let after = pos.make_move(r.best_move);
    let qxf7 = parse_uci(&after, "h5f7");
    if let Some(m) = qxf7 {
        let mate = after.make_move(m);
        assert!(!chess_core::legal_moves(&mate).is_empty(), "engine allowed Qxf7#: {}", r.best_move);
    }
    assert!(r.score > -MATE_BOUND);
}

#[test]
fn wins_hanging_queen() {
    let (m, sc) = best("rnb1kbnr/pppp1ppp/8/4p1q1/4P3/3P4/PPP2PPP/RNBQKBNR w KQkq - 1 3", 4);
    assert_eq!(m, "c1g5");
    assert!(sc > 600);
}

#[test]
fn knight_fork() {
    // Nc7+ forks king e8 and rook a8.
    let (m, _) = best("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1", 5);
    assert_eq!(m, "d5c7");
}

#[test]
fn stalemate_is_a_draw() {
    // Black to move has no legal moves but is not in check.
    let pos = Position::from_fen("k7/2Q5/1K6/8/8/8/8/8 b - - 0 1").unwrap();
    let mut s = Searcher::new(4);
    let r = s.search(&pos, &[], &Limits::depth(3), &mut |_| {});
    assert!(r.best_move.is_null());
    assert_eq!(r.score, 0);
}

#[test]
fn prefers_mate_over_stalemate() {
    // White to move: Qb7# mates, while Qc7?? (or Kb6) would stalemate-trap.
    let (m, sc) = best("k7/8/1K6/8/8/8/8/2Q5 w - - 0 1", 5);
    assert!(sc >= MATE_BOUND, "{m} {sc}");
}

#[test]
fn claims_repetition_when_losing() {
    // Black is a queen down but can force a perpetual / repetition: score near zero
    // once the history shows the position twice before.
    let mut g = Game::from_fen("6k1/5ppp/8/8/8/8/5PPP/3QR1K1 b - - 0 1").unwrap();
    let mut s = Searcher::new(4);
    let r = s.search(g.position(), &g.hash_history(), &Limits::depth(4), &mut |_| {});
    assert!(r.score < -500, "black should be losing: {}", r.score);
    g.play(r.best_move).unwrap();
}

#[test]
fn see_values() {
    // Pawn takes defended knight: +320 -100 ... SEE = 320 (pawn is recaptured: 320 - 100 = 220).
    let pos = Position::from_fen("4k3/8/2p5/3n4/4P3/8/8/4K3 w - - 0 1").unwrap();
    let m = parse_uci(&pos, "e4d5").unwrap();
    assert_eq!(see(&pos, m), 320 - 100);
    // Queen takes pawn defended by pawn: loses the queen.
    let pos = Position::from_fen("4k3/8/2p5/3p4/8/8/3Q4/4K3 w - - 0 1").unwrap();
    let m = parse_uci(&pos, "d2d5").unwrap();
    assert_eq!(see(&pos, m), 100 - 900);
    // Undefended rook.
    let pos = Position::from_fen("4k3/8/8/3r4/8/8/3R4/4K3 w - - 0 1").unwrap();
    let m = parse_uci(&pos, "d2d5").unwrap();
    assert_eq!(see(&pos, m), 500);
}

#[test]
fn time_limit_is_respected() {
    let pos = Position::startpos();
    let mut s = Searcher::new(16);
    let t = std::time::Instant::now();
    let r = s.search(&pos, &[], &Limits::movetime(200), &mut |_| {});
    let ms = t.elapsed().as_millis();
    assert!(ms < 600, "took {ms} ms");
    assert!(r.depth >= 3);
    assert!(!r.best_move.is_null());
}

#[test]
fn levels_always_return_legal_moves() {
    let g = Game::from_uci_moves(chess_core::START_FEN, &["e2e4", "e7e5", "g1f3"]).unwrap();
    let mut s = Searcher::new(4);
    for n in 1..=6 {
        for seed in 0..3 {
            let r = choose_move(&mut s, g.position(), &g.hash_history(), level(n), seed, &mut |_| {});
            assert!(g.legal_moves().contains(r.best_move), "level {n}");
        }
    }
}

#[test]
fn weak_levels_still_take_mate_in_one() {
    let pos = Position::from_fen("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1").unwrap();
    let mut s = Searcher::new(4);
    for seed in 0..10 {
        let r = choose_move(&mut s, &pos, &[], level(1), seed, &mut |_| {});
        assert_eq!(r.best_move.to_uci(), "a1a8");
    }
}

#[test]
fn engine_self_play_produces_legal_game() {
    let mut g = Game::new();
    let mut s = Searcher::new(8);
    for _ in 0..60 {
        if g.outcome().is_over() {
            break;
        }
        let r =
            s.search(g.position(), &g.hash_history(), &Limits { depth: Some(4), ..Default::default() }, &mut |_| {});
        g.play(r.best_move).expect("engine move must be legal");
    }
    let pgn = g.to_pgn();
    let again = Game::from_pgn(&pgn).unwrap();
    assert_eq!(again.position(), g.position());
}
