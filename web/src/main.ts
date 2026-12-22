// Chess web application: wires the WASM rules engine, the search worker,
// the board view and the side panels together.

import './style.css';
import { BoardView, type Arrow } from './board';
import { ChessClock } from './clock';
import { CancelledError, EngineClient, buildGame, checkFen, engineVersion, loadRules, readState, ChessGame } from './engine';
import { formatClock, formatNodes, formatScore, material, moveRows, onlyKing, whiteShare } from './format';
import { detectLang, s, setLang, t } from './i18n';
import { installIcons } from './icons';
import { installPieceStyles } from './pieces';
import { Sounds } from './sound';
import {
  DEFAULT_SETUP,
  TIME_CONTROLS,
  clearGame,
  loadGame,
  loadLastSetup,
  loadSettings,
  saveGame,
  saveLastSetup,
  saveSettings,
  type BoardTheme,
  type GameSetup,
  type Settings,
} from './storage';
import type { Color, GameState, Outcome, PieceKind, SearchInfo } from './types';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

class App {
  settings: Settings;
  setup: GameSetup = { ...DEFAULT_SETUP };
  moves: string[] = [];
  /** Ply currently shown on the board (moves.length when live). */
  viewPly = 0;
  game!: ChessGame;
  live!: GameState;
  view!: GameState;
  forced: Outcome | null = null;
  clock: ChessClock | null = null;
  flipped = false;
  hintArrow: Arrow | null = null;
  analysis: SearchInfo | null = null;
  analysisFen = '';
  aiThinking = false;
  aiInfo: SearchInfo | null = null;
  bookMove = false;
  resultShownFor = '';
  quietResult = false;
  generation = 0;
  lastLowTimeBeep = 0;

  board: BoardView;
  sounds = new Sounds();
  player = new EngineClient();
  analyst = new EngineClient();

  constructor() {
    this.settings = loadSettings(detectLang(navigator.language));
    this.board = new BoardView($('board'), {
      onMove: (from, to) => void this.onUserMove(from, to),
      onIllegal: () => this.sounds.play('illegal'),
    });
  }

  // ---------------------------------------------------------------- set-up

  async init(): Promise<void> {
    installPieceStyles();
    installIcons();
    this.applySettings();
    await loadRules();
    $('about').textContent = t('about', { v: engineVersion() });
    this.bindUi();

    const saved = loadGame();
    let started = false;
    if (saved) {
      try {
        this.startGame(saved.setup, saved.moves, saved.clocks, saved.forcedOutcome, saved.flipped);
        started = true;
        if (saved.moves.length > 0 && !this.over) this.toast(t('restored'));
      } catch {
        clearGame();
      }
    }
    if (!started) this.startGame({ ...loadLastSetup(), startFen: '' }, []);

    setInterval(() => this.tick(), 100);
    window.addEventListener('pagehide', () => this.save());
    document.addEventListener('visibilitychange', () => document.visibilityState === 'hidden' && this.save());
    this.registerServiceWorker();
  }

  private registerServiceWorker(): void {
    if (!('serviceWorker' in navigator) || !import.meta.env.PROD) return;
    navigator.serviceWorker
      .register(`${import.meta.env.BASE_URL}sw.js`)
      .then(() => navigator.serviceWorker.ready)
      .then((reg) => {
        // Wait for the engine worker to load too, then hand every asset to the service worker.
        setTimeout(() => {
          const urls = performance.getEntriesByType('resource').map((e) => e.name.split('#')[0]);
          reg.active?.postMessage({ type: 'cache', urls: urls.filter((u) => u.includes('/assets/')) });
        }, 1500);
      })
      .catch(() => {
        /* offline support is optional */
      });
  }

  startGame(
    setup: GameSetup,
    moves: string[],
    clocks: [number, number] | null = null,
    forced: Outcome | null = null,
    flipped?: boolean,
  ): void {
    const startFen = setup.startFen.trim() || START_FEN;
    const game = buildGame(startFen, moves); // throws on illegal input
    this.player.cancel();
    this.analyst.cancel();
    this.player.reset();
    this.game?.free();
    this.game = game;
    this.setup = { ...setup, startFen: setup.startFen.trim() };
    this.moves = [...moves];
    this.viewPly = moves.length;
    this.forced = forced;
    this.hintArrow = null;
    this.analysis = null;
    this.aiInfo = null;
    this.aiThinking = false;
    this.bookMove = false;
    this.analysisFen = '';
    // A game restored or imported in a finished state should not pop up the result again.
    this.quietResult = forced !== null || moves.length > 0;
    this.resultShownFor = '';
    this.flipped = flipped ?? (setup.mode === 'ai' && setup.human === 'b');
    this.clock = null;
    if (setup.time.base > 0) {
      this.clock = new ChessClock(setup.time.base * 1000, setup.time.inc * 1000);
      if (clocks) this.clock.set(clocks);
    }
    this.generation++;
    this.board.clearAnnotations();
    this.refresh(false);
  }

