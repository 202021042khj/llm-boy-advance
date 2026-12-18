// strgen - assets/ui-strings.json -> rom/gen/strings.h, strings.c, strings_{ko,en,ja}.c
// Contract: docs/m1/contracts.md section 5. Spec 5.11, 11.5.
// Checks (exit 1 on any violation):
//   - schema, 3 languages per id, NFC, no control chars except \n, required M1 ids present
//   (1) every char is in the body coverage (font_metrics.json gid space)
//   (2) width = sum of adv (fit cut) <= max_px (per line if the string has \n)
// Font source: bridge/assets/font_metrics.json (fontconv output). If it is missing,
// strgen warns and derives the same coverage/advances from the BDFs directly
// (target set = Galmuri7 n Galmuri9 n Galmuri11 within the fontconv ranges R1-R12, adv = DWIDTH).
// Node 24 built-ins only. Deterministic output, files rewritten only when content changes.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const INPUT = path.join(ROOT, 'assets', 'ui-strings.json');
const GEN_DIR = path.join(ROOT, 'rom', 'gen');
const METRICS = path.join(ROOT, 'bridge', 'assets', 'font_metrics.json');
const BDF_DIR = path.join(ROOT, 'fonts', 'galmuri');
const LANGS = ['ko', 'en', 'ja'];
const CUTS = { galmuri7: 'Galmuri7.bdf', galmuri9: 'Galmuri9.bdf', galmuri11: 'Galmuri11.bdf' };

// docs/m1/contracts.md 5.2: spec 5.11 table (slash groups expanded) + M1 additions.
const REQUIRED = [
  'boot.tagline', 'boot.row.link', 'boot.row.bridge', 'boot.row.local', 'boot.row.cloud',
  'boot.row.workspace', 'boot.update_app', 'hint.boot', 'models.title', 'models.empty',
  'models.no_tools', 'hint.models', 'chat.placeholder', 'chat.sent', 'chat.stopped',
  'chat.new_chip', 'chat.queued', 'hint.chat', 'hint.streaming',
  'chip.think', 'chip.tool', 'chip.wait', 'chip.paused', 'chip.done', 'chip.offline', 'chip.error',
  'hint.osk', 'hint.osk_kana', 'ime.convert', 'hint.ime_sheet', 'ime.kana_only',
  'approval.title.write', 'approval.title.edit', 'approval.title.run', 'approval.title.fetch',
  'risk.low', 'risk.med', 'risk.high', 'hint.approval', 'hint.approval_high',
  'menu.mode', 'menu.new_chat', 'menu.models', 'menu.plan', 'menu.stop_agent', 'menu.stop_confirm',
  'menu.send_desktop', 'menu.settings', 'menu.about',
  'settings.language', 'settings.keyboards', 'settings.text_size', 'settings.theme', 'settings.more',
  'err.link_lost', 'err.bridge_down', 'offline.title', 'about.font',
  'status.chat', 'settings.title', 'settings.lcd_gamma', 'settings.typing_speed', 'settings.motion',
  'settings.sound', 'settings.hints', 'settings.key_repeat', 'settings.kb_start', 'settings.approvals',
  'hint.settings',
  'settings.desc.text_size', 'settings.desc.language', 'settings.desc.theme', 'settings.desc.lcd_gamma',
  'settings.desc.typing_speed', 'settings.desc.motion', 'settings.desc.sound', 'settings.desc.hints',
  'val.size.compact', 'val.size.normal', 'val.size.large', 'val.theme.graphite', 'val.theme.paper',
  'val.theme.phosphor', 'val.theme.high_contrast', 'val.gamma.emulator', 'val.gamma.hardware',
  'val.speed.natural', 'val.speed.fast', 'val.speed.instant', 'val.motion.full', 'val.motion.reduced',
  'val.sound.off', 'val.sound.quiet', 'val.sound.all', 'val.on', 'val.off',
  'val.approvals.reads_auto', 'val.approvals.ask_all', 'lang.ko', 'lang.en', 'lang.ja',
];
// lang.* must be the language's own name in every UI language (contract 5.2).
const LANG_NAMES = { 'lang.ko': '한국어', 'lang.en': 'English', 'lang.ja': '日本語' };

