// Interactive chess board view: click-to-move, drag-and-drop (mouse, pen and
// touch via Pointer Events), legal-move dots, last-move / check highlights,
// move animation, engine arrows, right-click annotations and promotion picker.

import type { Color, LegalMove, PieceKind } from './types';

export interface Arrow {
  from: string;
  to: string;
  kind: 'hint' | 'user' | 'best';
}

export interface BoardRender {
  fen: string;
  orientation: Color;
  lastMove: { from: string; to: string } | null;
  check: string | null;
  /** Legal moves the user may play now (empty when the board is not interactive). */
  legal: LegalMove[];
  showLegal: boolean;
  coords: boolean;
  animate: boolean;
  arrows: Arrow[];
}

export interface BoardCallbacks {
  /** User picked a move; the host resolves promotions and legality. */
  onMove(from: string, to: string): void;
  /** User clicked somewhere that cannot be played (e.g. opponent piece). */
  onIllegal?(): void;
  /** Accessible name of a square, in the user's language. */
  describe?(square: string, piece: string | null, target: boolean): string;
}

const FILES = 'abcdefgh';

export function squareName(file: number, rank: number): string {
  return FILES[file] + String(rank + 1);
}

/** Parses the placement field of a FEN into a square → "wK"-style map. */
export function parsePlacement(fen: string): Map<string, string> {
  const map = new Map<string, string>();
  const rows = (fen.split(' ')[0] ?? '').split('/');
  rows.forEach((row, i) => {
    const rank = 7 - i;
    let file = 0;
    for (const ch of row) {
      if (/\d/.test(ch)) file += Number(ch);
      else {
        const color = ch === ch.toUpperCase() ? 'w' : 'b';
        map.set(squareName(file, rank), color + ch.toUpperCase());
        file++;
      }
    }
  });
  return map;
}

function coordsOf(sq: string): [number, number] {
  return [FILES.indexOf(sq[0]), Number(sq[1]) - 1];
}

export class BoardView {
  readonly el: HTMLElement;
  private squares = new Map<string, HTMLElement>();
  private pieces = new Map<string, string>();
  private orientation: Color | null = null;
  private svg: SVGSVGElement;
  private state: BoardRender | null = null;
  private selected: string | null = null;
  private drag: {
    from: string;
    pointerId: number;
    startX: number;
    startY: number;
    ghost: HTMLElement | null;
    pieceEl: HTMLElement;
    wasSelected: boolean;
  } | null = null;
  private userArrows: Arrow[] = [];
  private userCircles = new Set<string>();
  private rightStart: string | null = null;
  private hover: string | null = null;
  private promoEl: HTMLElement | null = null;
  /** Square that receives keyboard focus. */
  private cursor = 'e2';

  constructor(
    root: HTMLElement,
    private cb: BoardCallbacks,
  ) {
    this.el = root;
    this.el.classList.add('board');
    this.el.setAttribute('role', 'grid');
    this.svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    this.svg.setAttribute('viewBox', '0 0 8 8');
    this.svg.classList.add('board-arrows');
    this.svg.innerHTML = `<defs>
      ${['hint', 'user', 'best']
        .map(
          (k) => `<marker id="ah-${k}" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="2.6" markerHeight="2.6" orient="auto-start-reverse">
          <path d="M0,0 L10,5 L0,10 z" class="arrowhead ${k}"/></marker>`,
        )
        .join('')}</defs><g class="arrow-layer"></g>`;
    this.el.addEventListener('pointerdown', (e) => this.onPointerDown(e));
    this.el.addEventListener('pointermove', (e) => this.onPointerMove(e));
    this.el.addEventListener('pointerup', (e) => this.onPointerUp(e));
    this.el.addEventListener('pointercancel', () => this.cancelDrag());
    this.el.addEventListener('contextmenu', (e) => e.preventDefault());
    // Mouse and touch never take keyboard focus, so ← → keep browsing the moves for pointer users.
    this.el.addEventListener('mousedown', (e) => e.preventDefault());
    this.el.addEventListener('keydown', (e) => this.onKeyDown(e));
  }

