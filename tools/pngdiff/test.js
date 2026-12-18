#!/usr/bin/env node
// Unit tests for tools/pngdiff (run only in the final Test phase):
//   node tools/pngdiff/test.js
// Exit code 0 = all pass. Uses temp files under os.tmpdir() and cleans up.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { decodePng, encodePng, compareImages, crc32, PngError } from './png.js';

const HERE = path.dirname(fileURLToPath(import.meta.url));
let failed = 0;
let passed = 0;

function test(name, fn) {
  try {
    fn();
    passed++;
    console.log(`ok   ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}: ${e && e.stack ? e.stack : e}`);
  }
}
function eq(a, b, msg) {
  if (a !== b) throw new Error(`${msg || 'not equal'}: ${JSON.stringify(a)} !== ${JSON.stringify(b)}`);
}
function throws(fn, re) {
  try { fn(); } catch (e) {
    if (re && !re.test(e.message)) throw new Error(`wrong error: ${e.message}`);
    return;
  }
  throw new Error('expected an exception');
}

// Deterministic pseudo-random GBA-like image (240x160, RGB555 expanded to 8-bit).
function makeImage(w = 240, h = 160, seed = 1) {
  let s = seed >>> 0;
  const rnd = () => ((s = (Math.imul(s, 1664525) + 1013904223) >>> 0) >>> 24);
  const rgba = new Uint8Array(w * h * 4);
  for (let i = 0; i < w * h; i++) {
    const c5 = () => { const v = rnd() >> 3; return (v << 3) | (v >> 2); };
    rgba[i * 4] = c5(); rgba[i * 4 + 1] = c5(); rgba[i * 4 + 2] = c5(); rgba[i * 4 + 3] = 255;
  }
  return { width: w, height: h, rgba };
}

function sameRgb(a, b) {
  if (a.width !== b.width || a.height !== b.height) return false;
  for (let i = 0; i < a.width * a.height; i++) {
    for (let c = 0; c < 3; c++) if (a.rgba[i * 4 + c] !== b.rgba[i * 4 + c]) return false;
  }
  return true;
}

// Build an arbitrary PNG from raw (already filtered) scanlines.
function chunk(type, data) {
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  out.write(type, 4, 'latin1');
  data.copy(out, 8);
  out.writeUInt32BE(crc32(out, 4, 8 + data.length), 8 + data.length);
  return out;
}
function rawPng({ width, height, depth, colorType, interlace = 0 }, rows, extra = []) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = depth; ihdr[9] = colorType; ihdr[12] = interlace;
  const raw = Buffer.concat(rows.map((r) => Buffer.concat([Buffer.from([0]), Buffer.from(r)])));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), ...extra, chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0)),
  ]);
}

test('crc32 of "IEND" matches the PNG constant', () => {
  eq(crc32(Buffer.from('IEND', 'latin1')), 0xae426082);
});

for (const filter of [0, 1, 2, 3, 4, 'cycle']) {
  for (const alpha of [false, true]) {
    test(`round trip 240x160 filter=${filter} alpha=${alpha}`, () => {
      const img = makeImage(240, 160, 7);
      const back = decodePng(encodePng(img, { alpha, filter }));
      eq(back.width, 240); eq(back.height, 160);
      if (!sameRgb(img, back)) throw new Error('pixels changed in round trip');
    });
  }
}

test('palette 2-bit with tRNS decodes', () => {
  // 5x1: indices 0 1 2 3 0 -> bytes 0b00011011, 0b00000000
  const png = rawPng({ width: 5, height: 1, depth: 2, colorType: 3 }, [[0b00011011, 0b00000000]], [
    chunk('PLTE', Buffer.from([0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255])),
    chunk('tRNS', Buffer.from([0])),
  ]);
  const d = decodePng(png);
  eq(d.width, 5);
  eq(Array.from(d.rgba.subarray(4, 8)).join(), '255,0,0,255');
  eq(Array.from(d.rgba.subarray(12, 16)).join(), '0,0,255,255');
  eq(d.rgba[3], 0, 'tRNS alpha for index 0');
});

test('gray 1-bit expands to 0/255', () => {
  const d = decodePng(rawPng({ width: 3, height: 1, depth: 1, colorType: 0 }, [[0b10100000]]));
  eq(Array.from([d.rgba[0], d.rgba[4], d.rgba[8]]).join(), '255,0,255');
});

