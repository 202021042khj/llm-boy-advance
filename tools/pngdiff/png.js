// Minimal PNG decode/encode with Node built-ins only (node:zlib).
// Decode: color types 0 (gray), 2 (RGB), 3 (palette), 4 (gray+alpha), 6 (RGBA),
//         bit depths 1/2/4/8/16 as allowed by the PNG spec, all 5 row filters,
//         non-interlaced only (mGBA screenshots are never interlaced).
// Output of decode: { width, height, rgba: Uint8Array(width*height*4) } with
// 16-bit samples reduced to their high byte.
// Encode: 8-bit RGB (2) or RGBA (6), configurable row filter (used by tests).

import zlib from 'node:zlib';

const SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

export function crc32(buf, start = 0, end = buf.length) {
  let c = 0xffffffff;
  for (let i = start; i < end; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export class PngError extends Error {}

const CHANNELS = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 };
const VALID_DEPTHS = { 0: [1, 2, 4, 8, 16], 2: [8, 16], 3: [1, 2, 4, 8], 4: [8, 16], 6: [8, 16] };

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

export function decodePng(buf) {
  if (!Buffer.isBuffer(buf)) buf = Buffer.from(buf);
  if (buf.length < 8 || !buf.subarray(0, 8).equals(SIG)) throw new PngError('not a PNG (bad signature)');
  let pos = 8;
  let ihdr = null;
  let palette = null;
  let trns = null;
  const idat = [];
  let sawEnd = false;
  while (pos + 12 <= buf.length) {
    const len = buf.readUInt32BE(pos);
    const type = buf.toString('latin1', pos + 4, pos + 8);
    const dataStart = pos + 8;
    const dataEnd = dataStart + len;
    if (dataEnd + 4 > buf.length) throw new PngError(`truncated chunk ${type}`);
    const crc = buf.readUInt32BE(dataEnd);
    if (crc32(buf, pos + 4, dataEnd) !== crc) throw new PngError(`CRC mismatch in chunk ${type}`);
    const data = buf.subarray(dataStart, dataEnd);
    if (type === 'IHDR') {
      if (len !== 13) throw new PngError('bad IHDR length');
      ihdr = {
        width: data.readUInt32BE(0),
        height: data.readUInt32BE(4),
        depth: data[8],
        colorType: data[9],
        compression: data[10],
        filter: data[11],
        interlace: data[12],
      };
    } else if (type === 'PLTE') {
      palette = data;
    } else if (type === 'tRNS') {
      trns = data;
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      sawEnd = true;
      break;
    } else if (!(type.charCodeAt(0) & 0x20)) {
      throw new PngError(`unknown critical chunk ${type}`);
    }
    pos = dataEnd + 4;
  }
  if (!ihdr) throw new PngError('missing IHDR');
  if (!sawEnd) throw new PngError('missing IEND');
  if (idat.length === 0) throw new PngError('missing IDAT');
  const { width, height, depth, colorType, interlace } = ihdr;
  if (!(colorType in CHANNELS)) throw new PngError(`unsupported color type ${colorType}`);
  if (!VALID_DEPTHS[colorType].includes(depth)) throw new PngError(`invalid bit depth ${depth} for color type ${colorType}`);
  if (ihdr.compression !== 0 || ihdr.filter !== 0) throw new PngError('unsupported compression/filter method');
  if (interlace !== 0) throw new PngError('interlaced PNG not supported');
  if (width === 0 || height === 0) throw new PngError('zero-size image');
  if (colorType === 3 && !palette) throw new PngError('palette image without PLTE');

  let raw;
  try {
    raw = zlib.inflateSync(Buffer.concat(idat));
  } catch (e) {
    throw new PngError(`zlib inflate failed: ${e.message}`);
  }
  const ch = CHANNELS[colorType];
  const bitsPP = ch * depth;
  const bpp = Math.max(1, bitsPP >> 3); // filter byte distance
  const stride = Math.ceil((width * bitsPP) / 8);
  if (raw.length < (stride + 1) * height) throw new PngError('image data too short');

  const cur = Buffer.alloc(stride);
  let prev = Buffer.alloc(stride);
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const off = y * (stride + 1);
    const ft = raw[off];
    const line = raw.subarray(off + 1, off + 1 + stride);
    for (let i = 0; i < stride; i++) {
      const x = line[i];
      const a = i >= bpp ? cur[i - bpp] : 0;
      const b = prev[i];
      const c = i >= bpp ? prev[i - bpp] : 0;
      let v;
      switch (ft) {
        case 0: v = x; break;
        case 1: v = x + a; break;
        case 2: v = x + b; break;
        case 3: v = x + ((a + b) >> 1); break;
        case 4: v = x + paeth(a, b, c); break;
        default: throw new PngError(`bad filter type ${ft} on row ${y}`);
      }
      cur[i] = v & 0xff;
    }
    unpackRow(cur, y, width, depth, colorType, palette, trns, rgba);
    prev = Buffer.from(cur);
  }
  return { width, height, rgba };
}

function sample(row, idx, depth) {
  // idx = sample index within the row
  if (depth === 8) return row[idx];
  if (depth === 16) return row[idx * 2]; // high byte
  const perByte = 8 / depth;
  const byte = row[Math.floor(idx / perByte)];
  const shift = 8 - depth * ((idx % perByte) + 1);
  return (byte >> shift) & ((1 << depth) - 1);
}