  private build(orientation: Color): void {
    const hadFocus = this.hasFocus();
    this.el.querySelectorAll('.board-row').forEach((n) => n.remove());
    this.squares.clear();
    this.pieces.clear();
    for (let row = 0; row < 8; row++) {
      const rowEl = document.createElement('div');
      rowEl.className = 'board-row';
      rowEl.setAttribute('role', 'row');
      this.el.appendChild(rowEl);
      for (let col = 0; col < 8; col++) {
        const file = orientation === 'w' ? col : 7 - col;
        const rank = orientation === 'w' ? 7 - row : row;
        const name = squareName(file, rank);
        const sq = document.createElement('div');
        sq.className = `square ${(file + rank) % 2 === 0 ? 'dark' : 'light'}`;
        sq.dataset.square = name;
        sq.setAttribute('role', 'gridcell');
        sq.tabIndex = name === this.cursor ? 0 : -1;
        if (col === 0) {
          const r = document.createElement('span');
          r.className = 'coord rank';
          r.textContent = String(rank + 1);
          sq.appendChild(r);
        }
        if (row === 7) {
          const f = document.createElement('span');
          f.className = 'coord file';
          f.textContent = FILES[file];
          sq.appendChild(f);
        }
        rowEl.appendChild(sq);
        this.squares.set(name, sq);
      }
    }
    this.el.appendChild(this.svg);
    this.orientation = orientation;
    if (hadFocus) this.squares.get(this.cursor)?.focus();
  }

  private hasFocus(): boolean {
    return document.activeElement instanceof HTMLElement && document.activeElement.classList.contains('square');
  }