// fontconv body ranges R1-R12 (contract 3.1). R11 = JIS X 0208 + 3-cut intersection extras,
// which equals the intersection inside U+4E00-9FFF (JIS completeness is fontconv's assert).
const RANGES = [
  [0x20, 0x7E], [0xA0, 0xFF], [0x2010, 0x205E],
  [0x2190, 0x21FF], [0x2200, 0x22FF], [0x2500, 0x257F], [0x2580, 0x259F], [0x25A0, 0x25FF], [0x2600, 0x26FF],
  [0x391, 0x3C9], [0x401, 0x451], [0x3000, 0x303F], [0x3041, 0x3096], [0x3099, 0x309F], [0x30A0, 0x30FF],
  [0x3131, 0x3163], [0xAC00, 0xD7A3], [0x4E00, 0x9FFF], [0xFF01, 0xFF5E], [0xFFE0, 0xFFE6],
];
const inRanges = cp => RANGES.some(([a, b]) => cp >= a && cp <= b);

const errors = [];
const warnings = [];
const fail = m => errors.push(m);
function die() {
  if (!errors.length) return;
  for (const e of errors) console.error('strgen: ERROR: ' + e);
  console.error(`strgen: ${errors.length} error(s), no output written`);
  process.exit(1);
}
const U = cp => 'U+' + cp.toString(16).toUpperCase().padStart(4, '0');

// ---------------------------------------------------------------- font source
// Returns { source, advOf(cutName, cp) -> number|null (null = not covered) }
function loadFontFromMetrics(file) {
  const m = JSON.parse(fs.readFileSync(file, 'utf8'));
  if (m.schema !== 1) throw new Error('font_metrics.json schema != 1');
  const g = m.gid;
  const kanjiIndex = new Map();
  (m.kanji.cps || []).forEach((cp, i) => kanjiIndex.set(cp, i));
  const runs = m.runs || [];
  function gidOf(cp) {
    if (cp >= 0x20 && cp <= 0x7E) return g.ascii + (cp - 0x20);
    if (cp >= 0xAC00 && cp <= 0xD7A3) return g.hangul + (cp - 0xAC00);
    if (kanjiIndex.has(cp)) return m.kanji.base + kanjiIndex.get(cp);
    for (const r of runs) if (cp >= r.first && cp < r.first + r.count) return r.gid_base + (cp - r.first);
    return null;
  }
  const adv = {};
  for (const c of m.cuts) adv[c.name] = Buffer.from(c.adv_b64, 'base64');
  for (const name of Object.keys(CUTS)) {
    if (!adv[name]) throw new Error(`font_metrics.json has no cut "${name}"`);
    if (adv[name].length !== g.total) throw new Error(`font_metrics.json ${name} adv length ${adv[name].length} != gid.total ${g.total}`);
  }
  return {
    source: 'bridge/assets/font_metrics.json',
    advOf(cut, cp) { const gid = gidOf(cp); return gid === null ? null : adv[cut][gid]; },
  };
}

function parseBdfAdvances(file) {
  const text = fs.readFileSync(file, 'latin1');
  const map = new Map();
  let enc = -1, dw = null;
  for (const line of text.split(/\r?\n/)) {
    if (line.startsWith('STARTCHAR')) { enc = -1; dw = null; }
    else if (line.startsWith('ENCODING ')) enc = parseInt(line.slice(9), 10);
    else if (line.startsWith('DWIDTH ')) dw = parseInt(line.slice(7).trim().split(/\s+/)[0], 10);
    else if (line.startsWith('ENDCHAR')) { if (enc >= 0 && dw !== null) map.set(enc, dw); }
  }
  if (map.size === 0) throw new Error(`no glyphs parsed from ${file}`);
  return map;
}

function loadFontFromBdf() {
  const cuts = {};
  for (const [name, f] of Object.entries(CUTS)) cuts[name] = parseBdfAdvances(path.join(BDF_DIR, f));
  const names = Object.keys(CUTS);
  const covered = cp => inRanges(cp) && names.every(n => cuts[n].has(cp));
  return {
    source: 'fonts/galmuri/*.bdf (fallback)',
    advOf(cut, cp) { return covered(cp) ? cuts[cut].get(cp) : null; },
  };
}

let font;
try {
  if (fs.existsSync(METRICS)) font = loadFontFromMetrics(METRICS);
  else {
    warnings.push('bridge/assets/font_metrics.json not found - measuring with the BDFs directly (run tools/fontconv first for the real gid space)');
    font = loadFontFromBdf();
  }
} catch (e) {
  fail(`font source: ${e.message}`);
  die();
}

// ---------------------------------------------------------------- input
let raw;
try { raw = fs.readFileSync(INPUT, 'utf8'); } catch (e) { fail(`cannot read assets/ui-strings.json: ${e.message}`); die(); }
if (raw.charCodeAt(0) === 0xFEFF) fail('assets/ui-strings.json has a UTF-8 BOM');
let doc;
try { doc = JSON.parse(raw); } catch (e) { fail(`assets/ui-strings.json: JSON parse error: ${e.message}`); die(); }

