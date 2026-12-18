// Minimal BDF 2.1 parser (Node built-ins only).
// Returns { props, glyphs: Map<cp, {cp, dw, w, h, xoff, yoff, rows: Uint32Array}> }
// rows[i] = bits of bitmap row i (top row first); bit 0 = leftmost pixel.
import { readFileSync } from 'node:fs';

export function parseBdf(path) {
  const text = readFileSync(path, 'latin1');
  const lines = text.split(/\r?\n/);
  const props = {};
  const glyphs = new Map();
  let i = 0;
  let inProps = false;
  for (; i < lines.length; i++) {
    const l = lines[i];
    if (l.startsWith('STARTCHAR')) break;
    if (l.startsWith('STARTPROPERTIES')) { inProps = true; continue; }
    if (l.startsWith('ENDPROPERTIES')) { inProps = false; continue; }
    const sp = l.indexOf(' ');
    const key = sp < 0 ? l : l.slice(0, sp);
    let val = sp < 0 ? '' : l.slice(sp + 1).trim();
    if (val.startsWith('"') && val.endsWith('"')) val = val.slice(1, -1);
    if (key === 'FONTBOUNDINGBOX' || key === 'SIZE') props[key] = val.split(/\s+/).map(Number);
    else if (inProps || key === 'FONT') props[key] = /^-?\d+$/.test(val) ? Number(val) : val;
  }
  let cur = null;
  let bitmap = null;
  for (; i < lines.length; i++) {
    const l = lines[i];
    if (bitmap) {
      if (l.startsWith('ENDCHAR')) {
        finish(cur, bitmap, path);
        if (cur.cp >= 0) glyphs.set(cur.cp, cur);
        cur = null; bitmap = null;
      } else bitmap.push(l.trim());
      continue;
    }
    if (l.startsWith('STARTCHAR')) cur = { cp: -1, dw: 0, w: 0, h: 0, xoff: 0, yoff: 0, rows: null };
    else if (!cur) continue;
    else if (l.startsWith('ENCODING ')) cur.cp = Number(l.slice(9).trim().split(/\s+/)[0]);
    else if (l.startsWith('DWIDTH ')) cur.dw = Number(l.slice(7).trim().split(/\s+/)[0]);
    else if (l.startsWith('BBX ')) {
      const [w, h, xo, yo] = l.slice(4).trim().split(/\s+/).map(Number);
      Object.assign(cur, { w, h, xoff: xo, yoff: yo });
    } else if (l.startsWith('BITMAP')) bitmap = [];
  }
  return { props, glyphs };
}

function finish(g, hexRows, path) {
  if (hexRows.length !== g.h) throw new Error(`${path}: U+${g.cp.toString(16)} has ${hexRows.length} rows, BBX says ${g.h}`);
  if (g.w > 32) throw new Error(`${path}: U+${g.cp.toString(16)} wider than 32px`);
  g.rows = new Uint32Array(g.h);
  for (let r = 0; r < g.h; r++) {
    const hex = hexRows[r];
    let bits = 0;
    for (let x = 0; x < g.w; x++) {
      const nib = parseInt(hex[x >> 2] || '0', 16);
      if ((nib >> (3 - (x & 3))) & 1) bits |= (1 << x);
    }
    g.rows[r] = bits >>> 0;
  }
  // Ink bbox (trim blank rows/cols) for measurement.
  let top = -1, bot = -1, minx = 99, maxx = -1;
  for (let r = 0; r < g.h; r++) {
    const b = g.rows[r];
    if (!b) continue;
    if (top < 0) top = r;
    bot = r;
    for (let x = 0; x < g.w; x++) if ((b >> x) & 1) { if (x < minx) minx = x; if (x > maxx) maxx = x; }
  }
  g.ink = top < 0 ? null : {
    x0: g.xoff + minx, x1: g.xoff + maxx + 1,          // pen-relative columns [x0, x1)
    asc: g.yoff + g.h - top,                            // rows above baseline
    desc: -(g.yoff + g.h - 1 - bot),                    // >0 means below baseline
  };
}
