#!/usr/bin/env node
// M1 budget report (spec 13 M1 criteria, docs/m1/contracts.md).
// Reads MEASURED values from build artifacts and writes docs/m1/budget-report.md.
//   - ROM sizes: rom/llm-boy-advance.gba, rom/llm-boy-advance-test.gba
//   - font data per cut: .rodata size of font_*.o in the .map
//   - IWRAM / EWRAM: section sizes in the .map
//   - static BG VRAM layout: constants in rom/src/core/budget.h
//   - runtime counters: max over tests/golden/out/*/counters.json (absent -> not-measured)
// Usage: node scripts/lib/budget-report.mjs [--out <file>]
// Exit 1 if any row is FAIL.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const oi = args.indexOf('--out');
const outFile = oi >= 0 ? path.resolve(args[oi + 1]) : path.join(repo, 'docs/m1/budget-report.md');

const rows = []; // {group, item, measured, limit, status, note}
const fmt = (n) => (typeof n === 'number' ? n.toLocaleString('en-US') : String(n));
function row(group, item, measured, limit, ok, note = '') {
  const status = measured === null || measured === undefined ? 'not-measured' : ok ? 'PASS' : 'FAIL';
  rows.push({ group, item, measured: measured ?? '-', limit, status, note });
}
const info = (group, item, measured, note = '') =>
  rows.push({ group, item, measured: measured ?? '-', limit: '-', status: measured == null ? 'not-measured' : 'info', note });

// --- ROM sizes ---------------------------------------------------------------
const ROM_MAX = 4 * 1024 * 1024;
for (const name of ['llm-boy-advance.gba', 'llm-boy-advance-test.gba']) {
  const p = path.join(repo, 'rom', name);
  const size = fs.existsSync(p) ? fs.statSync(p).size : null;
  row('ROM', name, size, `<= ${fmt(ROM_MAX)} B`, size !== null && size <= ROM_MAX, size === null ? 'not built' : '');
}

// --- .map parsing ------------------------------------------------------------
function parseMap(p) {
  if (!fs.existsSync(p)) return null;
  const text = fs.readFileSync(p, 'utf8');
  const sections = {};
  for (const m of text.matchAll(/^(\.[A-Za-z_][\w.]*)\s+(0x[0-9a-f]+)\s+(0x[0-9a-f]+)/gm)) {
    sections[m[1]] = { addr: parseInt(m[2], 16), size: parseInt(m[3], 16) };
  }
  // Input sections may wrap: name on one line, addr/size on the next.
  const fonts = {};
  for (const m of text.matchAll(/^ \.rodata[\w.]*\s+(0x[0-9a-f]+)\s+(0x[0-9a-f]+)\s+\S*?(font_[\w]+)\.o$/gm)) {
    fonts[m[3]] = (fonts[m[3]] || 0) + parseInt(m[2], 16);
  }
  return { sections, fonts };
}
const IWRAM = 32 * 1024, EWRAM = 256 * 1024;
for (const [label, mapName] of [['normal', 'llm-boy-advance.map'], ['test', 'llm-boy-advance-test.map']]) {
  const map = parseMap(path.join(repo, 'rom', mapName));
  if (!map) { row('RAM', `${label}: map`, null, '-', false, `${mapName} missing`); continue; }
  const s = map.sections;
  let iw = 0, ew = 0;
  for (const [name, { addr, size }] of Object.entries(s)) {
    if (addr >= 0x03000000 && addr < 0x03008000) iw += size;
    else if (addr >= 0x02000000 && addr < 0x02040000) ew += size;
  }
  row('RAM', `${label}: IWRAM (all sections)`, iw, `<= ${fmt(IWRAM)} B`, iw <= IWRAM,
    `.iwram code ${fmt(s['.iwram']?.size ?? 0)} B, .bss ${fmt(s['.bss']?.size ?? 0)} B; stack shares the rest`);
  if (s['.iwram']) row('RAM', `${label}: .iwram code`, s['.iwram'].size, '<= 8,192 B (IWRAM_CODE_BUDGET)', s['.iwram'].size <= 8192);
  row('RAM', `${label}: EWRAM (all sections)`, ew, `<= ${fmt(EWRAM)} B`, ew <= EWRAM);
  if (label === 'normal') {
    let total = 0;
    for (const [cut, size] of Object.entries(map.fonts).sort()) { info('Font', `${cut} (.rodata)`, size); total += size; }
    row('Font', 'font data total (normal ROM)', Object.keys(map.fonts).length ? total : null, `<= ${fmt(ROM_MAX)} B (ROM)`, total <= ROM_MAX);
  }
}

