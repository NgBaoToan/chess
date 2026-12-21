// An original, geometric piece set drawn as SVG (no external assets).
// Pieces are exposed as CSS classes (`.piece.wK`, `.piece.bQ`, ...) whose
// background is an inline SVG data URL, so the board needs no network requests.

import type { Color, PieceKind } from './types';

interface Palette {
  fill: string;
  stroke: string;
  detail: string;
}

const PALETTES: Record<Color, Palette> = {
  w: { fill: '#fbfaf5', stroke: '#1f1f1f', detail: '#1f1f1f' },
  b: { fill: '#2d2b29', stroke: '#0c0c0c', detail: '#e9e4da' },
};

const BASE = `<rect x="20" y="80" width="60" height="11" rx="4"/><rect x="27" y="72" width="46" height="9" rx="3"/>`;

function shapes(kind: PieceKind, p: Palette): string {
  const detail = `fill="none" stroke="${p.detail}" stroke-width="3" stroke-linecap="round"`;
  switch (kind) {
    case 'p':
      return `
        <circle cx="50" cy="31" r="12.5"/>
        <path d="M37 72 C39 58 43 50 45.5 44 H54.5 C57 50 61 58 63 72 Z"/>
        <rect x="38" y="41" width="24" height="7" rx="3.5"/>
        ${BASE}`;
    case 'r':
      return `
        <path d="M26 16 H37 V24 H44.5 V16 H55.5 V24 H63 V16 H74 V36 H26 Z"/>
        <path d="M32 36 H68 L65 72 H35 Z"/>
        <line x1="34" y1="44" x2="66" y2="44" ${detail}/>
        ${BASE}`;
    case 'b':
      return `
        <circle cx="50" cy="11" r="5"/>
        <path d="M50 15 C63 26 67 39 60 51 H40 C33 39 37 26 50 15 Z"/>
        <line x1="55" y1="25" x2="47" y2="37" ${detail}/>
        <rect x="36" y="50" width="28" height="7" rx="3.5"/>
        <path d="M41 57 H59 L63 72 H37 Z"/>
        ${BASE}`;
    case 'n':
      return `
        <path d="M35 72 L39 55 C33 54 24 51 22 45 C20 39 25 34 32 32 L43 22 L45 10 L52 18
                 C66 20 77 33 76 52 L71 72 Z"/>
        <circle cx="41" cy="33" r="3" fill="${p.detail}" stroke="none"/>
        <path d="M54 24 C63 30 68 40 67 52" ${detail}/>
        <path d="M24 45 L29 45" ${detail}/>
        ${BASE}`;
    case 'q':
      return `
        <circle cx="20" cy="27" r="5"/><circle cx="35" cy="19" r="5"/><circle cx="50" cy="15" r="5"/>
        <circle cx="65" cy="19" r="5"/><circle cx="80" cy="27" r="5"/>
        <path d="M20 29 L33 60 H67 L80 29 L64 46 L65 21 L54 43 L50 17 L46 43 L35 21 L36 46 Z"/>
        <path d="M33 60 H67 L63 72 H37 Z"/>
        <line x1="36" y1="65" x2="64" y2="65" ${detail}/>
        ${BASE}`;
    case 'k':
      return `
        <rect x="45.5" y="5" width="9" height="24" rx="2"/>
        <rect x="38" y="11" width="24" height="9" rx="2"/>
        <path d="M27 42 C27 30 73 30 73 42 C73 50 67 56 64 60 H36 C33 56 27 50 27 42 Z"/>
        <path d="M36 60 H64 L62 72 H38 Z"/>
        <line x1="37" y1="65" x2="63" y2="65" ${detail}/>
        ${BASE}`;
  }
}

export function pieceSvg(color: Color, kind: PieceKind): string {
  const p = PALETTES[color];
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">` +
    `<g fill="${p.fill}" stroke="${p.stroke}" stroke-width="3" stroke-linejoin="round">` +
    shapes(kind, p) +
    `</g></svg>`
  );
}

export function pieceDataUrl(color: Color, kind: PieceKind): string {
  return `url("data:image/svg+xml,${encodeURIComponent(pieceSvg(color, kind))}")`;
}

/** Injects one CSS rule per piece. Call once at start-up. */
export function installPieceStyles(doc: Document = document): void {
  const rules: string[] = [];
  for (const c of ['w', 'b'] as Color[]) {
    for (const k of ['p', 'n', 'b', 'r', 'q', 'k'] as PieceKind[]) {
      rules.push(`.piece.${c}${k.toUpperCase()}{background-image:${pieceDataUrl(c, k)}}`);
    }
  }
  const style = doc.createElement('style');
  style.id = 'piece-styles';
  style.textContent = rules.join('\n');
  doc.head.appendChild(style);
}

export const PIECE_ORDER: PieceKind[] = ['q', 'r', 'b', 'n', 'p'];
export const PIECE_VALUE: Record<PieceKind, number> = { p: 1, n: 3, b: 3, r: 5, q: 9, k: 0 };
