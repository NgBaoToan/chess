import { describe, expect, it } from 'vitest';
import { ChessClock } from '../src/clock';

function fakeTime() {
  let now = 0;
  return { now: () => now, advance: (ms: number) => (now += ms) };
}

describe('ChessClock', () => {
  it('runs only the active side', () => {
    const t = fakeTime();
    const c = new ChessClock(60_000, 0, t.now);
    c.start(0);
    t.advance(1_500);
    expect(c.timeLeft(0)).toBe(58_500);
    expect(c.timeLeft(1)).toBe(60_000);
  });

  it('adds increment on press and switches sides', () => {
    const t = fakeTime();
    const c = new ChessClock(60_000, 2_000, t.now);
    c.start(0);
    t.advance(5_000);
    c.press(0);
    expect(c.timeLeft(0)).toBe(57_000);
    expect(c.active).toBe(1);
    t.advance(1_000);
    expect(c.timeLeft(1)).toBe(59_000);
  });

  it('flags at zero and pauses', () => {
    const t = fakeTime();
    const c = new ChessClock(1_000, 0, t.now);
    c.start(1);
    t.advance(999);
    expect(c.flagged()).toBeNull();
    t.advance(2);
    expect(c.flagged()).toBe(1);
    c.pause();
    expect(c.active).toBeNull();
    expect(c.timeLeft(1)).toBe(0);
  });

  it('can be restored from saved times', () => {
    const c = new ChessClock(60_000, 0, () => 0);
    c.set([12_345, 6_789]);
    expect(c.timeLeft(0)).toBe(12_345);
    expect(c.timeLeft(1)).toBe(6_789);
  });
});
