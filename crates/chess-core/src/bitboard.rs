//! Pre-computed attack tables (built at compile time) and sliding-piece attacks.
//!
//! Sliding attacks use the "classical approach": for each of the eight ray
//! directions the ray is cut at the first blocker found by a bit scan. It needs
//! no start-up initialisation (good for WebAssembly) and is fast enough for a
//! multi-million nodes-per-second search.

use crate::types::{Bitboard, Color, Square};

pub const FILE_A: Bitboard = 0x0101_0101_0101_0101;
pub const FILE_H: Bitboard = FILE_A << 7;
pub const RANK_1: Bitboard = 0xFF;
pub const RANK_2: Bitboard = RANK_1 << 8;
pub const RANK_4: Bitboard = RANK_1 << 24;
pub const RANK_5: Bitboard = RANK_1 << 32;
pub const RANK_7: Bitboard = RANK_1 << 48;
pub const RANK_8: Bitboard = RANK_1 << 56;
pub const LIGHT_SQUARES: Bitboard = 0x55AA_55AA_55AA_55AA;
pub const DARK_SQUARES: Bitboard = !LIGHT_SQUARES;

#[inline]
pub const fn bit(sq: Square) -> Bitboard {
    1u64 << sq
}

/// Index of the lowest set bit. `bb` must be non-zero.
#[inline]
pub const fn lsb(bb: Bitboard) -> Square {
    bb.trailing_zeros() as Square
}

/// Index of the highest set bit. `bb` must be non-zero.
#[inline]
pub const fn msb(bb: Bitboard) -> Square {
    (63 - bb.leading_zeros()) as Square
}

/// Removes and returns the lowest set bit.
#[inline]
pub fn pop_lsb(bb: &mut Bitboard) -> Square {
    let s = lsb(*bb);
    *bb &= *bb - 1;
    s
}

#[inline]
pub const fn file_mask(file: u8) -> Bitboard {
    FILE_A << file
}

#[inline]
pub const fn rank_mask(rank: u8) -> Bitboard {
    RANK_1 << (rank * 8)
}

/// Iterator over the squares of a bitboard.
pub struct Squares(pub Bitboard);

impl Iterator for Squares {
    type Item = Square;
    #[inline]
    fn next(&mut self) -> Option<Square> {
        if self.0 == 0 { None } else { Some(pop_lsb(&mut self.0)) }
    }
}

const fn leaper_table(deltas: &[(i8, i8)]) -> [Bitboard; 64] {
    let mut table = [0u64; 64];
    let mut sq = 0;
    while sq < 64 {
        let f = (sq % 8) as i8;
        let r = (sq / 8) as i8;
        let mut bb = 0u64;
        let mut i = 0;
        while i < deltas.len() {
            let nf = f + deltas[i].0;
            let nr = r + deltas[i].1;
            if nf >= 0 && nf < 8 && nr >= 0 && nr < 8 {
                bb |= 1u64 << (nr * 8 + nf);
            }
            i += 1;
        }
        table[sq] = bb;
        sq += 1;
    }
    table
}

pub const KNIGHT_ATTACKS: [Bitboard; 64] =
    leaper_table(&[(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]);

pub const KING_ATTACKS: [Bitboard; 64] =
    leaper_table(&[(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]);

/// `PAWN_ATTACKS[color][sq]`: squares attacked by a pawn of `color` standing on `sq`.
pub const PAWN_ATTACKS: [[Bitboard; 64]; 2] =
    [leaper_table(&[(-1, 1), (1, 1)]), leaper_table(&[(-1, -1), (1, -1)])];

/// Ray directions as (file delta, rank delta).
/// 0 N, 1 NE, 2 E, 3 SE, 4 S, 5 SW, 6 W, 7 NW.
const DIRS: [(i8, i8); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];

const fn ray_table() -> [[Bitboard; 64]; 8] {
    let mut t = [[0u64; 64]; 8];
    let mut d = 0;
    while d < 8 {
        let mut sq = 0;
        while sq < 64 {
            let mut f = (sq % 8) as i8 + DIRS[d].0;
            let mut r = (sq / 8) as i8 + DIRS[d].1;
            let mut bb = 0u64;
            while f >= 0 && f < 8 && r >= 0 && r < 8 {
                bb |= 1u64 << (r * 8 + f);
                f += DIRS[d].0;
                r += DIRS[d].1;
            }
            t[d][sq] = bb;
            sq += 1;
        }
        d += 1;
    }
    t
}

/// `RAYS[dir][sq]`: all squares from `sq` (exclusive) to the edge in direction `dir`.
pub const RAYS: [[Bitboard; 64]; 8] = ray_table();

#[inline]
fn ray_positive(dir: usize, sq: Square, occ: Bitboard) -> Bitboard {
    let ray = RAYS[dir][sq as usize];
    let blockers = ray & occ;
    if blockers == 0 { ray } else { ray ^ RAYS[dir][lsb(blockers) as usize] }
}

#[inline]
fn ray_negative(dir: usize, sq: Square, occ: Bitboard) -> Bitboard {
    let ray = RAYS[dir][sq as usize];
    let blockers = ray & occ;
    if blockers == 0 { ray } else { ray ^ RAYS[dir][msb(blockers) as usize] }
}

#[inline]
pub fn rook_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    ray_positive(0, sq, occ) | ray_positive(2, sq, occ) | ray_negative(4, sq, occ) | ray_negative(6, sq, occ)
}

#[inline]
pub fn bishop_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    ray_positive(1, sq, occ) | ray_positive(7, sq, occ) | ray_negative(3, sq, occ) | ray_negative(5, sq, occ)
}

