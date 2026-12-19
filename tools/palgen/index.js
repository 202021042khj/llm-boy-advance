// palgen - assets/themes/*.json -> rom/gen/palettes.{h,c} (+ app/src/styles/tokens.css if app/ exists)
// Contract: docs/m1/contracts.md section 4. Spec 5.1, 5.2, 11.5.
// Node 24 built-ins only. Deterministic output, files rewritten only when content changes.
// Run from the repo root: node tools/palgen

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const THEME_DIR = path.join(ROOT, 'assets', 'themes');
const GEN_DIR = path.join(ROOT, 'rom', 'gen');
const APP_DIR = path.join(ROOT, 'app');
const CSS_OUT = path.join(APP_DIR, 'src', 'styles', 'tokens.css');

// PalRole order (rom/src/gfx/palette_roles.h).
const ROLES = [
  'paper', 'paper-2', 'paper-3', 'rule', 'ink-dim', 'ink', 'ink-hi', 'accent',
  'accent-dim', 'add', 'add-bg', 'del', 'del-bg', 'stderr', 'code-dim', 'reserved',
];
// ThemeId order (palette_roles.h).
const THEME_FILES = ['graphite.json', 'paper.json', 'phosphor.json', 'high-contrast.json', 'pocket.json'];
const THEME_IDS = ['graphite', 'paper', 'phosphor', 'high-contrast', 'pocket'];
const GAMMA_EXP = 0.6;
const BANKS_PER_THEME = 2;   // BG bank 0 + OBJ bank 0 (same 32 bytes)
const MAX_BANKS = 16;

// Spec 5.1 table: u16 column, idx 0..14 (15 is per-theme reserved). Self-check source.
const SPEC_U16 = {
  graphite: [0x0C64, 0x14A6, 0x1D09, 0x254C, 0x3E33, 0x5F5B, 0x6FBE, 0x1ADF,
             0x0DB4, 0x330D, 0x1525, 0x255D, 0x1089, 0x3A19, 0x35D0],
  paper:    [0x637C, 0x5719, 0x4696, 0x3A12, 0x254C, 0x1085, 0x0842, 0x0154,
             0x11F8, 0x11C4, 0x5376, 0x0C96, 0x52BD, 0x14D2, 0x298D],
};
// (The spec 5.1 hex column is display-only and rounds inconsistently, so only u16 is checked.)
// Spec 5.2 shell/LED tokens (not palette roles).
const WEB_EXTRA = {
  'shell': 'oklch(26% .01 60)',
  'shell-edge': 'oklch(33% .012 60)',
  'shell-day': 'oklch(86% .015 80)',
  'led-off': '#33405A',
  'led-data': '#3CE0B4',
  'led-approval': '#FFB531',
  'led-error': '#EF524A',
};

const errors = [];
function fail(msg) { errors.push(msg); }
function die() {
  if (errors.length) {
    for (const e of errors) console.error('palgen: ERROR: ' + e);
    console.error(`palgen: ${errors.length} error(s), no output written`);
    process.exit(1);
  }
}

function isInt5(v) { return Number.isInteger(v) && v >= 0 && v <= 31; }

