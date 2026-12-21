//! Static evaluation: tapered piece-square tables (PeSTO values by Ronald
//! Friederich, public domain via the Chess Programming Wiki) plus a few
//! classical terms (bishop pair, pawn structure, rook files, king safety and a
//! mop-up term that helps convert won endgames).

use crate::bitboard::*;
use crate::position::Position;
use crate::types::*;

const MG_VALUE: [i32; 6] = [82, 337, 365, 477, 1025, 0];
const EG_VALUE: [i32; 6] = [94, 281, 297, 512, 936, 0];
const PHASE_INC: [i32; 6] = [0, 1, 1, 2, 4, 0];

// Tables are written from White's point of view with a8 first (row 0 = rank 8).
#[rustfmt::skip]
const MG_PAWN: [i32; 64] = [
      0,   0,   0,   0,   0,   0,  0,   0,
     98, 134,  61,  95,  68, 126, 34, -11,
     -6,   7,  26,  31,  65,  56, 25, -20,
    -14,  13,   6,  21,  23,  12, 17, -23,
    -27,  -2,  -5,  12,  17,   6, 10, -25,
    -26,  -4,  -4, -10,   3,   3, 33, -12,
    -35,  -1, -20, -23, -15,  24, 38, -22,
      0,   0,   0,   0,   0,   0,  0,   0,
];
#[rustfmt::skip]
const EG_PAWN: [i32; 64] = [
      0,   0,   0,   0,   0,   0,   0,   0,
    178, 173, 158, 134, 147, 132, 165, 187,
     94, 100,  85,  67,  56,  53,  82,  84,
     32,  24,  13,   5,  -2,   4,  17,  17,
     13,   9,  -3,  -7,  -7,  -8,   3,  -1,
      4,   7,  -6,   1,   0,  -5,  -1,  -8,
     13,   8,   8,  10,  13,   0,   2,  -7,
      0,   0,   0,   0,   0,   0,   0,   0,
];
#[rustfmt::skip]
const MG_KNIGHT: [i32; 64] = [
    -167, -89, -34, -49,  61, -97, -15, -107,
     -73, -41,  72,  36,  23,  62,   7,  -17,
     -47,  60,  37,  65,  84, 129,  73,   44,
      -9,  17,  19,  53,  37,  69,  18,   22,
     -13,   4,  16,  13,  28,  19,  21,   -8,
     -23,  -9,  12,  10,  19,  17,  25,  -16,
     -29, -53, -12,  -3,  -1,  18, -14,  -19,
    -105, -21, -58, -33, -17, -28, -19,  -23,
];
#[rustfmt::skip]
const EG_KNIGHT: [i32; 64] = [
    -58, -38, -13, -28, -31, -27, -63, -99,
    -25,  -8, -25,  -2,  -9, -25, -24, -52,
    -24, -20,  10,   9,  -1,  -9, -19, -41,
    -17,   3,  22,  22,  22,  11,   8, -18,
    -18,  -6,  16,  25,  16,  17,   4, -18,
    -23,  -3,  -1,  15,  10,  -3, -20, -22,
    -42, -20, -10,  -5,  -2, -20, -23, -44,
    -29, -51, -23, -15, -22, -18, -50, -64,
];
#[rustfmt::skip]
const MG_BISHOP: [i32; 64] = [
    -29,   4, -82, -37, -25, -42,   7,  -8,
    -26,  16, -18, -13,  30,  59,  18, -47,
    -16,  37,  43,  40,  35,  50,  37,  -2,
     -4,   5,  19,  50,  37,  37,   7,  -2,
     -6,  13,  13,  26,  34,  12,  10,   4,
      0,  15,  15,  15,  14,  27,  18,  10,
      4,  15,  16,   0,   7,  21,  33,   1,
    -33,  -3, -14, -21, -13, -12, -39, -21,
];
#[rustfmt::skip]
const EG_BISHOP: [i32; 64] = [
    -14, -21, -11,  -8, -7,  -9, -17, -24,
     -8,  -4,   7, -12, -3, -13,  -4, -14,
      2,  -8,   0,  -1, -2,   6,   0,   4,
     -3,   9,  12,   9, 14,  10,   3,   2,
     -6,   3,  13,  19,  7,  10,  -3,  -9,
    -12,  -3,   8,  10, 13,   3,  -7, -15,
    -14, -18,  -7,  -1,  4,  -9, -15, -27,
    -23,  -9, -23,  -5, -9, -16,  -5, -17,
];
#[rustfmt::skip]
const MG_ROOK: [i32; 64] = [
     32,  42,  32,  51, 63,  9,  31,  43,
     27,  32,  58,  62, 80, 67,  26,  44,
     -5,  19,  26,  36, 17, 45,  61,  16,
    -24, -11,   7,  26, 24, 35,  -8, -20,
    -36, -26, -12,  -1,  9, -7,   6, -23,
    -45, -25, -16, -17,  3,  0,  -5, -33,
    -44, -16, -20,  -9, -1, 11,  -6, -71,
    -19, -13,   1,  17, 16,  7, -37, -26,
];
#[rustfmt::skip]
const EG_ROOK: [i32; 64] = [
    13, 10, 18, 15, 12,  12,   8,   5,
    11, 13, 13, 11, -3,   3,   8,   3,
     7,  7,  7,  5,  4,  -3,  -5,  -3,
     4,  3, 13,  1,  2,   1,  -1,   2,
     3,  5,  8,  4, -5,  -6,  -8, -11,
    -4,  0, -5, -1, -7, -12,  -8, -16,
    -6, -6,  0,  2, -9,  -9, -11,  -3,
    -9,  2,  3, -1, -5, -13,   4, -20,
];
#[rustfmt::skip]
const MG_QUEEN: [i32; 64] = [
    -28,   0,  29,  12,  59,  44,  43,  45,
    -24, -39,  -5,   1, -16,  57,  28,  54,
    -13, -17,   7,   8,  29,  56,  47,  57,
    -27, -27, -16, -16,  -1,  17,  -2,   1,
     -9, -26,  -9, -10,  -2,  -4,   3,  -3,
    -14,   2, -11,  -2,  -5,   2,  14,   5,
    -35,  -8,  11,   2,   8,  15,  -3,   1,
     -1, -18,  -9,  10, -15, -25, -31, -50,
];
#[rustfmt::skip]
const EG_QUEEN: [i32; 64] = [
     -9,  22,  22,  27,  27,  19,  10,  20,
    -17,  20,  32,  41,  58,  25,  30,   0,
    -20,   6,   9,  49,  47,  35,  19,   9,
      3,  22,  24,  45,  57,  40,  57,  36,
    -18,  28,  19,  47,  31,  34,  39,  23,
    -16, -27,  15,   6,   9,  17,  10,   5,
    -22, -23, -30, -16, -16, -23, -36, -32,
    -33, -28, -22, -43,  -5, -32, -20, -41,
];
#[rustfmt::skip]
const MG_KING: [i32; 64] = [
    -65,  23,  16, -15, -56, -34,   2,  13,
     29,  -1, -20,  -7,  -8,  -4, -38, -29,
     -9,  24,   2, -16, -20,   6,  22, -22,
    -17, -20, -12, -27, -30, -25, -14, -36,
    -49,  -1, -27, -39, -46, -44, -33, -51,
    -14, -14, -22, -46, -44, -30, -15, -27,
      1,   7,  -8, -64, -43, -16,   9,   8,
    -15,  36,  12, -54,   8, -28,  24,  14,
];
#[rustfmt::skip]
const EG_KING: [i32; 64] = [
    -74, -35, -18, -18, -11,  15,   4, -17,
    -12,  17,  14,  17,  17,  38,  23,  11,
     10,  17,  23,  15,  20,  45,  44,  13,
     -8,  22,  24,  27,  26,  33,  26,   3,
    -18,  -4,  21,  24,  27,  23,   9, -11,
    -19,  -3,  11,  21,  23,  16,   7,  -9,
    -27, -11,   4,  13,  14,   4,  -5, -17,
    -53, -34, -21, -11, -28, -14, -24, -43,
];

