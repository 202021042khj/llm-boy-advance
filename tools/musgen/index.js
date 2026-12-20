// musgen - assets/music/*.mml -> rom/gen/music_data.h, music_data.c (PSG BGM tables)
// Format: see the comment header of assets/music/main.mml.
// only when their content changes. Exit 1 on any error (bar check, loop/length mismatch, range).
//
// Event stream per channel (read by rom/src/core/sound.c, once per frame):
//   0x00 d        rest d frames (channel silent)
//   0x01-0x7F d   note (MIDI number; ch4: drum table index + 1), sounds d frames
//   0x80|i        instrument i (k_mus_inst), no time
//   0xFD d        hold: keep the current note d more frames (long notes)
//   0xFE          loop point
//   0xFF          end of track: jump to the loop point
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SRC = path.join(ROOT, 'assets', 'music');
const GEN = path.join(ROOT, 'rom', 'gen');
const FPS = 16777216 / 280896;        // 59.7275 Hz
const WHOLE = 192;                    // ticks per whole note (48 per quarter)

// Wave shapes for ch3 (32 x 4-bit samples). Simple, original shapes.
const WAVES = {
  tri: Array.from({ length: 32 }, (_, i) => (i < 16 ? i : 31 - i)),
  soft: Array.from({ length: 32 }, (_, i) => Math.round(7.5 + 7.5 * Math.sin((2 * Math.PI * i) / 32) * 0.8 + 7.5 * 0.2 * Math.sin((4 * Math.PI * i) / 32))),
};
// Noise drums: env vol, env step (decrease), SOUND4CNT_H low byte (bits 0-2 r, 3 width, 4-7 s).
const DRUMS = {
  k: { vol: 13, step: 1, nf: 0x64 },   // kick: low, fast decay
  s: { vol: 12, step: 2, nf: 0x32 },   // snare
  h: { vol: 7, step: 1, nf: 0x01 },    // closed hat
  o: { vol: 6, step: 3, nf: 0x01 },    // open hat
  x: { vol: 10, step: 6, nf: 0x21 },   // crash / swell
};

let errors = 0;
const fail = (file, msg) => { console.error(`musgen: ${file}: ${msg}`); errors++; };

