//! Alpha-beta search: iterative deepening, principal variation search,
//! aspiration windows, transposition table, null-move pruning, late move
//! reductions, reverse futility / futility / late-move pruning, killer and
//! history heuristics, check extensions and a SEE-pruned quiescence search.

use crate::eval::evaluate;
use crate::movegen::{GenType, generate, legal_moves};
use crate::position::Position;
use crate::tt::{Bound, TranspositionTable};
use crate::types::*;
use crate::bitboard::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const INF: i32 = 32_000;
pub const MATE: i32 = 31_000;
/// Scores beyond this magnitude are forced mates.
pub const MATE_BOUND: i32 = MATE - 1_000;
pub const MAX_PLY: usize = 128;

/// Wall-clock source in milliseconds; injected so the search also runs in
/// WebAssembly where `std::time::Instant` is unavailable.
pub trait Clock: Send {
    fn now_ms(&self) -> f64;
}

#[cfg(not(target_arch = "wasm32"))]
pub struct StdClock(std::time::Instant);

#[cfg(not(target_arch = "wasm32"))]
impl Default for StdClock {
    fn default() -> Self {
        StdClock(std::time::Instant::now())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Clock for StdClock {
    fn now_ms(&self) -> f64 {
        self.0.elapsed().as_secs_f64() * 1000.0
    }
}

/// A clock that never advances (time limits are then ignored).
pub struct FrozenClock;
impl Clock for FrozenClock {
    fn now_ms(&self) -> f64 {
        0.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Limits {
    /// Maximum iteration depth.
    pub depth: Option<i32>,
    /// Hard time limit: the search is aborted when it is reached.
    pub movetime_ms: Option<u64>,
    /// Soft time limit: no new iteration is started after this.
    pub soft_ms: Option<u64>,
    /// Node limit.
    pub nodes: Option<u64>,
}

impl Limits {
    pub fn depth(d: i32) -> Limits {
        Limits { depth: Some(d), ..Default::default() }
    }
    pub fn movetime(ms: u64) -> Limits {
        Limits { movetime_ms: Some(ms), ..Default::default() }
    }

    /// Time allocation from a chess clock (UCI `wtime/btime/winc/binc/movestogo`).
    pub fn from_clock(time_left_ms: u64, inc_ms: u64, moves_to_go: Option<u64>) -> Limits {
        let mtg = moves_to_go.unwrap_or(30).clamp(1, 50);
        let reserve = (time_left_ms / 20).min(1_000);
        let usable = time_left_ms.saturating_sub(reserve);
        let soft = (usable / mtg + inc_ms * 3 / 4).min(usable / 2).max(5);
        let hard = (soft * 3).min(usable * 3 / 4).max(soft).max(5);
        Limits { soft_ms: Some(soft), movetime_ms: Some(hard), ..Default::default() }
    }
}

#[derive(Clone, Debug)]
pub struct SearchInfo {
    pub depth: i32,
    pub seldepth: i32,
    /// Centipawns from the side to move's point of view (mate scores near ±MATE).
    pub score: i32,
    pub nodes: u64,
    pub time_ms: u64,
    pub nps: u64,
    pub hashfull: u32,
    pub pv: Vec<Move>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub best_move: Move,
    pub ponder: Option<Move>,
    pub score: i32,
    pub depth: i32,
    pub seldepth: i32,
    pub nodes: u64,
    pub time_ms: u64,
    pub pv: Vec<Move>,
}

/// Mate distance in moves (positive: side to move mates), if the score is a mate.
pub fn mate_in(score: i32) -> Option<i32> {
    if score >= MATE_BOUND {
        Some((MATE - score + 1) / 2)
    } else if score <= -MATE_BOUND {
        Some(-(MATE + score + 1) / 2)
    } else {
        None
    }
}

#[inline]
fn score_to_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score + ply as i32
    } else if score <= -MATE_BOUND {
        score - ply as i32
    } else {
        score
    }
}

#[inline]
fn score_from_tt(score: i32, ply: usize) -> i32 {
    if score >= MATE_BOUND {
        score - ply as i32
    } else if score <= -MATE_BOUND {
        score + ply as i32
    } else {
        score
    }
}

/// Static exchange evaluation: material outcome of the capture sequence on
/// `m.to()` started by `m`, both sides recapturing with their least valuable piece.
pub fn see(pos: &Position, m: Move) -> i32 {
    let from = m.from();
    let to = m.to();
    let Some(mover) = pos.piece_at(from) else { return 0 };
    let mut occ = pos.occupied();
    let mut gain = [0i32; 40];
    gain[0] = if m.is_en_passant() {
        let cap = if mover.color == Color::White { to - 8 } else { to + 8 };
        occ ^= bit(cap);
        PieceKind::Pawn.value()
    } else {
        pos.piece_at(to).map_or(0, |p| p.kind.value())
    };
    let mut attacker_val = mover.kind.value();
    if let Some(p) = m.promotion() {
        gain[0] += p.value() - PieceKind::Pawn.value();
        attacker_val = p.value();
    }
    let diag = pos.kind_bb(PieceKind::Bishop) | pos.kind_bb(PieceKind::Queen);
    let ortho = pos.kind_bb(PieceKind::Rook) | pos.kind_bb(PieceKind::Queen);
    let mut attackers = pos.attackers_to(to, occ);
    let mut from_bit = bit(from);
    let mut side = mover.color;
    let mut d = 0usize;
    loop {
        d += 1;
        gain[d] = attacker_val - gain[d - 1];
        if d >= 38 {
            break;
        }
        occ ^= from_bit;
        attackers &= occ;
        attackers |= (bishop_attacks(to, occ) & diag) | (rook_attacks(to, occ) & ortho);
        attackers &= occ;
        side = side.flip();
        let ours = attackers & pos.color_bb(side);
        if ours == 0 {
            break;
        }
        let mut found = None;
        for kind in PieceKind::ALL {
            let b = ours & pos.pieces(side, kind);
            if b != 0 {
                found = Some((kind, b & b.wrapping_neg()));
                break;
            }
        }
        let (kind, fb) = found.expect("attacker exists");
        from_bit = fb;
        attacker_val = kind.value();
    }
    while d > 1 {
        d -= 1;
        gain[d - 1] = -(-gain[d - 1]).max(gain[d]);
    }
    gain[0]
}

pub struct Searcher {
    tt: TranspositionTable,
    killers: Vec<[Move; 2]>,
    history: Vec<i32>, // [color][from][to]
    pv: Vec<[Move; MAX_PLY]>,
    pv_len: [usize; MAX_PLY + 1],
    lmr: Vec<[u8; 64]>,
    hashes: Vec<u64>,
    nodes: u64,
    seldepth: usize,
    stopped: bool,
    can_stop: bool,
    start_ms: f64,
    hard_ms: f64,
    node_limit: u64,
    stop_flag: Option<Arc<AtomicBool>>,
    clock: Box<dyn Clock>,
    root_best: Option<(Move, i32)>,
}

impl Searcher {
    /// New searcher with a transposition table of `tt_mb` megabytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(tt_mb: usize) -> Searcher {
        Searcher::with_clock(tt_mb, Box::new(StdClock::default()))
    }

    pub fn with_clock(tt_mb: usize, clock: Box<dyn Clock>) -> Searcher {
        let mut lmr = vec![[0u8; 64]; 64];
        for (d, row) in lmr.iter_mut().enumerate().skip(1) {
            for (n, r) in row.iter_mut().enumerate().skip(1) {
                *r = (0.75 + (d as f64).ln() * (n as f64).ln() / 2.25) as u8;
            }
        }
        Searcher {
            tt: TranspositionTable::new(tt_mb),
            killers: vec![[Move::NULL; 2]; MAX_PLY + 1],
            history: vec![0; 2 * 64 * 64],
            pv: vec![[Move::NULL; MAX_PLY]; MAX_PLY + 1],
            pv_len: [0; MAX_PLY + 1],
            lmr,
            hashes: Vec::with_capacity(512),
            nodes: 0,
            seldepth: 0,
            stopped: false,
            can_stop: false,
            start_ms: 0.0,
            hard_ms: f64::INFINITY,
            node_limit: u64::MAX,
            stop_flag: None,
            clock,
            root_best: None,
        }
    }

    /// External stop signal (e.g. UCI `stop`), checked periodically.
    pub fn set_stop_flag(&mut self, flag: Arc<AtomicBool>) {
        self.stop_flag = Some(flag);
    }

    pub fn resize_tt(&mut self, mb: usize) {
        self.tt = TranspositionTable::new(mb);
    }

    /// Forget everything learned (new game).
    pub fn clear(&mut self) {
        self.tt.clear();
        self.history.fill(0);
        for k in &mut self.killers {
            *k = [Move::NULL; 2];
        }
    }

    pub fn nodes(&self) -> u64 {
        self.nodes
    }

    fn elapsed(&self) -> f64 {
        self.clock.now_ms() - self.start_ms
    }

    #[inline]
    fn check_stop(&mut self) {
        if self.nodes & 1023 != 0 || !self.can_stop {
            return;
        }
        if self.nodes >= self.node_limit || self.elapsed() >= self.hard_ms {
            self.stopped = true;
        }
        if let Some(f) = &self.stop_flag {
            if f.load(Ordering::Relaxed) {
                self.stopped = true;
            }
        }
    }

    fn is_repetition(&self, pos: &Position) -> bool {
        let h = pos.hash();
        let n = self.hashes.len();
        // hashes[n-1] is the current position; look back at same-side positions.
        let window = (pos.halfmove_clock() as usize).min(n.saturating_sub(1));
        let mut i = 2;
        while i <= window {
            if self.hashes[n - 1 - i] == h {
                return true;
            }
            i += 2;
        }
        false
    }

    #[inline]
    fn hist_idx(color: Color, m: Move) -> usize {
        color.idx() * 4096 + m.from() as usize * 64 + m.to() as usize
    }

    fn score_moves(&self, pos: &Position, moves: &MoveList, scores: &mut [i32; 256], tt_move: Move, ply: usize) {
        let us = pos.side_to_move();
        for (i, m) in moves.iter().enumerate() {
            scores[i] = if m == tt_move {
                10_000_000
            } else if m.is_capture() || m.is_promotion() {
                let victim = if m.is_en_passant() {
                    PieceKind::Pawn.value()
                } else {
                    pos.piece_at(m.to()).map_or(0, |p| p.kind.value())
                };
                let attacker = pos.piece_at(m.from()).map_or(0, |p| p.kind.idx() as i32);
                let promo = m.promotion().map_or(0, |p| p.value());
                let base = victim * 10 - attacker + promo;
                if see(pos, m) >= 0 { 1_000_000 + base } else { -100_000 + base }
            } else if m == self.killers[ply][0] {
                900_000
            } else if m == self.killers[ply][1] {
                800_000
            } else {
                self.history[Self::hist_idx(us, m)]
            };
        }
    }

    #[inline]
    fn pick(moves: &mut MoveList, scores: &mut [i32; 256], i: usize) {
        let mut best = i;
        for j in i + 1..moves.len() {
            if scores[j] > scores[best] {
                best = j;
            }
        }
        if best != i {
            moves.swap(i, best);
            scores.swap(i, best);
        }
    }

    fn update_history(&mut self, color: Color, m: Move, bonus: i32) {
        let h = &mut self.history[Self::hist_idx(color, m)];
        *h += bonus - *h * bonus.abs() / 16_384;
    }

    fn update_pv(&mut self, ply: usize, m: Move) {
        self.pv[ply][ply] = m;
        let child_len = self.pv_len[ply + 1].max(ply + 1);
        for j in ply + 1..child_len {
            self.pv[ply][j] = self.pv[ply + 1][j];
        }
        self.pv_len[ply] = child_len;
    }

    /// Runs an iterative-deepening search and returns the best move found.
    /// `history` holds the hashes of earlier positions in the game (oldest first),
    /// for repetition detection; it may or may not include `pos` itself.
    pub fn search(
        &mut self,
        pos: &Position,
        history: &[u64],
        limits: &Limits,
        on_info: &mut dyn FnMut(&SearchInfo),
    ) -> SearchResult {
        self.nodes = 0;
        self.seldepth = 0;
        self.stopped = false;
        self.can_stop = false;
        self.start_ms = self.clock.now_ms();
        self.hard_ms = limits.movetime_ms.map_or(f64::INFINITY, |t| t as f64);
        self.node_limit = limits.nodes.unwrap_or(u64::MAX);
        self.hashes.clear();
        self.hashes.extend_from_slice(history);
        if self.hashes.last() != Some(&pos.hash()) {
            self.hashes.push(pos.hash());
        }
        self.tt.new_search();
        for k in &mut self.killers {
            *k = [Move::NULL; 2];
        }
        for h in &mut self.history {
            *h /= 4;
        }

        let root_moves = legal_moves(pos);
        let mut result = SearchResult {
            best_move: root_moves.as_slice().first().copied().unwrap_or(Move::NULL),
            ponder: None,
            score: 0,
            depth: 0,
            seldepth: 0,
            nodes: 0,
            time_ms: 0,
            pv: Vec::new(),
        };
        if root_moves.is_empty() {
            result.score = if pos.in_check() { -MATE } else { 0 };
            return result;
        }

        let max_depth = limits.depth.unwrap_or(MAX_PLY as i32 - 8).clamp(1, MAX_PLY as i32 - 8);
        let mut score: i32 = 0;
        for depth in 1..=max_depth {
            self.can_stop = depth > 1;
            self.root_best = None;
            let mut window = 20;
            let (mut alpha, mut beta) = if depth >= 4 && score.abs() < MATE_BOUND {
                (score - window, score + window)
            } else {
                (-INF, INF)
            };
            let s = loop {
                self.seldepth = 0;
                let s = self.negamax(pos, depth, alpha, beta, 0, false);
                if self.stopped {
                    break s;
                }
                if s <= alpha {
                    beta = (alpha + beta) / 2;
                    alpha = (s - window).max(-INF);
                } else if s >= beta {
                    beta = (s + window).min(INF);
                } else {
                    break s;
                }
                window *= 2;
                if window > 600 {
                    alpha = -INF;
                    beta = INF;
                }
            };

            if self.stopped {
                if let Some((m, sc)) = self.root_best {
                    if m != result.best_move {
                        result.best_move = m;
                        result.score = sc;
                        result.pv = vec![m];
                    }
                }
                break;
            }

            score = s;
            let pv: Vec<Move> = self.pv[0][..self.pv_len[0]].to_vec();
            result.best_move = pv.first().copied().unwrap_or(result.best_move);
            result.score = s;
            result.depth = depth;
            result.seldepth = self.seldepth as i32;
            result.pv = pv.clone();

            let time_ms = self.elapsed() as u64;
            on_info(&SearchInfo {
                depth,
                seldepth: self.seldepth as i32,
                score: s,
                nodes: self.nodes,
                time_ms,
                nps: if time_ms > 0 { self.nodes * 1000 / time_ms } else { 0 },
                hashfull: self.tt.hashfull(),
                pv,
            });

            if let Some(m) = mate_in(s) {
                if depth >= 2 * m.abs() + 2 {
                    break;
                }
            }
            if root_moves.len() == 1 && depth >= 4 && limits.depth.is_none() {
                break; // only move: no need to think long
            }
            if let Some(soft) = limits.soft_ms {
                if self.elapsed() >= soft as f64 * 0.6 {
                    break;
                }
            }
            if let Some(hard) = limits.movetime_ms {
                // An iteration costs roughly as much as all earlier ones together.
                if self.elapsed() >= hard as f64 * 0.55 && limits.soft_ms.is_none() {
                    break;
                }
            }
        }

        result.nodes = self.nodes;
        result.time_ms = self.elapsed() as u64;
        result.ponder = result.pv.get(1).copied();
        if result.pv.is_empty() {
            result.pv.push(result.best_move);
        }
        result
    }

    fn negamax(&mut self, pos: &Position, mut depth: i32, mut alpha: i32, mut beta: i32, ply: usize, allow_null: bool) -> i32 {
        self.pv_len[ply] = ply;
        let root = ply == 0;
        let pv_node = beta - alpha > 1;

        if !root {
            if pos.halfmove_clock() >= 100 || self.is_repetition(pos) || pos.is_insufficient_material() {
                return 0;
            }
            // Mate distance pruning.
            alpha = alpha.max(-MATE + ply as i32);
            beta = beta.min(MATE - ply as i32 - 1);
            if alpha >= beta {
                return alpha;
            }
        }
        if ply >= MAX_PLY - 2 {
            return evaluate(pos);
        }

        let in_check = pos.in_check();
        if in_check {
            depth += 1;
        }
        if depth <= 0 {
            return self.qsearch(pos, alpha, beta, ply);
        }

        self.nodes += 1;
        self.check_stop();
        if self.stopped {
            return 0;
        }
        if ply > self.seldepth {
            self.seldepth = ply;
        }

        let key = pos.hash();
        let mut tt_move = Move::NULL;
        let mut tt_eval = None;
        if let Some(e) = self.tt.probe(key) {
            tt_move = e.mv;
            tt_eval = Some(e.eval as i32);
            if !pv_node && e.depth as i32 >= depth {
                let s = score_from_tt(e.score as i32, ply);
                match e.bound {
                    Bound::Exact => return s,
                    Bound::Lower if s >= beta => return s,
                    Bound::Upper if s <= alpha => return s,
                    _ => {}
                }
            }
        }

        let static_eval = if in_check { -INF } else { tt_eval.unwrap_or_else(|| evaluate(pos)) };

        if !pv_node && !in_check {
            // Reverse futility pruning.
            if depth <= 6 && static_eval - 85 * depth >= beta && beta.abs() < MATE_BOUND {
                return static_eval;
            }
            // Null-move pruning.
            if allow_null
                && depth >= 3
                && static_eval >= beta
                && beta.abs() < MATE_BOUND
                && pos.has_non_pawn_material(pos.side_to_move())
            {
                let r = 3 + depth / 4 + ((static_eval - beta) / 200).min(2);
                let child = pos.make_null_move();
                self.hashes.push(child.hash());
                let s = -self.negamax(&child, depth - 1 - r, -beta, -beta + 1, ply + 1, false);
                self.hashes.pop();
                if self.stopped {
                    return 0;
                }
                if s >= beta {
                    return if s >= MATE_BOUND { beta } else { s };
                }
            }
        }

        // Internal iterative reduction: without a hash move, ordering is poor.
        if tt_move.is_null() && depth >= 5 && !in_check {
            depth -= 1;
        }

        let mut moves = MoveList::new();
        generate(pos, GenType::All, &mut moves);
        let mut scores = [0i32; 256];
        self.score_moves(pos, &moves, &mut scores, tt_move, ply);

        let us = pos.side_to_move();
        let orig_alpha = alpha;
        let mut best = -INF;
        let mut best_move = Move::NULL;
        let mut legal = 0;
        let mut quiets = [Move::NULL; 64];
        let mut n_quiets = 0;

        for i in 0..moves.len() {
            Self::pick(&mut moves, &mut scores, i);
            let m = moves.get(i);
            let child = pos.make_move(m);
            if child.mover_in_check() {
                continue;
            }
            legal += 1;
            let gives_check = child.in_check();
            let quiet = m.is_quiet();

            if !root && !in_check && !gives_check && best > -MATE_BOUND {
                if quiet && !pv_node {
                    // Late move pruning.
                    if depth <= 4 && legal > 3 + depth * depth * 2 {
                        continue;
                    }
                    // Futility pruning.
                    if depth <= 3 && static_eval + 100 + 100 * depth <= alpha {
                        continue;
                    }
                }
                // Skip clearly losing captures near the leaves.
                if !quiet && depth <= 3 && scores[i] < 0 && !pv_node && see(pos, m) < -50 * depth * depth {
                    continue;
                }
            }

            self.hashes.push(child.hash());
            let new_depth = depth - 1;
            let mut s;
            if legal == 1 {
                s = -self.negamax(&child, new_depth, -beta, -alpha, ply + 1, true);
            } else {
                let mut r = 0;
                if depth >= 3 && legal > 2 + pv_node as i32 && quiet && !in_check && !gives_check {
                    r = self.lmr[(depth as usize).min(63)][(legal as usize).min(63)] as i32;
                    if pv_node {
                        r -= 1;
                    }
                    if m == self.killers[ply][0] || m == self.killers[ply][1] {
                        r -= 1;
                    }
                    if self.history[Self::hist_idx(us, m)] > 4_000 {
                        r -= 1;
                    }
                    r = r.clamp(0, new_depth - 1);
                }
                s = -self.negamax(&child, new_depth - r, -alpha - 1, -alpha, ply + 1, true);
                if s > alpha && r > 0 {
                    s = -self.negamax(&child, new_depth, -alpha - 1, -alpha, ply + 1, true);
                }
                if s > alpha && s < beta {
                    s = -self.negamax(&child, new_depth, -beta, -alpha, ply + 1, true);
                }
            }
            self.hashes.pop();
            if self.stopped {
                return 0;
            }

            if s > best {
                best = s;
                best_move = m;
                if s > alpha {
                    alpha = s;
                    self.update_pv(ply, m);
                    if root {
                        self.root_best = Some((m, s));
                    }
                    if s >= beta {
                        if quiet {
                            if self.killers[ply][0] != m {
                                self.killers[ply][1] = self.killers[ply][0];
                                self.killers[ply][0] = m;
                            }
                            let bonus = (depth * depth).min(400) * 4;
                            self.update_history(us, m, bonus);
                            for &q in &quiets[..n_quiets] {
                                self.update_history(us, q, -bonus);
                            }
                        }
                        break;
                    }
                }
            }
            if quiet && n_quiets < quiets.len() {
                quiets[n_quiets] = m;
                n_quiets += 1;
            }
        }

        if legal == 0 {
            return if in_check { -MATE + ply as i32 } else { 0 };
        }

        let bound = if best >= beta {
            Bound::Lower
        } else if best > orig_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        let eval_store = if in_check { 0 } else { static_eval };
        self.tt.store(key, best_move, score_to_tt(best, ply), eval_store, depth, bound);
        best
    }

    fn qsearch(&mut self, pos: &Position, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        self.pv_len[ply] = ply;
        self.nodes += 1;
        self.check_stop();
        if self.stopped {
            return 0;
        }
        if ply > self.seldepth {
            self.seldepth = ply;
        }
        if ply >= MAX_PLY - 2 {
            return evaluate(pos);
        }
        if pos.is_insufficient_material() {
            return 0;
        }

        let in_check = pos.in_check();
        let mut best;
        let stand;
        if in_check {
            best = -MATE + ply as i32;
            stand = -INF;
        } else {
            stand = evaluate(pos);
            if stand >= beta {
                return stand;
            }
            if stand > alpha {
                alpha = stand;
            }
            best = stand;
        }

        let mut moves = MoveList::new();
        generate(pos, if in_check { GenType::All } else { GenType::Tactical }, &mut moves);
        let mut scores = [0i32; 256];
        for (i, m) in moves.iter().enumerate() {
            let victim = if m.is_en_passant() {
                PieceKind::Pawn.value()
            } else {
                pos.piece_at(m.to()).map_or(0, |p| p.kind.value())
            };
            let attacker = pos.piece_at(m.from()).map_or(0, |p| p.kind.idx() as i32);
            scores[i] = if m.is_capture() || m.is_promotion() {
                100_000 + victim * 10 - attacker + m.promotion().map_or(0, |p| p.value())
            } else {
                0
            };
        }

        let mut legal = 0;
        for i in 0..moves.len() {
            Self::pick(&mut moves, &mut scores, i);
            let m = moves.get(i);
            if !in_check {
                if !m.is_promotion() {
                    let victim = if m.is_en_passant() {
                        PieceKind::Pawn.value()
                    } else {
                        pos.piece_at(m.to()).map_or(0, |p| p.kind.value())
                    };
                    // Delta pruning.
                    if stand + victim + 200 <= alpha {
                        continue;
                    }
                }
                if see(pos, m) < 0 {
                    continue;
                }
            }
            let child = pos.make_move(m);
            if child.mover_in_check() {
                continue;
            }
            legal += 1;
            let s = -self.qsearch(&child, -beta, -alpha, ply + 1);
            if self.stopped {
                return 0;
            }
            if s > best {
                best = s;
                if s > alpha {
                    alpha = s;
                    self.update_pv(ply, m);
                    if s >= beta {
                        break;
                    }
                }
            }
        }
        if in_check && legal == 0 {
            return -MATE + ply as i32;
        }
        best
    }

    /// Scores every root move with a full-window search of `depth` plies
    /// (used to make deliberately imperfect choices at low skill levels).
    pub fn score_root_moves(&mut self, pos: &Position, history: &[u64], depth: i32) -> Vec<(Move, i32)> {
        self.nodes = 0;
        self.stopped = false;
        self.can_stop = false;
        self.hashes.clear();
        self.hashes.extend_from_slice(history);
        if self.hashes.last() != Some(&pos.hash()) {
            self.hashes.push(pos.hash());
        }
        let mut out = Vec::new();
        for m in legal_moves(pos).iter() {
            let child = pos.make_move(m);
            self.hashes.push(child.hash());
            let s = -self.negamax(&child, depth - 1, -INF, INF, 1, false);
            self.hashes.pop();
            out.push((m, s));
        }
        out
    }
}

/// Small deterministic PRNG (xorshift64*), seeded by the caller.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x2545_F491_4F6C_DD1D | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform integer in `[-n, n]`.
    pub fn symmetric(&mut self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        (self.next_u64() % (2 * n as u64 + 1)) as i32 - n
    }
}