const MG_TABLES: [&[i32; 64]; 6] = [&MG_PAWN, &MG_KNIGHT, &MG_BISHOP, &MG_ROOK, &MG_QUEEN, &MG_KING];
const EG_TABLES: [&[i32; 64]; 6] = [&EG_PAWN, &EG_KNIGHT, &EG_BISHOP, &EG_ROOK, &EG_QUEEN, &EG_KING];

/// Combined material + PST lookup: `[color][kind][square]` → (mg, eg).
const fn build_psqt() -> [[[(i32, i32); 64]; 6]; 2] {
    let mut t = [[[(0, 0); 64]; 6]; 2];
    let mut k = 0;
    while k < 6 {
        let mut sq = 0;
        while sq < 64 {
            // Our square numbering has a1 = 0; tables have a8 = 0.
            let w = sq ^ 56;
            t[0][k][sq] = (MG_VALUE[k] + MG_TABLES[k][w], EG_VALUE[k] + EG_TABLES[k][w]);
            t[1][k][sq] = (MG_VALUE[k] + MG_TABLES[k][sq], EG_VALUE[k] + EG_TABLES[k][sq]);
            sq += 1;
        }
        k += 1;
    }
    t
}
const PSQT: [[[(i32, i32); 64]; 6]; 2] = build_psqt();