  // ------------------------------------------------------------- game flow

  get outcome(): Outcome {
    return this.forced ?? this.live.outcome;
  }

  get over(): boolean {
    return this.outcome.code !== 'ongoing';
  }

  get isLive(): boolean {
    return this.viewPly === this.moves.length;
  }

  humanToMove(turn: Color = this.live.turn): boolean {
    if (this.setup.mode === 'pvp') return true;
    if (this.setup.mode === 'watch') return false;
    return turn === this.setup.human;
  }

  private resultKey(): string {
    return `${this.moves.length}:${this.outcome?.code ?? ''}`;
  }

  /** Recomputes state from the move list and re-renders everything. */
  refresh(animate: boolean): void {
    this.live = readState(this.game);
    if (this.isLive) {
      this.view = this.live;
    } else {
      const g = buildGame(this.live.startFen, this.moves.slice(0, this.viewPly));
      this.view = readState(g);
      g.free();
    }
    this.syncClock();
    this.render(animate);
    this.save();
    this.scheduleEngine();
    if (this.over && this.isLive && this.resultShownFor !== this.resultKey()) {
      this.resultShownFor = this.resultKey();
      this.clock?.pause();
      if (!this.quietResult) {
        this.sounds.play('end');
        setTimeout(() => this.showResult(), 450);
      }
    }
    this.quietResult = false;
  }

  private syncClock(): void {
    const c = this.clock;
    if (!c) return;
    if (this.over) {
      c.pause();
      return;
    }
    // Clocks start after the first move of each side, like online play.
    const side = this.live.turn === 'w' ? 0 : 1;
    if (this.moves.length >= 2 && c.active !== side) c.start(side);
  }

  private async onUserMove(from: string, to: string): Promise<void> {
    if (!this.isLive || this.over || !this.humanToMove() || this.aiThinking) return;
    const candidates = this.live.legal.filter((m) => m.from === from && m.to === to);
    if (candidates.length === 0) return;
    let uci = candidates[0].uci;
    if (candidates.length > 1) {
      let piece: PieceKind | null = 'q';
      if (!this.settings.autoQueen) piece = await this.board.choosePromotion(to, this.live.turn, s().promotion);
      if (!piece) {
        this.render(false);
        return;
      }
      uci = candidates.find((m) => m.promotion === piece)?.uci ?? candidates[0].uci;
    }
    this.applyMove(uci);
  }

  applyMove(uci: string): void {
    const move = this.live.legal.find((m) => m.uci === uci);
    if (!move) return;
    const mover = this.live.turn === 'w' ? 0 : 1;
    this.game.play(uci);
    this.moves.push(uci);
    this.viewPly = this.moves.length;
    this.hintArrow = null;
    this.board.clearAnnotations();
    if (this.clock && this.moves.length > 2) this.clock.press(mover);
    this.generation++;
    this.refresh(this.settings.animation);
    this.playMoveSound(move.san, move.capture, move.castle, move.promotion !== null);
  }

  private playMoveSound(san: string, capture: boolean, castle: boolean, promo: boolean): void {
    if (this.over) return; // the end sound plays instead
    if (san.includes('+')) this.sounds.play('check');
    else if (promo) this.sounds.play('promote');
    else if (castle) this.sounds.play('castle');
    else if (capture) this.sounds.play('capture');
    else this.sounds.play('move');
  }

  private scheduleEngine(): void {
    const gen = this.generation;
    // Live analysis for the eval bar.
    const fen = this.view.fen;
    if (this.settings.evalBar && this.view.outcome.code === 'ongoing' && !(this.forced && this.isLive)) {
      if (this.analysisFen !== fen) {
        this.analysisFen = fen;
        this.analysis = null;
        const moves = this.moves.slice(0, this.viewPly);
        this.analyst
          .think({ startFen: this.live.startFen, moves, level: 10, movetimeMs: 2500, seed: 1, useBook: false }, (info) => {
            if (this.analysisFen === fen) {
              this.analysis = info;
              this.renderEngine();
            }
          })
          .catch(() => {});
      }
    } else {
      this.analyst.cancel();
      this.analysisFen = '';
      this.analysis = null;
    }

    // Engine move.
    if (!this.isLive || this.over || this.humanToMove() || this.aiThinking) return;
    this.aiThinking = true;
    this.aiInfo = null;
    this.bookMove = false;
    this.renderStatus();
    const started = performance.now();
    const level = this.setup.level;
    let movetime = 0;
    if (this.clock) {
      const left = this.clock.timeLeft(this.live.turn === 'w' ? 0 : 1);
      const budget = Math.max(50, Math.min(left / 30 + this.clock.incMs * 0.7, left / 4));
      // Weak levels are fast anyway; only cap strong levels by the clock.
      if (level >= 7) movetime = Math.round(Math.min(budget, [250, 700, 1500, 3000][level - 7]));
    }
    this.player
      .think(
        {
          startFen: this.live.startFen,
          moves: [...this.moves],
          level,
          movetimeMs: movetime,
          seed: Math.floor(Math.random() * 2 ** 31),
          useBook: this.setup.book,
        },
        (info) => {
          this.aiInfo = info;
          this.renderEngine();
        },
      )
      .then((r) => {
        const minDelay = this.setup.mode === 'watch' ? 500 : 280;
        const wait = Math.max(0, minDelay - (performance.now() - started));
        setTimeout(() => {
          if (gen !== this.generation) return;
          this.aiThinking = false;
          this.bookMove = r.book;
          if (r.best) this.applyMove(r.best);
          else this.renderStatus();
        }, wait);
      })
      .catch((e) => {
        if (gen === this.generation) this.aiThinking = false;
        if (!(e instanceof CancelledError)) {
          this.toast(t('engineError', { e: String(e?.message ?? e) }));
          this.renderStatus();
        }
      });
  }