  /** Arrow keys move a cursor over the squares; Enter or Space picks up and drops a piece. */
  private onKeyDown(e: KeyboardEvent): void {
    const sq = (e.target as HTMLElement).closest<HTMLElement>('.square')?.dataset.square;
    if (!sq || this.promoEl || e.ctrlKey || e.metaKey || e.altKey) return;
    const step = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] } as Record<string, [number, number]>)[e.key];
    if (step) {
      const flip = this.orientation === 'b' ? -1 : 1;
      const [f, r] = coordsOf(sq);
      const nf = f + step[0] * flip;
      const nr = r + step[1] * flip;
      if (nf >= 0 && nf < 8 && nr >= 0 && nr < 8) this.moveCursor(squareName(nf, nr));
    } else if (e.key === 'Enter' || e.key === ' ') {
      if (!e.repeat) this.activate(sq);
    } else if (e.key === 'Escape' && this.selected) {
      this.selected = null;
      this.renderSelection();
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  private moveCursor(sq: string): void {
    const old = this.squares.get(this.cursor);
    if (old) old.tabIndex = -1;
    this.cursor = sq;
    const el = this.squares.get(sq);
    if (el) {
      el.tabIndex = 0;
      el.focus();
    }
  }

  private activate(sq: string): void {
    const from = this.selected;
    if (from && from !== sq && this.targetsOf(from).some((m) => m.to === sq)) {
      this.selected = null;
      this.renderSelection();
      this.cb.onMove(from, sq);
      return;
    }
    if (from !== sq && this.targetsOf(sq).length > 0) this.selected = sq;
    else {
      if (!from) this.cb.onIllegal?.();
      this.selected = null;
    }
    this.renderSelection();
  }

  /** True while the promotion picker is open. */
  get picking(): boolean {
    return this.promoEl !== null;
  }

  render(r: BoardRender): void {
    const prev = this.state;
    if (this.orientation !== r.orientation) this.build(r.orientation);
    this.state = r;
    this.el.classList.toggle('no-coords', !r.coords);

    // Pieces: update only squares that changed.
    const next = parsePlacement(r.fen);
    for (const [name, sqEl] of this.squares) {
      const want = next.get(name) ?? null;
      const have = this.pieces.get(name) ?? null;
      if (want === have) continue;
      sqEl.querySelector('.piece')?.remove();
      if (want) {
        const p = document.createElement('div');
        p.className = `piece ${want}`;
        p.setAttribute('aria-hidden', 'true');
        sqEl.appendChild(p);
      }
    }
    this.pieces = next;

    // Highlights.
    if (this.selected && !r.legal.some((m) => m.from === this.selected)) this.selected = null;
    for (const [name, sqEl] of this.squares) {
      sqEl.classList.toggle('last', !!r.lastMove && (r.lastMove.from === name || r.lastMove.to === name));
      sqEl.classList.toggle('check', r.check === name);
      sqEl.classList.toggle('movable', r.legal.some((m) => m.from === name));
    }
    this.renderSelection();
    this.renderArrows();

    if (r.animate && r.lastMove && prev && prev.fen !== r.fen) this.animateMove(r.lastMove.from, r.lastMove.to);
  }

  private animateMove(from: string, to: string): void {
    const moves: [string, string][] = [[from, to]];
    const piece = this.pieces.get(to);
    // Castling also moves the rook.
    if (piece?.[1] === 'K' && Math.abs(coordsOf(from)[0] - coordsOf(to)[0]) === 2) {
      const rank = to[1];
      if (to[0] === 'g') moves.push([`h${rank}`, `f${rank}`]);
      if (to[0] === 'c') moves.push([`a${rank}`, `d${rank}`]);
    }
    for (const [f, t] of moves) {
      const el = this.squares.get(t)?.querySelector<HTMLElement>('.piece');
      if (!el) continue;
      const [ff, fr] = coordsOf(f);
      const [tf, tr] = coordsOf(t);
      const flip = this.orientation === 'b' ? -1 : 1;
      const dx = (ff - tf) * 100 * flip;
      const dy = (tr - fr) * 100 * flip;
      el.animate([{ transform: `translate(${dx}%, ${dy}%)` }, { transform: 'translate(0, 0)' }], {
        duration: 180,
        easing: 'cubic-bezier(.2,.7,.3,1)',
      });
    }
  }

  private targetsOf(from: string): LegalMove[] {
    return this.state?.legal.filter((m) => m.from === from) ?? [];
  }

  private renderSelection(): void {
    const targets = this.selected ? this.targetsOf(this.selected) : [];
    const showDots = this.state?.showLegal ?? true;
    for (const [name, sqEl] of this.squares) {
      sqEl.classList.toggle('selected', name === this.selected);
      sqEl.setAttribute('aria-selected', String(name === this.selected));
      const t = targets.find((m) => m.to === name);
      const piece = this.pieces.get(name) ?? null;
      sqEl.setAttribute('aria-label', this.cb.describe?.(name, piece, !!t) ?? `${name} ${piece ?? ''}`);
      sqEl.classList.toggle('target', showDots && !!t && !this.pieces.has(name));
      sqEl.classList.toggle('target-capture', showDots && !!t && this.pieces.has(name));
      sqEl.classList.toggle('hover', !!this.drag && name === this.hover && !!t);
      sqEl.classList.toggle('circled', this.userCircles.has(name));
    }
  }

  private renderArrows(): void {
    const layer = this.svg.querySelector('.arrow-layer');
    if (!layer || !this.state) return;
    const all = [...this.state.arrows, ...this.userArrows];
    const center = (sq: string): [number, number] => {
      const [f, r] = coordsOf(sq);
      return this.orientation === 'w' ? [f + 0.5, 7 - r + 0.5] : [7 - f + 0.5, r + 0.5];
    };
    layer.innerHTML = all
      .map((a) => {
        const [x1, y1] = center(a.from);
        const [x2, y2] = center(a.to);
        const len = Math.hypot(x2 - x1, y2 - y1);
        const shorten = 0.42;
        const ex = x2 - ((x2 - x1) / len) * shorten;
        const ey = y2 - ((y2 - y1) / len) * shorten;
        return `<line class="arrow ${a.kind}" x1="${x1}" y1="${y1}" x2="${ex}" y2="${ey}" marker-end="url(#ah-${a.kind})"/>`;
      })
      .join('');
  }

  clearAnnotations(): void {
    this.userArrows = [];
    this.userCircles.clear();
    this.renderArrows();
    this.renderSelection();
  }

  private squareAt(x: number, y: number): string | null {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>('.square');
    return el && this.el.contains(el) ? (el.dataset.square ?? null) : null;
  }

  private onPointerDown(e: PointerEvent): void {
    const sq = (e.target as HTMLElement).closest<HTMLElement>('.square')?.dataset.square;
    if (!sq || this.promoEl) return;
    if (e.button === 2) {
      this.rightStart = sq;
      return;
    }
    if (e.button !== 0) return;
    if (this.userArrows.length || this.userCircles.size) this.clearAnnotations();

    // Second click of click-to-move.
    if (this.selected && this.selected !== sq && this.targetsOf(this.selected).some((m) => m.to === sq)) {
      const from = this.selected;
      this.selected = null;
      this.renderSelection();
      this.cb.onMove(from, sq);
      return;
    }
    if (this.targetsOf(sq).length > 0) {
      const pieceEl = this.squares.get(sq)?.querySelector<HTMLElement>('.piece');
      if (!pieceEl) return;
      const wasSelected = this.selected === sq;
      this.selected = sq;
      this.drag = { from: sq, pointerId: e.pointerId, startX: e.clientX, startY: e.clientY, ghost: null, pieceEl, wasSelected };
      this.el.setPointerCapture(e.pointerId);
      e.preventDefault();
      this.renderSelection();
      return;
    }
    if (this.pieces.has(sq) && this.selected === null && this.state && this.state.legal.length > 0) {
      this.cb.onIllegal?.();
    }
    this.selected = null;
    this.renderSelection();
  }

  private onPointerMove(e: PointerEvent): void {
    const d = this.drag;
    if (!d || e.pointerId !== d.pointerId) return;
    if (!d.ghost) {
      if (Math.hypot(e.clientX - d.startX, e.clientY - d.startY) < 5) return;
      // Under a finger the piece is enlarged and lifted so that it stays visible.
      const size = d.pieceEl.getBoundingClientRect().width * (e.pointerType === 'touch' ? 1.7 : 1);
      const g = d.pieceEl.cloneNode() as HTMLElement;
      g.classList.add('ghost');
      g.style.width = g.style.height = `${size}px`;
      document.body.appendChild(g);
      d.ghost = g;
      d.pieceEl.classList.add('dragging');
    }
    const size = d.ghost.getBoundingClientRect().width;
    d.ghost.style.transform = `translate(${e.clientX - size / 2}px, ${e.clientY - size * (e.pointerType === 'touch' ? 0.95 : 0.5)}px)`;
    const over = this.squareAt(e.clientX, e.clientY);
    if (over !== this.hover) {
      this.hover = over;
      this.renderSelection();
    }
  }

  private onPointerUp(e: PointerEvent): void {
    if (e.button === 2 && this.rightStart) {
      const end = this.squareAt(e.clientX, e.clientY);
      const start = this.rightStart;
      this.rightStart = null;
      if (!end) return;
      if (end === start) {
        if (this.userCircles.has(end)) this.userCircles.delete(end);
        else this.userCircles.add(end);
      } else {
        const i = this.userArrows.findIndex((a) => a.from === start && a.to === end);
        if (i >= 0) this.userArrows.splice(i, 1);
        else this.userArrows.push({ from: start, to: end, kind: 'user' });
      }
      this.renderArrows();
      this.renderSelection();
      return;
    }
    const d = this.drag;
    if (!d || e.pointerId !== d.pointerId) return;
    const dragged = d.ghost !== null;
    const to = this.squareAt(e.clientX, e.clientY);
    this.cancelDrag();
    if (dragged) {
      if (to && to !== d.from && this.targetsOf(d.from).some((m) => m.to === to)) {
        this.selected = null;
        this.renderSelection();
        this.cb.onMove(d.from, to);
        return;
      }
      if (to && to !== d.from) this.cb.onIllegal?.();
      // Dropped back or off-board: keep the piece selected for click-to-move.
    } else if (d.wasSelected) {
      this.selected = null; // second click on the same piece toggles selection off
    }
    this.renderSelection();
  }

  private cancelDrag(): void {
    const d = this.drag;
    if (!d) return;
    d.ghost?.remove();
    d.pieceEl.classList.remove('dragging');
    if (this.el.hasPointerCapture(d.pointerId)) this.el.releasePointerCapture(d.pointerId);
    this.drag = null;
    this.hover = null;
  }

  /** Shows the promotion picker on the target square; resolves to the chosen piece or null. */
  choosePromotion(to: string, color: Color, label: string): Promise<PieceKind | null> {
    this.promoEl?.remove();
    const refocus = this.hasFocus();
    return new Promise((resolve) => {
      const [file] = coordsOf(to);
      const col = this.orientation === 'w' ? file : 7 - file;
      const fromTop = (color === 'w') === (this.orientation === 'w');
      const box = document.createElement('div');
      box.className = `promotion ${fromTop ? 'top' : 'bottom'}`;
      box.style.left = `${col * 12.5}%`;
      box.setAttribute('role', 'dialog');
      box.setAttribute('aria-label', label);
      const finish = (k: PieceKind | null) => {
        box.remove();
        this.promoEl = null;
        document.removeEventListener('keydown', onKey);
        if (refocus) this.squares.get(this.cursor)?.focus();
        resolve(k);
      };
      const onKey = (e: KeyboardEvent) => {
        if (e.key === 'Escape') finish(null);
        const k = e.key.toLowerCase();
        if ('qrbn'.includes(k) && k.length === 1) finish(k as PieceKind);
      };
      for (const k of ['q', 'n', 'r', 'b'] as PieceKind[]) {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = `piece ${color}${k.toUpperCase()}`;
        b.setAttribute('aria-label', k);
        b.addEventListener('click', (ev) => {
          ev.stopPropagation();
          finish(k);
        });
        box.appendChild(b);
      }
      const shade = document.createElement('div');
      shade.className = 'promotion-shade';
      shade.addEventListener('pointerdown', (ev) => {
        ev.stopPropagation();
        shade.remove();
        finish(null);
      });
      box.addEventListener('pointerdown', (ev) => ev.stopPropagation());
      this.el.appendChild(shade);
      this.el.appendChild(box);
      this.promoEl = box;
      document.addEventListener('keydown', onKey);
      // Remove the shade whenever the picker goes away, however that happens.
      const observer = new MutationObserver(() => {
        if (!box.isConnected) {
          shade.remove();
          observer.disconnect();
        }
      });
      observer.observe(this.el, { childList: true });
      (box.querySelector('button') as HTMLButtonElement).focus();
    });
  }
}
