// fontconv self-test (run only in the final Test phase): `node tools/fontconv --selftest`.
// 1. Rebuilds the model in memory.
// 2. Looks glyphs up with a JS mirror of glyph_lookup()/glyph_lookup_mono() (font.h algorithm)
//    using the generated tables, decodes the packed 1bpp cell and compares it pixel by pixel
//    against an independent rasterization of the BDF bitmap.
// 3. If rom/gen files exist, checks that the on-disk cell bytes and FONT_HASH match.
// Prints each round-tripped glyph as ASCII art.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { build } from './build.js';

const GID_NONE = 0xffff;
const SAMPLES = ['A', '가', '뷁', 'あ', '漢'];
const MONO_SAMPLES = ['A', 'g', '\u2500', '\u253c'];

function popcnt32(v) { v >>>= 0; let c = 0; while (v) { v &= v - 1; c++; } return c; }

function makeLookup(m) {
  const runSearch = (runs, cp) => {
    let lo = 0, hi = runs.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1, r = runs[mid];
      if (cp < r.first) hi = mid - 1;
      else if (cp >= r.first + r.count) lo = mid + 1;
      else return r.gid_base + (cp - r.first);
    }
    return GID_NONE;
  };
  const body = (cp) => {
    if (cp - 0x20 >>> 0 < 95) return cp - 0x20;
    if (cp - 0xac00 >>> 0 < 11172) return m.GID_HANGUL + (cp - 0xac00);
    if (cp - 0x4e00 >>> 0 < 0x5200) {
      const off = cp - 0x4e00, blk = off >> 5, bit = (1 << (off & 31)) >>> 0, w = m.kanjiBm[blk];
      if (!(w & bit)) return GID_NONE;
      return m.GID_KANJI + m.kanjiRank[blk] + popcnt32(w & (bit - 1));
    }
    return runSearch(m.runs, cp);
  };
  const mono = (cp) => (cp - 0x20 >>> 0 < 95 ? cp - 0x20 : runSearch(m.monoRuns, cp));
  return { body, mono };
}

function decodeCell(cut, gid) {
  const out = [];
  const base = gid * cut.cell_bytes;
  for (let y = 0; y < cut.cell_h; y++) {
    const o = base + y * cut.row_bytes;
    out.push(cut.row_bytes === 2 ? cut.packed[o] | (cut.packed[o + 1] << 8) : cut.packed[o]);
  }
  return out;
}

// Independent reference raster straight from the BDF hex rows.
function referenceCell(cut, cp) {
  const g = cut.glyphs.get(cp);
  const rows = new Array(cut.cell_h).fill(0);
  for (let r = 0; r < g.h; r++) for (let x = 0; x < g.w; x++) {
    if (!((g.rows[r] >> x) & 1)) continue;
    const y = cut.baseline - (g.yoff + g.h - 1 - r) - 1, px = g.xoff + x;
    if (y >= 0 && y < cut.cell_h && px >= 0 && px < cut.cell_w) rows[y] |= 1 << px;
  }
  return rows;
}

function art(rows, w, baseline) {
  return rows.map((b, y) => {
    let s = '';
    for (let x = 0; x < w; x++) s += (b >> x) & 1 ? '#' : '.';
    return s + (y === baseline - 1 ? ' _' : '  ');
  });
}

function parseCArray(text, name) {
  const i = text.indexOf(name);
  if (i < 0) return null;
  const body = text.slice(text.indexOf('{', i) + 1, text.indexOf('};', i));
  return Uint8Array.from(body.split(',').map((s) => s.trim()).filter(Boolean).map((s) => parseInt(s, s.startsWith('0x') ? 16 : 10)));
}

