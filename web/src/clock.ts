// Chess clock with increment. Time is measured with an injectable `now()` so
// it can be tested deterministically.

export class ChessClock {
  /** Remaining ms for [white, black]. */
  remaining: [number, number];
  readonly incMs: number;
  private running: 0 | 1 | null = null;
  private since = 0;

  constructor(
    baseMs: number,
    incMs: number,
    private now: () => number = () => performance.now(),
  ) {
    this.remaining = [baseMs, baseMs];
    this.incMs = incMs;
  }

  get active(): 0 | 1 | null {
    return this.running;
  }

  /** Remaining time of a side right now, including the running period. */
  timeLeft(side: 0 | 1): number {
    const r = this.remaining[side];
    return this.running === side ? Math.max(0, r - (this.now() - this.since)) : r;
  }

  start(side: 0 | 1): void {
    this.pause();
    this.running = side;
    this.since = this.now();
  }

  pause(): void {
    if (this.running === null) return;
    this.remaining[this.running] = this.timeLeft(this.running);
    this.running = null;
  }

  /** The side to move completed a move: add increment and start the other clock. */
  press(mover: 0 | 1): void {
    if (this.running === mover) this.pause();
    this.remaining[mover] += this.incMs;
    this.start(mover === 0 ? 1 : 0);
  }

  flagged(): 0 | 1 | null {
    if (this.running !== null && this.timeLeft(this.running) <= 0) return this.running;
    return null;
  }

  set(remaining: [number, number]): void {
    this.pause();
    this.remaining = [...remaining];
  }
}
