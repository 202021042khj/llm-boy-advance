// musgen/samples.js - the DirectSound BGM instruments, synthesized here from scratch (no
// recordings, nothing downloaded). Each instrument is a short 8-bit signed sample, most of
// them a short attack plus a seamless loop: the loop holds a whole number of periods of a
// harmonic (integer-partial) waveform, so it repeats without a click.
//
// Every sample is rendered at rate = f_root * P (P samples per period of the root note), so a
// period is an exact number of samples. The ROM plays it back at any pitch with a 20.12 fixed
// point step (rom/src/core/mixer.iwram.c); step60 below is that step at MIDI 60.
//
// Sound design notes (all original):
//   strings  ensemble pad: 12 sawtooth-ish partials, three layers whose phases drift by a slow
//            sine that completes whole cycles inside the 64-period loop (chorus without detune)
//   brass    sawtooth with a formant bump around partials 3-6; the first 12 periods open the
//            "filter" (bright-up) and carry a small pitch scoop; then a static bright loop
//   epiano   2-operator FM (ratio 1:1) with a decaying index and a short 14x "tine"; the loop
//            keeps the soft tail (the ADSR decay does the fade)
//   pizz     plucked string, Karplus-Strong with a 2-tap average; one-shot 0.35 s
//   flute    sine + soft 2nd/3rd partials, a breath-noise chiff in the first 8 periods
//   bass     round fingered bass: plucky bright attack, then fundamental + 2nd + a little 3rd
//   bell     inharmonic FM bell (ratio 3.5), one-shot 0.75 s
//   harp     softer plucked string (Karplus-Strong, 4-tap low-pass), one-shot 0.6 s

const TAU = Math.PI * 2;
const midiHz = (n) => 440 * 2 ** ((n - 69) / 12);

// deterministic noise (xorshift) so the generated tables never change between runs
let seed = 0x1234567;
const rnd = () => { seed ^= seed << 13; seed >>>= 0; seed ^= seed >>> 17; seed ^= seed << 5; seed >>>= 0; return seed / 4294967296; };

function toS8(f, peak = 118) {
  let m = 0; for (const v of f) m = Math.max(m, Math.abs(v));
  const g = m ? peak / m : 0;
  return Int8Array.from(f, (v) => Math.max(-127, Math.min(127, Math.round(v * g))));
}

// periodic helper: value of a sum of partials at period phase ph (0..1)
const partials = (ph, amps, phases) => { let s = 0; for (let k = 0; k < amps.length; k++) if (amps[k]) s += amps[k] * Math.sin(TAU * (k + 1) * ph + (phases ? phases[k] : 0)); return s; };

function strings() {
  const root = 64, P = 32, periods = 64, n = P * periods;   // E4, loop all 64 periods
  const amps = Array.from({ length: 12 }, (_, i) => 1 / (i + 1) ** 1.15);
  amps[0] *= 0.8;
  const f = new Float64Array(n);
  const layers = [{ d: 0.55, c: 1, o: 0 }, { d: 0.75, c: 2, o: 1.7 }, { d: 0.4, c: 3, o: 4.1 }];
  for (let i = 0; i < n; i++) {
    const ph = (i % P) / P, t = i / n;   // t: position in the loop
    let s = 0;
    for (const L of layers) {
      const drift = L.d * Math.sin(TAU * L.c * t + L.o);   // whole cycles per loop: seamless
      for (let k = 0; k < amps.length; k++) s += amps[k] * Math.sin(TAU * (k + 1) * ph + (k + 1) * drift * 0.35 + L.o * k);
    }
    f[i] = s;
  }
  return { name: 'strings', root, P, data: toS8(f, 110), loopStart: 0 };
}

function brass() {
  const root = 60, P = 32, att = 12, loop = 16, n = P * (att + loop);
  const f = new Float64Array(n);
  const ampsAt = (b) => Array.from({ length: 14 }, (_, i) => { const k = i + 1; const form = 1 + 0.9 * Math.exp(-((k - 4.5) ** 2) / 4); return (form / k) * Math.min(1, Math.exp(-(k - 1) * (1 - b) * 0.9)); });
  let ph = 0;
  for (let i = 0; i < n; i++) {
    const per = i / P, b = per < att ? (per / att) ** 0.7 : 1;
    const scoop = per < att ? 1 - 0.03 * (1 - per / att) ** 2 : 1;   // a small pitch scoop up
    ph += scoop / P;
    if (per >= att) ph = (i % P) / P;                 // the loop is exactly periodic
    f[i] = partials(ph % 1, ampsAt(b));
  }
  return { name: 'brass', root, P, data: toS8(f, 112), loopStart: P * att };
}