export function runSelftest(repoRoot) {
  let ok = true;
  const bad = (msg) => { ok = false; console.log(`FAIL ${msg}`); };
  const res = build(repoRoot);
  if (res.errors.length) { res.errors.forEach((e) => bad(e)); return false; }
  const m = res.model;
  const look = makeLookup(m);

  // Body cuts.
  for (const ch of SAMPLES) {
    const cp = ch.codePointAt(0);
    const gid = look.body(cp);
    const label = `${ch} U+${cp.toString(16).toUpperCase().padStart(4, '0')} gid ${gid}`;
    if (gid === GID_NONE || m.gidCp[gid] !== cp) { bad(`${label}: lookup mismatch (gid->cp ${m.gidCp[gid]})`); continue; }
    const columns = [];
    for (const cut of m.body) {
      const got = decodeCell(cut, gid), want = referenceCell(cut, cp);
      if (got.some((v, y) => v !== want[y])) bad(`${label} ${cut.name}: cell differs from BDF`);
      if (cut.adv[gid] !== cut.glyphs.get(cp).dw) bad(`${label} ${cut.name}: adv ${cut.adv[gid]} != DWIDTH`);
      columns.push({ title: `${cut.name} adv ${cut.adv[gid]}`, lines: art(got, cut.cell_w, cut.baseline) });
    }
    printColumns(label, columns);
  }

  // Unknown code point -> GID_NONE (tofu); tofu cell is non-empty.
  if (look.body(0x0100) !== GID_NONE) bad('U+0100 should be GID_NONE');
  if (look.body(0x4e02) !== GID_NONE && !m.gidCp.includes(0x4e02)) bad('U+4E02 lookup');
  printColumns('tofu (GID_COUNT)', m.body.map((cut) => ({ title: `${cut.name} adv ${cut.adv[m.GID_COUNT]}`, lines: art(decodeCell(cut, m.GID_COUNT), cut.cell_w, cut.baseline) })));

  // Full lookup round trip over every body gid.
  let mism = 0;
  m.gidCp.forEach((cp, gid) => { if (look.body(cp) !== gid) mism++; });
  if (mism) bad(`${mism} body gids do not round-trip through lookup`); else console.log(`body lookup round trip: ${m.gidCp.length} gids ok`);

  // Mono cuts.
  for (const ch of MONO_SAMPLES) {
    const cp = ch.codePointAt(0), gid = look.mono(cp);
    if (gid === GID_NONE || m.monoCps[gid] !== cp) { bad(`mono U+${cp.toString(16)}: lookup mismatch`); continue; }
    const columns = [];
    for (const cut of m.mono) {
      const got = decodeCell(cut, gid), want = referenceCell(cut, cp);
      if (got.some((v, y) => v !== want[y])) bad(`mono U+${cp.toString(16)} ${cut.name}: cell differs`);
      columns.push({ title: `${cut.name} adv ${cut.adv[gid]}`, lines: art(got, cut.cell_w, cut.baseline) });
    }
    printColumns(`mono U+${cp.toString(16).toUpperCase().padStart(4, '0')} gid ${gid}`, columns);
  }
  if (look.mono(0xac00) !== GID_NONE) bad('mono 가 should fall back (GID_NONE)');

  // On-disk outputs.
  for (const cut of [...m.body, ...m.mono]) {
    const path = join(repoRoot, 'rom', 'gen', `font_${cut.lower}.c`);
    if (!existsSync(path)) { bad(`${path} missing (run node tools/fontconv)`); continue; }
    const cells = parseCArray(readFileSync(path, 'latin1'), `font_${cut.lower}_cells[`);
    if (!cells || !Buffer.from(cells).equals(Buffer.from(cut.packed))) bad(`font_${cut.lower}.c cells differ from model (stale?)`);
  }
  const mpath = join(repoRoot, 'bridge', 'assets', 'font_metrics.json');
  const hpath = join(repoRoot, 'rom', 'gen', 'font_gen.h');
  if (existsSync(mpath) && existsSync(hpath)) {
    const h = createHash('sha256').update(readFileSync(mpath)).digest().readUInt32BE(0);
    const hx = '0x' + h.toString(16).padStart(8, '0');
    if (!readFileSync(hpath, 'latin1').includes(`FONT_HASH        ${hx}u`)) bad(`FONT_HASH in font_gen.h != sha256(font_metrics.json) ${hx}`);
    else console.log(`font_hash ${hx} matches font_metrics.json`);
  } else bad('font_metrics.json or font_gen.h missing');

  console.log(ok ? 'fontconv selftest: PASS' : 'fontconv selftest: FAIL');
  return ok;
}

function printColumns(label, columns) {
  console.log(`\n== ${label}`);
  const width = Math.max(...columns.map((c) => Math.max(c.title.length, ...c.lines.map((l) => l.length)))) + 3;
  console.log(columns.map((c) => c.title.padEnd(width)).join(''));
  const n = Math.max(...columns.map((c) => c.lines.length));
  for (let i = 0; i < n; i++) console.log(columns.map((c) => (c.lines[i] || '').padEnd(width)).join(''));
}