function resolveTheme(theme, file) {
  const roles = theme.roles;
  if (!roles || typeof roles !== 'object' || Array.isArray(roles)) {
    fail(`${file}: "roles" must be an object`);
    return null;
  }
  for (const k of Object.keys(roles)) if (!ROLES.includes(k)) fail(`${file}: unknown role "${k}"`);
  for (const k of ROLES) if (!(k in roles)) fail(`${file}: missing role "${k}" (all 16 roles are required)`);
  if (errors.length) return null;

  const out = {};
  const visiting = new Set();
  function resolve(role, chain) {
    if (out[role]) return out[role];
    if (visiting.has(role)) { fail(`${file}: reference cycle ${[...chain, role].join(' -> ')}`); return null; }
    visiting.add(role);
    const v = roles[role];
    let rgb = null;
    if (Array.isArray(v)) {
      if (v.length === 3 && v.every(isInt5)) rgb = v.slice();
      else fail(`${file}: ${role}: [r,g,b] must be three integers 0..31`);
    } else if (typeof v === 'string') {
      const m = /^#([0-9A-Fa-f]{2})([0-9A-Fa-f]{2})([0-9A-Fa-f]{2})$/.exec(v);
      if (m) rgb = [1, 2, 3].map(i => parseInt(m[i], 16) >> 3);
      else fail(`${file}: ${role}: bad color string "${v}" (want #RRGGBB)`);
    } else if (v && typeof v === 'object' && 'ref' in v && Object.keys(v).length === 1) {
      if (!ROLES.includes(v.ref)) fail(`${file}: ${role}: ref to unknown role "${v.ref}"`);
      else { const r = resolve(v.ref, [...chain, role]); if (r) rgb = r.slice(); }
    } else if (v && typeof v === 'object' && 'mix' in v && Object.keys(v).length === 1) {
      const mx = v.mix;
      if (!Array.isArray(mx) || mx.length !== 3 || typeof mx[2] !== 'number' || !Number.isFinite(mx[2])) {
        fail(`${file}: ${role}: mix must be [roleA, roleB, t]`);
      } else if (!ROLES.includes(mx[0]) || !ROLES.includes(mx[1])) {
        fail(`${file}: ${role}: mix refers to unknown role`);
      } else {
        const a = resolve(mx[0], [...chain, role]);
        const b = resolve(mx[1], [...chain, role]);
        if (a && b) {
          const t = mx[2];
          // rgb5 per component: round(a + (b - a) * t). No clamping: out of range fails.
          rgb = [0, 1, 2].map(i => Math.round(a[i] + (b[i] - a[i]) * t));
          if (!rgb.every(isInt5)) {
            fail(`${file}: ${role}: mix result ${JSON.stringify(rgb)} out of 0..31`);
            rgb = null;
          }
        }
      }
    } else {
      fail(`${file}: ${role}: unsupported value ${JSON.stringify(v)}`);
    }
    visiting.delete(role);
    if (rgb) out[role] = rgb;
    return rgb;
  }
  for (const r of ROLES) resolve(r, []);
  if (errors.length) return null;
  return ROLES.map(r => out[r]);
}

const u16Of = ([r, g, b]) => r | (g << 5) | (b << 10);
const c8 = c => (c << 3) | (c >> 2);
const hex2 = n => n.toString(16).toUpperCase().padStart(2, '0');
const hexOf = ([r, g, b]) => '#' + hex2(c8(r)) + hex2(c8(g)) + hex2(c8(b));
const hex4 = n => '0x' + n.toString(16).toUpperCase().padStart(4, '0');
const gammaLift = c => Math.round(31 * Math.pow(c / 31, GAMMA_EXP));

function writeIfChanged(file, content) {
  const buf = Buffer.from(content, 'utf8');
  if (fs.existsSync(file) && fs.readFileSync(file).equals(buf)) return 'unchanged';
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, buf);
  return 'written';
}

// ---- load ----
const themes = [];
for (let i = 0; i < THEME_FILES.length; i++) {
  const file = THEME_FILES[i];
  const p = path.join(THEME_DIR, file);
  if (!fs.existsSync(p)) { fail(`missing assets/themes/${file}`); continue; }
  let theme;
  try { theme = JSON.parse(fs.readFileSync(p, 'utf8')); }
  catch (e) { fail(`${file}: JSON parse error: ${e.message}`); continue; }
  if (theme.schema !== 1) fail(`${file}: schema must be 1`);
  if (theme.index !== i) fail(`${file}: index ${theme.index} != ThemeId ${i}`);
  if (theme.id !== THEME_IDS[i]) fail(`${file}: id "${theme.id}" != "${THEME_IDS[i]}"`);
  if (typeof theme.label !== 'string' || !theme.label) fail(`${file}: label required`);
  const rgb = resolveTheme(theme, file);
  if (rgb) themes.push({ file, id: theme.id, label: theme.label, rgb, web: theme.web || null });
}
for (const f of fs.existsSync(THEME_DIR) ? fs.readdirSync(THEME_DIR) : []) {
  if (f.endsWith('.json') && !THEME_FILES.includes(f)) fail(`unexpected theme file assets/themes/${f} (ThemeId has ${THEME_FILES.length} entries)`);
}
die();

// ---- self-checks ----
for (const t of themes) {
  const spec = SPEC_U16[t.id];
  if (!spec) continue;
  for (let i = 0; i < spec.length; i++) {
    const got = u16Of(t.rgb[i]);
    if (got !== spec[i]) fail(`${t.id}.${ROLES[i]}: u16 ${hex4(got)} != spec 5.1 ${hex4(spec[i])}`);
  }
}
if (themes.length !== THEME_FILES.length) fail(`expected ${THEME_FILES.length} themes, got ${themes.length}`);
if (themes.length * BANKS_PER_THEME > MAX_BANKS) fail('palette bank budget exceeded');
// Each theme loads into BG bank 0 + OBJ bank 0 only (1 + 1 <= 16 banks).
if (BANKS_PER_THEME > MAX_BANKS) fail('per-theme bank budget exceeded');
for (const t of themes) {
  // Text legibility: ink must differ from paper (OBJ idx 0 is transparent, never used as color).
  if (u16Of(t.rgb[5]) === u16Of(t.rgb[0])) fail(`${t.id}: ink == paper`);
}
die();