function epiano() {
  const root = 72, P = 24, att = 120, loop = 8, n = P * (att + loop);   // C5
  const f = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const per = Math.min(i / P, att), ph = (i % P) / P;
    const idx = 0.35 + 1.6 * Math.exp(-per / 18);
    const tine = per < att ? 0.18 * Math.exp(-per / 6) * Math.sin(TAU * 7 * ph) : 0;
    const amp = per < att ? 0.55 + 0.45 * Math.exp(-per / 25) : 0.55;
    f[i] = amp * Math.sin(TAU * ph + idx * Math.sin(TAU * ph)) + tine;
  }
  return { name: 'epiano', root, P, data: toS8(f, 112), loopStart: P * att };
}

function pluck(name, root, rate, secs, taps, damp, bright) {
  const hz = midiHz(root), L = rate / hz, N = Math.round(L), n = Math.round(rate * secs);
  const buf = Float64Array.from({ length: N }, () => (rnd() * 2 - 1));
  // pre-filter the excitation (softer pluck for the harp)
  for (let pass = 0; pass < (bright ? 0 : 2); pass++) for (let i = 1; i < N; i++) buf[i] = (buf[i] + buf[i - 1]) / 2;
  const f = new Float64Array(n);
  let p = 0;
  for (let i = 0; i < n; i++) {
    const out = buf[p];
    let s = 0; for (let t = 0; t < taps; t++) s += buf[(p + t) % N];
    buf[p] = (s / taps) * damp;
    p = (p + 1) % N;
    const fade = i > n - 400 ? (n - i) / 400 : 1;
    f[i] = out * fade;
  }
  // the real period is rate / hz; tell the player the exact rate at the root
  const actual = rate / (N + (taps - 1) / 2);   // the averaging filter adds (taps-1)/2 samples of delay
  return { name, root, rate: (rate * hz) / actual, data: toS8(f, 118), loopStart: -1 };
}

function flute() {
  const root = 76, P = 24, att = 10, loop = 16, n = P * (att + loop);   // E5
  const f = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const per = i / P, ph = (i % P) / P;
    const chiff = per < att ? 0.35 * (1 - per / att) ** 2 * (rnd() * 2 - 1) : 0;
    f[i] = Math.sin(TAU * ph) + 0.22 * Math.sin(TAU * 2 * ph + 0.6) + 0.08 * Math.sin(TAU * 3 * ph + 1.1) + chiff;
  }
  return { name: 'flute', root, P, data: toS8(f, 110), loopStart: P * att };
}

function bass() {
  const root = 45, P = 64, att = 10, loop = 8, n = P * (att + loop);   // A2
  const f = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const per = Math.min(i / P, att), ph = (i % P) / P;
    const br = per < att ? Math.exp(-per / 2.5) : 0;
    const amps = [1, 0.45 + 0.3 * br, 0.12 + 0.35 * br, 0.25 * br, 0.18 * br, 0.1 * br];
    f[i] = partials(ph, amps);
  }
  return { name: 'bass', root, P, data: toS8(f, 120), loopStart: P * att };
}

function bell() {
  const root = 84, rate = 13379, secs = 0.75, n = Math.round(rate * secs);   // C6
  const hz = midiHz(root), f = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const t = i / rate, idx = 2.2 * Math.exp(-t * 5);
    const env = Math.exp(-t * 4.2) * Math.min(1, i / 20);
    f[i] = env * (Math.sin(TAU * hz * t + idx * Math.sin(TAU * hz * 3.5 * t)) + 0.25 * Math.exp(-t * 9) * Math.sin(TAU * hz * 2.76 * t));
  }
  return { name: 'bell', root, rate, data: toS8(f, 116), loopStart: -1 };
}

// name -> sample; rate is P * f_root for the looped ones
export function buildSamples() {
  seed = 0x1234567;
  const list = [strings(), brass(), epiano(), pluck('pizz', 67, 12544, 0.35, 2, 0.994, true), flute(), bass(), bell(),
    pluck('harp', 67, 12544, 0.6, 4, 0.9995, false)];
  for (const s of list) {
    if (!s.rate) s.rate = midiHz(s.root) * s.P;
    s.loopLen = s.loopStart < 0 ? 0 : s.data.length - s.loopStart;
  }
  return list;
}
export const SAMPLE_NAMES = ['strings', 'brass', 'epiano', 'pizz', 'flute', 'bass', 'bell', 'harp'];
