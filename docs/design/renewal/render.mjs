// Renders the ROM renewal mockups (240x160) to PNG using the real Galmuri BDF fonts.
// Run: node docs/design/renewal/render.mjs   -> docs/design/renewal/png/*.png
// Mockup only. Each direction uses ONE 16-colour palette (checked at the end).
import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseBdf } from '../../../tools/fontconv/bdf.js';
import { encodePng } from '../../../tools/pngdiff/png.js';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '../../..');
const OUT = join(HERE, 'png');
mkdirSync(OUT, { recursive: true });

// ---------- fonts ----------
const load = (n, lh, base) => ({ ...parseBdf(join(ROOT, 'fonts/galmuri', n + '.bdf')), lh, base });
const F = {
  g7: load('Galmuri7', 10, 8),
  g9: load('Galmuri9', 12, 10),
  g11: load('Galmuri11', 14, 12),
  m7: load('GalmuriMono7', 10, 8),
};
F.m7.fallback = F.g7;

// ---------- canvas ----------
const W = 240, H = 160;
let img, pal, clip;
const hex = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
function begin(palette) {
  pal = palette.map(hex);
  img = new Uint8Array(W * H * 4);
  clip = [0, 0, W, H];
}
function px(x, y, c) {
  if (c == null || x < clip[0] || y < clip[1] || x >= clip[2] || y >= clip[3]) return;
  const i = (y * W + x) * 4, p = pal[c];
  img[i] = p[0]; img[i + 1] = p[1]; img[i + 2] = p[2]; img[i + 3] = 255;
}
function rect(x, y, w, h, c) { for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) px(i, j, c); }
function hl(x, y, w, c) { rect(x, y, w, 1, c); }
function vl(x, y, h, c) { rect(x, y, 1, h, c); }
function frame(x, y, w, h, c) { hl(x, y, w, c); hl(x, y + h - 1, w, c); vl(x, y, h, c); vl(x + w - 1, y, h, c); }
// rounded (r=1 or 2) filled box with optional border colour
function rbox(x, y, w, h, fill, border, r = 2) {
  rect(x, y, w, h, fill);
  if (border != null) frame(x, y, w, h, border);
  const cut = (cx, cy) => { px(cx, cy, under(cx, cy)); };
  // knock corners back to the caller-supplied background
  const bg = rbox.bg;
  const corners = r === 2
    ? [[0, 0], [1, 0], [0, 1]]
    : [[0, 0]];
  for (const [dx, dy] of corners) {
    px(x + dx, y + dy, bg); px(x + w - 1 - dx, y + dy, bg);
    px(x + dx, y + h - 1 - dy, bg); px(x + w - 1 - dx, y + h - 1 - dy, bg);
  }
  if (border != null && r === 2) {
    px(x + 1, y + 1, border); px(x + w - 2, y + 1, border);
    px(x + 1, y + h - 2, border); px(x + w - 2, y + h - 2, border);
  }
  function under() { return bg; }
}
function dither(x, y, w, h, a, b) { for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) px(i, j, (i + j) & 1 ? b : a); }

// ---------- text ----------
function glyph(f, cp) {
  let g = f.glyphs.get(cp);
  if (!g && f.fallback) return glyph(f.fallback, cp);
  return g || f.glyphs.get(0x3f);
}
function tw(f, s) { let w = 0; for (const ch of s) w += glyph(f, ch.codePointAt(0)).dw; return w; }
// y = top of line box. opts: scale, bold
function text(f, s, x, y, c, o = {}) {
  const sc = o.scale || 1;
  let pen = x;
  const base = y + f.base * sc;
  for (const ch of s) {
    const g = glyph(f, ch.codePointAt(0));
    for (let r = 0; r < g.h; r++) {
      const bits = g.rows[r];
      if (!bits) continue;
      for (let b = 0; b < g.w; b++) if ((bits >> b) & 1) {
        let gx = pen + (g.xoff + b) * sc; const gy = base - (g.yoff + g.h - r) * sc;
        if (o.italic) gx += Math.floor((base - gy) / o.italic);
        rect(gx, gy, sc, sc, c);
        if (o.bold) rect(gx + 1, gy, sc, sc, c);
      }
    }
    pen += (g.dw + (o.bold ? 1 : 0) + (o.track || 0)) * sc;
  }
  return pen - x;
}
const textR = (f, s, xr, y, c, o) => text(f, s, xr - tw(f, s), y, c, o);
const textC = (f, s, cx, y, c, o = {}) => text(f, s, cx - ((tw(f, s) * (o.scale || 1)) >> 1), y, c, o);
// span list: [[str, colour], ...]
function spans(f, list, x, y) { let p = x; for (const [s, c, o] of list) p += text(f, s, p, y, c, o); return p - x; }