function parseSong(file, text) {
  const song = { file, id: null, title: '', tempo: 120, bar: WHOLE, insts: {}, ch: ['', '', '', ''] };
  for (const raw of text.split('\n')) {
    const line = raw.replace(/#.*/, '').trim();
    if (!line) continue;
    let m;
    if ((m = line.match(/^([1-4]):(.*)$/))) { song.ch[+m[1] - 1] += ' ' + m[2]; continue; }
    const [kw, ...rest] = line.split(/\s+/);
    if (kw === 'id') song.id = rest[0];
    else if (kw === 'title') song.title = rest.join(' ');
    else if (kw === 'tempo') song.tempo = +rest[0];
    else if (kw === 'measure') { const [n, d] = rest[0].split('/').map(Number); song.bar = (WHOLE / d) * n; }
    else if (kw === 'inst') {
      const [name, kind, ...kv] = rest;
      const o = { kind, duty: 2, vol: 10, env: 0, gate: 1, sweep: 0x08, wave: 'tri', level: 1, scale: 15 };
      for (const p of kv) { const [k, v] = p.split('='); o[k] = k === 'wave' ? v : Number(v); }
      if (!['sq', 'wave', 'noise'].includes(kind)) fail(file, `inst ${name}: kind ${kind}`);
      if (kind === 'wave' && !WAVES[o.wave]) fail(file, `inst ${name}: wave ${o.wave}`);
      song.insts[name] = o;
    } else fail(file, `unknown line: ${line}`);
  }
  if (!song.id) fail(file, 'missing id');
  return song;
}

function tokenize(file, s, drums) {
  const re = drums
    ? /\s+|(\|)|(L)|@(\w+)|v(\d+)|(\[)|\](\d*)|([ksohx])(\d+)?(\.*)|r(\d+)?(\.*)|\^(\d+)?(\.*)|l(\d+)(\.*)|(.)/gy
    : /\s+|(\|)|(L)|@(\w+)|v(\d+)|(\[)|\](\d*)|([a-g][+#-]*)(\d+)?(\.*)|r(\d+)?(\.*)|\^(\d+)?(\.*)|l(\d+)(\.*)|o(\d)|(<)|(>)|(.)/gy;
  const out = []; let m;
  while (re.lastIndex < s.length && (m = re.exec(s))) {
    if (m[0].trim() === '') continue;
    if (m[1]) out.push({ t: 'bar' });
    else if (m[2]) out.push({ t: 'loop' });
    else if (m[3]) out.push({ t: 'inst', v: m[3] });
    else if (m[4]) out.push({ t: 'vol', v: +m[4] });
    else if (m[5]) out.push({ t: '[' });
    else if (m[0][0] === ']') out.push({ t: ']', n: m[6] ? +m[6] : 2 });
    else if (m[7]) out.push({ t: 'note', v: m[7], len: m[8], dots: m[9].length });
    else if (m[10] !== undefined || m[0][0] === 'r') out.push({ t: 'rest', len: m[10], dots: m[11].length });
    else if (m[0][0] === '^') out.push({ t: 'tie', len: m[12], dots: m[13].length });
    else if (m[0][0] === 'l') out.push({ t: 'len', len: m[14], dots: m[15].length });
    else if (!drums && m[16]) out.push({ t: 'oct', v: +m[16] });
    else if (!drums && m[17]) out.push({ t: '<' });
    else if (!drums && m[18]) out.push({ t: '>' });
    else { fail(file, `bad token '${m[0]}' near '${s.slice(Math.max(0, re.lastIndex - 12), re.lastIndex + 8)}'`); break; }
  }
  return out;
}

function expand(file, toks) {
  const stack = [[]];
  for (const t of toks) {
    if (t.t === '[') stack.push([]);
    else if (t.t === ']') {
      if (stack.length < 2) { fail(file, 'unmatched ]'); continue; }
      const body = stack.pop();
      for (let i = 0; i < t.n; i++) stack[stack.length - 1].push(...body);
    } else stack[stack.length - 1].push(t);
  }
  if (stack.length !== 1) fail(file, 'unmatched [');
  return stack[0];
}

const SEMI = { c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 };
function ticksOf(file, len, dots, dflt) {
  let t = len ? WHOLE / +len : dflt;
  if (!Number.isInteger(t)) fail(file, `length ${len}`);
  let add = t; for (let i = 0; i < dots; i++) { add /= 2; t += add; }
  return t;
}

// -> { events: [{pitch|0, ticks, inst}], loopTick|null, total }
function interpret(song, ci) {
  const drums = ci === 3, file = `${song.file} ch${ci + 1}`;
  const toks = expand(file, tokenize(file, song.ch[ci], drums));
  let oct = 4, dflt = WHOLE / 8, inst = null, vol = null, pos = 0, loopTick = null, lastBar = null;
  const ev = [];
  for (const t of toks) {
    switch (t.t) {
    case 'bar':
      if (lastBar !== null && pos - lastBar !== song.bar) fail(file, `bar check at tick ${pos}: bar has ${pos - lastBar} ticks, want ${song.bar}`);
      lastBar = pos; break;
    case 'loop': loopTick = pos; ev.push({ loop: true }); break;
    case 'inst': inst = song.insts[t.v]; vol = null; if (!inst) fail(file, `unknown inst @${t.v}`); break;
    case 'vol': vol = t.v; break;
    case 'len': dflt = ticksOf(file, t.len, t.dots, dflt); break;
    case 'oct': oct = t.v; break;
    case '<': oct--; break;
    case '>': oct++; break;
    case 'rest': { const n = ticksOf(file, t.len, t.dots, dflt); ev.push({ pitch: 0, ticks: n }); pos += n; break; }
    case 'tie': { const n = ticksOf(file, t.len, t.dots, dflt); const last = [...ev].reverse().find((e) => !e.loop);
      if (!last) fail(file, 'tie without a note'); else last.ticks += n; pos += n; break; }
    case 'note': {
      const n = ticksOf(file, t.len, t.dots, dflt);
      if (!inst) { fail(file, 'note before any @inst'); break; }
      let pitch;
      if (drums) pitch = t.v;
      else {
        pitch = 12 * (oct + 1) + SEMI[t.v[0]];
        for (const c of t.v.slice(1)) pitch += c === '-' ? -1 : 1;
        if (pitch < 36 || pitch > 108) fail(file, `pitch ${t.v} o${oct} out of range`);
      }
      ev.push({ pitch, ticks: n, inst: vol === null ? inst : { ...inst, vol } });
      pos += n; break;
    }
    default: break;
    }
  }
  return { events: ev, loopTick, total: pos };
}

// ---- global tables ----------------------------------------------------------------
const instTab = [], instKey = new Map(), drumTab = [], drumKey = new Map(), waveNames = Object.keys(WAVES);
function instIndex(o) {
  let duty = 0, env = 0, aux = 0, kind = 0;
  if (o.kind === 'sq') { kind = 0; duty = o.duty & 3; aux = o.sweep & 0x7F; }
  if (o.kind === 'wave') { kind = 1; duty = [0, 1, 2, 3][o.level & 3]; aux = waveNames.indexOf(o.wave); }
  if (o.kind === 'noise') kind = 2;
  if (o.kind !== 'wave') {
    const v = Math.max(0, Math.min(15, o.vol | 0)), e = o.env | 0;
    env = (v << 4) | (e > 0 ? 8 : 0) | Math.min(7, Math.abs(e));
  }
  const key = [kind, duty, env, aux].join(',');
  if (!instKey.has(key)) { instKey.set(key, instTab.length); instTab.push({ kind, duty, env, aux }); }
  return instKey.get(key);
}
function drumIndex(letter, scale) {
  const d = DRUMS[letter], vol = Math.max(1, Math.round((d.vol * scale) / 15));
  const key = `${letter},${vol}`;
  if (!drumKey.has(key)) { drumKey.set(key, drumTab.length); drumTab.push({ env: (vol << 4) | d.step, nf: d.nf, name: letter }); }
  return drumKey.get(key);
}

function encode(song, ci, tr, frameAt) {
  const it = []; let tick = 0, lastInst = -1;   // items: [cmd] or [byte, frames]
  const dur = (b, f, holdByte) => { let first = true; while (f > 0) { const d = Math.min(255, f); it.push([first ? b : holdByte, d]); f -= d; first = false; } };
  for (const e of tr.events) {
    if (e.loop) { it.push([0xFE]); lastInst = -1; continue; }
    const f = frameAt(tick + e.ticks) - frameAt(tick); tick += e.ticks;
    if (f <= 0) { fail(song.file, `ch${ci + 1}: event shorter than a frame at tick ${tick}`); continue; }
    if (!e.pitch) { dur(0x00, f, 0x00); continue; }
    const ii = instIndex(e.inst);
    if (ii > 0x7C) fail(song.file, 'too many instruments');
    if (ii !== lastInst) { it.push([0x80 | ii]); lastInst = ii; }
    const pitch = ci === 3 ? drumIndex(e.pitch, e.inst.scale ?? 15) + 1 : e.pitch;
    const gate = ci === 3 ? 1 : e.inst.gate;
    const on = gate >= 1 ? f : Math.max(1, Math.min(f, Math.round(f * gate)));
    dur(pitch, on, 0xFD);
    if (f - on > 0) dur(0x00, f - on, 0x00);
  }
  it.push([0xFF]);
  const m = [];
  for (const x of it) {
    const p = m[m.length - 1];
    if (x.length === 2 && x[0] === 0 && p && p.length === 2 && p[0] === 0 && p[1] + x[1] <= 255) { p[1] += x[1]; continue; }
    m.push([...x]);
  }
  return m.flat();
}

// ---- main -------------------------------------------------------------------------
const files = fs.existsSync(SRC) ? fs.readdirSync(SRC).filter((f) => f.endsWith('.mml')).sort() : [];
const songs = [];
for (const f of files) {
  const song = parseSong(f, fs.readFileSync(path.join(SRC, f), 'utf8'));
  const trs = [0, 1, 2, 3].map((ci) => interpret(song, ci));
  const total = Math.max(...trs.map((t) => t.total));
  const loops = [...new Set(trs.filter((t) => t.events.length).map((t) => t.loopTick))];
  if (loops.length !== 1) fail(f, `loop points differ between channels: ${loops.join(', ')}`);
  for (const [ci, t] of trs.entries()) {
    if (!t.events.length) { t.events.push({ loop: true }, { pitch: 0, ticks: total }); t.loopTick = 0; t.total = total; if (loops[0]) { t.events = [{ pitch: 0, ticks: loops[0] }, { loop: true }, { pitch: 0, ticks: total - loops[0] }]; } }
    if (t.total !== total) fail(f, `ch${ci + 1} is ${t.total} ticks, song is ${total}`);
  }
  const fpt = (60 / song.tempo) * FPS / (WHOLE / 4);
  const frameAt = (t) => Math.round(t * fpt);
  const loopTick = loops[0] ?? 0;
  song.data = trs.map((t, ci) => encode(song, ci, t, frameAt));
  song.totalFrames = frameAt(total);
  song.loopFrames = frameAt(total) - frameAt(loopTick);
  songs.push(song);
}
if (!songs.length) fail('assets/music', 'no .mml files');

const rate = Array.from({ length: 128 }, (_, n) => {
  const f = 440 * 2 ** ((n - 69) / 12);
  return Math.max(0, Math.min(2047, Math.round(2048 - 131072 / f)));
});
const hex = (a, w = 2) => a.map((v) => '0x' + v.toString(16).toUpperCase().padStart(w, '0'));
const wrap = (items, per = 16) => { const l = []; for (let i = 0; i < items.length; i += per) l.push('    ' + items.slice(i, i + per).join(', ') + ','); return l.join('\n'); };

const h = `// GENERATED by tools/musgen from assets/music/*.mml - do not edit.
#ifndef LBA_GEN_MUSIC_DATA_H
#define LBA_GEN_MUSIC_DATA_H
#include <tonc_types.h>

typedef struct MusInst { u8 kind, duty, env, aux; } MusInst;   // kind 0 square, 1 wave, 2 noise
typedef struct MusDrum { u8 env, nfreq; } MusDrum;
typedef struct MusSong { const u8 *ch[4]; u16 loop_frames, total_frames; } MusSong;

enum { BGM_NONE = 0,${songs.map((s, i) => ` BGM_${s.id.toUpperCase()} = ${i + 1},`).join('')} BGM_COUNT = ${songs.length + 1} };

extern const MusInst k_mus_inst[${instTab.length}];
extern const MusDrum k_mus_drum[${drumTab.length}];
extern const u8 k_mus_wave[${waveNames.length}][16];
extern const u16 k_mus_rate[128];
extern const MusSong k_mus_song[BGM_COUNT];
#endif
`;
const c = [`// GENERATED by tools/musgen from assets/music/*.mml - do not edit.`, `#include "music_data.h"`, ''];
c.push(`const MusInst k_mus_inst[${instTab.length}] = {`, ...instTab.map((i) => `    { ${i.kind}, ${i.duty}, 0x${i.env.toString(16).toUpperCase().padStart(2, '0')}, ${i.aux} },`), '};');
c.push(`const MusDrum k_mus_drum[${drumTab.length}] = {`, ...drumTab.map((d) => `    { 0x${d.env.toString(16).toUpperCase().padStart(2, '0')}, 0x${d.nf.toString(16).toUpperCase().padStart(2, '0')} },   // ${d.name}`), '};');
c.push(`const u8 k_mus_wave[${waveNames.length}][16] = {`, ...waveNames.map((n) => {
  const s = WAVES[n]; const b = []; for (let i = 0; i < 32; i += 2) b.push((s[i] << 4) | s[i + 1]);
  return `    { ${hex(b).join(', ')} },   // ${n}`;
}), '};');
c.push('const u16 k_mus_rate[128] = {', wrap(hex(rate, 4), 12), '};');
for (const s of songs) for (let ci = 0; ci < 4; ci++) c.push(`static const u8 k_${s.id}_ch${ci + 1}[${s.data[ci].length}] = {`, wrap(hex(s.data[ci])), '};');
c.push('const MusSong k_mus_song[BGM_COUNT] = {', '    { { 0, 0, 0, 0 }, 0, 0 },',
  ...songs.map((s) => `    { { k_${s.id}_ch1, k_${s.id}_ch2, k_${s.id}_ch3, k_${s.id}_ch4 }, ${s.loopFrames}, ${s.totalFrames} },   // ${s.title}`), '};', '');

if (errors) { console.error(`musgen: ${errors} error(s)`); process.exit(1); }
fs.mkdirSync(GEN, { recursive: true });
const put = (n, txt) => { const p = path.join(GEN, n); if (!fs.existsSync(p) || fs.readFileSync(p, 'utf8') !== txt) { fs.writeFileSync(p, txt); console.log(`musgen: wrote rom/gen/${n}`); } };
put('music_data.h', h);
put('music_data.c', c.join('\n'));
let bytes = instTab.length * 4 + drumTab.length * 2 + waveNames.length * 16 + 256 + BGM_SIZE();
function BGM_SIZE() { return songs.reduce((a, s) => a + s.data.reduce((x, d) => x + d.length, 0) + 12, 12); }
for (const s of songs) console.log(`musgen: ${s.id} "${s.title}" loop ${(s.loopFrames / FPS).toFixed(1)} s, total ${(s.totalFrames / FPS).toFixed(1)} s, ${s.data.map((d) => d.length).join('+')} B`);
console.log(`musgen: ${songs.length} songs, ${instTab.length} instruments, ${drumTab.length} drums, ${bytes} B ROM data`);