function scaleGray(v, depth) {
  if (depth >= 8) return v;
  return Math.round((v * 255) / ((1 << depth) - 1));
}

function unpackRow(row, y, width, depth, colorType, palette, trns, out) {
  let o = y * width * 4;
  for (let x = 0; x < width; x++, o += 4) {
    let r, g, b, a = 255;
    switch (colorType) {
      case 0: {
        const raw = depth === 16 ? (row[x * 2] << 8) | row[x * 2 + 1] : sample(row, x, depth);
        r = g = b = depth === 16 ? row[x * 2] : scaleGray(raw, depth);
        if (trns && trns.length >= 2 && raw === trns.readUInt16BE(0)) a = 0;
        break;
      }
      case 2: {
        r = sample(row, x * 3, depth);
        g = sample(row, x * 3 + 1, depth);
        b = sample(row, x * 3 + 2, depth);
        if (trns && trns.length >= 6 && depth === 8 &&
            r === trns.readUInt16BE(0) && g === trns.readUInt16BE(2) && b === trns.readUInt16BE(4)) a = 0;
        break;
      }
      case 3: {
        const i = sample(row, x, depth);
        if (i * 3 + 2 >= palette.length) throw new PngError(`palette index ${i} out of range`);
        r = palette[i * 3]; g = palette[i * 3 + 1]; b = palette[i * 3 + 2];
        if (trns && i < trns.length) a = trns[i];
        break;
      }
      case 4:
        r = g = b = sample(row, x * 2, depth);
        a = sample(row, x * 2 + 1, depth);
        break;
      case 6:
        r = sample(row, x * 4, depth);
        g = sample(row, x * 4 + 1, depth);
        b = sample(row, x * 4 + 2, depth);
        a = sample(row, x * 4 + 3, depth);
        break;
    }
    out[o] = r; out[o + 1] = g; out[o + 2] = b; out[o + 3] = a;
  }
}

function chunk(type, data) {
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  out.write(type, 4, 'latin1');
  data.copy(out, 8);
  out.writeUInt32BE(crc32(out, 4, 8 + data.length), 8 + data.length);
  return out;
}

// filter: 0..4 for every row, or 'cycle' (row y uses y % 5).
export function encodePng({ width, height, rgba }, { alpha = false, filter = 0 } = {}) {
  const ch = alpha ? 4 : 3;
  const stride = width * ch;
  const raw = Buffer.alloc((stride + 1) * height);
  let prev = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const cur = Buffer.alloc(stride);
    for (let x = 0; x < width; x++) {
      for (let c = 0; c < ch; c++) cur[x * ch + c] = rgba[(y * width + x) * 4 + c];
    }
    const ft = filter === 'cycle' ? y % 5 : filter;
    const off = y * (stride + 1);
    raw[off] = ft;
    for (let i = 0; i < stride; i++) {
      const a = i >= ch ? cur[i - ch] : 0;
      const b = prev[i];
      const c = i >= ch ? prev[i - ch] : 0;
      let p;
      switch (ft) {
        case 0: p = 0; break;
        case 1: p = a; break;
        case 2: p = b; break;
        case 3: p = (a + b) >> 1; break;
        case 4: p = paeth(a, b, c); break;
        default: throw new PngError(`bad filter ${ft}`);
      }
      raw[off + 1 + i] = (cur[i] - p) & 0xff;
    }
    prev = cur;
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = alpha ? 6 : 2;
  return Buffer.concat([
    SIG,
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// RGB-only comparison (alpha ignored, per contract 7.3).
// Returns { sameSize, diffCount, total, firstDiff, diff: {width,height,rgba} | null }.
export function compareImages(actual, golden) {
  if (actual.width !== golden.width || actual.height !== golden.height) {
    return { sameSize: false, diffCount: -1, total: 0, firstDiff: null, diff: null };
  }
  const { width, height } = actual;
  const total = width * height;
  const out = new Uint8Array(total * 4);
  let diffCount = 0;
  let firstDiff = null;
  for (let i = 0; i < total; i++) {
    const o = i * 4;
    const same = actual.rgba[o] === golden.rgba[o] &&
      actual.rgba[o + 1] === golden.rgba[o + 1] &&
      actual.rgba[o + 2] === golden.rgba[o + 2];
    if (same) {
      // dimmed grayscale of the golden so differences stand out
      const l = (golden.rgba[o] * 77 + golden.rgba[o + 1] * 150 + golden.rgba[o + 2] * 29) >> 8;
      const v = 32 + (l >> 2);
      out[o] = v; out[o + 1] = v; out[o + 2] = v;
    } else {
      diffCount++;
      if (!firstDiff) {
        firstDiff = {
          x: i % width, y: Math.floor(i / width),
          actual: [actual.rgba[o], actual.rgba[o + 1], actual.rgba[o + 2]],
          golden: [golden.rgba[o], golden.rgba[o + 1], golden.rgba[o + 2]],
        };
      }
      out[o] = 255; out[o + 1] = 0; out[o + 2] = 255; // magenta
    }
    out[o + 3] = 255;
  }
  return { sameSize: true, diffCount, total, firstDiff, diff: { width, height, rgba: out } };
}