// ---------- icons (8x8 / 16x16), digits index into a per-call colour map ----------
const ICON = {
  spark: ['...1....', '.1.1.1..', '..111...', '1111111.', '..111...', '.1.1.1..', '...1....', '........'],
  link: ['........', '.11..11.', '1..11..1', '1..11..1', '.11..11.', '........', '........', '........'],
  plug: ['..1..1..', '..1..1..', '.111111.', '.111111.', '..1111..', '...11...', '...11...', '........'],
  bars: ['......1.', '......1.', '....1.1.', '....1.1.', '..1.1.1.', '..1.1.1.', '1.1.1.1.', '........'],
  dot: ['........', '..11....', '.1111...', '.1111...', '..11....', '........', '........', '........'],
  file: ['11111...', '1...11..', '1...1.1.', '1...1111', '1.22..21', '1......1', '1.222..1', '11111111'],
  pencil: ['.....11.', '....1221', '...1221.', '..1221..', '.1221...', '1331....', '111.....', '........'],
  check: ['........', '......1.', '.....11.', '1...11..', '11.11...', '.111....', '..1.....', '........'],
  cross: ['........', '.1...1..', '..1.1...', '...1....', '..1.1...', '.1...1..', '........', '........'],
  gear: ['...11...', '.1.11.1.', '..1111..', '1111.111', '111.1111', '..1111..', '.1.11.1.', '...11...'],
  globe: ['..111...', '.1.1.1..', '1111111.', '1..1..1.', '1111111.', '.1.1.1..', '..111...', '........'],
  font: ['........', '.111....', '1...1...', '11111.11', '1...11..', '1...1.11', '......11', '........'],
  shield: ['.111111.', '.1....1.', '.1.11.1.', '.1.11.1.', '..1..1..', '..1..1..', '...11...', '........'],
  bolt: ['....11..', '...11...', '..11....', '.11111..', '...11...', '..11....', '.11.....', '........'],
  palette: ['..1111..', '.1....1.', '1.2.3..1', '1......1', '1.4..111', '.1...1..', '..111...', '........'],
  chip: ['.1.1.1..', '1111111.', '.1...1..', '11.2.11.', '.1...1..', '1111111.', '.1.1.1..', '........'],
  speaker: ['...1....', '..11..1.', '1111.1..', '1111.1.1', '1111.1..', '..11..1.', '...1....', '........'],
  arrowR: ['........', '..1.....', '..11....', '..111...', '..11....', '..1.....', '........', '........'],
  arrowL: ['........', '....1...', '...11...', '..111...', '...11...', '....1...', '........', '........'],
  user: ['..111...', '.11111..', '.11111..', '..111...', '........', '.11111..', '1111111.', '1111111.'],
  bot: ['...1....', '.11111..', '1.2.2.1.', '1.....1.', '.11111..', '..1.1...', '.11111..', '........'],
  term: ['11111111', '12222221', '1.1....1', '1..1...1', '1.1.33.1', '1......1', '11111111', '........'],
};
const ICON16 = {
  robot: [
    '.......11.......',
    '.......22.......',
    '...1111111111...',
    '..122222222221..',
    '..123333333321..',
    '.1123433334321.1',
    '.1123433334321.1',
    '..123333333321..',
    '..123335533321..',
    '..122222222221..',
    '...1111111111...',
    '....12222221....',
    '..112222222211..',
    '.12212222221221.',
    '.11.12222221.11.',
    '.....111111.....',
  ],
  person: [
    '.....111111.....',
    '....12222221....',
    '...1222222221...',
    '...1232222321...',
    '...1222222221...',
    '...1222442221...',
    '....12222221....',
    '.....111111.....',
    '...1155555511...',
    '..155555555551..',
    '.15555555555551.',
    '.15555555555551.',
    '.15555555555551.',
    '.11111111111111.',
    '................',
    '................',
  ],
  doc: [
    '..111111111.....',
    '..1222222211....',
    '..12222222121...',
    '..122222221111..',
    '..122222222221..',
    '..123333332221..',
    '..122222222221..',
    '..123333333321..',
    '..122222222221..',
    '..123333322221..',
    '..122222222221..',
    '..123333333321..',
    '..122222222221..',
    '..111111111111..',
    '................',
    '................',
  ],
};
function icon(name, x, y, map, set = ICON) {
  const rows = set[name];
  rows.forEach((row, j) => [...row].forEach((ch, i) => { if (ch !== '.') px(x + i, y + j, map[ch]); }));
}

// ---------- word/char wrap ----------
function wrap(f, s, maxw) {
  const out = []; let line = ''; let word = '';
  const flush = () => {
    if (tw(f, line + word) <= maxw) { line += word; }
    else { if (line.trim()) out.push(line.trimEnd()); line = word.trimStart(); }
    word = '';
  };
  for (const ch of s) {
    const cjk = ch.codePointAt(0) > 0x2e80;
    if (cjk) { flush(); word = ch; flush(); }
    else if (ch === ' ') { word += ch; flush(); }
    else word += ch;
  }
  flush(); if (line) out.push(line);
  return out;
}

// ---------- shared content ----------
const MODEL = 'qwen2.5-coder:7b';
const U1 = 'main.rs 읽고 parse() 좀 빠르게 고쳐줘';
const A1 = 'parse()가 줄마다 Vec를 새로 할당해요. Reuse one buffer — 直します。';

function save(name) {
  const used = new Set();
  for (let i = 0; i < W * H; i++) used.add((img[i * 4] << 16) | (img[i * 4 + 1] << 8) | img[i * 4 + 2]);
  writeFileSync(join(OUT, name + '.png'), encodePng({ width: W, height: H, rgba: img }));
  console.log(name.padEnd(22), 'colours used:', used.size);
  if (used.size > 16) throw new Error(name + ' exceeds 16 colours');
}

// =====================================================================
// Direction 1 — "Ember Term": terminal / IDE dark, agent-first
// =====================================================================
const D1 = ['#0E1014', '#161A20', '#20252D', '#2F3540', '#525A68', '#858E9C', '#C8CDD5', '#F3F4F6',
  '#E2784C', '#F5B08C', '#7DC48A', '#1F3426', '#E5707B', '#3B2228', '#7AA8E8', '#E6C36A'];
const d1 = { bg: 0, panel: 1, line: 2, edge: 3, dim2: 4, dim: 5, text: 6, hi: 7, acc: 8, acc2: 9, ok: 10, okbg: 11, err: 12, errbg: 13, info: 14, warn: 15 };

function d1Status(title) {
  const c = d1;
  rect(0, 0, W, 12, c.panel); hl(0, 12, W, c.line);
  icon('spark', 3, 2, { 1: c.acc });
  text(F.g7, title, 13, 1, c.hi);
  const tx = 13 + tw(F.g7, title) + 6;
  text(F.g7, '·', tx - 4, 1, c.dim2);
  text(F.g7, MODEL, tx + 2, 1, c.dim);
  icon('link', 205, 3, { 1: c.ok });
  icon('bars', 215, 2, { 1: c.text });
  text(F.g7, '●', 226, 1, c.ok);
}
function d1Hint(list) {
  const c = d1; let x = 4;
  for (const [k, label] of list) {
    const kw = tw(F.g7, k) + 4;
    rbox.bg = c.bg; rbox(x, 150, kw, 9, c.edge, null, 1);
    text(F.g7, k, x + 2, 150, c.hi);
    x += kw + 2; x += text(F.g7, label, x, 150, c.dim) + 7;
  }
}