// --- static BG VRAM layout (budget.h) ---------------------------------------
const budgetH = fs.readFileSync(path.join(repo, 'rom/src/core/budget.h'), 'utf8');
const def = (n) => { const m = budgetH.match(new RegExp(`#define\\s+${n}\\s+\\(?([0-9]+)(?:\\s*\\*\\s*([0-9]+))?`)); return m ? Number(m[1]) * (m[2] ? Number(m[2]) : 1) : null; };
const T = def('TILE_BYTES');
const bgTiles = ['VRAM_BG_LOG_TILES', 'VRAM_BG_FIXED_TILES', 'VRAM_BG_CHROME_TILES', 'VRAM_BG_BACK_TILES'].map(def);
const bgBytes = bgTiles.every((v) => v !== null) && T ? bgTiles.reduce((a, b) => a + b, 0) * T + def('VRAM_BG_MAP_BYTES') : null;
row('VRAM', 'BG static layout (budget.h)', bgBytes, '<= 63,488 B (62 KB of 64 KB)', bgBytes !== null && bgBytes <= 62 * 1024,
  `tiles log/fixed/chrome/back = ${bgTiles.join('/')}, maps ${fmt(def('VRAM_BG_MAP_BYTES'))} B`);
const objBudget = def('OBJ_TILES_BUDGET');
info('VRAM', 'OBJ tile budget (budget.h)', objBudget && T ? objBudget * T : null, `${objBudget} tiles of ${def('OBJ_VRAM_BYTES')} B OBJ VRAM`);

// --- runtime counters --------------------------------------------------------
const outRoot = path.join(repo, 'tests/golden/out');
const counters = [];
if (fs.existsSync(outRoot)) {
  for (const d of fs.readdirSync(outRoot)) {
    const p = path.join(outRoot, d, 'counters.json');
    if (fs.existsSync(p)) { try { counters.push({ scene: d, c: JSON.parse(fs.readFileSync(p, 'utf8')) }); } catch { /* skip */ } }
  }
}
function maxOf(key) {
  let best = null, scene = '';
  for (const { scene: s, c } of counters) if (typeof c[key] === 'number' && (best === null || c[key] > best)) { best = c[key]; scene = s; }
  return { best, scene };
}
const note = (r) => (counters.length ? `max over ${counters.length} scenes (${r.scene})` : 'no tests/golden/out/*/counters.json');
for (const [key, label, limit, lim, cmp] of [
  ['vblank_overrun', 'VBlank overrun', '== 0', 0, (v) => v === 0],
  ['oam_used_max', 'OAM entries used (max)', '<= 128', 128, (v) => v <= 128],
  ['dma_bytes_max', 'commit DMA bytes / frame (max)', '<= 8,192 B', 8192, (v) => v <= 8192],
  ['glyphs_max', 'glyphs rendered / frame (max)', '<= 20', 20, (v) => v <= 20],
  ['vram_obj_bytes', 'OBJ VRAM bytes uploaded (max)', '<= 32,768 B', 32768, (v) => v <= 32768],
]) {
  const r = maxOf(key);
  row('Runtime', label, r.best, limit, r.best !== null && cmp(r.best), note(r));
}

// --- M7: CPU / link / desktop (T7 runs and the soak, when present) -----------
const vspan = counters.map(({ scene, c }) => ({ scene, v: (c.commit_vcount_end ?? 0) - (c.commit_vcount_start ?? 0) }))
  .reduce((a, b) => (b.v > (a?.v ?? -1) ? b : a), null);
row('CPU', 'commit time in VBlank (scanlines, max)', vspan ? vspan.v : null, '<= 68 lines (VBlank)', vspan ? vspan.v <= 68 : false,
  vspan ? `max over ${counters.length} scenes (${vspan.scene}); VCOUNT start→end` : 'no golden counters');
