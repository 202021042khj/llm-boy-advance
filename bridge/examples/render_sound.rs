//! Renders the ROM's sound to WAV previews in docs/sound/:
//!   cargo run --features romtext --example render_sound [-- <out dir>]
//! The ROM code itself (rom/src/core/sound.c + mixer.iwram.c + rom/gen/music_data.c, compiled
//! for the host) runs frame by frame; every PSG register write it makes is logged with its frame
//! number and fed into the GBA PSG model below (2 squares with sweep/envelope, 4-bit wave with
//! two banks, 15/7-bit LFSR noise, 512 Hz frame sequencer, SOUNDCNT_L/H mixing, DC-blocking
//! output). The DirectSound BGM is the ROM mixer's own 8-bit output (MUS_MIX_N samples per
//! frame), played one frame after it was mixed (the double buffer), held per sample like the
//! FIFO, then a one-pole low-pass (~9 kHz) standing in for the GBA output filter.
//! Model runs at 131072 Hz and is box-filtered down to 32768 Hz mono 16-bit.
#[cfg(feature = "romtext")]
fn main() {
    use lba_bridge::romtext::*;
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/sound").into());
    std::fs::create_dir_all(&out_dir).unwrap();
    let _g = SOUND_LOCK.lock().unwrap();

    // Each job: (file, frames, BGM, [(frame, sfx id)])
    let (_, main_total, _) = mus_song(BGM_MAIN);
    let (_, idle_total, _) = mus_song(BGM_IDLE);
    let (mix_rate, mix_n, voices, _, _) = snd_ds_info();
    println!("DirectSound mixer: {mix_rate} Hz, {mix_n} samples/frame, {voices} sample voices");
    const N_SFX: u8 = 22;   // SND_COUNT - 1 (rom/src/core/sound.h)
    let reel: Vec<(u32, u8)> = (1..=N_SFX).map(|id| (30 + (id as u32 - 1) * 54, id)).collect();
    // UI feedback over the BGM: cursor x3, select, menu open, tab, page, back, menu close, buzz, transition, ticks
    let ui: Vec<(u32, u8)> = [13u8, 13, 13, 14, 16, 19, 18, 15, 17, 21, 22, 20, 20, 20, 20].iter().enumerate().map(|(i, &id)| (1650 + i as u32 * 24, id)).collect();
    let mut over: Vec<(u32, u8)> = [2u8, 3, 4, 6, 7, 8, 9, 11, 12, 5].iter().enumerate().map(|(i, &id)| (150 + i as u32 * 96, id)).collect();
    over.extend(ui);
    let jobs: Vec<(&str, u32, u8, Vec<(u32, u8)>)> = vec![
        ("bgm_main.wav", main_total + 240, BGM_MAIN, vec![]),
        ("bgm_idle.wav", idle_total + 240, BGM_IDLE, vec![]),
        ("sfx_reel.wav", 30 + N_SFX as u32 * 54 + 30, 0, reel),
        ("sfx_over_bgm.wav", 1650 + 15 * 24 + 90, BGM_MAIN, over),
    ];
    for (name, frames, bgm, sfx) in jobs {
        // fresh state: level off (APU reset) -> All, BGM restarted from its first frame
        snd_level(0); snd_bgm(0); snd_tick(30);
        snd_log_on(true);
        snd_level(3);
        snd_bgm(bgm);
        let mut log = snd_log_take();
        let base = log.first().map(|w| w.frame).unwrap_or(0);
        let mut ds: Vec<i8> = Vec::new();
        let mut si = 0;
        for f in 0..frames {
            while si < sfx.len() && sfx[si].0 == f { snd_play(sfx[si].1); si += 1; }
            snd_tick(1);
            if f % 1024 == 1023 { log.extend(snd_log_take()); ds.extend(snd_pcm_take()); }
        }
        log.extend(snd_log_take());
        ds.extend(snd_pcm_take());
        snd_log_on(false);
        let pcm = render(&log, base, frames, &ds, mix_n as usize);
        let path = format!("{out_dir}/{name}");
        write_wav(&path, &pcm, OUT_RATE);
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        println!("wrote {path}: {:.1} s, {} register writes, peak {peak}", pcm.len() as f64 / OUT_RATE as f64, log.len());
    }
    crosscheck_mgba();
    snd_level(0);
}

