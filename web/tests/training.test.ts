import { describe, expect, it } from 'vitest';
import {
  MAX_DRILLS,
  addDrills,
  challengeStars,
  emptyProgress,
  isUnlocked,
  mergeProgress,
  nextDrill,
  sanitizeProgress,
  solveDrill,
  withStars,
  type Drill,
} from '../src/training';

const drill = (fen: string, at = 1, game = 'g1', solved = false): Drill => ({
  fen,
  game,
  played: 'Qh5',
  best: 'g1f3',
  bestSan: 'Nf3',
  solved,
  at,
});
const fens = (d: Drill[]) => d.map((x) => x.fen);

describe('challenge', () => {
  it('gives stars for winning, winning fast and few errors', () => {
    expect(challengeStars(false, 10, 0)).toBe(0);
    expect(challengeStars(true, 41, 2)).toBe(1);
    expect(challengeStars(true, 40, null)).toBe(2);
    expect(challengeStars(true, 40, 1)).toBe(3);
  });
  it('unlocks one level at a time and keeps the best result', () => {
    let p = emptyProgress();
    expect([isUnlocked(p, 1), isUnlocked(p, 2)]).toEqual([true, false]);
    p = withStars(withStars(p, 1, 2), 1, 1);
    expect(p.stars[0]).toBe(2);
    expect([isUnlocked(p, 2), isUnlocked(p, 3)]).toEqual([true, false]);
  });
});

describe('drills', () => {
  it('ignores a game seen before, but asks again after a repeated mistake', () => {
    let p = solveDrill(addDrills(emptyProgress(), [drill('a')]), 'a');
    p = addDrills(p, [drill('a', 5, 'g1')]);
    expect(p.drills[0].solved).toBe(true);
    p = addDrills(p, [drill('a', 9, 'g2')]);
    expect(p.drills).toEqual([drill('a', 9, 'g2')]);
  });
  it('goes round the unsolved ones', () => {
    const p = addDrills(emptyProgress(), [drill('a', 3), drill('b', 2, 'g1', true), drill('c', 1)]);
    expect(nextDrill(p)?.fen).toBe('a');
    expect(nextDrill(p, 'a')?.fen).toBe('c');
    expect(nextDrill(p, 'c')?.fen).toBe('a');
    expect(nextDrill(solveDrill(p, 'a'), 'c')?.fen).toBe('c');
    expect(nextDrill(emptyProgress())).toBeNull();
  });
  it('drops solved drills first when there are too many', () => {
    const many = Array.from({ length: MAX_DRILLS }, (_, i) => drill(`f${i}`, i));
    const p = addDrills({ ...emptyProgress(), drills: [drill('solved', 999, 'g', true)] }, many);
    expect(p.drills).toHaveLength(MAX_DRILLS);
    expect(fens(p.drills)).not.toContain('solved');
  });
});

describe('progress from two devices', () => {
  it('keeps the best of both', () => {
    const a = { ...withStars(emptyProgress(), 1, 3), drills: [drill('x', 1, 'g1', true), drill('y', 1)] };
    const b = { ...withStars(emptyProgress(), 2, 1), drills: [drill('x', 1), drill('y', 2, 'g2'), drill('z', 3)] };
    for (const m of [mergeProgress(a, b), mergeProgress(b, a)]) {
      expect(m.stars.slice(0, 3)).toEqual([3, 1, 0]);
      expect(fens(m.drills)).toEqual(['z', 'y', 'x']);
      expect(m.drills.map((d) => d.solved)).toEqual([false, false, true]);
    }
  });
  it('repairs malformed data', () => {
    expect(sanitizeProgress(null)).toEqual(emptyProgress());
    expect(sanitizeProgress({ stars: [9, -1, 'x'], drills: [{ fen: 1 }, drill('a')] })).toEqual({
      stars: [3, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      drills: [drill('a')],
    });
  });
});