  takeBack(): void {
    if (this.moves.length === 0) return;
    this.player.cancel();
    this.aiThinking = false;
    let n = 1;
    if (this.setup.mode === 'ai') {
      // Undo back to the human's previous turn.
      const humanIsWhite = this.setup.human === 'w';
      const startBlack = this.live.startFen.split(' ')[1] === 'b';
      const turnAfter = (k: number): Color => ((k % 2 === 0) !== startBlack ? 'w' : 'b');
      n = 0;
      do n++;
      while (n < this.moves.length && turnAfter(this.moves.length - n) !== (humanIsWhite ? 'w' : 'b'));
      if (turnAfter(this.moves.length - n) !== (humanIsWhite ? 'w' : 'b')) return;
    }
    for (let i = 0; i < n; i++) {
      this.game.undo();
      this.moves.pop();
    }
    this.viewPly = this.moves.length;
    this.forced = null;
    this.hintArrow = null;
    this.resultShownFor = '';
    this.generation++;
    this.refresh(false);
  }

  async hint(): Promise<void> {
    if (!this.isLive || this.over || !this.humanToMove()) return;
    const gen = this.generation;
    $('btn-hint').classList.add('busy');
    const helper = new EngineClient();
    try {
      const r = await helper.think({
        startFen: this.live.startFen,
        moves: [...this.moves],
        level: 10,
        movetimeMs: 1200,
        seed: 7,
        useBook: false,
      });
      if (gen !== this.generation || !r.best) return;
      this.hintArrow = { from: r.best.slice(0, 2), to: r.best.slice(2, 4), kind: 'hint' };
      this.render(false);
    } catch {
      /* cancelled */
    } finally {
      helper.dispose();
      $('btn-hint').classList.remove('busy');
    }
  }

  resign(): void {
    if (this.over || this.moves.length === 0) return;
    if (!confirm(t('resignConfirm'))) return;
    const loser: Color = this.setup.mode === 'ai' ? this.setup.human : this.live.turn;
    const winner = loser === 'w' ? 'black' : 'white';
    this.forced = { code: 'resign', winner, result: winner === 'white' ? '1-0' : '0-1' };
    this.player.cancel();
    this.aiThinking = false;
    this.generation++;
    this.refresh(false);
  }

  offerDraw(): void {
    if (this.over || this.moves.length === 0) return;
    if (this.setup.mode === 'ai') {
      // The computer accepts when its own evaluation is clearly worse.
      const a = this.analysis ?? this.aiInfo;
      const engineSign = this.setup.human === 'w' ? -1 : 1; // engine plays the other colour
      const engineScore = a ? (a.mate !== null ? Math.sign(a.mate) * 10000 : a.score) * engineSign : 0;
      if (engineScore > -150 || this.moves.length < 20) {
        this.toast(t('drawDeclined'));
        return;
      }
      this.toast(t('drawAccepted'));
    } else if (this.setup.mode === 'watch') {
      return;
    }
    this.forced = { code: 'agreement', winner: null, result: '1/2-1/2' };
    this.player.cancel();
    this.aiThinking = false;
    this.generation++;
    this.refresh(false);
  }

  setView(ply: number): void {
    const p = Math.max(0, Math.min(this.moves.length, ply));
    if (p === this.viewPly) return;
    const forward = p === this.viewPly + 1;
    this.viewPly = p;
    this.hintArrow = null;
    this.refresh(forward && this.settings.animation);
  }

