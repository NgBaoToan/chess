// Post-game review: turns per-position engine evaluations into move judgements
// ("??", "?", "?!"), per-player totals and the shape of the evaluation graph.

import { whiteShare } from './format';

export interface PlyEval {
  /** Centipawns / moves to mate, White's point of view. */
  score: number;
  mate: number | null;
  /** The engine's preferred move in this position. */
  best: string | null;
  bestSan: string | null;
}

export type Judgement = 'inaccuracy' | 'mistake' | 'blunder';

export const GLYPH: Record<Judgement, string> = { inaccuracy: '?!', mistake: '?', blunder: '??' };

/** Expected score for White, 0..1. Flatter than the evaluation bar so that lost positions stop counting. */
export function winChance(e: Pick<PlyEval, 'score' | 'mate'>): number {
  if (e.mate !== null) return e.mate > 0 ? 1 : 0;
  return 1 / (1 + Math.exp(-0.00368 * e.score));
}

/** Winning chance (0..1) the mover gave away between two evaluations; negative if it gained. */
export function lostChance(before: PlyEval, after: PlyEval, white: boolean): number {
  return (winChance(before) - winChance(after)) * (white ? 1 : -1);
}

/** Smallest loss worth mentioning, and worth a second, deeper look. */
export const NOTABLE_LOSS = 0.1;

/** Judges a move by how much winning chance it gave away. The engine's own choice is never criticised. */
export function judge(before: PlyEval, after: PlyEval, white: boolean, played: string): Judgement | null {
  if (before.best === played) return null;
  const drop = lostChance(before, after, white);
  if (drop >= 0.3) return 'blunder';
  if (drop >= 0.2) return 'mistake';
  if (drop >= NOTABLE_LOSS) return 'inaccuracy';
  return null;
}

export type Tally = Record<Judgement, number>;

export function tally(marks: (Judgement | null)[], colors: ('white' | 'black')[]): { white: Tally; black: Tally } {
  const zero = (): Tally => ({ inaccuracy: 0, mistake: 0, blunder: 0 });
  const out = { white: zero(), black: zero() };
  marks.forEach((m, i) => {
    if (m) out[colors[i]][m]++;
  });
  return out;
}

/** Area path of White's share, in a box `n` wide and 100 high (n = number of moves). */
export function graphPath(evals: (PlyEval | null)[]): string {
  const pts: string[] = [];
  let x = 0;
  for (const e of evals) {
    if (!e) break;
    pts.push(`${x},${(100 - whiteShare(e.score, e.mate) * 100).toFixed(1)}`);
    x++;
  }
  if (pts.length === 0) return '';
  return `M0,100 L${pts.join(' L')} L${x - 1},100 Z`;
}