if (doc.schema !== 1) fail('schema must be 1');
if (JSON.stringify(doc.langs) !== JSON.stringify(LANGS)) fail(`langs must be ${JSON.stringify(LANGS)}`);
const rules = Array.isArray(doc.fit_rules) ? doc.fit_rules : (fail('fit_rules must be an array'), []);
function checkFit(f, where) {
  if (!f || typeof f !== 'object') { fail(`${where}: fit must be an object`); return false; }
  if (!(f.cut in CUTS)) { fail(`${where}: unknown cut "${f.cut}" (want ${Object.keys(CUTS).join('/')})`); return false; }
  if (!Number.isInteger(f.max_px) || f.max_px <= 0) { fail(`${where}: max_px must be a positive integer`); return false; }
  return true;
}
rules.forEach((r, i) => {
  if (typeof r.prefix !== 'string' || !r.prefix) fail(`fit_rules[${i}]: prefix required`);
  checkFit(r, `fit_rules[${i}]`);
});
const seenPrefix = new Set();
for (const r of rules) { if (seenPrefix.has(r.prefix)) fail(`fit_rules: duplicate prefix "${r.prefix}"`); seenPrefix.add(r.prefix); }

const strings = doc.strings;
if (!strings || typeof strings !== 'object' || Array.isArray(strings)) { fail('strings must be an object'); die(); }

// Duplicate keys are silently merged by JSON.parse: scan the raw "strings" body for them.
{
  const body = raw.slice(raw.indexOf('"strings"'));
  const counts = new Map();
  for (const m of body.matchAll(/"([^"\\]+)"\s*:\s*\{\s*"(?:ko|en|ja)"/g)) counts.set(m[1], (counts.get(m[1]) || 0) + 1);
  for (const [k, n] of counts) if (n > 1) fail(`duplicate string id "${k}" (${n}x)`);
}

const ids = Object.keys(strings);
const enumOf = id => 'STR_' + id.toUpperCase().replace(/[.\-]/g, '_');
const enumSeen = new Map();
for (const id of ids) {
  if (!/^[a-z][a-z0-9_]*(\.[a-z0-9_\-]+)*$/.test(id)) fail(`bad id "${id}" (lowercase dotted)`);
  const e = enumOf(id);
  if (enumSeen.has(e)) fail(`ids "${enumSeen.get(e)}" and "${id}" both map to ${e}`);
  enumSeen.set(e, id);
}
for (const id of REQUIRED) if (!(id in strings)) fail(`required M1 id missing: ${id}`);

function fitFor(id, entry) {
  if (entry.fit !== undefined) return checkFit(entry.fit, `${id}.fit`) ? entry.fit : null;
  let best = null;
  for (const r of rules) if (id.startsWith(r.prefix) && (!best || r.prefix.length > best.prefix.length)) best = r;
  return best;
}

// ---------------------------------------------------------------- checks
const report = [];
for (const id of ids) {
  const e = strings[id];
  if (!e || typeof e !== 'object' || Array.isArray(e)) { fail(`${id}: entry must be an object`); continue; }
  for (const k of Object.keys(e)) if (!LANGS.includes(k) && k !== 'fit') fail(`${id}: unknown key "${k}"`);
  const fit = fitFor(id, e);
  const row = { id, fit, w: {} };
  for (const lang of LANGS) {
    const s = e[lang];
    if (typeof s !== 'string') { fail(`${id}: missing "${lang}"`); continue; }
    if (s.length === 0) { fail(`${id}.${lang}: empty string`); continue; }
    if (s !== s.normalize('NFC')) fail(`${id}.${lang}: not NFC`);
    if (LANG_NAMES[id] && s !== LANG_NAMES[id]) fail(`${id}.${lang}: must be "${LANG_NAMES[id]}" in every language`);
    let lineW = 0, maxW = 0;
    const missing = [];
    for (const ch of s) {
      const cp = ch.codePointAt(0);
      if (cp === 0x0A) { maxW = Math.max(maxW, lineW); lineW = 0; continue; }
      if (cp < 0x20 || (cp >= 0x7F && cp < 0xA0) || (cp >= 0xD800 && cp <= 0xDFFF)) { fail(`${id}.${lang}: control/invalid char ${U(cp)}`); continue; }
      // (1) coverage: the body gid space is shared by all three cuts, so check it with the fit
      // cut if any, else Galmuri9 (any body cut gives the same answer).
      const a = font.advOf(fit ? fit.cut : 'galmuri9', cp);
      if (a === null) { missing.push(`${ch} ${U(cp)}`); continue; }
      lineW += a;
    }
    maxW = Math.max(maxW, lineW);
    if (missing.length) fail(`${id}.${lang}: not in font coverage (would draw tofu): ${[...new Set(missing)].join(', ')}  "${s}"`);
    row.w[lang] = maxW;
    // (2) width
    if (fit && maxW > fit.max_px) fail(`${id}.${lang}: ${maxW}px > ${fit.max_px}px (${fit.cut})  "${s}"`);
  }
  report.push(row);
}
die();