function d1Boot() {
  const c = d1; begin(D1); rect(0, 0, W, H, c.bg);
  // subtle scanline texture on top band
  for (let y = 0; y < 64; y += 2) hl(0, y, W, c.panel);
  // logo
  icon('spark', 24, 26, { 1: c.acc }); icon('spark', 25, 26, { 1: c.acc });
  text(F.g11, 'llm', 38, 14, c.hi, { scale: 2 });
  text(F.g11, 'boy', 38 + tw(F.g11, 'llm') * 2 + 8, 14, c.acc, { scale: 2 });
  rect(38 + (tw(F.g11, 'llm') + tw(F.g11, 'boy')) * 2 + 12, 20, 8, 20, c.acc2); // block cursor
  text(F.g7, 'pocket agent · v1.0', 40, 44, c.dim);
  hl(16, 64, W - 32, c.edge);
  const rows = [
    ['ok', 'link', 'NORMAL_32 · 256 kbit/s'],
    ['ok', 'font', 'Galmuri 9 · 한글 / かな / 漢字'],
    ['ok', 'save', 'SRAM 32KB · 8 chats'],
    ['..', 'host', MODEL + ' via ollama'],
  ];
  rows.forEach(([st, k, v], i) => {
    const y = 72 + i * 11;
    const col = st === 'ok' ? c.ok : c.warn;
    text(F.m7, '[', 16, y, c.dim2); text(F.m7, st === 'ok' ? ' ok ' : ' .. ', 20, y, col); text(F.m7, ']', 36, y, c.dim2);
    text(F.m7, k, 46, y, c.text);
    text(F.g7, v, 76, y, c.dim);
  });
  // start prompt
  rbox.bg = c.bg; rbox(70, 124, 100, 15, c.panel, c.acc);
  icon('arrowR', 78, 128, { 1: c.acc });
  textC(F.g9, 'Press START', 124, 125, c.hi);
  text(F.g7, '안녕하세요 · こんにちは', 16, 147, c.dim2);
  textR(F.g7, 'open source', 224, 147, c.dim2);
  save('d1_boot');
}

function d1Chat() {
  const c = d1; begin(D1); rect(0, 0, W, H, c.bg);
  d1Status('CHAT');
  let y = 15;
  // user turn: highlighted strip, chevron gutter
  rect(0, y, W, 13, c.panel);
  text(F.g9, '›', 4, y, c.acc, { bold: true });
  text(F.g9, U1, 13, y, c.hi);
  y += 16;
  // tool call (done)
  icon('dot', 3, y + 1, { 1: c.ok });
  spans(F.g7, [['Read', c.hi, { bold: true }], ['(src/main.rs)', c.text]], 13, y);
  y += 9;
  text(F.g7, '└ 128 lines · 3.1 KB', 13, y, c.dim);
  y += 12;
  // assistant
  icon('dot', 3, y + 3, { 1: c.hi });
  for (const l of wrap(F.g9, A1, 222)) { text(F.g9, l, 13, y, c.text); y += 12; }
  y += 2;
  // approval card
  const cy = y, ch = 150 - 2 - cy - 12;
  rbox.bg = c.bg; rbox(3, cy, 234, 52, c.panel, c.acc);
  icon('pencil', 8, cy + 4, { 1: c.hi, 2: c.acc, 3: c.acc2 });
  spans(F.g7, [['Edit', c.hi, { bold: true }], ['  src/main.rs', c.text]], 19, cy + 3);
  textR(F.g7, '+3 −5', 231, cy + 3, c.dim);
  // diff lines
  rect(7, cy + 14, 226, 9, c.errbg); text(F.m7, '- let mut v = Vec::new();', 10, cy + 14, c.err);
  rect(7, cy + 23, 226, 9, c.okbg); text(F.m7, '+ buf.clear();', 10, cy + 23, c.ok);
  // buttons
  text(F.g7, 'Apply edit?', 8, cy + 38, c.text);
  rbox.bg = c.panel; rbox(118, cy + 37, 56, 12, c.acc, null);
  icon('check', 121, cy + 39, { 1: c.bg }); text(F.g7, 'A  Yes', 131, cy + 38, c.bg, { bold: false });
  rbox(178, cy + 37, 54, 12, c.edge, null);
  icon('cross', 181, cy + 39, { 1: c.text }); text(F.g7, 'B  No', 191, cy + 38, c.text);
  void ch;
  // input
  hl(0, 137, W, c.line);
  text(F.g9, '›', 4, 138, c.dim2);
  text(F.g9, '승인 대기 중…', 13, 138, c.dim2);
  rect(218, 140, 2, 8, c.warn); text(F.g7, '1', 223, 139, c.warn);
  d1Hint([['A', 'apply'], ['B', 'deny'], ['R', 'always'], ['↕', 'scroll']]);
  save('d1_chat');
}

function d1Settings() {
  const c = d1; begin(D1); rect(0, 0, W, H, c.bg);
  d1Status('SETTINGS');
  // left rail: section tabs
  rect(0, 13, 60, 135, c.panel); vl(60, 13, 135, c.line);
  const secs = [['chip', 'Model'], ['globe', 'Language'], ['palette', 'Display'], ['shield', 'Agent'], ['link', 'Link']];
  secs.forEach(([ic, s], i) => {
    const y = 17 + i * 16; const on = i === 0;
    if (on) { rect(0, y - 2, 60, 14, c.edge); vl(0, y - 2, 14, c.acc); }
    icon(ic, 5, y + 1, { 1: on ? c.acc : c.dim, 2: c.hi, 3: c.ok, 4: c.info });
    text(F.g7, s, 16, y, on ? c.hi : c.dim);
  });
  const rows = [
    ['Provider', 'ollama'], ['Model', MODEL], ['Temperature', '0.2'], ['Context', '8k'],
    ['Stream', 'On'], ['Language', '한국어'], ['Font size', 'Normal 9'], ['Theme', 'Ember'],
  ];
  rows.forEach(([k, v], i) => {
    const y = 16 + i * 16; const on = i === 1;
    if (on) { rbox.bg = c.bg; rbox(64, y - 2, 173, 15, c.line, c.acc); }
    text(F.g9, k, 69, y, on ? c.hi : c.text);
    if (on) { icon('arrowL', 138, y + 2, { 1: c.acc }); textR(F.g7, v, 226, y + 1, c.acc2); icon('arrowR', 228, y + 2, { 1: c.acc }); }
    else textR(F.g7, v, 230, y + 1, v === 'On' ? c.ok : c.dim);
    if (!on && i < rows.length - 1) hl(68, y + 13, 166, c.panel);
  });
  hl(0, 148, W, c.line);
  d1Hint([['↔', 'change'], ['L R', 'section'], ['B', 'back']]);
  save('d1_settings');
}