const readJson = (p) => { try { return JSON.parse(fs.readFileSync(path.join(repo, p), 'utf8')); } catch { return null; } };
for (const prof of ['baseline', 'noisy']) {
  const t = readJson(`tests/t7/out/${prof}.json`);
  const l = t?.romResult?.link;
  if (!l || !l.frame) { row('CPU', `SIO ISR CPU share (T7 ${prof})`, null, '<= 5 %', false, `no tests/t7/out/${prof}.json`); continue; }
  const pct = (l.isrCyclesTotal / (l.frame * 280896)) * 100;
  row('CPU', `SIO ISR CPU share (T7 ${prof}, ‰)`, Math.round(pct * 10), '<= 50 ‰ (5 %)', pct <= 5,
    `${l.isrCount} ISRs, ${l.isrCyclesTotal} cycles over ${l.frame} frames; max ${l.isrCyclesMax} cycles/ISR`);
  row('Link', `link throughput (T7 ${prof}, B/s)`, t.romResult.tputBps ?? null, '>= 2,000 B/s', (t.romResult.tputBps ?? 0) >= 2000,
    `RTT min/max ${t.romResult.rttMin}/${t.romResult.rttMax} f, linkLost ${l.linkLost}, crcErr ${l.crcErr}`);
}
// --- M7+: sound (PSG effects + drums, DirectSound sample BGM) ----------------------
{
  const mapText = (() => { try { return fs.readFileSync(path.join(repo, 'rom/llm-boy-advance.map'), 'utf8'); } catch { return ''; } })();
  const objSize = (obj, sec) => { let n = 0; for (const m of mapText.matchAll(new RegExp(`^ (\\${sec}[\\w.]*)\\s+(0x[0-9a-f]+)\\s+(0x[0-9a-f]+)\\s+\\S*?${obj}\\.o$`, 'gm'))) n += parseInt(m[3], 16); return n; };
  if (mapText) {
    const code = objSize('sound', '.text'), ro = objSize('sound', '.rodata') + objSize('music_data', '.rodata');
    const mixCode = objSize('mixer.iwram', '.text');
    const ram = objSize('sound', '.bss') + objSize('sound', '.data') + objSize('mixer.iwram', '.bss') + objSize('mixer.iwram', '.data');
    const rom = code + ro + mixCode;
    row('Sound', 'sound + mixer code + effect/BGM/sample tables (ROM, B)', rom, '<= 307,200 B (300 KB)', rom <= 300 * 1024,
      `sound.o code ${fmt(code)} B, tables ${fmt(ro)} B (music_data incl. samples ${fmt(objSize('music_data', '.rodata'))} B), mixer ${fmt(mixCode)} B`);
    row('Sound', 'sound state + mixer buffers + mixer code in IWRAM (B)', ram + mixCode, '<= 32,768 B', ram + mixCode <= 32768,
      `.bss/.data of sound.o + mixer.iwram.o ${fmt(ram)} B (DMA double buffer, accumulator, voices), mixer code ${fmt(mixCode)} B`);
  }
  const tick = maxOf('snd_tick_max');
  row('CPU', 'sound_tick cycles / frame incl. the sample mixer (max, golden)', tick.best, '<= 28,090 (10 % of a frame)', tick.best !== null && tick.best <= 28090,
    tick.best !== null ? `max over ${counters.length} scenes (${tick.scene}); TM2 cycles incl. any IRQ in between` : 'no golden counters');
  const b = readJson('tests/t7/out/bgm.json'), base = readJson('tests/t7/out/baseline.json');
  if (b?.romResult?.link) {
    const rv = b.romResult.reserved >>> 0, bl = base?.romResult;
    row('Link', 'link throughput with BGM on (T7 bgm, B/s)', b.romResult.tputBps, '>= 10,000 B/s (baseline bar)', b.romResult.tputBps >= 10000 && (rv >>> 31) === 1,
      `BGM ${(rv >>> 31) ? 'playing' : 'NOT playing'}; RTT min/max ${b.romResult.rttMin}/${b.romResult.rttMax} f (baseline ${bl ? `${bl.tputBps} B/s, ${bl.rttMin}/${bl.rttMax} f` : '-'}); sound_tick max ${rv & 0xFFFF} cycles; late frames ${(rv >>> 16) & 0x7FFF} (baseline ${bl ? (bl.reserved >>> 16) & 0x7FFF : '-'})`);
    const s = b.romResult.snd;
    if (s) row('CPU', 'sample mixer cycles / frame (T7 bgm, max)', s.mixMax, '<= 28,090 (10 % of a frame)', s.mixMax > 0 && s.mixMax <= 28090,
      `sound_tick avg ${fmt(s.tickAvg)} / max ${fmt(rv & 0xFFFF)} cycles (TM2, SIO IRQs included); ${s.voicesMax} voices max; mix ${fmt(s.mixRate)} Hz`);
  } else row('Link', 'link throughput with BGM on (T7 bgm)', null, '>= 10,000 B/s', false, 'no tests/t7/out/bgm.json');
}
const soak = readJson('tests/m7/out/soak.json');
if (soak) {
  const host = soak.link?.proto?.host ?? {};
  const wps = Math.round((host.romWords ?? 0) / soak.windowSecs);
  row('Link', `soak: ROM words / s (${Math.round(soak.windowSecs / 60)} min, noisy)`, wps, '<= 7,680 (pump budget)', wps <= 7680,
    `retransmits ${host.pktsRetx}/${host.pktsTx} pkts, rto ${host.rto}, NAK rx ${host.naksRx}, credit stalls ${host.creditStalls}`);
  row('Link', 'soak: LINK_LOST', soak.link?.proto?.app?.linkLost ?? null, '== 0', (soak.link?.proto?.app?.linkLost ?? 1) === 0, `sessions new ${soak.link?.proto?.app?.sessionsNew}`);
  const drop = Math.max(0, 1 - soak.frames / (soak.windowSecs * 60));
  row('CPU', 'soak: emulated frame drop (ppm)', Math.round(drop * 1e6), '< 1,000 ppm (0.1 %)', drop < 0.001, `${soak.frames} frames in ${soak.windowSecs} s (${soak.fps} fps)`);
  try {
    const rs = fs.readFileSync(path.join(repo, 'tests/m7/out/soak-rss.tsv'), 'utf8').trim().split('\n').slice(1).map((x) => x.split('\t').map(Number));
    const lastR = rs[rs.length - 1];
    const peak = Math.max(...rs.map((r) => r[1] + r[2]));
    // info only: no spec limit; WebKit RSS swings 150 MB–1 GB (open risk, docs/m7/test-report.md)
    info('Desktop', 'soak: app + WebKit RSS at end (KB)', lastR[1] + lastR[2],
      `app ${lastR[1]} KB, WebKit ${lastR[2]} KB (${lastR[3]} procs), peak ${peak} KB; not a pass/fail row, see docs/m7/test-report.md`);
  } catch { /* no rss */ }
} else row('Link', 'soak (M7)', null, 'scripts/test-m7-soak.sh', false, 'no tests/m7/out/soak.json');

