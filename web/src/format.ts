// Small pure helpers for displaying engine output, clocks and material.

import type { HistoryEntry, PieceKind } from './types';
import { PIECE_VALUE } from './pieces';

/** "+1.25", "-0.40", "#3", "#-2" (White's point of view). */
export function formatScore(score: number, mate: number | null): string {
  if (mate !== null) return mate > 0 ? `#${mate}` : `#-${Math.abs(mate)}`;
  const v = score / 100;
  return `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(2)}`;
}

/** Compact score for the evaluation bar: "1.3", "12", "#3" (the side is shown by its position). */
export function formatScoreShort(score: number, mate: number | null): string {
  if (mate !== null) return `#${Math.abs(mate)}`;
  const v = Math.abs(score) / 100;
  return v >= 9.95 ? v.toFixed(0) : v.toFixed(1);
}

/**
 * Share of the evaluation bar for White, 0..1, using a logistic curve so that
 * small advantages are visible and large ones saturate.
 */
export function whiteShare(score: number, mate: number | null): number {
  if (mate !== null) return mate > 0 ? 1 : 0;
  const s = 1 / (1 + Math.exp(-score / 250));
  return Math.min(0.98, Math.max(0.02, s));
}

export function formatClock(ms: number): string {
  const clamped = Math.max(0, ms);
  if (clamped < 10_000) {
    const tenths = Math.floor(clamped / 100);
    return `${Math.floor(tenths / 10)}.${tenths % 10}`;
  }
  const total = Math.ceil(clamped / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = total % 60;
  const mm = h > 0 ? String(m).padStart(2, '0') : String(m);
  return `${h > 0 ? `${h}:` : ''}${mm}:${String(sec).padStart(2, '0')}`;
}

export function formatNodes(n: number): string {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(0)}k`;
  return String(n);
}

export interface MaterialSummary {
  /** Pieces captured BY white (i.e. black pieces taken), sorted by value. */
  byWhite: PieceKind[];
  byBlack: PieceKind[];
  /** Material balance in pawns, White's point of view (incl. promotions). */
  balance: number;
}

/** Material balance computed from a FEN placement field. */
export function fenBalance(fen: string): number {
  let bal = 0;
  for (const ch of fen.split(' ')[0] ?? '') {
    const k = ch.toLowerCase() as PieceKind;
    if (k in PIECE_VALUE) bal += ch === k ? -PIECE_VALUE[k] : PIECE_VALUE[k];
  }
  return bal;
}

export function material(history: HistoryEntry[], fen: string): MaterialSummary {
  const byWhite: PieceKind[] = [];
  const byBlack: PieceKind[] = [];
  for (const h of history) {
    if (!h.captured) continue;
    (h.color === 'white' ? byWhite : byBlack).push(h.captured);
  }
  const order = (a: PieceKind, b: PieceKind) => PIECE_VALUE[b] - PIECE_VALUE[a];
  byWhite.sort(order);
  byBlack.sort(order);
  return { byWhite, byBlack, balance: fenBalance(fen) };
}

/** Groups SAN moves into numbered rows, honouring a black-to-move start. */
export function moveRows(history: HistoryEntry[], startFen: string): { num: number; white?: number; black?: number }[] {
  const parts = startFen.split(' ');
  let num = Number(parts[5]) || 1;
  const blackFirst = parts[1] === 'b';
  const rows: { num: number; white?: number; black?: number }[] = [];
  let i = 0;
  if (blackFirst && history.length > 0) {
    rows.push({ num, black: 0 });
    i = 1;
    num++;
  }
  for (; i < history.length; i += 2) {
    const row: { num: number; white?: number; black?: number } = { num, white: i };
    if (i + 1 < history.length) row.black = i + 1;
    rows.push(row);
    num++;
  }
  return rows;
}

/** True if the side has only a king left (cannot win on time). */
export function onlyKing(fen: string, color: 'w' | 'b'): boolean {
  const placement = fen.split(' ')[0] ?? '';
  const pieces = [...placement].filter((c) => /[a-zA-Z]/.test(c));
  const own = pieces.filter((c) => (color === 'w' ? c === c.toUpperCase() : c === c.toLowerCase()));
  return own.length === 1;
}
