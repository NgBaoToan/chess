//! Playing-strength levels for human opponents.
//!
//! Low levels search shallowly and add random noise to every root move's score,
//! so they make plausible but imperfect moves. High levels use the full search
//! with a time budget.

use crate::position::Position;
use crate::search::{Limits, MATE_BOUND, Rng, SearchInfo, SearchResult, Searcher};
use crate::types::Move;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// 1 (weakest) ..= 10 (strongest).
    pub number: u8,
    /// Depth for the noisy root scoring (levels 1–6), 0 for full search.
    pub noisy_depth: i32,
    /// Max noise in centipawns added to each root move.
    pub noise: i32,
    /// Time budget for full-strength levels.
    pub movetime_ms: u64,
}

pub const LEVELS: [Level; 10] = [
    Level { number: 1, noisy_depth: 1, noise: 350, movetime_ms: 0 },
    Level { number: 2, noisy_depth: 1, noise: 200, movetime_ms: 0 },
    Level { number: 3, noisy_depth: 2, noise: 140, movetime_ms: 0 },
    Level { number: 4, noisy_depth: 2, noise: 80, movetime_ms: 0 },
    Level { number: 5, noisy_depth: 3, noise: 50, movetime_ms: 0 },
    Level { number: 6, noisy_depth: 4, noise: 25, movetime_ms: 0 },
    Level { number: 7, noisy_depth: 0, noise: 0, movetime_ms: 250 },
    Level { number: 8, noisy_depth: 0, noise: 0, movetime_ms: 700 },
    Level { number: 9, noisy_depth: 0, noise: 0, movetime_ms: 1_500 },
    Level { number: 10, noisy_depth: 0, noise: 0, movetime_ms: 3_000 },
];

pub fn level(n: u8) -> Level {
    LEVELS[(n.clamp(1, 10) - 1) as usize]
}

/// Chooses a move for the given level. `seed` makes weak levels varied but reproducible.
pub fn choose_move(
    searcher: &mut Searcher,
    pos: &Position,
    history: &[u64],
    lvl: Level,
    seed: u64,
    on_info: &mut dyn FnMut(&SearchInfo),
) -> SearchResult {
    if lvl.noisy_depth == 0 {
        return searcher.search(pos, history, &Limits::movetime(lvl.movetime_ms), on_info);
    }
    let mut rng = Rng::new(seed);
    let scored = searcher.score_root_moves(pos, history, lvl.noisy_depth);
    if scored.is_empty() {
        return searcher.search(pos, history, &Limits::depth(1), on_info);
    }
    let best_true = scored.iter().map(|s| s.1).max().unwrap_or(0);
    let mut pick: (Move, i32, i32) = (scored[0].0, scored[0].1, i32::MIN);
    for &(m, s) in &scored {
        // Never overlook a forced mate for either side: mates keep their exact score.
        let noisy = if s.abs() >= MATE_BOUND || best_true >= MATE_BOUND { s } else { s + rng.symmetric(lvl.noise) };
        if noisy > pick.2 {
            pick = (m, s, noisy);
        }
    }
    let info = SearchInfo {
        depth: lvl.noisy_depth,
        seldepth: lvl.noisy_depth,
        score: pick.1,
        nodes: searcher.nodes(),
        time_ms: 0,
        nps: 0,
        hashfull: 0,
        pv: vec![pick.0],
    };
    on_info(&info);
    SearchResult {
        best_move: pick.0,
        ponder: None,
        score: pick.1,
        depth: lvl.noisy_depth,
        seldepth: lvl.noisy_depth,
        nodes: searcher.nodes(),
        time_ms: 0,
        pv: vec![pick.0],
    }
}