// =====================================================================
// Direction 2 — "Field Notebook": warm paper, ink, sticky notes
// =====================================================================
const D2 = ['#F2EBDA', '#E7DDC6', '#D6C8AA', '#B5A585', '#897B62', '#5A4F42', '#2C2620', '#FFFCF4',
  '#C4553B', '#EEC3B4', '#335B9C', '#CCDAEE', '#4C8A55', '#D2E5CC', '#E0AE3A', '#F7E6A2'];
const d2 = { paper: 0, shade: 1, rule: 2, edge: 3, dim: 4, mid: 5, ink: 6, white: 7, red: 8, redT: 9, blue: 10, blueT: 11, green: 12, greenT: 13, yel: 14, yelT: 15 };

function d2Tabs(active) {
  const c = d2;
  rect(0, 0, W, 13, c.shade); hl(0, 13, W, c.edge);
  const tabs = ['Chat', 'Agent', 'Files', 'Settings'];
  let x = 4;
  tabs.forEach((t) => {
    const w = tw(F.g7, t) + 12; const on = t === active;
    rbox.bg = c.shade;
    if (on) { rbox(x, 2, w, 13, c.paper, c.edge); hl(x + 1, 13, w - 2, c.paper); rect(x + 2, 2, w - 4, 2, c.red); }
    text(F.g7, t, x + 6, 3, on ? c.ink : c.dim);
    x += w + 2;
  });
  icon('plug', 200, 3, { 1: c.green });
  text(F.g7, 'ollama', 209, 3, c.mid);
}
function d2Hint(s) {
  const c = d2; hl(0, 148, W, c.rule); rect(0, 149, W, 11, c.shade);
  let x = 5;
  for (const [k, l] of s) {
    const kw = tw(F.g7, k) + 6; rbox.bg = c.shade; rbox(x, 150, kw, 9, c.white, c.edge, 1);
    text(F.g7, k, x + 3, 150, c.ink); x += kw + 3; x += text(F.g7, l, x, 150, c.mid) + 8;
  }
}

function d2Boot() {
  const c = d2; begin(D2); rect(0, 0, W, H, c.paper);
  // ruled paper + margin
  for (let y = 22; y < H; y += 12) hl(0, y, W, c.shade);
  vl(22, 0, H, c.redT);
  // binding holes
  for (let y = 14; y < H; y += 24) { rbox.bg = c.paper; rbox(6, y, 7, 7, c.rule, c.edge); }
  // label card
  rbox.bg = c.paper; rect(54, 30, 140, 72, c.edge); rbox(52, 28, 140, 72, c.white, c.ink);
  hl(56, 44, 132, c.redT); hl(56, 46, 132, c.redT);
  text(F.g7, 'NOTEBOOK  No.01', 60, 33, c.red);
  text(F.g11, 'LLM Boy', 60, 50, c.ink, { scale: 2 });
  text(F.g9, '포켓 속 작은 조수', 60, 80, c.mid);
  icon('pencil', 174, 82, { 1: c.ink, 2: c.yel, 3: c.red });
  // sticky note
  rect(158, 110, 66, 30, c.rule); rect(156, 108, 66, 30, c.yelT); rect(178, 105, 22, 6, c.blueT);
  text(F.g7, 'START を', 161, 112, c.ink);
  text(F.g7, '押してね!', 161, 123, c.ink);
  text(F.g7, 'linked · ' + MODEL, 30, 140, c.dim);
  icon('check', 30, 128, { 1: c.green }); text(F.g7, 'cable ok', 40, 127, c.green);
  save('d2_boot');
}

function d2Chat() {
  const c = d2; begin(D2); rect(0, 14, W, 134, c.paper);
  d2Tabs('Chat');
  // user bubble (right, blue ink on blue tint)
  let y = 18;
  const ul = wrap(F.g9, U1, 214);
  const uw = Math.max(...ul.map((l) => tw(F.g9, l))) + 10;
  rbox.bg = c.paper; rbox(234 - uw, y, uw, ul.length * 12 + 4, c.blueT, null);
  ul.forEach((l, i) => text(F.g9, l, 239 - uw, y + 2 + i * 12, c.blue));
  px(234, y + ul.length * 12 + 1, c.blueT); px(235, y + ul.length * 12 + 2, c.blueT);
  y += ul.length * 12 + 8;
  // tool chip (done)
  rbox(6, y, 126, 11, c.greenT, null, 1);
  icon('check', 9, y + 2, { 1: c.green });
  spans(F.g7, [['read ', c.green], ['src/main.rs', c.ink], [' · 128L', c.dim]], 19, y + 1);
  y += 15;
  // assistant: no bubble, ink with left pencil rule
  const al = wrap(F.g9, A1, 220);
  vl(6, y, al.length * 12, c.edge);
  al.forEach((l, i) => text(F.g9, l, 12, y + i * 12, c.ink));
  y += al.length * 12 + 4;
  // approval sticky note
  rect(9, y + 2, 228, 49, c.rule);
  rect(6, y, 228, 49, c.yelT);
  rect(104, y - 3, 28, 6, c.blueT);
  icon('pencil', 11, y + 4, { 1: c.ink, 2: c.yel, 3: c.red });
  spans(F.g7, [['수정 제안 ', c.red], ['src/main.rs', c.ink], ['  +3 −5', c.dim]], 22, y + 3);
  text(F.m7, '- let mut v = Vec::new();', 12, y + 14, c.red);
  text(F.m7, '+ buf.clear();', 12, y + 23, c.green);
  // stamp buttons
  rbox.bg = c.yelT;
  rbox(92, y + 34, 68, 12, c.red, null); text(F.g7, 'A  적용하기', 100, y + 35, c.white);
  rbox(164, y + 34, 64, 12, c.white, c.edge); text(F.g7, 'B  그만두기', 171, y + 35, c.mid);
  text(F.g7, '적용할까요?', 12, y + 35, c.ink);
  d2Hint([['A', '적용'], ['B', '거절'], ['R', '항상 허용']]);
  save('d2_chat');
}