// --- write -------------------------------------------------------------------
const fails = rows.filter((r) => r.status === 'FAIL');
const lines = [
  '# Budget report (M1 + M7)',
  '',
  `Generated by \`scripts/lib/budget-report.mjs\` at ${new Date().toISOString()}. Values are measured from build artifacts`,
  '(ROM files, linker .map, budget.h layout), golden-run counters, M3 T7 link runs and the M7 soak. Do not edit by hand.',
  '',
  `Result: **${fails.length ? `FAIL (${fails.length})` : 'PASS'}**` +
    `, not-measured ${rows.filter((r) => r.status === 'not-measured').length}`,
  '',
  '| Group | Item | Measured | Limit | Status | Note |',
  '|---|---|---:|---|---|---|',
  ...rows.map((r) => `| ${r.group} | ${r.item} | ${fmt(r.measured)} | ${r.limit} | ${r.status} | ${r.note} |`),
  '',
];
fs.mkdirSync(path.dirname(outFile), { recursive: true });
fs.writeFileSync(outFile, lines.join('\n'));
for (const r of rows) console.log(`${r.status.padEnd(12)} ${r.group.padEnd(8)} ${r.item.padEnd(40)} ${fmt(r.measured).padStart(10)}  ${r.limit}`);
console.log(`== budget report -> ${path.relative(repo, outFile)}  (${fails.length ? `${fails.length} FAIL` : 'no FAIL'})`);
process.exit(fails.length ? 1 : 0);