  private tick(): void {
    const c = this.clock;
    if (!c || this.over) {
      if (c) this.renderClocks();
      return;
    }
    const flag = c.flagged();
    if (flag !== null) {
      const loser: Color = flag === 0 ? 'w' : 'b';
      const winnerColor: Color = loser === 'w' ? 'b' : 'w';
      // A side that only has its king left cannot win on time.
      const draw = onlyKing(this.live.fen, winnerColor);
      this.forced = draw
        ? { code: 'timeout', winner: null, result: '1/2-1/2' }
        : { code: 'timeout', winner: winnerColor === 'w' ? 'white' : 'black', result: winnerColor === 'w' ? '1-0' : '0-1' };
      this.player.cancel();
      this.aiThinking = false;
      this.generation++;
      this.refresh(false);
      return;
    }
    const active = c.active;
    if (active !== null && this.humanToMove(active === 0 ? 'w' : 'b')) {
      const left = c.timeLeft(active);
      if (left < 10_000 && performance.now() - this.lastLowTimeBeep > 1000) {
        this.lastLowTimeBeep = performance.now();
        this.sounds.play('lowtime');
      }
    }
    this.renderClocks();
  }

  save(): void {
    if (!this.live) return;
    const c = this.clock;
    saveGame({
      version: 1,
      setup: this.setup,
      moves: this.moves,
      clocks: c ? [c.timeLeft(0), c.timeLeft(1)] : null,
      forcedOutcome: this.forced,
      flipped: this.flipped,
      savedAt: Date.now(),
    });
  }

  // ------------------------------------------------------------- rendering

  get orientation(): Color {
    return this.flipped ? 'b' : 'w';
  }

  render(animate: boolean): void {
    const v = this.view;
    const last = v.history.at(-1);
    const interactive = this.isLive && !this.over && this.humanToMove() && !this.aiThinking;
    const arrows: Arrow[] = [];
    if (this.hintArrow && this.isLive) arrows.push(this.hintArrow);
    this.board.render({
      fen: v.fen,
      orientation: this.orientation,
      lastMove: last ? { from: last.from, to: last.to } : null,
      check: v.checkSquare,
      legal: interactive ? v.legal : [],
      showLegal: this.settings.legalHints,
      coords: this.settings.coords,
      animate,
      arrows,
    });
    this.renderStatus();
    this.renderMoves();
    this.renderPlayers();
    this.renderEngine();
    this.renderButtons();
  }

  private renderStatus(): void {
    const el = $('status');
    const st = this.view;
    let text: string;
    let cls = '';
    if (!this.isLive) {
      text = t('reviewing', { n: this.viewPly });
      cls = 'review';
    } else if (this.over) {
      const o = this.outcome;
      const reason = s().outcome[o.code] ?? '';
      text = `${this.resultHeadline(o)} · ${reason}`;
      cls = 'over';
    } else if (this.aiThinking) {
      text = t('thinking');
      cls = 'thinking';
    } else if (this.setup.mode === 'ai' && this.humanToMove()) {
      text = st.inCheck ? `${t('yourTurn')} — ${t('check')}` : t('yourTurn');
      cls = 'your-turn';
    } else {
      text = st.turn === 'w' ? t('whiteToMove') : t('blackToMove');
      if (st.inCheck) text += ` — ${t('check')}`;
    }
    el.textContent = text;
    el.className = `status ${cls}`;
    const op = st.opening ?? this.live.opening;
    $('opening').textContent = op ? `${op.eco} · ${op.name}` : '';
  }

  private resultHeadline(o: Outcome): string {
    if (!o.winner) return t('drawResult');
    if (this.setup.mode === 'ai') {
      return (o.winner === 'white') === (this.setup.human === 'w') ? t('youWin') : t('youLose');
    }
    return o.winner === 'white' ? t('whiteWins') : t('blackWins');
  }

  private renderMoves(): void {
    const ol = $('moves');
    const h = this.live.history;
    if (h.length === 0) {
      ol.innerHTML = `<li class="empty">${t('noMoves')}</li>`;
      return;
    }
    const rows = moveRows(h, this.live.startFen);
    const cell = (i: number | undefined) =>
      i === undefined
        ? '<span class="mv empty"></span>'
        : `<button type="button" class="mv${i + 1 === this.viewPly ? ' current' : ''}" data-ply="${i + 1}">${h[i].san}</button>`;
    ol.innerHTML = rows
      .map((r) => `<li><span class="num">${r.num}.</span>${r.white === undefined ? '<span class="mv">…</span>' : cell(r.white)}${cell(r.black)}</li>`)
      .join('');
    if (this.over && this.isLive) ol.insertAdjacentHTML('beforeend', `<li class="result">${this.outcome.result}</li>`);
    // Scroll only the list (scrollIntoView would also scroll the page on phones).
    const cur = ol.querySelector<HTMLElement>('.current');
    if (cur) {
      const row = cur.parentElement as HTMLElement;
      if (row.offsetTop < ol.scrollTop || row.offsetTop + row.offsetHeight > ol.scrollTop + ol.clientHeight) {
        ol.scrollTop = row.offsetTop - ol.clientHeight / 2;
      }
    } else ol.scrollTop = ol.scrollHeight;
  }