function d2Settings() {
  const c = d2; begin(D2); rect(0, 14, W, 134, c.paper);
  d2Tabs('Settings');
  text(F.g9, '설정', 10, 18, c.ink, { bold: true }); text(F.g7, 'preferences · 設定', 40, 20, c.dim);
  hl(10, 31, 220, c.ink);
  const rows = [
    ['globe', '언어', 'seg', ['한', 'EN', '日'], 0],
    ['font', '글자 크기', 'seg', ['7', '9', '11'], 1],
    ['palette', '종이', 'seg', ['크림', '회색', '밤'], 0],
    ['shield', '편집 전에 묻기', 'chk', true],
    ['speaker', '효과음', 'chk', false],
    ['chip', '모델', 'val', MODEL],
  ];
  rows.forEach(([ic, k, kind, v, sel], i) => {
    const y = 36 + i * 18; const on = i === 1;
    if (on) { rect(4, y - 3, 232, 17, c.yelT); vl(4, y - 3, 17, c.yel); }
    icon(ic, 10, y + 1, { 1: c.mid, 2: c.red, 3: c.blue, 4: c.green });
    text(F.g9, k, 22, y, c.ink);
    if (kind === 'seg') {
      let x = 230; const ws = v.map((s) => tw(F.g7, s) + 10);
      x -= ws.reduce((a, b) => a + b, 0);
      v.forEach((s, j) => {
        const w = ws[j]; const act = j === sel;
        rect(x, y, w, 11, act ? c.ink : c.white); frame(x, y, w, 11, c.ink);
        text(F.g7, s, x + 5, y + 1, act ? c.white : c.mid); x += w - 1;
      });
    } else if (kind === 'chk') {
      rect(219, y, 11, 11, c.white); frame(219, y, 11, 11, c.ink);
      if (v) icon('check', 221, y + 2, { 1: c.red });
    } else textR(F.g7, v, 230, y + 1, c.blue);
    hl(22, y + 14, 208, c.rule);
  });
  d2Hint([['↔', '바꾸기'], ['↕', '이동'], ['B', '닫기']]);
  save('d2_settings');
}

// =====================================================================
// Direction 3 — "Pocket OS": chunky framed windows, bevels, icons
// =====================================================================
const D3 = ['#141833', '#26336E', '#3A56B5', '#7393F2', '#F3EFE4', '#D9D1BE', '#A0977F', '#4B4535',
  '#17140F', '#FFFFFF', '#F4B53F', '#E5683B', '#55B26A', '#D8485A', '#8AD5EA', '#B98DE2'];
const d3 = { deep: 0, navy: 1, blue: 2, sky: 3, face: 4, shade: 5, bev: 6, dark: 7, ink: 8, white: 9, amber: 10, orange: 11, green: 12, red: 13, cyan: 14, purple: 15 };

function d3Desk() { const c = d3; rect(0, 0, W, H, c.navy); for (let y = 0; y < H; y += 4) for (let x = (y / 4) % 2 ? 2 : 0; x < W; x += 4) px(x, y, c.deep); }
function bevel(x, y, w, h, up = true) {
  const c = d3; rect(x, y, w, h, c.face);
  hl(x, y, w, up ? c.white : c.bev); vl(x, y, h, up ? c.white : c.bev);
  hl(x, y + h - 1, w, up ? c.bev : c.white); vl(x + w - 1, y, h, up ? c.bev : c.white);
}
function win(x, y, w, h, title, ic) {
  const c = d3;
  rect(x + 2, y + 2, w, h, c.deep); // drop shadow
  rect(x, y, w, h, c.ink);
  bevel(x + 1, y + 1, w - 2, h - 2);
  // title bar: 2-tone band
  rect(x + 2, y + 2, w - 4, 11, c.blue); hl(x + 2, y + 2, w - 4, c.sky); hl(x + 2, y + 12, w - 4, c.navy);
  if (ic) icon(ic, x + 4, y + 4, { 1: c.white, 2: c.amber, 3: c.amber, 4: c.cyan });
  text(F.g7, title, x + (ic ? 14 : 5), y + 3, c.white, { bold: true });
  // close box
  const bx = x + w - 13; bevel(bx, y + 3, 9, 9); icon('cross', bx + 1, y + 4, { 1: c.ink });
  return { x: x + 3, y: y + 15, w: w - 6, h: h - 18 };
}
function btn(x, y, w, label, key, primary) {
  const c = d3; rect(x, y, w, 14, c.ink);
  const ix = x + 1, iy = y + 1, iw = w - 2;
  rect(ix, iy, iw, 12, primary ? c.amber : c.face);
  hl(ix, iy, iw, c.white); hl(ix, iy + 11, iw, primary ? c.orange : c.bev); vl(ix + iw - 1, iy, 12, primary ? c.orange : c.bev);
  // key cap circle
  rect(ix + 3, iy + 2, 9, 8, primary ? c.ink : c.dark); px(ix + 3, iy + 2, primary ? c.amber : c.face); px(ix + 11, iy + 2, primary ? c.amber : c.face); px(ix + 3, iy + 9, primary ? c.amber : c.face); px(ix + 11, iy + 9, primary ? c.amber : c.face);
  text(F.g7, key, ix + 5, iy + 1, c.white);
  text(F.g7, label, ix + 15, iy + 2, c.ink, { bold: primary });
}
function d3Taskbar(items) {
  const c = d3; rect(0, 148, W, 12, c.face); hl(0, 148, W, c.white); hl(0, 147, W, c.ink);
  let x = 3;
  for (const [k, l] of items) {
    rect(x, 149, tw(F.g7, k) + 4, 10, c.dark); text(F.g7, k, x + 2, 149, c.white);
    x += tw(F.g7, k) + 6; x += text(F.g7, l, x, 149, c.ink) + 6;
  }
  bevel(196, 150, 42, 9, false);
  icon('link', 198, 150, { 1: c.green }); text(F.g7, '12:04', 208, 149, c.ink);
}