test('16-bit RGB keeps the high byte', () => {
  const d = decodePng(rawPng({ width: 1, height: 1, depth: 16, colorType: 2 }, [[0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc]]));
  eq(Array.from(d.rgba.subarray(0, 3)).join(), '18,86,154');
});

test('gray+alpha 8-bit', () => {
  const d = decodePng(rawPng({ width: 1, height: 1, depth: 8, colorType: 4 }, [[0x40, 0x80]]));
  eq(Array.from(d.rgba.subarray(0, 4)).join(), '64,64,64,128');
});

test('interlaced PNG is rejected', () => {
  throws(() => decodePng(rawPng({ width: 1, height: 1, depth: 8, colorType: 2, interlace: 1 }, [[1, 2, 3]])), /interlaced/);
});

test('bad signature and corrupted CRC are rejected', () => {
  throws(() => decodePng(Buffer.from('not a png at all')), /signature/);
  const png = encodePng(makeImage(4, 4));
  png[20] ^= 0xff; // inside IHDR data
  throws(() => decodePng(png), /CRC/);
});

test('compare: identical images have 0 diffs, alpha ignored', () => {
  const a = makeImage(16, 8, 3);
  const b = { width: 16, height: 8, rgba: Uint8Array.from(a.rgba) };
  b.rgba[3] = 0;
  const r = compareImages(a, b);
  eq(r.sameSize, true); eq(r.diffCount, 0);
});

test('compare: one changed channel counts as one pixel', () => {
  const a = makeImage(16, 8, 3);
  const b = { width: 16, height: 8, rgba: Uint8Array.from(a.rgba) };
  b.rgba[(2 * 16 + 5) * 4 + 1] ^= 8;
  const r = compareImages(a, b);
  eq(r.diffCount, 1); eq(r.firstDiff.x, 5); eq(r.firstDiff.y, 2);
  eq(Array.from(r.diff.rgba.subarray((2 * 16 + 5) * 4, (2 * 16 + 5) * 4 + 3)).join(), '255,0,255');
});

test('compare: size mismatch', () => {
  eq(compareImages(makeImage(4, 4), makeImage(4, 5)).sameSize, false);
});

// CLI exit codes
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'pngdiff-test-'));
try {
  const cli = (...a) => spawnSync(process.execPath, [HERE, ...a], { encoding: 'utf8' });
  const img = makeImage(240, 160, 11);
  const pA = path.join(tmp, 'a.png');
  const pB = path.join(tmp, 'b.png');
  const pC = path.join(tmp, 'c.png');
  const pD = path.join(tmp, 'diff.png');
  fs.writeFileSync(pA, encodePng(img, { filter: 0 }));
  fs.writeFileSync(pB, encodePng(img, { alpha: true, filter: 'cycle' })); // same pixels, other encoding
  const changed = { ...img, rgba: Uint8Array.from(img.rgba) };
  changed.rgba[0] ^= 0x80;
  changed.rgba[4 * 1000 + 2] ^= 0x08;
  fs.writeFileSync(pC, encodePng(changed));

  test('cli: same pixels, different encoding -> exit 0', () => {
    const r = cli(pA, pB, pD);
    eq(r.status, 0, r.stdout + r.stderr);
    eq(fs.existsSync(pD), false, 'no diff png when identical');
  });
  test('cli: 2 differing pixels -> exit 1 and diff png', () => {
    const r = cli(pA, pC, pD);
    eq(r.status, 1, r.stdout + r.stderr);
    const line = r.stdout.split(/\r?\n/).find((l) => l.startsWith('PNGDIFF_JSON '));
    eq(JSON.parse(line.slice(13)).diff, 2);
    eq(decodePng(fs.readFileSync(pD)).width, 240);
  });
  test('cli: missing file -> exit 2', () => {
    eq(cli(pA, path.join(tmp, 'missing.png')).status, 2);
  });
  test('cli: bad usage -> exit 2', () => {
    eq(cli(pA).status, 2);
  });
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}

void PngError;
console.log(`\npngdiff tests: ${passed} passed, ${failed} failed`);
process.exitCode = failed ? 1 : 0;