  private playerName(color: Color): string {
    const lvl = `${t('computer')} · ${t('level')} ${this.setup.level} (${s().levelNames[this.setup.level - 1]})`;
    if (this.setup.mode === 'watch') return `${t('computer')} · ${t('level')} ${this.setup.level}`;
    if (this.setup.mode === 'pvp') return `${color === 'w' ? t('white') : t('black')}`;
    return color === this.setup.human ? t('you') : lvl;
  }

  private renderPlayers(): void {
    const mat = material(this.view.history, this.view.fen);
    const card = (color: Color) => {
      const caps = color === 'w' ? mat.byWhite : mat.byBlack;
      const capColor = color === 'w' ? 'b' : 'w';
      const adv = color === 'w' ? mat.balance : -mat.balance;
      const capturedHtml = caps.map((k) => `<span class="piece mini cap-${capColor} ${capColor}${k.toUpperCase()}"></span>`).join('');
      const thinking = this.aiThinking && this.live.turn === color && this.isLive;
      return `<div class="player ${this.live.turn === color && !this.over ? 'to-move' : ''}">
        <span class="piece avatar ${color}K"></span>
        <div class="player-info">
          <div class="player-name">${this.playerName(color)}${thinking ? '<span class="dots"><i></i><i></i><i></i></span>' : ''}</div>
          <div class="captured">${capturedHtml}${adv > 0 ? `<span class="adv">+${adv}</span>` : ''}</div>
        </div>
        ${this.clock ? `<div class="clock" data-color="${color}"></div>` : ''}
      </div>`;
    };
    const top: Color = this.orientation === 'w' ? 'b' : 'w';
    $('card-top').innerHTML = card(top);
    $('card-bottom').innerHTML = card(top === 'w' ? 'b' : 'w');
    this.renderClocks();
  }

  private renderClocks(): void {
    const c = this.clock;
    if (!c) return;
    document.querySelectorAll<HTMLElement>('.clock').forEach((el) => {
      const side = el.dataset.color === 'w' ? 0 : 1;
      const left = c.timeLeft(side);
      el.textContent = formatClock(left);
      el.classList.toggle('running', c.active === side);
      el.classList.toggle('low', left < 20_000);
    });
  }

  private renderEngine(): void {
    const el = $('engine');
    const bar = $('evalbar');
    const info = this.analysis ?? (this.setup.level >= 7 ? this.aiInfo : null);
    bar.hidden = !this.settings.evalBar;
    bar.classList.toggle('flipped', this.orientation === 'b');
    if (this.over && this.isLive) {
      const w = this.outcome.winner;
      (bar.querySelector('.evalbar-fill') as HTMLElement).style.height = `${w === 'white' ? 100 : w === 'black' ? 0 : 50}%`;
      (bar.querySelector('.evalbar-label') as HTMLElement).textContent = this.outcome.result === '1/2-1/2' ? '½' : this.outcome.result;
      el.innerHTML = '';
      return;
    } else if (info) {
      const share = whiteShare(info.score, info.mate);
      (bar.querySelector('.evalbar-fill') as HTMLElement).style.height = `${share * 100}%`;
      (bar.querySelector('.evalbar-label') as HTMLElement).textContent = formatScore(info.score, info.mate);
    }
    if (!this.settings.evalBar) {
      el.innerHTML = this.bookMove ? `<span class="muted">${t('engine')}: ${t('book')}</span>` : '';
      return;
    }
    if (!info) {
      el.innerHTML = this.bookMove ? `<span class="muted">${t('engine')}: ${t('book')}</span>` : '';
      return;
    }
    const pv = info.pvSan.slice(0, 10).join(' ');
    el.innerHTML = `<div class="engine-head"><strong class="score">${formatScore(info.score, info.mate)}</strong>
      <span class="muted">${t('depth')} ${info.depth} · ${formatNodes(info.nodes)} ${t('nodes')}${info.nps ? ` · ${formatNodes(info.nps)}/s` : ''}</span></div>
      <div class="pv">${pv}</div>`;
  }

  private renderButtons(): void {
    const n = this.moves.length;
    ($('nav-first') as HTMLButtonElement).disabled = this.viewPly === 0;
    ($('nav-prev') as HTMLButtonElement).disabled = this.viewPly === 0;
    ($('nav-next') as HTMLButtonElement).disabled = this.viewPly === n;
    ($('nav-last') as HTMLButtonElement).disabled = this.viewPly === n;
    ($('btn-undo') as HTMLButtonElement).disabled = n === 0 || this.setup.mode === 'watch';
    ($('btn-hint') as HTMLButtonElement).disabled = !this.isLive || this.over || !this.humanToMove() || this.aiThinking;
    ($('btn-resign') as HTMLButtonElement).disabled = this.over || n === 0 || this.setup.mode === 'watch';
    ($('btn-draw') as HTMLButtonElement).disabled = this.over || n === 0 || this.setup.mode === 'watch';
  }