function d3Boot() {
  const c = d3; begin(D3); d3Desk();
  // sun-ray floor
  for (let y = 112; y < 148; y++) hl(0, y, W, (y - 112) % 6 < 3 ? c.blue : c.navy);
  hl(0, 112, W, c.sky);
  // mascot
  ICON16.robot.forEach((row, j) => [...row].forEach((ch, i) => { if (ch !== '.') rect(14 + i * 2, 80 + j * 2, 2, 2, { 1: c.ink, 2: c.face, 3: c.cyan, 4: c.ink, 5: c.orange }[ch]); }));
  // logo: original extra-bold italic wordmark + upright ADVANCE
  const L1 = { scale: 2, bold: true, italic: 3 };
  const heavy = (x, y, col) => { for (const dx of [0, 1, 2]) text(F.g11, 'LLM BOY', x + dx, y, col, L1); };
  for (const [dx, dy] of [[-1,0],[1,0],[0,-1],[0,1],[-1,-1],[1,1],[1,-1],[-1,1]]) heavy(50 + dx, 14 + dy, c.navy);
  heavy(52, 17, c.deep);
  heavy(50, 14, c.white);
  rect(52, 46, 156, 2, c.orange);
  for (const dx of [0, 1]) text(F.g9, 'ADVANCE', 52 + dx, 52, c.white, { bold: true, track: 2 });
  text(F.g7, 'chat · agent · 한/日/EN', 132, 54, c.sky);
  // start window
  const r = win(60, 76, 150, 52, 'WELCOME', 'spark');
  text(F.g9, '시작하려면', r.x + 4, r.y + 1, c.ink);
  btn(r.x + 4, r.y + 17, 74, 'START', '▶', true);
  btn(r.x + 82, r.y + 17, 60, 'MENU', '≡', false);
  d3Taskbar([['ST', 'start'], ['SE', 'menu']]);
  save('d3_boot');
}

function d3Chat() {
  const c = d3; begin(D3); d3Desk();
  const r = win(0, 0, W, 147, 'CHAT · ' + MODEL, 'spark');
  rect(r.x, r.y, r.w, r.h, c.white); frame(r.x, r.y, r.w, r.h, c.bev);
  let y = r.y + 3;
  // user row: avatar right
  icon('person', 216, y, { 1: c.ink, 2: c.amber, 3: c.ink, 4: c.orange, 5: c.blue }, ICON16);
  const uw = tw(F.g9, U1) + 10;
  rect(212 - uw, y + 1, uw, 14, c.sky); frame(212 - uw, y + 1, uw, 14, c.blue); px(212 - uw, y + 1, c.white); px(211, y + 1, c.white);
  text(F.g9, U1, 217 - uw, y + 2, c.ink);
  y += 19;
  // assistant row: avatar left
  icon('robot', 5, y, { 1: c.ink, 2: c.face, 3: c.cyan, 4: c.ink, 5: c.orange }, ICON16);
  // tool card mini-window
  rect(24, y, 120, 13, c.face); frame(24, y, 120, 13, c.ink);
  icon('file', 27, y + 3, { 1: c.ink, 2: c.blue });
  spans(F.g7, [['READ', c.blue, { bold: true }], [' src/main.rs', c.ink]], 37, y + 2);
  icon('check', 133, y + 3, { 1: c.green });
  y += 16;
  const al = wrap(F.g9, A1, 206);
  rect(24, y, 212, al.length * 12 + 4, c.face); frame(24, y, 212, al.length * 12 + 4, c.bev);
  al.forEach((l, i) => text(F.g9, l, 29, y + 2 + i * 12, c.ink));
  y += al.length * 12 + 7;
  // approval dialog window
  const d = win(10, y, 224, 147 - 4 - y, 'APPROVE EDIT?', 'pencil');
  rect(d.x + 1, d.y, d.w - 2, 20, c.white); frame(d.x + 1, d.y, d.w - 2, 20, c.bev);
  text(F.m7, '- let mut v = Vec::new();', d.x + 4, d.y, c.red);
  text(F.m7, '+ buf.clear();', d.x + 4, d.y + 9, c.green);
  textR(F.g7, 'main.rs +3 −5', d.x + d.w - 4, d.y + 9, c.bev);
  btn(d.x + 1, d.y + 22, 66, 'YES', 'A', true);
  btn(d.x + 70, d.y + 22, 60, 'NO', 'B', false);
  text(F.g7, 'R 길게=항상', d.x + 136, d.y + 25, c.dark);
  d3Taskbar([['A', 'yes'], ['B', 'no'], ['R', 'always']]);
  save('d3_chat');
}