/// Passed pawn bonus by relative rank (0 = own back rank).
const PASSED_MG: [i32; 8] = [0, 5, 10, 15, 30, 50, 80, 0];
const PASSED_EG: [i32; 8] = [0, 10, 20, 35, 60, 100, 150, 0];

/// Mobility weight per attacked square (mg, eg) for N, B, R, Q.
const MOBILITY: [(i32, i32); 4] = [(4, 4), (5, 5), (2, 4), (1, 2)];

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Breakdown {
    pub material_psqt: i32,
    pub pawns: i32,
    pub pieces: i32,
    pub king: i32,
    pub mop_up: i32,
    pub phase: i32,
    pub total: i32,
}

/// Evaluation in centipawns from the side to move's point of view.
pub fn evaluate(pos: &Position) -> i32 {
    let b = evaluate_white(pos);
    b.total * pos.side_to_move().sign()
}

/// Detailed evaluation from White's point of view.
pub fn evaluate_white(pos: &Position) -> Breakdown {
    if pos.is_insufficient_material() {
        return Breakdown::default();
    }
    let mut mg = 0;
    let mut eg = 0;
    let mut phase = 0;
    let occ = pos.occupied();

    let mut psqt_mg = 0;
    let mut psqt_eg = 0;
    let mut pawn_mg = 0;
    let mut pawn_eg = 0;
    let mut piece_mg = 0;
    let mut piece_eg = 0;
    let mut king_mg = 0;

    for color in Color::BOTH {
        let s = color.sign();
        let c = color.idx();
        let them = color.flip();
        let own_pawns = pos.pieces(color, PieceKind::Pawn);
        let their_pawns = pos.pieces(them, PieceKind::Pawn);
        // Squares attacked by enemy pawns: our pieces gain no mobility there.
        let mut enemy_pawn_att = 0u64;
        for sq in Squares(their_pawns) {
            enemy_pawn_att |= pawn_attacks(them, sq);
        }
        let safe = !(pos.color_bb(color) | enemy_pawn_att);

        for kind in PieceKind::ALL {
            for sq in Squares(pos.pieces(color, kind)) {
                let (m, e) = PSQT[c][kind.idx()][sq as usize];
                psqt_mg += s * m;
                psqt_eg += s * e;
                phase += PHASE_INC[kind.idx()];

                let mob = match kind {
                    PieceKind::Knight => KNIGHT_ATTACKS[sq as usize],
                    PieceKind::Bishop => bishop_attacks(sq, occ),
                    PieceKind::Rook => rook_attacks(sq, occ),
                    PieceKind::Queen => queen_attacks(sq, occ),
                    _ => 0,
                };
                if (1..=4).contains(&kind.idx()) {
                    let n = (mob & safe).count_ones() as i32;
                    let (wm, we) = MOBILITY[kind.idx() - 1];
                    // Centre the count so an average piece scores about zero.
                    let centre = [4, 7, 7, 14][kind.idx() - 1];
                    piece_mg += s * wm * (n - centre);
                    piece_eg += s * we * (n - centre);
                }
                if kind == PieceKind::Rook {
                    let f = file_mask(file_of(sq));
                    if f & own_pawns == 0 {
                        if f & their_pawns == 0 {
                            piece_mg += s * 25;
                            piece_eg += s * 10;
                        } else {
                            piece_mg += s * 12;
                            piece_eg += s * 5;
                        }
                    }
                }
            }
        }

        // Bishop pair.
        if pos.pieces(color, PieceKind::Bishop).count_ones() >= 2 {
            piece_mg += s * 30;
            piece_eg += s * 50;
        }

        // Pawn structure.
        for sq in Squares(own_pawns) {
            let file = file_of(sq);
            let rel_rank = if color == Color::White { rank_of(sq) } else { 7 - rank_of(sq) } as usize;
            if ADJACENT_FILES[file as usize] & own_pawns == 0 {
                pawn_mg -= s * 10;
                pawn_eg -= s * 15;
            }
            if PASSED_MASK[c][sq as usize] & their_pawns == 0 {
                // Not counting it if one of our own pawns is in front on the same file.
                let front = PASSED_MASK[c][sq as usize] & file_mask(file);
                if front & own_pawns == 0 {
                    pawn_mg += s * PASSED_MG[rel_rank];
                    pawn_eg += s * PASSED_EG[rel_rank];
                }
            }
        }
        for f in 0..8 {
            let n = (own_pawns & file_mask(f)).count_ones() as i32;
            if n > 1 {
                pawn_mg -= s * 10 * (n - 1);
                pawn_eg -= s * 20 * (n - 1);
            }
        }

        // King shelter: own pawns in front of a castled king (middlegame only).
        let ksq = pos.king_square(color);
        let kfile = file_of(ksq);
        if kfile <= 2 || kfile >= 5 {
            let shield_zone = KING_ATTACKS[ksq as usize]
                | if color == Color::White {
                    KING_ATTACKS[ksq as usize] << 8
                } else {
                    KING_ATTACKS[ksq as usize] >> 8
                };
            let shield = (shield_zone & own_pawns).count_ones() as i32;
            king_mg += s * 8 * shield.min(3);
        }
        // Open files next to the king are dangerous when the enemy has a queen.
        if pos.pieces(them, PieceKind::Queen) != 0 {
            let files = file_mask(kfile) | ADJACENT_FILES[kfile as usize];
            let mut open = 0;
            for f in 0..8u8 {
                let fm = file_mask(f);
                if files & fm != 0 && fm & own_pawns == 0 {
                    open += 1;
                }
            }
            king_mg -= s * 15 * open;
        }
    }

    mg += psqt_mg + pawn_mg + piece_mg + king_mg;
    eg += psqt_eg + pawn_eg + piece_eg;

    let phase = phase.min(24);
    let mut total = (mg * phase + eg * (24 - phase)) / 24;

    // Mop-up: with a clear material lead and no pawns for the defender, drive
    // the losing king to the edge and bring our king closer.
    let mop = mop_up(pos, psqt_eg);
    total += mop;

    // Tempo bonus for the side to move.
    total += 10 * pos.side_to_move().sign();

    // Scale down drawish endings where the stronger side has no pawns and only a
    // minor-piece advantage.
    total = scale_drawish(pos, total);

    Breakdown {
        material_psqt: (psqt_mg * phase + psqt_eg * (24 - phase)) / 24,
        pawns: (pawn_mg * phase + pawn_eg * (24 - phase)) / 24,
        pieces: (piece_mg * phase + piece_eg * (24 - phase)) / 24,
        king: king_mg * phase / 24,
        mop_up: mop,
        phase,
        total,
    }
}

