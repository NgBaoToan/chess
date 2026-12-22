import { describe, expect, it } from 'vitest';
import { graphPath, judge, tally, winChance, winPercent, type PlyEval } from '../src/review';

const ev = (score: number, mate: number | null = null, best = 'a2a3'): PlyEval => ({ score, mate, best, bestSan: 'a3' });

describe('judge', () => {
  it('grades by lost winning chances for the side that moved', () => {
    expect(judge(ev(0), ev(-20), true, 'e2e4')).toBeNull();
    expect(judge(ev(0), ev(-130), true, 'e2e4')).toBe('inaccuracy');
    expect(judge(ev(0), ev(-250), true, 'e2e4')).toBe('mistake');
    expect(judge(ev(0), ev(-500), true, 'e2e4')).toBe('blunder');
    expect(judge(ev(0), ev(500), false, 'e7e5')).toBe('blunder');
    expect(judge(ev(0), ev(500), true, 'e2e4')).toBeNull();
  });
  it('handles mates and ignores losses in decided positions', () => {
    expect(judge(ev(0, 2), ev(0, -1), true, 'e2e4')).toBe('blunder');
    expect(judge(ev(0, 2), ev(1500), true, 'e2e4')).toBeNull();
    expect(winChance(ev(0, 3))).toBe(1);
  });
  it("never criticises the engine's own choice", () => {
    expect(judge(ev(0, null, 'e2e4'), ev(-900), true, 'e2e4')).toBeNull();
  });
});

describe('winPercent', () => {
  it('shows 0 and 100 only for decided positions', () => {
    expect(winPercent(ev(0))).toBe(50);
    expect(winPercent(ev(3000))).toBe(99);
    expect(winPercent(ev(-3000))).toBe(1);
    expect(winPercent(ev(0, 4))).toBe(100);
    expect(winPercent(ev(-10_000))).toBe(0);
  });
});

describe('tally', () => {
  it('counts per colour', () => {
    const t = tally(['blunder', null, 'mistake', 'blunder'], ['white', 'black', 'white', 'black']);
    expect(t.white).toEqual({ inaccuracy: 0, mistake: 1, blunder: 1 });
    expect(t.black).toEqual({ inaccuracy: 0, mistake: 0, blunder: 1 });
  });
});

describe('graphPath', () => {
  it('draws only the evaluated prefix', () => {
    expect(graphPath([null, null])).toBe('');
    expect(graphPath([ev(0), ev(0, 1), null])).toBe('M0,100 L0,50.0 L1,0.0 L1,100 Z');
  });
});