  private showResult(): void {
    const o = this.outcome;
    if (o.code === 'ongoing') return;
    $('result-title').textContent = this.resultHeadline(o);
    $('result-reason').textContent = `${s().outcome[o.code]} · ${o.result}`;
    const icon = $('result-icon');
    icon.className = `result-trophy ${o.winner ? `piece ${o.winner === 'white' ? 'wK' : 'bK'}` : 'draw'}`;
    const dlg = $('dlg-result') as HTMLDialogElement;
    if (!dlg.open) dlg.showModal();
  }

  // ------------------------------------------------------------- settings

  applySettings(): void {
    const st = this.settings;
    setLang(st.lang);
    document.documentElement.lang = st.lang;
    const dark = st.theme === 'dark' || (st.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    document.documentElement.dataset.board = st.board;
    this.sounds.enabled = st.sound;
    document.title = t('appName');
    document.querySelectorAll<HTMLElement>('[data-i18n]').forEach((el) => {
      el.textContent = (s() as unknown as Record<string, string>)[el.dataset.i18n ?? ''] ?? '';
    });
    document.querySelectorAll<HTMLElement>('[data-i18n-title]').forEach((el) => {
      const v = (s() as unknown as Record<string, string>)[el.dataset.i18nTitle ?? ''] ?? '';
      el.title = v;
      el.setAttribute('aria-label', v);
    });
    document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('[data-i18n-placeholder]').forEach((el) => {
      el.placeholder = (s() as unknown as Record<string, string>)[el.dataset.i18nPlaceholder ?? ''] ?? '';
    });
    if (this.live) {
      $('about').textContent = t('about', { v: engineVersion() });
      this.render(false);
    }
  }

  private updateSettings(patch: Partial<Settings>): void {
    const evalWasOn = this.settings.evalBar;
    this.settings = { ...this.settings, ...patch };
    saveSettings(this.settings);
    this.applySettings();
    if (evalWasOn !== this.settings.evalBar) {
      this.analysisFen = '';
      this.scheduleEngine();
    }
  }

  // ------------------------------------------------------------- dialogs

  private bindUi(): void {
    $('btn-new').addEventListener('click', () => this.openNewGame());
    $('btn-settings').addEventListener('click', () => this.openSettings());
    $('btn-io').addEventListener('click', () => this.openIo());
    $('btn-undo').addEventListener('click', () => this.takeBack());
    $('btn-hint').addEventListener('click', () => void this.hint());
    $('btn-flip').addEventListener('click', () => {
      this.flipped = !this.flipped;
      this.render(false);
      this.save();
    });
    $('btn-resign').addEventListener('click', () => this.resign());
    $('btn-draw').addEventListener('click', () => this.offerDraw());
    $('nav-first').addEventListener('click', () => this.setView(0));
    $('nav-prev').addEventListener('click', () => this.setView(this.viewPly - 1));
    $('nav-next').addEventListener('click', () => this.setView(this.viewPly + 1));
    $('nav-last').addEventListener('click', () => this.setView(this.moves.length));
    $('moves').addEventListener('click', (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>('[data-ply]');
      if (b) this.setView(Number(b.dataset.ply));
    });
    $('dlg-result').addEventListener('close', () => {
      const v = ($('dlg-result') as HTMLDialogElement).returnValue;
      if (v === 'new') this.openNewGame();
    });
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => this.applySettings());

    document.addEventListener('keydown', (e) => {
      if (document.querySelector('dialog[open]')) return;
      const tag = (e.target as HTMLElement).tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (e.key === 'ArrowLeft') this.setView(this.viewPly - 1);
      else if (e.key === 'ArrowRight') this.setView(this.viewPly + 1);
      else if (e.key === 'Home') this.setView(0);
      else if (e.key === 'End') this.setView(this.moves.length);
      else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') this.takeBack();
      else if (e.ctrlKey || e.metaKey || e.altKey) return;
      else if (e.key.toLowerCase() === 'f') $('btn-flip').click();
      else if (e.key.toLowerCase() === 'h') void this.hint();
      else if (e.key.toLowerCase() === 'n') this.openNewGame();
      else return;
      e.preventDefault();
    });

    this.bindNewGameDialog();
    this.bindSettingsDialog();
    this.bindIoDialog();
  }

