// fontconv core: BDF -> in-memory model -> generated file contents.
// Contract: docs/m1/contracts.md section 3 (spec 5.4-5.9, 11.5).
// Deterministic: no timestamps, no absolute paths, LF, ASCII-only C.
import { createHash } from 'node:crypto';
import { join } from 'node:path';
import { parseBdf } from './bdf.js';

export const FONT_ID = 'galmuri-2.40.4';
export const GENERATOR = 'fontconv/1';
export const DEFAULT_FLAGS = { hangul: 'full', kanji: 'jis0208', kana: 'on', pack: 'cell', mono_cjk: 'fallback' };

// LineBreakClass (rom/src/text/font.h)
export const LBC = { LATIN: 0, SPACE: 1, HANGUL: 2, CJK: 3, PUNCT: 4, SYMBOL: 5 };

// Body cut targets (contracts 3.4). cell_h is asserted >= measured core extent.
const BODY_CUTS = [
  { id: 0, key: 'G7', lower: 'g7', name: 'galmuri7', file: 'Galmuri7.bdf', cell_w: 8, cell_h: 10, line_px: 10, tofu: [4, 6, 5] },
  { id: 1, key: 'G9', lower: 'g9', name: 'galmuri9', file: 'Galmuri9.bdf', cell_w: 16, cell_h: 12, line_px: 12, tofu: [5, 7, 6] },
  { id: 2, key: 'G11', lower: 'g11', name: 'galmuri11', file: 'Galmuri11.bdf', cell_w: 16, cell_h: 13, line_px: 14, tofu: [6, 8, 7] },
];
const MONO_CUTS = [
  { id: 3, key: 'MONO7', lower: 'mono7', name: 'galmurimono7', file: 'GalmuriMono7.bdf', line_px: 10, pair_cut: 0 },
  { id: 4, key: 'MONO9', lower: 'mono9', name: 'galmurimono9', file: 'GalmuriMono9.bdf', line_px: 10, pair_cut: 1 },
];

// Target ranges (contracts 3.1).
const RANGES = {
  R1: [[0x20, 0x7e]],
  R2: [[0xa0, 0xff]],
  R3: [[0x2010, 0x205e]],
  R4: [[0x2190, 0x21ff], [0x2200, 0x22ff], [0x2500, 0x257f], [0x2580, 0x259f], [0x25a0, 0x25ff], [0x2600, 0x26ff]],
  R5: [[0x391, 0x3c9], [0x401, 0x451]],
  R6: [[0x3000, 0x303f]],
  R7: [[0x3041, 0x3096], [0x3099, 0x309f]],
  R8: [[0x30a0, 0x30ff]],
  R9: [[0x3131, 0x3163]],
  R10: [[0xac00, 0xd7a3]],
  R11: [[0x4e00, 0x9fff]],
  R12: [[0xff01, 0xff5e], [0xffe0, 0xffe6]],
};
const RUN_RANGES = ['R2', 'R3', 'R4', 'R5', 'R6', 'R7', 'R8', 'R9', 'R12'];
// Minimums. `assert: true` fails the build; others only drive the scripts bit / report.
const RANGE_MIN = {
  R1: { min: 95, assert: true }, R2: { min: 96 }, R3: { min: 40 }, R4: { min: 128, assert: true, note: 'box U+2500-257F' },
  R5: { min: 114 }, R6: { min: 1, assert: true, note: 'U+3013 required' }, R7: { min: 87, assert: true },
  R8: { min: 90, assert: true }, R9: { min: 51, assert: true }, R10: { min: 11172, assert: true },
  R11: { min: 6355, assert: true }, R12: { min: 101, assert: true },
};

// Kinsoku (spec 5.9 / contracts 3.5).
const NO_START = '、。，．・：；？！゛゜ーヽヾゝゞ々〻ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ）」』】〕〉》］｝”’〜…‥' + ')]},.!?:;%';
const NO_END = '（「『【〔〈《［｛“‘' + '([{';

const inRanges = (cp, rs) => rs.some(([a, b]) => cp >= a && cp <= b);
const hex = (cp) => 'U+' + cp.toString(16).toUpperCase().padStart(4, '0');
const range = (a, b) => { const o = []; for (let c = a; c <= b; c++) o.push(c); return o; };
const rangeCps = (key) => RANGES[key].flatMap(([a, b]) => range(a, b));

