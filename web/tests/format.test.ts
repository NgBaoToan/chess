import { describe, expect, it } from 'vitest';
import { fenBalance, formatClock, formatNodes, formatScore, formatScoreShort, material, moveRows, onlyKing, whiteShare } from '../src/format';
import type { HistoryEntry } from '../src/types';

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';

describe('formatScore', () => {
  it('formats centipawns with sign', () => {
    expect(formatScore(125, null)).toBe('+1.25');
    expect(formatScore(-40, null)).toBe('−0.40');
    expect(formatScore(0, null)).toBe('0.00');
  });
  it('formats mates', () => {
    expect(formatScore(0, 3)).toBe('#3');
    expect(formatScore(0, -2)).toBe('#-2');
  });
});

describe('formatScoreShort', () => {
  it('fits the evaluation bar', () => {
    expect(formatScoreShort(-126, null)).toBe('1.3');
    expect(formatScoreShort(1240, null)).toBe('12');
    expect(formatScoreShort(0, -2)).toBe('#2');
  });
});

describe('whiteShare', () => {
  it('is centred at zero and monotonic', () => {
    expect(whiteShare(0, null)).toBeCloseTo(0.5);
    expect(whiteShare(300, null)).toBeGreaterThan(whiteShare(100, null));
    expect(whiteShare(-300, null)).toBeLessThan(0.5);
  });
  it('saturates for mates', () => {
    expect(whiteShare(0, 1)).toBe(1);
    expect(whiteShare(0, -1)).toBe(0);
    expect(whiteShare(5000, null)).toBeLessThanOrEqual(0.98);
  });
});

describe('formatClock', () => {
  it('shows minutes and seconds', () => {
    expect(formatClock(180_000)).toBe('3:00');
    expect(formatClock(61_001)).toBe('1:02');
    expect(formatClock(3_600_000)).toBe('1:00:00');
  });
  it('shows tenths under ten seconds and never negative', () => {
    expect(formatClock(9_870)).toBe('9.8');
    expect(formatClock(-5)).toBe('0.0');
  });
});

describe('formatNodes', () => {
  it('abbreviates', () => {
    expect(formatNodes(512)).toBe('512');
    expect(formatNodes(45_000)).toBe('45k');
    expect(formatNodes(2_340_000)).toBe('2.3M');
  });
});

const h = (san: string, color: 'white' | 'black', captured: HistoryEntry['captured'] = null): HistoryEntry => ({
  uci: '',
  san,
  from: '',
  to: '',
  color,
  captured,
  fen: '',
});

describe('material', () => {
  it('collects captures per side sorted by value', () => {
    const m = material([h('exd5', 'white', 'p'), h('Qxd5', 'black', 'p'), h('Bxf7', 'white', 'q')], START);
    expect(m.byWhite).toEqual(['q', 'p']);
    expect(m.byBlack).toEqual(['p']);
  });
  it('computes balance from the board', () => {
    expect(fenBalance(START)).toBe(0);
    expect(fenBalance('4k3/8/8/8/8/8/8/3QK3 w - - 0 1')).toBe(9);
    expect(fenBalance('4k3/8/8/8/8/8/8/r3K3 w - - 0 1')).toBe(-5);
  });
});

describe('moveRows', () => {
  it('pairs moves from the start position', () => {
    const rows = moveRows([h('e4', 'white'), h('e5', 'black'), h('Nf3', 'white')], START);
    expect(rows).toEqual([
      { num: 1, white: 0, black: 1 },
      { num: 2, white: 2 },
    ]);
  });
  it('handles black to move first', () => {
    const rows = moveRows([h('Kd7', 'black'), h('e4', 'white')], '4k3/8/8/8/8/8/4P3/4K3 b - - 0 12');
    expect(rows).toEqual([
      { num: 12, black: 0 },
      { num: 13, white: 1 },
    ]);
  });
});

describe('onlyKing', () => {
  it('detects a lone king', () => {
    expect(onlyKing('4k3/8/8/8/8/8/8/3QK3 w - - 0 1', 'b')).toBe(true);
    expect(onlyKing('4k3/8/8/8/8/8/8/3QK3 w - - 0 1', 'w')).toBe(false);
  });
});