function d3Settings() {
  const c = d3; begin(D3); d3Desk();
  const r = win(0, 0, W, 147, 'SETTINGS', 'gear');
  // icon grid on the left (control-panel feel)
  const tiles = [['chip', 'Model'], ['globe', 'Lang'], ['palette', 'Theme'], ['shield', 'Agent'], ['link', 'Link'], ['speaker', 'Sound']];
  tiles.forEach(([ic, l], i) => {
    const x = r.x + 3 + (i % 2) * 38, y = r.y + 3 + Math.floor(i / 2) * 32; const on = i === 3;
    if (on) { rect(x, y, 36, 30, c.blue); frame(x, y, 36, 30, c.navy); } else bevel(x, y, 36, 30);
    rect(x + 10, y + 3, 16, 14, on ? c.navy : c.shade);
    icon(ic, x + 14, y + 6, { 1: on ? c.amber : c.dark, 2: c.red, 3: c.green, 4: c.blue });
    textC(F.g7, l, x + 18, y + 19, on ? c.white : c.ink);
  });
  // detail panel
  const px0 = r.x + 82, pw = r.w - 84;
  bevel(px0, r.y + 3, pw, 118, false);
  text(F.g9, 'Agent', px0 + 6, r.y + 6, c.ink, { bold: true });
  icon('shield', px0 + pw - 14, r.y + 8, { 1: c.blue });
  hl(px0 + 4, r.y + 19, pw - 8, c.bev);
  const opts = [['Ask before edit', true], ['Ask before run', true], ['Read without asking', true], ['Outside workspace', false]];
  opts.forEach(([l, on], i) => {
    const y = r.y + 24 + i * 15; const sel = i === 1;
    if (sel) rect(px0 + 3, y - 2, pw - 6, 14, c.sky);
    text(F.g7, l, px0 + 7, y, c.ink);
    // toggle switch
    const tx = px0 + pw - 28; rect(tx, y, 22, 9, on ? c.green : c.bev); frame(tx, y, 22, 9, c.ink);
    rect(on ? tx + 12 : tx + 1, y + 1, 9, 7, c.white); hl(on ? tx + 12 : tx + 1, y + 7, 9, c.shade);
  });
  text(F.g7, 'Risk', px0 + 7, r.y + 88, c.dark);
  ['LOW', 'MID', 'HIGH'].forEach((s, i) => { const col = [c.green, c.amber, c.red][i]; rect(px0 + 34 + i * 34, r.y + 88, 30, 10, col); frame(px0 + 34 + i * 34, r.y + 88, 30, 10, c.ink); textC(F.g7, s, px0 + 49 + i * 34, r.y + 88, i === 1 ? c.ink : c.white); });
  text(F.g7, '높은 위험은 R 길게 눌러 확정', px0 + 7, r.y + 104, c.dark);
  d3Taskbar([['↕', 'pick'], ['A', 'toggle'], ['B', 'back']]);
  save('d3_settings');
}

// chip: small rounded label. kind: fill/text colours
function chip(x, y, label, fill, ink, bg) {
  const w = tw(F.g7, label) + 6; rbox.bg = bg; rbox(x, y, w, 10, fill, null, 1);
  text(F.g7, label, x + 3, y, ink); return w;
}

function d3Models() {
  const c = d3; begin(D3); d3Desk();
  const r = win(0, 0, W, 147, 'MODELS', 'chip');
  rect(r.x, r.y, r.w, r.h, c.face);
  // group tabs with L / R shoulder caps
  const tabY = r.y + 2;
  const cap = (x, k) => { rect(x, tabY + 1, 11, 10, c.dark); text(F.g7, k, x + 3, tabY + 1, c.white); };
  cap(r.x + 3, 'L'); cap(r.x + r.w - 14, 'R');
  [['LOCAL', 'plug', true], ['CLOUD', 'globe', false]].forEach(([l, ic, on], i) => {
    const x = r.x + 18 + i * 98, w = 96;
    if (on) { rect(x, tabY, w, 13, c.blue); frame(x, tabY, w, 13, c.navy); hl(x + 1, tabY + 1, w - 2, c.sky); }
    else bevel(x, tabY, w, 13);
    icon(ic, x + 30, tabY + 3, { 1: on ? c.amber : c.dark });
    text(F.g7, l, x + 41, tabY + 2, on ? c.white : c.dark, { bold: on });
  });
  // provider card (sunken)
  const py = r.y + 18;
  bevel(r.x + 3, py, r.w - 6, 92, false);
  rect(r.x + 5, py + 2, r.w - 10, 14, c.shade);
  icon('term', r.x + 8, py + 5, { 1: c.ink, 2: c.white, 3: c.green });
  text(F.g9, 'oMLX', r.x + 19, py + 3, c.ink, { bold: true });
  text(F.g7, '127.0.0.1:8000', r.x + 48, py + 4, c.dark);
  let cx = r.x + r.w - 8;
  cx -= tw(F.g7, '● online') + 6; chip(cx, py + 4, '● online', c.green, c.white, c.shade);
  cx -= tw(F.g7, 'local') + 9; chip(cx, py + 4, 'local', c.cyan, c.ink, c.shade);
  const models = [['Qwen2.5-Coder-3B', '3B · 4bit', true, false], ['Qwen3.5-9B', '9B · 4bit', false, true], ['gemma-4-e4b', 'e4b · 4bit', false, false]];
  models.forEach(([n, meta, cur, sel], i) => {
    const y = py + 19 + i * 17;
    if (sel) { rbox.bg = c.face; rbox(r.x + 6, y - 1, r.w - 12, 16, c.sky, c.blue); icon('arrowR', r.x + 8, y + 3, { 1: c.ink }); }
    // radio
    const rx = r.x + 18; rbox.bg = sel ? c.sky : c.face; rbox(rx, y + 3, 9, 9, c.white, c.ink, 2);
    if (cur) rect(rx + 3, y + 6, 3, 3, c.blue);
    text(F.g9, n, r.x + 32, y + 1, c.ink, { bold: cur });
    textR(F.g7, meta, r.x + r.w - (cur ? 46 : 10), y + 3, sel ? c.navy : c.dark);
    if (cur) chip(r.x + r.w - 42, y + 3, '사용중', c.amber, c.ink, sel ? c.sky : c.face);
  });
  // second provider: offline, collapsed
  const oy = py + 72;
  hl(r.x + 6, oy - 2, r.w - 12, c.bev);
  icon('term', r.x + 8, oy + 3, { 1: c.bev, 2: c.face, 3: c.bev });
  text(F.g9, 'Ollama', r.x + 19, oy + 1, c.bev);
  text(F.g7, ':11434', r.x + 58, oy + 2, c.bev);
  chip(r.x + r.w - 8 - tw(F.g7, 'offline') - 6, oy + 2, 'offline', c.bev, c.face, c.face);
  // footer: cloud teaser + rescan
  const fy = r.y + 113;
  text(F.g7, 'CLOUD', r.x + 5, fy + 2, c.dark, { bold: true });
  let fx = r.x + 38;
  fx += chip(fx, fy + 2, 'Anthropic', c.purple, c.white, c.face) + 3;
  fx += chip(fx, fy + 2, 'OpenAI', c.bev, c.face, c.face) + 3;
  text(F.g7, '키 필요', fx + 1, fy + 2, c.bev);
  btn(r.x + r.w - 56, fy, 54, 'SCAN', 'Y', false);
  d3Taskbar([['↕', 'pick'], ['A', 'use'], ['L/R', 'group']]);
  save('d3_models');
}