  private bindNewGameDialog(): void {
    const form = $('form-new') as HTMLFormElement;
    const sel = $('in-time') as HTMLSelectElement;
    const level = $('in-level') as HTMLInputElement;
    const updateLevel = () => {
      const n = Number(level.value);
      $('level-out').textContent = `${n} · ${s().levelNames[n - 1]}`;
    };
    level.addEventListener('input', updateLevel);
    form.addEventListener('change', () => {
      const mode = (form.elements.namedItem('mode') as RadioNodeList).value;
      $('seg-color').hidden = mode !== 'ai';
      $('field-level').hidden = mode === 'pvp';
    });
    ($('in-fen') as HTMLInputElement).addEventListener('input', () => {
      const v = ($('in-fen') as HTMLInputElement).value.trim();
      const e = v ? checkFen(v) : '';
      $('fen-error').textContent = e ? t('invalidFen', { e }) : '';
      ($('btn-start') as HTMLButtonElement).disabled = !!e;
    });
    $('dlg-new').addEventListener('close', () => {
      if (($('dlg-new') as HTMLDialogElement).returnValue !== 'start') return;
      const mode = (form.elements.namedItem('mode') as RadioNodeList).value as GameSetup['mode'];
      let color = (form.elements.namedItem('color') as RadioNodeList).value;
      if (color === 'random') color = Math.random() < 0.5 ? 'w' : 'b';
      const tc = TIME_CONTROLS[Number(sel.value)] ?? TIME_CONTROLS[0];
      const setup: GameSetup = {
        mode,
        human: color as Color,
        level: Number(level.value),
        time: { ...tc },
        startFen: ($('in-fen') as HTMLInputElement).value.trim(),
        book: ($('in-book') as HTMLInputElement).checked,
      };
      saveLastSetup(setup);
      try {
        this.startGame(setup, [], null, null, mode === 'ai' ? color === 'b' : false);
      } catch (err) {
        this.toast(t('invalidFen', { e: String((err as Error)?.message ?? err) }));
      }
    });
  }

  openNewGame(): void {
    const form = $('form-new') as HTMLFormElement;
    const last = loadLastSetup();
    (form.elements.namedItem('mode') as RadioNodeList).value = last.mode;
    (form.elements.namedItem('color') as RadioNodeList).value = last.human;
    const level = $('in-level') as HTMLInputElement;
    level.value = String(last.level);
    $('level-out').textContent = `${last.level} · ${s().levelNames[last.level - 1]}`;
    const sel = $('in-time') as HTMLSelectElement;
    sel.innerHTML = TIME_CONTROLS.map(
      (tc, i) => `<option value="${i}">${tc.base === 0 ? t('unlimited') : `${tc.base / 60} + ${tc.inc}`}</option>`,
    ).join('');
    const idx = TIME_CONTROLS.findIndex((tc) => tc.base === last.time.base && tc.inc === last.time.inc);
    sel.value = String(Math.max(0, idx));
    ($('in-fen') as HTMLInputElement).value = '';
    $('fen-error').textContent = '';
    ($('btn-start') as HTMLButtonElement).disabled = false;
    ($('in-book') as HTMLInputElement).checked = last.book;
    $('seg-color').hidden = last.mode !== 'ai';
    $('field-level').hidden = last.mode === 'pvp';
    ($('dlg-new') as HTMLDialogElement).showModal();
  }

