// Synthesised sound effects (Web Audio API): no audio files to download.

export type SoundName = 'move' | 'capture' | 'check' | 'castle' | 'promote' | 'end' | 'illegal' | 'lowtime';

export class Sounds {
  private ctx: AudioContext | null = null;
  enabled = true;
  volume = 0.6;

  private context(): AudioContext | null {
    if (!this.enabled) return null;
    const Ctor = globalThis.AudioContext ?? (globalThis as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) return null;
    this.ctx ??= new Ctor();
    if (this.ctx.state === 'suspended') void this.ctx.resume();
    return this.ctx;
  }

  private knock(ctx: AudioContext, at: number, freq: number, gain: number, dur = 0.08): void {
    // A short filtered noise burst plus a low thump: sounds like wood on wood.
    const len = Math.floor(ctx.sampleRate * dur);
    const buf = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buf.getChannelData(0);
    for (let i = 0; i < len; i++) data[i] = (Math.random() * 2 - 1) * Math.pow(1 - i / len, 4);
    const src = ctx.createBufferSource();
    src.buffer = buf;
    const filter = ctx.createBiquadFilter();
    filter.type = 'bandpass';
    filter.frequency.value = freq;
    filter.Q.value = 1.2;
    const g = ctx.createGain();
    g.gain.value = gain * this.volume;
    src.connect(filter).connect(g).connect(ctx.destination);
    src.start(at);

    const osc = ctx.createOscillator();
    osc.frequency.setValueAtTime(freq / 6, at);
    osc.frequency.exponentialRampToValueAtTime(freq / 12, at + dur);
    const og = ctx.createGain();
    og.gain.setValueAtTime(gain * 0.5 * this.volume, at);
    og.gain.exponentialRampToValueAtTime(0.0001, at + dur);
    osc.connect(og).connect(ctx.destination);
    osc.start(at);
    osc.stop(at + dur);
  }

  private tone(ctx: AudioContext, at: number, freq: number, dur: number, gain: number, type: OscillatorType = 'sine'): void {
    const osc = ctx.createOscillator();
    osc.type = type;
    osc.frequency.value = freq;
    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, at);
    g.gain.exponentialRampToValueAtTime(gain * this.volume, at + 0.01);
    g.gain.exponentialRampToValueAtTime(0.0001, at + dur);
    osc.connect(g).connect(ctx.destination);
    osc.start(at);
    osc.stop(at + dur + 0.02);
  }

  play(name: SoundName): void {
    const ctx = this.context();
    if (!ctx) return;
    const t = ctx.currentTime + 0.005;
    switch (name) {
      case 'move':
        this.knock(ctx, t, 1800, 0.9);
        break;
      case 'capture':
        this.knock(ctx, t, 1300, 1.0, 0.1);
        this.knock(ctx, t + 0.06, 900, 0.7, 0.1);
        break;
      case 'castle':
        this.knock(ctx, t, 1800, 0.8);
        this.knock(ctx, t + 0.09, 1600, 0.8);
        break;
      case 'check':
        this.knock(ctx, t, 1700, 0.8);
        this.tone(ctx, t + 0.02, 880, 0.18, 0.18, 'triangle');
        break;
      case 'promote':
        this.knock(ctx, t, 1800, 0.8);
        this.tone(ctx, t + 0.03, 660, 0.12, 0.15, 'triangle');
        this.tone(ctx, t + 0.12, 990, 0.18, 0.15, 'triangle');
        break;
      case 'end':
        [523.25, 659.25, 783.99].forEach((f, i) => this.tone(ctx, t + i * 0.1, f, 0.5, 0.15, 'triangle'));
        break;
      case 'illegal':
        this.tone(ctx, t, 140, 0.15, 0.2, 'square');
        break;
      case 'lowtime':
        this.tone(ctx, t, 1200, 0.08, 0.12);
        break;
    }
  }
}