fn centre_distance(sq: Square) -> i32 {
    let f = file_of(sq) as i32;
    let r = rank_of(sq) as i32;
    let df = (2 * f - 7).abs() / 2;
    let dr = (2 * r - 7).abs() / 2;
    df + dr
}

fn king_distance(a: Square, b: Square) -> i32 {
    let df = (file_of(a) as i32 - file_of(b) as i32).abs();
    let dr = (rank_of(a) as i32 - rank_of(b) as i32).abs();
    df.max(dr)
}

fn material(pos: &Position, c: Color) -> i32 {
    PieceKind::ALL[..5].iter().map(|&k| pos.pieces(c, k).count_ones() as i32 * k.value()).sum()
}

fn mop_up(pos: &Position, eg_balance: i32) -> i32 {
    let strong = if eg_balance > 0 { Color::White } else { Color::Black };
    let weak = strong.flip();
    if pos.pieces(weak, PieceKind::Pawn) != 0 {
        return 0;
    }
    let lead = material(pos, strong) - material(pos, weak);
    if lead < 400 || !pos.has_non_pawn_material(strong) {
        return 0;
    }
    let wk = pos.king_square(weak);
    let sk = pos.king_square(strong);
    let score = 10 * centre_distance(wk) * 4 + 4 * (14 - king_distance(wk, sk) * 2);
    score * strong.sign()
}

fn scale_drawish(pos: &Position, total: i32) -> i32 {
    let strong = if total > 0 { Color::White } else { Color::Black };
    if pos.pieces(strong, PieceKind::Pawn) != 0 {
        return total;
    }
    let diff = material(pos, strong) - material(pos, strong.flip());
    // e.g. K+N vs K, K+B vs K+P, K+R vs K+B: hard or impossible to win.
    if diff < 400 { total / 4 } else { total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_position_is_balanced() {
        let p = Position::startpos();
        // Only the tempo bonus remains.
        assert_eq!(evaluate(&p), 10);
    }

    #[test]
    fn symmetry() {
        let fens = [
            ("r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
             "rnbqkb1r/pppp1ppp/5n2/4p3/4P3/2N5/PPPP1PPP/R1BQKBNR b KQkq - 2 3"),
            ("8/5k2/8/3P4/8/8/2K5/8 w - - 0 1", "8/2k5/8/8/3p4/8/5K2/8 b - - 0 1"),
        ];
        for (a, b) in fens {
            let pa = Position::from_fen(a).unwrap();
            let pb = Position::from_fen(b).unwrap();
            assert_eq!(evaluate(&pa), evaluate(&pb), "{a} vs {b}");
        }
    }

    #[test]
    fn material_advantage_is_visible() {
        let up_queen = Position::from_fen("rnb1kbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap();
        assert!(evaluate(&up_queen) > 800);
    }

    #[test]
    fn insufficient_is_zero() {
        let p = Position::from_fen("8/8/4k3/8/8/3KB3/8/8 w - - 0 1").unwrap();
        assert_eq!(evaluate(&p), 0);
    }
}
