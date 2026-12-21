//! Pseudo-legal move generation plus legality filtering.

use crate::bitboard::*;
use crate::position::{Position, castle};
use crate::types::*;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum GenType {
    /// Every pseudo-legal move.
    All,
    /// Captures and queen promotions only (quiescence search).
    Tactical,
}

fn push_promotions(list: &mut MoveList, from: Square, to: Square, capture: bool, kind: GenType) {
    let base = if capture { flag::PROMO_CAPTURE_N } else { flag::PROMO_N };
    list.push(Move::new(from, to, base + 3)); // queen first
    if kind == GenType::All {
        list.push(Move::new(from, to, base));
        list.push(Move::new(from, to, base + 2));
        list.push(Move::new(from, to, base + 1));
    }
}

/// Generates pseudo-legal moves (they may leave the own king in check).
pub fn generate(pos: &Position, kind: GenType, list: &mut MoveList) {
    let us = pos.side_to_move();
    let them = us.flip();
    let own = pos.color_bb(us);
    let enemy = pos.color_bb(them);
    let occ = own | enemy;
    let empty = !occ;
    let targets = if kind == GenType::All { !own } else { enemy };

    // Pawns.
    let pawns = pos.pieces(us, PieceKind::Pawn);
    let (up, promo_rank, start_rank): (i8, Bitboard, Bitboard) =
        if us == Color::White { (8, RANK_8, RANK_2) } else { (-8, RANK_1, RANK_7) };
    let fwd = |b: Bitboard| if us == Color::White { b << 8 } else { b >> 8 };

    let single = fwd(pawns) & empty;
    let mut b = single & promo_rank;
    while b != 0 {
        let to = pop_lsb(&mut b);
        push_promotions(list, (to as i8 - up) as Square, to, false, kind);
    }
    if kind == GenType::All {
        let mut b = single & !promo_rank;
        while b != 0 {
            let to = pop_lsb(&mut b);
            list.push(Move::new((to as i8 - up) as Square, to, flag::QUIET));
        }
        let mut b = fwd(fwd(pawns & start_rank) & empty) & empty;
        while b != 0 {
            let to = pop_lsb(&mut b);
            list.push(Move::new((to as i8 - 2 * up) as Square, to, flag::DOUBLE_PUSH));
        }
    }
    let mut pw = pawns;
    while pw != 0 {
        let from = pop_lsb(&mut pw);
        let mut att = pawn_attacks(us, from) & enemy;
        while att != 0 {
            let to = pop_lsb(&mut att);
            if bit(to) & promo_rank != 0 {
                push_promotions(list, from, to, true, kind);
            } else {
                list.push(Move::new(from, to, flag::CAPTURE));
            }
        }
        if let Some(ep) = pos.ep_square() {
            if pawn_attacks(us, from) & bit(ep) != 0 {
                list.push(Move::new(from, ep, flag::EP_CAPTURE));
            }
        }
    }

    // Pieces.
    for kind in [PieceKind::Knight, PieceKind::Bishop, PieceKind::Rook, PieceKind::Queen, PieceKind::King] {
        let mut bb = pos.pieces(us, kind);
        while bb != 0 {
            let from = pop_lsb(&mut bb);
            let att = match kind {
                PieceKind::Knight => KNIGHT_ATTACKS[from as usize],
                PieceKind::Bishop => bishop_attacks(from, occ),
                PieceKind::Rook => rook_attacks(from, occ),
                PieceKind::Queen => queen_attacks(from, occ),
                _ => KING_ATTACKS[from as usize],
            };
            let mut t = att & targets;
            while t != 0 {
                let to = pop_lsb(&mut t);
                let f = if bit(to) & enemy != 0 { flag::CAPTURE } else { flag::QUIET };
                list.push(Move::new(from, to, f));
            }
        }
    }

    // Castling.
    if kind == GenType::All && pos.castling_rights() != 0 {
        let rights = pos.castling_rights();
        let (k_right, q_right, ksq) = if us == Color::White {
            (castle::WK, castle::WQ, 4u8)
        } else {
            (castle::BK, castle::BQ, 60u8)
        };
        if rights & (k_right | q_right) != 0 && !pos.is_attacked(ksq, them) {
            if rights & k_right != 0
                && occ & (bit(ksq + 1) | bit(ksq + 2)) == 0
                && !pos.is_attacked(ksq + 1, them)
                && !pos.is_attacked(ksq + 2, them)
            {
                list.push(Move::new(ksq, ksq + 2, flag::KING_CASTLE));
            }
            if rights & q_right != 0
                && occ & (bit(ksq - 1) | bit(ksq - 2) | bit(ksq - 3)) == 0
                && !pos.is_attacked(ksq - 1, them)
                && !pos.is_attacked(ksq - 2, them)
            {
                list.push(Move::new(ksq, ksq - 2, flag::QUEEN_CASTLE));
            }
        }
    }
}

/// All legal moves in `pos`.
pub fn legal_moves(pos: &Position) -> MoveList {
    let mut pseudo = MoveList::new();
    generate(pos, GenType::All, &mut pseudo);
    let mut legal = MoveList::new();
    for m in pseudo.iter() {
        if !pos.make_move(m).mover_in_check() {
            legal.push(m);
        }
    }
    legal
}

/// True if the side to move has at least one legal move.
pub fn has_legal_move(pos: &Position) -> bool {
    let mut pseudo = MoveList::new();
    generate(pos, GenType::All, &mut pseudo);
    pseudo.iter().any(|m| !pos.make_move(m).mover_in_check())
}

/// Counts leaf nodes of the legal move tree (move generator verification).
pub fn perft(pos: &Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut pseudo = MoveList::new();
    generate(pos, GenType::All, &mut pseudo);
    let mut nodes = 0;
    for m in pseudo.iter() {
        let child = pos.make_move(m);
        if child.mover_in_check() {
            continue;
        }
        nodes += if depth == 1 { 1 } else { perft(&child, depth - 1) };
    }
    nodes
}

/// Perft split by root move: `(uci, count)` pairs, for debugging.
pub fn divide(pos: &Position, depth: u32) -> Vec<(String, u64)> {
    legal_moves(pos)
        .iter()
        .map(|m| (m.to_uci(), if depth <= 1 { 1 } else { perft(&pos.make_move(m), depth - 1) }))
        .collect()
}