/// Cross-check against mGBA nightly: tests/golden/scenes/m7_bgm.lua records the readable PSG
/// registers every frame while the ROM plays the main theme (op psg_trace). The same registers,
/// replayed from the host log of the same song, must match frame for frame (after aligning the
/// start frame). Skipped when the golden output is missing (scripts/test-golden.sh --scene m7_bgm).
#[cfg(feature = "romtext")]
fn crosscheck_mgba() {
    use lba_bridge::romtext::*;
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/golden/out/m7_bgm/psg_trace.txt");
    let Ok(text) = std::fs::read_to_string(path) else { println!("mGBA cross-check: skipped (no {path})"); return; };
    const REGS: [(u16, u16); 8] = [(0x60, 0x007F), (0x62, 0xFFC0), (0x68, 0xFFC0), (0x70, 0x00E0), (0x72, 0xE000), (0x78, 0xFF00), (0x7C, 0x40FF), (0x80, 0xFF77)];
    let mg: Vec<Vec<u16>> = text.lines().map(|l| l.split_whitespace().map(|h| u16::from_str_radix(h, 16).unwrap()).collect()).collect();
    let mg: Vec<Vec<u16>> = mg.into_iter().map(|r| r.iter().zip(REGS).map(|(v, (_, m))| v & m).collect()).collect();
    snd_level(0); snd_bgm(0); snd_tick(30);
    snd_log_on(true);
    snd_level(3); snd_bgm(BGM_MAIN);
    let n = mg.len() as u32 + 60;
    let mut log = snd_log_take();
    for _ in 0..n { snd_tick(1); }
    log.extend(snd_log_take());
    snd_log_on(false);
    let base = log.first().map(|w| w.frame).unwrap_or(0);
    let mut regs = [0u16; 0x50];
    let mut host = Vec::new();
    let mut li = 0;
    for f in 0..=n {
        while li < log.len() && log[li].frame <= base + f { regs[((log[li].off - 0x60) >> 1) as usize] = log[li].val; li += 1; }
        host.push(REGS.iter().map(|&(o, m)| regs[((o - 0x60) >> 1) as usize] & m).collect::<Vec<u16>>());
    }
    // align: the trace starts a frame or two before the BGM does; take the best offset
    let score = |k: usize| (0..mg.len() - k).filter(|&i| mg[k + i] == host[1 + i]).count();
    let k = (0..30.min(mg.len())).max_by_key(|&k| (score(k), usize::MAX - k)).unwrap();
    let cmp = mg.len() - k;
    let mut bad = 0; let mut first_bad = None;
    for i in 0..cmp { if mg[k + i] != host[1 + i] { bad += 1; first_bad.get_or_insert(i); } }
    let notes = (0..cmp).filter(|&i| i > 0 && host[1 + i] != host[i]).count();
    println!("mGBA cross-check: {} of {cmp} frames identical (8 readable PSG registers per frame, {notes} frames with register changes, BGM start at trace frame {k}){}",
        cmp - bad, first_bad.map(|i| format!(", first difference at BGM frame {}: mGBA {:04x?} host {:04x?}", i + 1, mg[k + i], host[1 + i])).unwrap_or_default());
}

#[cfg(not(feature = "romtext"))]
fn main() { eprintln!("needs --features romtext"); }

const SR: u32 = 131072;
const OVER: u32 = 4;
const OUT_RATE: u32 = SR / OVER;
const FPS: f64 = 16777216.0 / 280896.0;