  private bindSettingsDialog(): void {
    const boards: BoardTheme[] = ['wood', 'green', 'blue', 'slate'];
    const sw = $('set-board');
    sw.innerHTML = boards
      .map((b) => `<button type="button" class="swatch" data-board-swatch="${b}" title="${b}"><i></i><i></i><i></i><i></i></button>`)
      .join('');
    sw.addEventListener('click', (e) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>('[data-board-swatch]');
      if (!b) return;
      this.updateSettings({ board: b.dataset.boardSwatch as BoardTheme });
      this.syncSettingsForm();
    });
    const bindCheck = (id: string, key: keyof Settings) =>
      $(id).addEventListener('change', (e) => this.updateSettings({ [key]: (e.target as HTMLInputElement).checked } as Partial<Settings>));
    bindCheck('set-sound', 'sound');
    bindCheck('set-coords', 'coords');
    bindCheck('set-legal', 'legalHints');
    bindCheck('set-anim', 'animation');
    bindCheck('set-eval', 'evalBar');
    bindCheck('set-queen', 'autoQueen');
    $('set-lang').addEventListener('change', (e) => {
      this.updateSettings({ lang: (e.target as HTMLSelectElement).value as Settings['lang'] });
      this.syncSettingsForm();
    });
    $('set-theme').addEventListener('change', (e) =>
      this.updateSettings({ theme: (e.target as HTMLSelectElement).value as Settings['theme'] }),
    );
  }

  private syncSettingsForm(): void {
    const st = this.settings;
    ($('set-lang') as HTMLSelectElement).value = st.lang;
    ($('set-theme') as HTMLSelectElement).value = st.theme;
    ($('set-sound') as HTMLInputElement).checked = st.sound;
    ($('set-coords') as HTMLInputElement).checked = st.coords;
    ($('set-legal') as HTMLInputElement).checked = st.legalHints;
    ($('set-anim') as HTMLInputElement).checked = st.animation;
    ($('set-eval') as HTMLInputElement).checked = st.evalBar;
    ($('set-queen') as HTMLInputElement).checked = st.autoQueen;
    document.querySelectorAll<HTMLElement>('[data-board-swatch]').forEach((b) => {
      b.classList.toggle('active', b.dataset.boardSwatch === st.board);
      b.title = s().boards[b.dataset.boardSwatch ?? ''] ?? '';
    });
  }

  openSettings(): void {
    this.syncSettingsForm();
    ($('dlg-settings') as HTMLDialogElement).showModal();
  }

  private pgnText(): string {
    const today = new Date();
    const date = `${today.getFullYear()}.${String(today.getMonth() + 1).padStart(2, '0')}.${String(today.getDate()).padStart(2, '0')}`;
    const tags: Record<string, string> = {
      Event: this.setup.mode === 'ai' ? 'Game vs computer' : 'Casual game',
      Site: location.host || 'Chess',
      Date: date,
      White: this.pgnName('w'),
      Black: this.pgnName('b'),
    };
    if (this.forced) {
      tags.Result = this.forced.result;
      tags.Termination = this.forced.code === 'timeout' ? 'time forfeit' : this.forced.code === 'resign' ? 'resignation' : 'agreement';
    }
    if (this.setup.time.base > 0) tags.TimeControl = `${this.setup.time.base}+${this.setup.time.inc}`;
    return this.game.pgn(JSON.stringify(tags));
  }

  private pgnName(c: Color): string {
    if (this.setup.mode === 'pvp') return '?';
    if (this.setup.mode === 'watch' || c !== this.setup.human) return `Computer level ${this.setup.level}`;
    return 'Player';
  }

  private bindIoDialog(): void {
    const copy = async (text: string, btn: HTMLElement) => {
      try {
        await navigator.clipboard.writeText(text);
        const old = btn.textContent;
        btn.textContent = t('copied');
        setTimeout(() => (btn.textContent = old), 1200);
      } catch {
        /* clipboard unavailable */
      }
    };
    $('io-copy-fen').addEventListener('click', (e) => void copy(($('io-fen') as HTMLInputElement).value, e.currentTarget as HTMLElement));
    $('io-copy-pgn').addEventListener('click', (e) => void copy(($('io-pgn') as HTMLTextAreaElement).value, e.currentTarget as HTMLElement));
    $('io-download').addEventListener('click', () => {
      const blob = new Blob([this.pgnText()], { type: 'application/x-chess-pgn' });
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = `chess-${new Date().toISOString().slice(0, 10)}.pgn`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });
    $('io-load').addEventListener('click', () => {
      const text = ($('io-paste') as HTMLTextAreaElement).value.trim();
      if (!text) return;
      try {
        this.importText(text);
        ($('dlg-io') as HTMLDialogElement).close();
      } catch (err) {
        $('io-error').textContent = t('loadError', { e: String((err as Error)?.message ?? err) });
      }
    });
  }

  /** Loads a PGN game or a FEN position. Imported games open in two-player mode for analysis. */
  importText(text: string): void {
    const looksLikeFen = !text.includes('[') && !/\d\.\s*\S/.test(text) && text.split('/').length === 8;
    if (looksLikeFen) {
      const e = checkFen(text);
      if (e) throw new Error(e);
      this.startGame({ ...this.setup, mode: 'pvp', startFen: text, time: { base: 0, inc: 0 } }, []);
      return;
    }
    const g = ChessGame.fromPgn(text);
    const st = readState(g);
    const moves = g.uciMoves();
    g.free();
    const startFen = st.startFen === START_FEN ? '' : st.startFen;
    this.startGame({ ...this.setup, mode: 'pvp', startFen, time: { base: 0, inc: 0 } }, moves, null, null, false);
  }

  openIo(): void {
    ($('io-fen') as HTMLInputElement).value = this.view.fen;
    ($('io-pgn') as HTMLTextAreaElement).value = this.pgnText();
    ($('io-paste') as HTMLTextAreaElement).value = '';
    $('io-error').textContent = '';
    ($('dlg-io') as HTMLDialogElement).showModal();
  }

  private toastTimer = 0;
  toast(msg: string): void {
    const el = $('toast');
    el.textContent = msg;
    el.hidden = false;
    el.classList.add('show');
    clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => {
      el.classList.remove('show');
      setTimeout(() => (el.hidden = true), 300);
    }, 2600);
  }
}

const app = new App();
// Exposed for debugging and automated browser tests.
(globalThis as unknown as { chess: App }).chess = app;
app.init().catch((e) => {
  document.body.insertAdjacentHTML('afterbegin', `<p class="fatal">Failed to start: ${String(e?.message ?? e)}</p>`);
});