// JIS X 0208 kanji rows 16-84 derived offline via Node ICU (EUC-JP: 0xA0+row, 0xA0+col).
export function jisKanji() {
  const dec = new TextDecoder('euc-jp');
  const level1 = [], level2 = [];
  const seen = new Set();
  for (let row = 16; row <= 84; row++) {
    for (let col = 1; col <= 94; col++) {
      const s = dec.decode(new Uint8Array([0xa0 + row, 0xa0 + col]));
      const cp = s.codePointAt(0);
      if ([...s].length !== 1 || cp === 0xfffd || cp < 0x4e00 || cp > 0x9fff || seen.has(cp)) continue;
      seen.add(cp);
      (row <= 47 ? level1 : level2).push(cp);
    }
  }
  return { level1, level2, all: [...level1, ...level2] };
}

function mode(values) {
  const m = new Map();
  for (const v of values) m.set(v, (m.get(v) || 0) + 1);
  let best = null, bc = -1;
  for (const [v, c] of [...m].sort((a, b) => a[0] - b[0])) if (c > bc) { best = v; bc = c; }
  return best;
}

// Ink extent over a set of glyphs.
function extent(glyphs, cps) {
  let asc = 0, desc = 0, maxW = 0, maxX1 = 0, minX0 = 0;
  for (const cp of cps) {
    const g = glyphs.get(cp);
    if (!g || !g.ink) continue;
    asc = Math.max(asc, g.ink.asc); desc = Math.max(desc, g.ink.desc);
    maxW = Math.max(maxW, g.ink.x1 - g.ink.x0); maxX1 = Math.max(maxX1, g.ink.x1); minX0 = Math.min(minX0, g.ink.x0);
  }
  return { asc, desc, maxW, maxX1, minX0 };
}

// Horizontal eligibility of a glyph for a cell width.
function fitsH(g, cellW) {
  if (!g) return 'missing';
  if (g.dw <= 0) return 'zero advance (combining)';
  if (!g.ink) return null;
  // Negative x offset (e.g. U+FF3F, U+FFE3 overlap the previous cell by 1px): the pixels
  // left of the pen are clipped by placeGlyph() and listed in the report (contracts 3.4 note).
  if (g.ink.x1 > cellW) return `ink x1 ${g.ink.x1} > cell_w ${cellW}`;
  return null;
}

// Rasterize glyph into a cell: rows[cell_h] of bit masks (bit 0 = pen x). Returns clipped pixel count.
function placeGlyph(g, cell, baseline, cellH) {
  let clipped = 0;
  for (let r = 0; r < g.h; r++) {
    const bits = g.rows[r];
    if (!bits) continue;
    const y = baseline - g.yoff - g.h + r;
    const shifted = g.xoff >= 0 ? (bits << g.xoff) >>> 0 : bits >>> -g.xoff;
    if (y < 0 || y >= cellH) { clipped += popcount(bits); continue; }
    if (g.xoff < 0) clipped += popcount(bits) - popcount(shifted);
    cell[y] = (cell[y] | shifted) >>> 0;
  }
  return clipped;
}
function popcount(v) { let c = 0; while (v) { v &= v - 1; c++; } return c; }

function clipCost(glyphs, cps, baseline, cellH) {
  let px = 0, n = 0;
  for (const cp of cps) {
    const g = glyphs.get(cp);
    if (!g || !g.ink) continue;
    const top = baseline - g.ink.asc, bot = baseline + g.ink.desc - 1;
    if (top < 0 || bot >= cellH) {
      n++;
      for (let r = 0; r < g.h; r++) {
        const y = baseline - g.yoff - g.h + r;
        if (y < 0 || y >= cellH) px += popcount(g.rows[r]);
      }
    }
  }
  return { px, n };
}

// Choose baseline: core set must fit; minimize clipped pixels of the whole set; tie -> centered core.
function chooseBaseline(glyphs, coreCps, allCps, cellH, label, fail) {
  const core = extent(glyphs, coreCps);
  const lo = core.asc, hi = cellH - core.desc;
  if (lo > hi) { fail(`${label}: cell_h ${cellH} < measured core extent ${core.asc + core.desc} (asc ${core.asc}, desc ${core.desc})`); return { baseline: lo, core }; }
  let best = null;
  for (let b = lo; b <= hi; b++) {
    const c = clipCost(glyphs, allCps, b, cellH);
    const centerErr = Math.abs((b - core.asc) - (cellH - b - core.desc));
    const key = [c.px, centerErr, -b];
    if (!best || key[0] < best.key[0] || (key[0] === best.key[0] && (key[1] < best.key[1] || (key[1] === best.key[1] && key[2] < best.key[2])))) best = { b, key };
  }
  return { baseline: best.b, core };
}

function tofuCell(w, h, baseline, cellH) {
  const cell = new Uint32Array(cellH);
  const full = (1 << w) - 1, edge = 1 | (1 << (w - 1));
  for (let i = 0; i < h; i++) {
    const y = baseline - h + i;
    if (y >= 0 && y < cellH) cell[y] = (i === 0 || i === h - 1) ? full : edge;
  }
  return cell;
}