#[derive(Default, Clone)]
struct Env { init: u8, up: bool, step: u8, vol: u8, timer: u8 }
impl Env {
    fn set(&mut self, hi: u8) { self.init = hi >> 4; self.up = hi & 8 != 0; self.step = hi & 7; }
    fn dac(&self) -> bool { self.init != 0 || self.up }
    fn trigger(&mut self) { self.vol = self.init; self.timer = self.step; }
    fn clock(&mut self) {
        if self.step == 0 { return; }
        if self.timer > 1 { self.timer -= 1; return; }
        self.timer = self.step;
        if self.up && self.vol < 15 { self.vol += 1 } else if !self.up && self.vol > 0 { self.vol -= 1 }
    }
}
#[derive(Default, Clone)]
struct Square { on: bool, duty: u8, env: Env, freq: u16, phase: f64, sw_time: u8, sw_down: bool, sw_shift: u8, sw_timer: u8, shadow: u16 }
impl Square {
    fn trigger(&mut self) {
        self.on = self.env.dac(); self.env.trigger(); self.shadow = self.freq; self.sw_timer = self.sw_time;
        if self.sw_shift != 0 && !self.sw_down && self.shadow + (self.shadow >> self.sw_shift) > 2047 { self.on = false; }
    }
    fn sweep(&mut self) {
        if self.sw_time == 0 { return; }
        if self.sw_timer > 1 { self.sw_timer -= 1; return; }
        self.sw_timer = self.sw_time;
        let d = self.shadow >> self.sw_shift;
        let n = if self.sw_down { self.shadow.saturating_sub(d) } else { self.shadow + d };
        if n > 2047 { self.on = false; } else if self.sw_shift != 0 { self.shadow = n; self.freq = n; }
    }
    fn out(&mut self) -> f64 {
        if !self.on { return 0.0; }
        let hz = 131072.0 / (2048 - self.freq.min(2047)) as f64;
        self.phase = (self.phase + hz / SR as f64).fract();
        let duty = [0.125, 0.25, 0.5, 0.75][self.duty as usize & 3];
        if self.phase < duty { self.env.vol as f64 } else { 0.0 }
    }
}
#[derive(Default, Clone)]
struct Wave { dac: bool, on: bool, dim: bool, bank: u8, vol: u8, force: bool, freq: u16, pos: f64, ram: [[u8; 16]; 2] }
impl Wave {
    fn out(&mut self) -> f64 {
        if !self.on || !self.dac { return 0.0; }
        let rate = 2097152.0 / (2048 - self.freq.min(2047)) as f64;   // samples per second
        let len = if self.dim { 64.0 } else { 32.0 };
        self.pos = (self.pos + rate / SR as f64) % len;
        let i = self.pos as usize;
        let bank = if self.dim { (self.bank as usize + i / 32) & 1 } else { self.bank as usize };
        let byte = self.ram[bank][(i % 32) / 2];
        let s = if i % 2 == 0 { byte >> 4 } else { byte & 15 } as f64;
        if self.force { s * 0.75 } else { match self.vol { 0 => 0.0, 1 => s, 2 => (s as u8 >> 1) as f64, _ => (s as u8 >> 2) as f64 } }
    }
}
#[derive(Clone)]
struct Noise { on: bool, env: Env, r: u8, s: u8, narrow: bool, lfsr: u16, acc: f64 }
impl Noise {
    fn out(&mut self) -> f64 {
        if !self.on { return 0.0; }
        if self.s < 14 {
            let div = if self.r == 0 { 0.5 } else { self.r as f64 };
            let clk = 524288.0 / div / (1u32 << (self.s + 1)) as f64;
            self.acc += clk / SR as f64;
            while self.acc >= 1.0 {
                self.acc -= 1.0;
                let bit = (self.lfsr ^ (self.lfsr >> 1)) & 1;
                self.lfsr = (self.lfsr >> 1) | (bit << 14);
                if self.narrow { self.lfsr = (self.lfsr & !0x40) | (bit << 6); }
            }
        }
        if self.lfsr & 1 == 0 { self.env.vol as f64 } else { 0.0 }
    }
}
struct Psg { master: bool, sq: [Square; 2], wave: Wave, noise: Noise, lvol: u8, rvol: u8, len: u8, ren: u8, ratio: u8, fs: u32, seq: u8, dsa_full: bool, dsa_on: bool }
impl Psg {
    fn new() -> Self {
        Psg { master: false, sq: [Square::default(), Square::default()], wave: Wave::default(),
              noise: Noise { on: false, env: Env::default(), r: 0, s: 0, narrow: false, lfsr: 0x7FFF, acc: 0.0 },
              lvol: 0, rvol: 0, len: 0, ren: 0, ratio: 0, fs: 0, seq: 0, dsa_full: false, dsa_on: false }
    }
    fn write(&mut self, off: u16, v: u16) {
        if off == 0x84 {
            self.master = v & 0x80 != 0;
            if !self.master { let ram = self.wave.ram; *self = Psg::new(); self.wave.ram = ram; }
            return;
        }
        if !self.master && off < 0x90 { return; }
        match off {
            0x60 => { let s = &mut self.sq[0]; s.sw_shift = (v & 7) as u8; s.sw_down = v & 8 != 0; s.sw_time = ((v >> 4) & 7) as u8; }
            0x62 | 0x68 => { let s = &mut self.sq[(off == 0x68) as usize]; s.duty = ((v >> 6) & 3) as u8; s.env.set((v >> 8) as u8); if !s.env.dac() { s.on = false; } }
            0x64 | 0x6C => { let s = &mut self.sq[(off == 0x6C) as usize]; s.freq = v & 0x7FF; if v & 0x8000 != 0 { s.trigger(); } }
            0x70 => { let w = &mut self.wave; w.dim = v & 0x20 != 0; w.bank = ((v >> 6) & 1) as u8; w.dac = v & 0x80 != 0; if !w.dac { w.on = false; } }
            0x72 => { self.wave.vol = ((v >> 13) & 3) as u8; self.wave.force = v & 0x8000 != 0; }
            0x74 => { let w = &mut self.wave; w.freq = v & 0x7FF; if v & 0x8000 != 0 { w.on = w.dac; w.pos = 0.0; } }
            0x78 => { let n = &mut self.noise; n.env.set((v >> 8) as u8); if !n.env.dac() { n.on = false; } }
            0x7C => { let n = &mut self.noise; n.r = (v & 7) as u8; n.narrow = v & 8 != 0; n.s = ((v >> 4) & 15) as u8;
                      if v & 0x8000 != 0 { n.on = n.env.dac(); n.env.trigger(); n.lfsr = 0x7FFF; n.acc = 0.0; } }
            0x80 => { self.rvol = (v & 7) as u8; self.lvol = ((v >> 4) & 7) as u8; self.ren = ((v >> 8) & 15) as u8; self.len = ((v >> 12) & 15) as u8; }
            0x82 => { self.ratio = (v & 3) as u8; self.dsa_full = v & 4 != 0; self.dsa_on = v & 0x0300 != 0; }
            0x90..=0x9F => { // CPU writes go to the bank that is not playing
                let b = 1 - self.wave.bank as usize; let i = (off - 0x90) as usize;
                self.wave.ram[b][i] = v as u8; self.wave.ram[b][i + 1] = (v >> 8) as u8;
            }
            _ => {}
        }
    }
    fn sample(&mut self) -> f64 {
        if !self.master { return 0.0; }
        self.fs += 1;
        if self.fs >= SR / 512 {
            self.fs = 0; self.seq = (self.seq + 1) & 7;
            if self.seq == 2 || self.seq == 6 { self.sq[0].sweep(); }
            if self.seq == 7 { self.sq[0].env.clock(); self.sq[1].env.clock(); self.noise.env.clock(); }
        }
        let o = [self.sq[0].out(), self.sq[1].out(), self.wave.out(), self.noise.out()];
        let (mut l, mut r) = (0.0, 0.0);
        for (i, v) in o.iter().enumerate() {
            if self.len >> i & 1 != 0 { l += v; }
            if self.ren >> i & 1 != 0 { r += v; }
        }
        let ratio = [0.25, 0.5, 1.0, 0.0][self.ratio as usize];
        (l * (self.lvol as f64 + 1.0) / 8.0 + r * (self.rvol as f64 + 1.0) / 8.0) * 0.5 * ratio
    }
}

