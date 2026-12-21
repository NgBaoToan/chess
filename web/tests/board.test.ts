import { describe, expect, it } from 'vitest';
import { parsePlacement, squareName } from '../src/board';

describe('parsePlacement', () => {
  it('reads the start position', () => {
    const m = parsePlacement('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1');
    expect(m.size).toBe(32);
    expect(m.get('e1')).toBe('wK');
    expect(m.get('d8')).toBe('bQ');
    expect(m.get('a2')).toBe('wP');
    expect(m.has('e4')).toBe(false);
  });
  it('handles gaps', () => {
    const m = parsePlacement('8/8/8/3k4/8/8/8/4K2R w K - 0 1');
    expect([...m.entries()].sort()).toEqual([
      ['d5', 'bK'],
      ['e1', 'wK'],
      ['h1', 'wR'],
    ]);
  });
  it('names squares', () => {
    expect(squareName(0, 0)).toBe('a1');
    expect(squareName(7, 7)).toBe('h8');
  });
});