#[inline]
pub fn queen_attacks(sq: Square, occ: Bitboard) -> Bitboard {
    rook_attacks(sq, occ) | bishop_attacks(sq, occ)
}

#[inline]
pub fn pawn_attacks(color: Color, sq: Square) -> Bitboard {
    PAWN_ATTACKS[color.idx()][sq as usize]
}

const fn adjacent_files_table() -> [Bitboard; 8] {
    let mut t = [0u64; 8];
    let mut f = 0;
    while f < 8 {
        let mut bb = 0;
        if f > 0 {
            bb |= FILE_A << (f - 1);
        }
        if f < 7 {
            bb |= FILE_A << (f + 1);
        }
        t[f] = bb;
        f += 1;
    }
    t
}

/// Files adjacent to the given file (for isolated / passed pawn detection).
pub const ADJACENT_FILES: [Bitboard; 8] = adjacent_files_table();

const fn passed_mask_table() -> [[Bitboard; 64]; 2] {
    let mut t = [[0u64; 64]; 2];
    let mut sq = 0;
    while sq < 64 {
        let f = sq % 8;
        let r = sq / 8;
        let mut files = FILE_A << f;
        if f > 0 {
            files |= FILE_A << (f - 1);
        }
        if f < 7 {
            files |= FILE_A << (f + 1);
        }
        // White: all ranks strictly above r. Black: all ranks strictly below r.
        let above = if r < 7 { !0u64 << ((r + 1) * 8) } else { 0 };
        let below = if r > 0 { !0u64 >> ((8 - r) * 8) } else { 0 };
        t[0][sq] = files & above;
        t[1][sq] = files & below;
        sq += 1;
    }
    t
}

/// `PASSED_MASK[color][sq]`: squares that must be free of enemy pawns for a
/// pawn of `color` on `sq` to be passed.
pub const PASSED_MASK: [[Bitboard; 64]; 2] = passed_mask_table();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaper_counts() {
        assert_eq!(KNIGHT_ATTACKS[0].count_ones(), 2);
        assert_eq!(KNIGHT_ATTACKS[27].count_ones(), 8);
        assert_eq!(KING_ATTACKS[0].count_ones(), 3);
        assert_eq!(KING_ATTACKS[27].count_ones(), 8);
        assert_eq!(PAWN_ATTACKS[0][8], bit(17));
        assert_eq!(PAWN_ATTACKS[1][9], bit(0) | bit(2));
    }

    #[test]
    fn sliders_on_empty_board() {
        assert_eq!(rook_attacks(0, 0).count_ones(), 14);
        assert_eq!(bishop_attacks(27, 0).count_ones(), 13);
        assert_eq!(queen_attacks(27, 0).count_ones(), 27);
    }

    #[test]
    fn sliders_stop_at_blockers() {
        // Rook on a1, blocker on a4 and d1.
        let occ = bit(24) | bit(3);
        let att = rook_attacks(0, occ);
        assert_eq!(att, bit(8) | bit(16) | bit(24) | bit(1) | bit(2) | bit(3));
    }

    #[test]
    fn passed_masks() {
        // White pawn on e4 (28): d5..f8 region.
        let m = PASSED_MASK[0][28];
        assert_eq!(m.count_ones(), 12);
        let b = PASSED_MASK[1][28];
        assert_eq!(b.count_ones(), 9);
    }
}