// ---- tables ----
const pal = themes.map(t => [
  t.rgb.map(u16Of),                                         // GAMMA_EMULATOR
  t.rgb.map(c => u16Of(c.map(gammaLift))),                  // GAMMA_HARDWARE
]);
for (const p of pal) for (const g of p) for (const v of g) if (v < 0 || v > 0x7FFF) fail('u16 out of RGB555 range');
die();

// ---- palettes.h ----
const H = `// GENERATED by tools/palgen from assets/themes/*.json. Do not edit.
#ifndef LBA_GEN_PALETTES_H
#define LBA_GEN_PALETTES_H

#include <tonc_types.h>
#include "gfx/palette_roles.h"

#define PALGEN_THEME_COUNT ${THEME_FILES.length}

// [ThemeId][GammaId][PalRole], RGB555 = r | g<<5 | b<<10.
// The same 16 colors go to BG bank 0 and OBJ bank 0 (OBJ idx 0 is transparent).
extern const u16 g_theme_pal[THEME_COUNT][GAMMA_COUNT][PAL_ROLE_COUNT];

#endif // LBA_GEN_PALETTES_H
`;

let C = `// GENERATED by tools/palgen from assets/themes/*.json. Do not edit.
#include "palettes.h"

_Static_assert(PALGEN_THEME_COUNT == THEME_COUNT, "palgen theme count != ThemeId count");
_Static_assert(PAL_ROLE_COUNT == 16, "palgen expects 16 palette roles");
_Static_assert(GAMMA_COUNT == 2, "palgen expects 2 gamma variants");

// GAMMA_HARDWARE: c' = round(31 * (c/31)^${GAMMA_EXP}) per rgb5 component.
const u16 g_theme_pal[THEME_COUNT][GAMMA_COUNT][PAL_ROLE_COUNT] __attribute__((aligned(4))) = {
`;
themes.forEach((t, ti) => {
  C += `    // ${ti}: ${t.id}\n    {\n`;
  ['emulator', 'hardware'].forEach((gname, gi) => {
    C += `        { // ${gname}\n`;
    for (let r = 0; r < 16; r += 4) {
      const row = [];
      for (let k = r; k < r + 4; k++) row.push(hex4(pal[ti][gi][k]) + ',');
      C += `            ${row.join(' ')}  // ${ROLES.slice(r, r + 4).join(' ')}\n`;
    }
    C += `        },\n`;
  });
  C += `    },\n`;
});
C += `};\n`;

const results = [];
results.push(['rom/gen/palettes.h', writeIfChanged(path.join(GEN_DIR, 'palettes.h'), H)]);
results.push(['rom/gen/palettes.c', writeIfChanged(path.join(GEN_DIR, 'palettes.c'), C)]);

// ---- web tokens (spec 5.2) ----
function buildCss() {
  let s = `/* GENERATED by tools/palgen from assets/themes/*.json. Do not edit. */\n`;
  const graphite = themes[0];
  s += `:root {\n`;
  for (let i = 0; i < 15; i++) {
    const r = ROLES[i];
    const v = (graphite.web && graphite.web[r]) || hexOf(graphite.rgb[i]);
    s += `  --color-${r}: ${v};\n`;
  }
  for (const [k, v] of Object.entries(WEB_EXTRA)) s += `  --color-${k}: ${v};\n`;
  s += `}\n`;
  for (const t of themes) {
    s += `\n[data-theme="${t.id}"] {\n`;
    for (let i = 0; i < 16; i++) s += `  --rom-${ROLES[i]}: ${hexOf(t.rgb[i])};\n`;
    s += `}\n`;
  }
  return s;
}
const css = buildCss();
if (fs.existsSync(APP_DIR)) {
  results.push(['app/src/styles/tokens.css', writeIfChanged(CSS_OUT, css)]);
} else {
  results.push(['app/src/styles/tokens.css', 'skipped (no app/ yet)']);
}

// ---- report ----
for (const t of themes) {
  const lifted = pal[themes.indexOf(t)][1];
  console.log(`palgen: ${t.id.padEnd(13)} ${t.rgb.map(c => hex4(u16Of(c))).join(' ')}`);
  console.log(`palgen: ${''.padEnd(13)} ${lifted.map(hex4).join(' ')}  (hardware gamma)`);
}
for (const [f, st] of results) console.log(`palgen: ${f}: ${st}`);