function packCells(cells, rowBytes) {
  const cellH = cells[0].length;
  const out = new Uint8Array(cells.length * cellH * rowBytes);
  let o = 0;
  for (const cell of cells) for (let y = 0; y < cellH; y++) {
    out[o++] = cell[y] & 0xff;
    if (rowBytes === 2) out[o++] = (cell[y] >> 8) & 0xff;
  }
  return out;
}

// ---------------------------------------------------------------------------
export function build(repoRoot, flags = DEFAULT_FLAGS) {
  const errors = [], warnings = [], asserts = [];
  const fail = (m) => errors.push(m);
  const check = (name, ok) => { asserts.push({ name, ok: !!ok }); if (!ok) fail(`assert failed: ${name}`); return ok; };

  for (const [k, v] of Object.entries(DEFAULT_FLAGS)) {
    if (flags[k] !== v) throw new Error(`--${k.replace('_', '-')}=${flags[k]} unsupported in M1 (only ${v})`);
  }

  const fontDir = join(repoRoot, 'fonts', 'galmuri');
  const body = BODY_CUTS.map((c) => ({ ...c, ...parseBdf(join(fontDir, c.file)) }));
  const mono = MONO_CUTS.map((c) => ({ ...c, ...parseBdf(join(fontDir, c.file)) }));
  for (const c of [...body, ...mono]) {
    const v = String(c.props.FONT_VERSION || '');
    if (v !== '2.404') warnings.push(`${c.file}: FONT_VERSION ${v} != 2.404 (FONT_ID ${FONT_ID})`);
  }

  const jis = jisKanji();
  check('jis0208.kanji==6355', jis.all.length === 6355);
  check('jis0208.level1==2965', jis.level1.length === 2965);
  check('jis0208.level2==3390', jis.level2.length === 3390);

  // ---- per-cut eligibility and BDF counts -------------------------------
  const excluded = new Map(); // cp -> {cp, reasons: {cut: reason}}
  const exclude = (cp, cut, reason) => {
    if (!excluded.has(cp)) excluded.set(cp, { cp: hex(cp), reasons: {} });
    excluded.get(cp).reasons[cut] = reason;
  };
  const candidate = new Set();
  for (const key of Object.keys(RANGES)) for (const cp of rangeCps(key)) candidate.add(cp);
  const eligible = body.map((c) => {
    const s = new Set();
    for (const cp of candidate) {
      const g = c.glyphs.get(cp);
      if (!g) continue;
      const why = fitsH(g, c.cell_w);
      if (why) exclude(cp, c.name, why); else s.add(cp);
    }
    return s;
  });

  const bdfCounts = (glyphs) => {
    const cnt = (a, b) => { let n = 0; for (let cp = a; cp <= b; cp++) if (glyphs.has(cp)) n++; return n; };
    return {
      ascii: cnt(0x20, 0x7e), hangul: cnt(0xac00, 0xd7a3), hiragana: cnt(0x3040, 0x309f), katakana: cnt(0x30a0, 0x30ff),
      cjk: cnt(0x4e00, 0x9fff), fullwidth: cnt(0xff00, 0xffef), jamo: cnt(0x3131, 0x3163),
    };
  };

  // Per-cut coverage asserts (spec 11.5).
  body.forEach((c, i) => {
    const el = eligible[i];
    const n = (key) => rangeCps(key).filter((cp) => el.has(cp)).length;
    check(`${c.name}.ascii==95`, n('R1') === 95);
    check(`${c.name}.hangul>=11172`, n('R10') === 11172);
    check(`${c.name}.hiragana>=87`, n('R7') >= 87);
    check(`${c.name}.katakana>=90`, n('R8') >= 90);
    const miss = jis.all.filter((cp) => !el.has(cp));
    check(`${c.name}.jis0208_kanji==6355`, miss.length === 0);
    if (miss.length) warnings.push(`${c.name}: JIS kanji missing ${miss.slice(0, 20).map(hex).join(' ')}`);
    check(`${c.name}.jamo==51`, n('R9') === 51);
  });

  // ---- body target set (intersection) ----------------------------------
  const inAll = (cp) => eligible.every((s) => s.has(cp));
  const target = {};
  for (const key of Object.keys(RANGES)) target[key] = rangeCps(key).filter(inAll);
  const jisMissing = jis.all.filter((cp) => !inAll(cp));
  const ranges = {};
  for (const key of Object.keys(RANGES)) {
    const { min, assert } = RANGE_MIN[key];
    let count = target[key].length, ok;
    const entry = { min, count };
    if (key === 'R4') { const box = target.R4.filter((cp) => cp >= 0x2500 && cp <= 0x257f).length; entry.box = box; ok = box === 128; }
    else if (key === 'R6') { entry.has_3013 = target.R6.includes(0x3013); ok = entry.has_3013; }
    else if (key === 'R11') { entry.jis_missing = jisMissing.map(hex); entry.extra = count - (jis.all.length - jisMissing.length); ok = jisMissing.length === 0; }
    else if (key === 'R12') { ok = count >= min; entry.ff01_ff5e = target.R12.filter((cp) => cp <= 0xff5e).length; entry.ffe0_ffe6 = target.R12.filter((cp) => cp >= 0xffe0).length; }
    else ok = count >= min;
    if (key === 'R1') ok = count === 95;
    if (key === 'R10') ok = count === 11172;
    if (key === 'R9') ok = count === 51;
    entry.ok = ok;
    if (!assert) entry.report_only = true;
    ranges[key] = entry;
    if (assert) check(`intersection.${key}${RANGE_MIN[key].note ? ' (' + RANGE_MIN[key].note + ')' : ''}>=${min}`, ok);
    else if (!ok) warnings.push(`${key}: intersection has ${count} < target ${min} (report only)`);
  }

  // ---- gid layout --------------------------------------------------------
  const classOf = (key, cp) => {
    const ch = String.fromCodePoint(cp);
    switch (key) {
      case 'R2': return /[\p{L}\p{N}]/u.test(ch) ? LBC.LATIN : LBC.SYMBOL;
      case 'R3': return /\p{P}/u.test(ch) ? LBC.PUNCT : LBC.SYMBOL;
      case 'R4': return LBC.SYMBOL;
      case 'R5': return LBC.LATIN;
      case 'R9': return LBC.HANGUL;
      default: return LBC.CJK; // R6, R7, R8, R12
    }
  };
  const runCps = [];
  for (const key of RUN_RANGES) for (const cp of target[key]) runCps.push({ cp, lbc: classOf(key, cp) });
  runCps.sort((a, b) => a.cp - b.cp);
  const gidCp = []; // gid -> cp
  for (const cp of target.R1) gidCp.push(cp);
  const GID_RUNS = gidCp.length;
  if (GID_RUNS !== 95) fail('GID_RUNS != 95');
  const runs = [];
  for (const { cp, lbc } of runCps) {
    const last = runs[runs.length - 1];
    if (last && last.first + last.count === cp && last.lbc === lbc) last.count++;
    else runs.push({ first: cp, count: 1, gid_base: gidCp.length, lbc });
    gidCp.push(cp);
  }
  const GID_HANGUL = gidCp.length;
  for (const cp of target.R10) gidCp.push(cp);
  const GID_KANJI = gidCp.length;
  const kanji = target.R11;
  for (const cp of kanji) gidCp.push(cp);
  const GID_COUNT = gidCp.length;
  const GID_TOTAL = GID_COUNT + 1;
  if (GID_TOTAL > 0xfffe) fail('gid space overflow');

  const kanjiBm = new Uint32Array(656), kanjiRank = new Uint16Array(656);
  for (const cp of kanji) { const o = cp - 0x4e00; kanjiBm[o >> 5] = (kanjiBm[o >> 5] | (1 << (o & 31))) >>> 0; }
  for (let i = 1; i < 656; i++) kanjiRank[i] = kanjiRank[i - 1] + popcount(kanjiBm[i - 1]);

  // Kinsoku table.
  const gidOf = new Map(gidCp.map((cp, g) => [cp, g]));
  const kinsoku = new Uint8Array((GID_TOTAL + 3) >> 2);
  const kinsokuMissing = [];
  const setK = (str, bit) => {
    for (const ch of str) {
      const g = gidOf.get(ch.codePointAt(0));
      if (g === undefined) { kinsokuMissing.push(hex(ch.codePointAt(0))); continue; }
      kinsoku[g >> 2] |= bit << ((g & 3) * 2);
    }
  };
  setK(NO_START, 1); setK(NO_END, 2);
  if (kinsokuMissing.length) warnings.push(`kinsoku chars not in target set: ${kinsokuMissing.join(' ')}`);

  // ---- body cut rasterization ------------------------------------------
  const coreCps = [...target.R1, ...target.R7, ...target.R8, ...target.R10, ...target.R11];
  const cutReports = {};
  const bodyModel = body.map((c) => {
    const { baseline, core } = chooseBaseline(c.glyphs, coreCps, gidCp, c.cell_h, c.name, fail);
    const row_bytes = c.cell_w > 8 ? 2 : 1;
    if (core.maxX1 > 8 && row_bytes === 1) fail(`${c.name}: core ink width ${core.maxX1} > 8 but cell_w 8`);
    const cells = [], adv = new Uint8Array(GID_TOTAL), clipped = [];
    gidCp.forEach((cp, gid) => {
      const g = c.glyphs.get(cp);
      const cell = new Uint32Array(c.cell_h);
      const px = placeGlyph(g, cell, baseline, c.cell_h);
      if (px) clipped.push({ cp: hex(cp), px });
      if (g.dw > 255) fail(`${c.name}: ${hex(cp)} advance ${g.dw} > 255`);
      adv[gid] = g.dw;
      cells.push(cell);
    });
    const [tw, th, ta] = c.tofu;
    cells.push(tofuCell(tw, th, baseline, c.cell_h));
    adv[GID_COUNT] = ta;
    const cjk_adv = c.glyphs.get(0xac00).dw;
    const kanaAdv = [...target.R7, ...target.R8].map((cp) => c.glyphs.get(cp).dw);
    const kanjiAdv = kanji.map((cp) => c.glyphs.get(cp).dw);
    const mismatch = [...target.R7, ...target.R8, ...kanji].filter((cp) => c.glyphs.get(cp).dw !== cjk_adv);
    if (mismatch.length) warnings.push(`${c.name}: ${mismatch.length} kana/kanji advances != cjk_adv ${cjk_adv}: ${mismatch.slice(0, 16).map(hex).join(' ')}`);
    const cell_bytes = row_bytes * c.cell_h;
    const packed = packCells(cells, row_bytes);
    const worst = {};
    for (const cp of [0xbdc1, 0xc00d]) { const g = c.glyphs.get(cp); worst[hex(cp)] = { bbox: [g.w, g.h, g.xoff, g.yoff], adv: g.dw }; }
    cutReports[c.name] = {
      bdf_counts: bdfCounts(c.glyphs),
      measured: { ascent: core.asc, descent: core.desc, max_ink_w: core.maxW, max_ink_x1: core.maxX1 },
      cell: { w: c.cell_w, h: c.cell_h, row_bytes, bytes: cell_bytes, baseline, cell_y: (c.line_px - c.cell_h) >> 1, line_px: c.line_px },
      adv: { latin_mode: mode(target.R1.map((cp) => c.glyphs.get(cp).dw)), hangul: cjk_adv, kana: mode(kanaAdv), kanji: mode(kanjiAdv), mismatch: mismatch.map(hex) },
      worst_syllables: worst,
      clipped: { glyphs: clipped.length, px: clipped.reduce((a, b) => a + b.px, 0), list: clipped.map((x) => x.cp) },
      rom_bytes: { cells: packed.length, adv: adv.length },
    };
    return {
      ...c, cells, packed, adv, row_bytes, cell_bytes, baseline, cell_y: (c.line_px - c.cell_h) >> 1,
      cjk_adv, mono_cw: 0, pair_cut: c.id, gid_count: GID_COUNT, gid_total: GID_TOTAL,
    };
  });

  // ---- mono cuts -------------------------------------------------------
  const monoAscii = range(0x20, 0x7e);
  const monoBox = range(0x2500, 0x259f).filter((cp) => mono.every((m) => m.glyphs.has(cp) && !fitsH(m.glyphs.get(cp), 16)));
  const monoCps = [...monoAscii, ...monoBox];
  const monoRuns = [];
  monoBox.forEach((cp, i) => {
    const last = monoRuns[monoRuns.length - 1];
    if (last && last.first + last.count === cp) last.count++;
    else monoRuns.push({ first: cp, count: 1, gid_base: 95 + i, lbc: LBC.SYMBOL });
  });
  const MONO_GID_COUNT = monoCps.length, MONO_GID_TOTAL = MONO_GID_COUNT + 1;
  const monoReports = {};
  const monoModel = mono.map((m) => {
    for (const cp of monoAscii) check(`${m.name}.ascii[${hex(cp)}]`, m.glyphs.has(cp) && !fitsH(m.glyphs.get(cp), 16));
    const asciiAdv = new Set(monoAscii.map((cp) => m.glyphs.get(cp)?.dw));
    check(`${m.name}.ascii_advance_uniform`, asciiAdv.size === 1);
    const mono_cw = [...asciiAdv][0];
    if (mono_cw !== 5 && mono_cw !== 6) warnings.push(`${m.name}: mono_cw measured ${mono_cw} (spec expected 5 or 6)`);
    const ext = extent(m.glyphs, monoCps);
    const cell_w = ext.maxX1 > 8 ? 16 : 8, row_bytes = cell_w > 8 ? 2 : 1, cell_h = m.line_px;
    const { baseline } = chooseBaseline(m.glyphs, monoCps, monoCps, cell_h, m.name, fail);
    const cells = [], adv = new Uint8Array(MONO_GID_TOTAL);
    monoCps.forEach((cp, gid) => {
      const g = m.glyphs.get(cp);
      const cell = new Uint32Array(cell_h);
      if (placeGlyph(g, cell, baseline, cell_h)) fail(`${m.name}: ${hex(cp)} clipped`);
      adv[gid] = g.dw; cells.push(cell);
    });
    const capH = m.glyphs.get(0x48).ink.asc;
    cells.push(tofuCell(Math.max(3, mono_cw - 1), capH, baseline, cell_h));
    adv[MONO_GID_COUNT] = mono_cw;
    const packed = packCells(cells, row_bytes);
    const pairAdv = bodyModel[m.pair_cut].cjk_adv;
    if (2 * mono_cw < pairAdv) warnings.push(`${m.name}: 2*cw ${2 * mono_cw} < pair cut cjk_adv ${pairAdv}`);
    monoReports[m.name] = {
      cw: mono_cw, count: MONO_GID_COUNT, box: monoBox.length, pair_cut: m.pair_cut, pair_cjk_adv: pairAdv,
      cjk_center_px: (2 * mono_cw - pairAdv) >> 1, box_adv: mode(monoBox.map((cp) => m.glyphs.get(cp).dw)),
      measured: { ascent: ext.asc, descent: ext.desc, max_ink_x1: ext.maxX1 },
      cell: { w: cell_w, h: cell_h, row_bytes, bytes: row_bytes * cell_h, baseline, cell_y: (m.line_px - cell_h) >> 1 },
      bdf_counts: bdfCounts(m.glyphs),
      rom_bytes: { cells: packed.length, adv: adv.length },
    };
    return {
      ...m, cells, packed, adv, cell_w, cell_h, row_bytes, cell_bytes: row_bytes * cell_h, baseline,
      cell_y: (m.line_px - cell_h) >> 1, cjk_adv: 2 * mono_cw, mono_cw, gid_count: MONO_GID_COUNT, gid_total: MONO_GID_TOTAL,
    };
  });

  // ---- scripts bitmask (contracts 3.8) ---------------------------------
  const has = (cps) => cps.every(inAll);
  const bits = [];
  bits[0] = ranges.R1.ok; bits[1] = ranges.R2.ok; bits[2] = ranges.R3.ok; bits[3] = ranges.R4.ok; bits[4] = ranges.R5.ok;
  bits[5] = ranges.R9.ok; bits[7] = ranges.R10.ok; bits[6] = bits[7]; bits[8] = ranges.R6.ok;
  bits[9] = ranges.R7.ok; bits[10] = ranges.R8.ok; bits[11] = has(jis.level1); bits[12] = has(jis.level2);
  bits[13] = has(range(0xff01, 0xff5e)); bits[14] = has(range(0xffe0, 0xffe6));
  let scripts = 0x70000;
  bits.forEach((b, i) => { if (b) scripts |= 1 << i; });
  scripts >>>= 0;
  if (scripts !== 0x00077fff) {
    const off = bits.map((b, i) => (b ? null : i)).filter((x) => x !== null);
    warnings.push(`scripts 0x${scripts.toString(16).padStart(8, '0')} != expected 0x00077fff (bits off: ${off.join(',')})`);
  }

  // ---- font_metrics.json -----------------------------------------------
  const b64 = (u8) => Buffer.from(u8).toString('base64');
  const gidObj = { ascii: 0, runs: GID_RUNS, hangul: GID_HANGUL, kanji: GID_KANJI, count: GID_COUNT, tofu: GID_COUNT, total: GID_TOTAL };
  const monoGidObj = { ascii: 0, runs: 95, count: MONO_GID_COUNT, tofu: MONO_GID_COUNT, total: MONO_GID_TOTAL };
  const metrics = {
    schema: 1,
    font_id: FONT_ID,
    generator: GENERATOR,
    flags: { hangul: flags.hangul, kanji: flags.kanji, kana: flags.kana, pack: flags.pack, mono_cjk: flags.mono_cjk },
    scripts,
    gid: gidObj,
    runs: runs.map((r) => ({ first: r.first, count: r.count, gid_base: r.gid_base, lbc: r.lbc })),
    kanji: { base: GID_KANJI, count: kanji.length, cps: kanji },
    kinsoku_b64: b64(kinsoku),
    cuts: bodyModel.map((c) => ({
      id: c.id, name: c.name, line_px: c.line_px, cell_w: c.cell_w, cell_h: c.cell_h, row_bytes: c.row_bytes,
      baseline: c.baseline, cell_y: c.cell_y, cjk_adv: c.cjk_adv, adv_b64: b64(c.adv),
    })),
    mono: {
      gid: monoGidObj,
      runs: monoRuns.map((r) => ({ first: r.first, count: r.count, gid_base: r.gid_base, lbc: r.lbc })),
      cuts: monoModel.map((m) => ({
        id: m.id, name: m.name, pair_cut: m.pair_cut, mono_cw: m.mono_cw, line_px: m.line_px, cell_w: m.cell_w,
        cell_h: m.cell_h, row_bytes: m.row_bytes, baseline: m.baseline, cell_y: m.cell_y, adv_b64: b64(m.adv),
      })),
    },
  };
  const metricsText = JSON.stringify(metrics) + '\n';
  const fontHash = createHash('sha256').update(Buffer.from(metricsText, 'utf8')).digest().readUInt32BE(0);
  const hashHex = '0x' + fontHash.toString(16).padStart(8, '0');
  const scriptsHex = '0x' + scripts.toString(16).padStart(8, '0');

  // ---- C sources ---------------------------------------------------------
  const allCuts = [...bodyModel, ...monoModel];
  const files = new Map();
  const H = [];
  H.push('// GENERATED by tools/fontconv - do not edit. Contract: docs/m1/contracts.md 3.5');
  H.push('#ifndef LBA_FONT_GEN_H', '#define LBA_FONT_GEN_H', '');
  H.push(`#define FONT_ID_STR      "${FONT_ID}"`);
  H.push(`#define FONT_HASH        ${hashHex}u`);
  H.push(`#define FONT_SCRIPTS     ${scriptsHex}u`);
  H.push(`#define GID_HANGUL       ${GID_HANGUL}`);
  H.push(`#define GID_KANJI        ${GID_KANJI}`);
  H.push(`#define GID_COUNT        ${GID_COUNT}`);
  H.push('#define GID_TOFU         GID_COUNT');
  H.push('#define GID_TOTAL        (GID_COUNT + 1)');
  H.push(`#define KANJI_COUNT      ${kanji.length}`);
  H.push(`#define RUN_COUNT        ${runs.length}`);
  H.push(`#define MONO_GID_COUNT   ${MONO_GID_COUNT}`);
  H.push('#define MONO_GID_TOTAL   (MONO_GID_COUNT + 1)');
  H.push(`#define MONO_RUN_COUNT   ${monoRuns.length}`);
  for (const c of allCuts) {
    H.push('', `// ${c.name}`);
    const X = `FONT_${c.key}`;
    for (const [k, v] of [['CELL_W', c.cell_w], ['ROW_BYTES', c.row_bytes], ['CELL_H', c.cell_h], ['CELL_BYTES', c.cell_bytes],
      ['BASELINE', c.baseline], ['LINE_PX', c.line_px], ['CELL_Y', c.cell_y], ['CJK_ADV', c.cjk_adv], ['MONO_CW', c.mono_cw]]) {
      H.push(`#define ${(X + '_' + k).padEnd(22)} ${v}`);
    }
  }
  H.push('', '#endif // LBA_FONT_GEN_H', '');
  files.set('rom/gen/font_gen.h', H.join('\n'));

  const hdr = (what) => [`// GENERATED by tools/fontconv - do not edit. ${what}`, '#include <tonc_types.h>', '#include "text/font.h"', ''];
  const T = hdr('Shared font tables (contracts 3.5).');
  for (const c of allCuts) T.push(`extern const u8 font_${c.lower}_cells[];`, `extern const u8 font_${c.lower}_adv[];`);
  T.push('');
  const runLines = (rs) => rs.map((r) => `    { 0x${r.first.toString(16).padStart(5, '0')}u, ${r.count}, ${r.gid_base} },`);
  T.push('const GlyphRun g_runs[RUN_COUNT] __attribute__((aligned(4))) = {', ...runLines(runs), '};');
  T.push('const u16 g_run_count = RUN_COUNT;', '');
  T.push('const u8 g_run_class[RUN_COUNT] = {', ...cArray(runs.map((r) => r.lbc), 10, (v) => String(v)), '};', '');
  T.push('const u32 g_kanji_bm[656] __attribute__((aligned(4))) = {', ...cArray([...kanjiBm], 8, (v) => '0x' + v.toString(16).padStart(8, '0') + 'u'), '};', '');
  T.push('const u16 g_kanji_rank[656] __attribute__((aligned(4))) = {', ...cArray([...kanjiRank], 12, (v) => String(v)), '};', '');
  T.push('const u8 g_kinsoku[(GID_TOTAL + 3) / 4] __attribute__((aligned(4))) = {', ...cArray([...kinsoku], 16, hx2), '};', '');
  T.push('const GlyphRun g_mono_runs[MONO_RUN_COUNT] __attribute__((aligned(4))) = {', ...runLines(monoRuns), '};');
  T.push('const u16 g_mono_run_count = MONO_RUN_COUNT;', '');
  T.push('const u32 g_font_hash = FONT_HASH;', 'const u32 g_font_scripts = FONT_SCRIPTS;', '');
  T.push('const FontCut g_font_cuts[FONT_CUT_COUNT] = {');
  for (const c of allCuts) {
    const X = `FONT_${c.key}`;
    const [cnt, tot] = c.mono_cw ? ['MONO_GID_COUNT', 'MONO_GID_TOTAL'] : ['GID_COUNT', 'GID_TOTAL'];
    T.push(`    { font_${c.lower}_cells, font_${c.lower}_adv, ${cnt}, ${cnt}, ${tot}, ${X}_ROW_BYTES, ${X}_CELL_W, ${X}_CELL_H,`,
      `      ${X}_CELL_BYTES, ${X}_BASELINE, ${X}_LINE_PX, ${X}_CELL_Y, ${X}_CJK_ADV, ${X}_MONO_CW, ${c.pair_cut} },   // ${c.name}`);
  }
  T.push('};', '');
  files.set('rom/gen/font_tables.c', T.join('\n'));

  for (const c of allCuts) {
    const X = `FONT_${c.key}`;
    const tot = c.mono_cw ? 'MONO_GID_TOTAL' : 'GID_TOTAL';
    const L = hdr(`${c.name}: 1bpp cells (bit 0 = leftmost pixel, u16 rows little-endian).`);
    L.push(`const u8 font_${c.lower}_cells[${tot} * ${X}_CELL_BYTES] __attribute__((aligned(4))) = {`);
    L.push(...cArray([...c.packed], c.cell_bytes <= 16 ? c.cell_bytes * Math.max(1, Math.floor(24 / c.cell_bytes)) : c.cell_bytes, hx2));
    L.push('};', '');
    L.push(`const u8 font_${c.lower}_adv[${tot}] __attribute__((aligned(4))) = {`, ...cArray([...c.adv], 32, (v) => String(v)), '};', '');
    files.set(`rom/gen/font_${c.lower}.c`, L.join('\n'));
  }

  files.set('bridge/assets/font_metrics.json', metricsText);

  // ---- report ------------------------------------------------------------
  const tableBytes = runs.length * 8 + runs.length + 656 * 4 + 656 * 2 + kinsoku.length + monoRuns.length * 8 + allCuts.length * 20 + 8;
  const cutBytes = [...Object.values(cutReports), ...Object.values(monoReports)].reduce((a, r) => a + r.rom_bytes.cells + r.rom_bytes.adv, 0);
  const romTotal = cutBytes + tableBytes;
  if (romTotal > 1.1 * 1024 * 1024) warnings.push(`font ROM total ${romTotal} B > 1.1 MB (consider --pack=tight)`);
  const report = {
    schema: 1,
    ok: errors.length === 0,
    font_id: FONT_ID,
    font_hash: hashHex,
    scripts: scriptsHex,
    gid: gidObj,
    run_count: runs.length,
    kanji_count: kanji.length,
    ranges,
    cuts: cutReports,
    mono: { gid: monoGidObj, run_count: monoRuns.length, ...monoReports },
    excluded: [...excluded.values()].sort((a, b) => (a.cp < b.cp ? -1 : 1)),
    kinsoku_missing: kinsokuMissing,
    rom_bytes_tables: tableBytes,
    rom_bytes_total: romTotal,
    warnings,
    errors,
    asserts: asserts.filter((a) => !a.name.includes('.ascii[U+') || !a.ok),
  };
  files.set('rom/gen/font_report.json', JSON.stringify(report, null, 2) + '\n');

  return {
    files, report, errors, warnings,
    model: { gidCp, runs, kanjiBm, kanjiRank, kinsoku, monoRuns, monoCps, body: bodyModel, mono: monoModel, GID_HANGUL, GID_KANJI, GID_COUNT, MONO_GID_COUNT, fontHash, scripts },
  };
}

function hx2(v) { return '0x' + v.toString(16).padStart(2, '0'); }
function cArray(values, perLine, fmt) {
  const out = [];
  for (let i = 0; i < values.length; i += perLine) out.push('    ' + values.slice(i, i + perLine).map(fmt).join(',') + ',');
  return out;
}