#[cfg(feature = "romtext")]
fn render(log: &[lba_bridge::romtext::SndWrite], base: u32, frames: u32, ds: &[i8], mix_n: usize) -> Vec<i16> {
    let mut p = Psg::new();
    let mut out = Vec::new();
    let (mut li, mut t, mut acc, mut n) = (0usize, 0.0f64, 0.0f64, 0u32);
    let (mut hp_x, mut hp_y, mut lp) = (0.0f64, 0.0f64, 0.0f64);
    let per_frame = SR as f64 / FPS;
    let lp_a = 1.0 - (-2.0 * std::f64::consts::PI * 9000.0 / SR as f64).exp();
    for f in 0..=frames {
        while li < log.len() && log[li].frame <= base + f { p.write(log[li].off, log[li].val); li += 1; }
        let start = f as f64 * per_frame;
        let end = (f + 1) as f64 * per_frame;
        // tick k (log frame base + k + 1) mixed block k; DMA1 plays it during the next frame
        let blk = f as i64 - 2;
        while t < end {
            let mut x = p.sample();
            let j = (((t - start) / per_frame) * mix_n as f64) as usize;
            let s = if blk >= 0 && p.master && p.dsa_on { ds.get(blk as usize * mix_n + j.min(mix_n - 1)).copied().unwrap_or(0) as f64 } else { 0.0 };
            // DirectSound A: 8-bit sample x2 (100 %) on the 10-bit mix; one full PSG channel
            // is 0..15 x (vol 7 + 1) / 8 per side here, i.e. a DS step = 1/4 of a PSG level
            lp += lp_a * (s * if p.dsa_full { 0.25 } else { 0.125 } - lp);
            x += lp;
            acc += x; n += 1; t += 1.0;
            if n == OVER {
                let x = acc / OVER as f64; acc = 0.0; n = 0;
                let y = x - hp_x + 0.9985 * hp_y; hp_x = x; hp_y = y;   // DC block (~8 Hz)
                out.push((y * 640.0).clamp(-32767.0, 32767.0) as i16);
            }
        }
    }
    out
}

fn write_wav(path: &str, pcm: &[i16], rate: u32) {
    let mut b = Vec::with_capacity(44 + pcm.len() * 2);
    let data = (pcm.len() * 2) as u32;
    b.extend_from_slice(b"RIFF"); b.extend_from_slice(&(36 + data).to_le_bytes()); b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes()); b.extend_from_slice(&(rate * 2).to_le_bytes()); b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes()); b.extend_from_slice(b"data"); b.extend_from_slice(&data.to_le_bytes());
    for s in pcm { b.extend_from_slice(&s.to_le_bytes()); }
    std::fs::write(path, b).unwrap();
}