// ---------------------------------------------------------------- C output
function cString(s) {
  let out = '"';
  for (const b of Buffer.from(s, 'utf8')) {
    if (b === 0x22) out += '\\"';
    else if (b === 0x5C) out += '\\\\';
    else if (b === 0x3F) out += '\\?';            // no trigraphs
    else if (b === 0x0A) out += '\\n';
    else if (b >= 0x20 && b < 0x7F) out += String.fromCharCode(b);
    else out += '\\' + b.toString(8).padStart(3, '0');
  }
  return out + '"';
}

const HEADER = '// GENERATED by tools/strgen from assets/ui-strings.json. Do not edit.\n';
let H = HEADER + `#ifndef LBA_GEN_STRINGS_H
#define LBA_GEN_STRINGS_H

#include <tonc_types.h>

typedef enum UiLang { UI_LANG_KO = 0, UI_LANG_EN = 1, UI_LANG_JA = 2, UI_LANG_COUNT = 3 } UiLang;

typedef enum StrId {
`;
ids.forEach((id, i) => { H += `    ${enumOf(id)} = ${i},\n`; });
H += `    STR_COUNT = ${ids.length}
} StrId;

// UTF-8, NUL-terminated, NFC. Index with StrId.
extern const char *const g_strings_ko[STR_COUNT];
extern const char *const g_strings_en[STR_COUNT];
extern const char *const g_strings_ja[STR_COUNT];
extern const char *const *const g_strings[UI_LANG_COUNT];

static inline const char *str_get(UiLang lang, StrId id) { return g_strings[lang][id]; }

#endif // LBA_GEN_STRINGS_H
`;

const files = [['strings.h', H]];
for (const lang of LANGS) {
  let C = HEADER + `#include "strings.h"\n\nconst char *const g_strings_${lang}[STR_COUNT] = {\n`;
  for (const id of ids) C += `    [${enumOf(id)}] = ${cString(strings[id][lang])},\n`;
  C += `};\n`;
  files.push([`strings_${lang}.c`, C]);
}
files.push(['strings.c', HEADER + `#include "strings.h"

const char *const *const g_strings[UI_LANG_COUNT] = {
    [UI_LANG_KO] = g_strings_ko,
    [UI_LANG_EN] = g_strings_en,
    [UI_LANG_JA] = g_strings_ja,
};
`]);

for (const [, c] of files) if (/[^\x00-\x7F]/.test(c)) { fail('internal: non-ASCII byte in generated C'); die(); }

function writeIfChanged(file, content) {
  const buf = Buffer.from(content, 'utf8');
  if (fs.existsSync(file) && fs.readFileSync(file).equals(buf)) return 'unchanged';
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, buf);
  return 'written';
}

// ---------------------------------------------------------------- report
for (const w of warnings) console.warn('strgen: WARNING: ' + w);
console.log(`strgen: font source: ${font.source}`);
console.log(`strgen: ${ids.length} ids x ${LANGS.length} langs, all chars covered`);
const tight = report.filter(r => r.fit).map(r => {
  const worst = Math.max(...LANGS.map(l => r.w[l]));
  return { ...r, worst, slack: r.fit.max_px - worst };
}).sort((a, b) => a.slack - b.slack);
console.log('strgen: tightest fits (px used / limit, ko en ja):');
for (const r of tight.slice(0, 12)) {
  console.log(`strgen:   ${r.id.padEnd(26)} ${String(r.worst).padStart(3)}/${String(r.fit.max_px).padEnd(3)} ${r.fit.cut.padEnd(9)} ko ${r.w.ko} en ${r.w.en} ja ${r.w.ja}`);
}
console.log(`strgen: ${tight.length} ids width-checked, ${report.length - tight.length} unconstrained (${report.filter(r => !r.fit).map(r => r.id).join(', ')})`);
for (const [f, c] of files) console.log(`strgen: rom/gen/${f}: ${writeIfChanged(path.join(GEN_DIR, f), c)}`);
