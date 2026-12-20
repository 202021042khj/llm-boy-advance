// M7 criterion 1 verdict for scripts/test-m7-soak.sh.
//   node scripts/lib/m7-soak-check.mjs tests/m7/out
// Criteria (docs/m7/test-report.md):
//   memory: total RSS (app + WebKit) median of the last 20 min vs the 15–35 min window:
//           growth ≤ 5 % and ≤ 40 MB, and the least-squares slope after 15 min ≤ 10 MB/h
//   link:   host LINK_LOST == 0 (bridge counter), one host session for the whole run
//   frames: drop = 1 − frames / (wall × 60) < 0.1 %
//   work:   turns kept going (≥ 1 turn / 2 min), approvals answered, no driver stalls
import { readFileSync } from "node:fs";
import { join } from "node:path";
const dir = process.argv[2];
import { existsSync, writeFileSync } from "node:fs";
// A run stopped early (user-shortened soak) has no final LBA_STATUS: the last 60 s LBA_SOAK
// sample stands in for it (frames, link counters, chat counters) and is saved as soak.json.
const lastSample = () => readFileSync(join(dir, "soak.log"), "utf8").split("\n").filter((l) => l.startsWith("LBA_SOAK ")).map((l) => JSON.parse(l.slice(9))).pop();
let st;
if (existsSync(join(dir, "soak.json")) && readFileSync(join(dir, "soak.json"), "utf8").trim()) st = JSON.parse(readFileSync(join(dir, "soak.json"), "utf8"));
else {
  const x = lastSample();
  st = { fromSample: true, windowSecs: x.wallSecs, frames: x.frames, fps: +(x.frames / x.wallSecs).toFixed(3), sio: x.sio, pump: x.pump, errors: x.errors,
    link: { pending: x.link.pending, proto: { lost: x.link.lost, host: x.link.host, app: { linkLost: x.link.linkLost, sessionsNew: x.link.sessionsNew, sessionsResumed: x.link.sessionsResumed } } } };
  writeFileSync(join(dir, "soak.json"), JSON.stringify(st));
}
const rss = readFileSync(join(dir, "soak-rss.tsv"), "utf8").trim().split("\n").slice(1).map((l) => l.split("\t").map(Number))
  .map(([t, a, w, n]) => ({ t, a, w, n, tot: (a + w) / 1024 }));
const samples = readFileSync(join(dir, "soak.log"), "utf8").split("\n").filter((l) => l.startsWith("LBA_SOAK ")).map((l) => JSON.parse(l.slice(9)));
const med = (xs) => { const v = [...xs].sort((a, b) => a - b); return v.length ? v[v.length >> 1] : NaN; };
const T = rss.length ? rss[rss.length - 1].t : 0;
const early = rss.filter((r) => r.t >= 900 && r.t < 2100).map((r) => r.tot);
const late = rss.filter((r) => r.t >= T - 1200).map((r) => r.tot);
const tail = rss.filter((r) => r.t >= 900);
let slope = 0;
if (tail.length > 2) {
  const mt = tail.reduce((s, r) => s + r.t, 0) / tail.length, my = tail.reduce((s, r) => s + r.tot, 0) / tail.length;
  slope = tail.reduce((s, r) => s + (r.t - mt) * (r.tot - my), 0) / tail.reduce((s, r) => s + (r.t - mt) ** 2, 0) * 3600;
}
const e = med(early), l = med(late), growMB = l - e, growPct = (growMB / e) * 100;
const expected = st.windowSecs * 60; // mGBA-wasm paces to the 60 Hz display (measured 59.99 fps), stricter than 59.7275
const drop = Math.max(0, 1 - st.frames / expected);
const app = st.link?.proto?.app ?? {};
const last = samples[samples.length - 1] ?? {};
const turns = last.driver?.turns ?? 0, approvals = last.driver?.approvals ?? 0, stalls = last.driver?.stalls ?? 0;
const rows = [
  ["memory growth", early.length && late.length ? growPct <= 5 && growMB <= 40 && slope <= 10 : false,
    `15–35 min median ${e?.toFixed(1)} MB → last 20 min ${l?.toFixed(1)} MB (${growMB >= 0 ? "+" : ""}${growMB.toFixed(1)} MB, ${growPct.toFixed(2)} %), slope ${slope.toFixed(2)} MB/h; app ${(rss.at(-1)?.a / 1024).toFixed(1)} MB + webkit ${(rss.at(-1)?.w / 1024).toFixed(1)} MB (${rss.at(-1)?.n} procs)`],
  ["LINK_LOST 0", (app.linkLost ?? 1) === 0 && st.link?.proto?.lost === false,
    `linkLost ${app.linkLost}, sessionsNew ${app.sessionsNew}, resumed ${app.sessionsResumed}, host resyncs ${st.link?.proto?.host?.resyncs ?? "?"}, noisyFlips ${st.sio?.noisyFlips}`],
  ["frame drop < 0.1 %", drop < 0.001, `${st.frames} frames / ${st.windowSecs} s = ${st.fps} fps; expected ${expected.toFixed(0)}; drop ${(drop * 100).toFixed(4)} %; slow seconds (<55 fps) ${last.slowSecs ?? "?"}, min 1 s fps ${Math.min(...samples.map((x) => x.minFps1s ?? 99))}`],
  ["work kept going", turns >= Math.floor(st.windowSecs / 120) && approvals > 0 && stalls === 0,
    `turns ${turns}, approvals ${approvals}, stalls ${stalls}, chat turnEnds ${last.chat?.turnEnds}, appendsRx ${last.chat?.appendsRx}, bytesRx ${last.chat?.bytesRx}, errorsRx ${last.chat?.errorsRx}`],
];
for (const [n, ok, ev] of rows) console.log(`${ok ? "PASS" : "FAIL"}  ${n}: ${ev}`);
console.log(`pump: ${JSON.stringify(st.pump)}  link.pending ${st.link?.pending}  errors ${JSON.stringify(st.errors)}`);
process.exit(rows.every((r) => r[1]) ? 0 : 1);