function d3Osk() {
  const c = d3; begin(D3); d3Desk();
  const r = win(0, 0, W, 147, 'CHAT · Qwen2.5-Coder-3B', 'spark');
  rect(r.x, r.y, r.w, r.h, c.white); frame(r.x, r.y, r.w, r.h, c.bev);
  let y = r.y + 2;
  // assistant bubble (compact, chat is pushed up by the keyboard)
  icon('bot', 6, y + 3, { 1: c.ink, 2: c.cyan });
  const a = 'parse() 고쳤어요. 더 할 일 있나요?';
  rect(17, y, tw(F.g9, a) + 10, 14, c.face); frame(17, y, tw(F.g9, a) + 10, 14, c.bev);
  text(F.g9, a, 22, y + 1, c.ink);
  y += 17;
  // input field with preedit
  rect(r.x + 2, y, r.w - 4, 16, c.white); frame(r.x + 2, y, r.w - 4, 16, c.ink); hl(r.x + 3, y + 1, r.w - 6, c.shade);
  icon('pencil', r.x + 6, y + 4, { 1: c.ink, 2: c.amber, 3: c.orange });
  let ix = r.x + 17 + text(F.g9, '테스트도 추가', r.x + 17, y + 2, c.ink);
  // preedit block: highlighted + underline
  const pre = '해';
  rect(ix, y + 2, tw(F.g9, pre) + 2, 12, c.amber); text(F.g9, pre, ix + 1, y + 2, c.ink); hl(ix, y + 14, tw(F.g9, pre) + 2, c.orange);
  ix += tw(F.g9, pre) + 2; vl(ix + 1, y + 3, 11, c.blue);
  textR(F.g7, '14/256', r.x + r.w - 6, y + 4, c.bev);
  // keyboard panel
  const ky = y + 23, kx = 2, kw = 236;
  rect(kx, ky, kw, 147 - ky - 1, c.face); hl(kx, ky, kw, c.ink); hl(kx, ky + 1, kw, c.white);
  // layer tabs
  const tabs = ['EN', '한', 'かな', '123'];
  tabs.forEach((t, i) => {
    const x = kx + 3 + i * 34, on = i === 1;
    if (on) { rbox.bg = c.face; rbox(x, ky + 3, 32, 11, c.blue, c.navy, 1); text(F.g7, t, x + 16 - (tw(F.g7, t) >> 1), ky + 4, c.white, { bold: true }); }
    else { bevel(x, ky + 3, 32, 11); textC(F.g7, t, x + 16, ky + 4, c.dark); }
  });
  text(F.g7, 'SE 레이어', kx + 142, ky + 4, c.dark);
  textR(F.g7, '두벌식', kx + kw - 4, ky + 4, c.bev);
  // keys
  const rows = [['ㅂ','ㅈ','ㄷ','ㄱ','ㅅ','ㅛ','ㅕ','ㅑ','ㅐ','ㅔ'], ['ㅁ','ㄴ','ㅇ','ㄹ','ㅎ','ㅗ','ㅓ','ㅏ','ㅣ'], ['⇧','ㅋ','ㅌ','ㅊ','ㅍ','ㅠ','ㅜ','ㅡ','←']];
  const KW = 22, KH = 14, P = 23;
  const key = (x, yy, w, l, o = {}) => {
    rect(x, yy, w, KH, c.ink);
    const fill = o.sel ? c.amber : o.mod ? c.shade : c.white;
    rect(x + 1, yy + 1, w - 2, KH - 2, fill); hl(x + 1, yy + KH - 2, w - 2, o.sel ? c.orange : c.bev);
    px(x, yy, c.face); px(x + w - 1, yy, c.face); px(x, yy + KH - 1, c.face); px(x + w - 1, yy + KH - 1, c.face);
    const f = /[ㄱ-ㆎ]/.test(l) ? F.g9 : F.g7;
    textC(f, l, x + (w >> 1), yy + (f === F.g9 ? 0 : 2), c.ink, { bold: !!o.sel && f === F.g7 });
  };
  rows.forEach((row, j) => {
    const yy = ky + 17 + j * 15;
    const off = kx + 3 + Math.floor((10 - row.length) * P / 2);
    row.forEach((l, i) => key(off + i * P, yy, KW, l, { sel: j === 1 && i === 4, mod: l === '⇧' || l === '←' }));
  });
  const by = ky + 17 + 45;
  key(kx + 3, by, 45, '한/EN', { mod: true });
  key(kx + 49, by, 114, 'space', {});
  key(kx + 164, by, 30, '.,?', { mod: true });
  key(kx + 195, by, 38, '↵ 보내기', { sel: false, mod: true });
  d3Taskbar([['A', 'type'], ['B', 'del'], ['ST', 'send']]);
  save('d3_osk');
}

const ALL = { d1Boot, d1Chat, d1Settings, d2Boot, d2Chat, d2Settings, d3Boot, d3Chat, d3Settings, d3Models, d3Osk };
// `node render.mjs d3Models d3Osk` renders only the named screens.
const pick = process.argv.slice(2);
for (const [n, fn] of Object.entries(ALL)) if (!pick.length || pick.includes(n)) fn();
