// M3 T7 checker: reads tests/t7/out/<name>.json (one LBA_STATUS each) and judges
// the per-profile criteria (docs/m3/t7.md). Prints a table, writes summary.json,
// exits 1 if any check fails.
//   node scripts/lib/t7-check.mjs <outdir> <name...>
import fs from "node:fs";
import path from "node:path";

const [dir, ...names] = process.argv.slice(2);
const results = {};
let failed = 0;

function load(n) {
  try { return JSON.parse(fs.readFileSync(path.join(dir, `${n}.json`), "utf8")); } catch { return null; }
}

for (const n of names) {
  const d = load(n);
  const checks = [];
  const ck = (name, ok, val) => checks.push({ name, ok: !!ok, val });
  if (!d || !d.romResult || d.romResult.kind !== "linktest") {
    ck("LBA_STATUS with link test result", false, d ? "romResult missing" : "no output");
    results[n] = { checks };
    failed++;
    continue;
  }
  const r = d.romResult, ls = r.link, sio = d.sio, host = d.link.proto.host, app = d.link.proto.app;
  // "<profile>@bgm": the same profile with the DirectSound BGM playing (scripts/test-t7.sh --bgm)
  const base = n.split("@")[0], withBgm = base === "bgm" || n.endsWith("@bgm");
  const snd = r.snd || {};
  const kbps = r.tputBps / 1000;
  const isrUs = ls.isrCount ? ls.isrCyclesTotal / ls.isrCount / 16.777216 : 0;
  // common to every profile
  ck("fps >= 59", d.fps >= 59, d.fps);
  ck("ROM in SESSION at the end", ls.state === 3, ls.state);
  ck("link test finished (phase 3)", r.phase === 3, r.phase);
  ck("echo bytes verified (0 bad)", r.echoBad === 0, r.echoBad);
  ck("no SIOCNT start overlap (ROM)", ls.overlap === 0, ls.overlap);
  ck("no transfer aborted (llm-sio)", sio.aborted === 0, sio.aborted);
  ck("no watchdog resets", ls.wdResets === 0, ls.wdResets);
  ck("no RX ring overflow", ls.rxOverflow === 0 && ls.lqOverflow === 0, `${ls.rxOverflow}/${ls.lqOverflow}`);
  ck("host: no packet abandoned", host.abandoned === 0, host.abandoned);
  ck("pump errors 0", d.pump.errors === 0, d.pump.errors);
  if (withBgm) {
    // reserved (linktest_publish): b31 BGM playing, b16-30 late main-loop passes, b0-15 sound_tick max cycles
    const rv = r.reserved >>> 0;
    ck("BGM playing during the link test", (rv >>> 31) === 1 && snd.dsOn === 1, `reserved ${rv.toString(16)} ds ${snd.dsOn}`);
    // M7+ DirectSound mixer budget: <= 10 % of a frame (280,896 cycles), worst case incl. any IRQ in between
    // (TM2 deltas: any IRQ taken meanwhile, the SIO ISR included, counts too)
    ck("sample mixer max <= 10 % of a frame (28,090 cycles)", snd.mixMax > 0 && snd.mixMax <= 28090, snd.mixMax);
    ck("sound_tick average <= 10 % of a frame", snd.tickAvg > 0 && snd.tickAvg <= 28090, snd.tickAvg);
  }
  switch (base) {
    case "bgm":
    // falls through: same throughput / RTT bar as the baseline
    case "baseline":
      ck("throughput >= 10 KB/s", kbps >= 10, `${kbps.toFixed(2)} KB/s`);
      ck("throughput < 32 KB/s (sanity)", kbps < 32, kbps);
      ck("RTT max <= 3 frames", r.rttN === 16 && r.rttMax <= 3, `${r.rttMin}/${(r.rttSum / Math.max(1, r.rttN)).toFixed(2)}/${r.rttMax} n=${r.rttN}`);
      ck("no state change after SESSION", ls.stateChanges === 2, ls.stateChanges);
      break;
    case "rp2040":
      ck("no state change after SESSION", ls.stateChanges === 2, ls.stateChanges);
      ck("throughput >= 10 KB/s", kbps >= 10, `${kbps.toFixed(2)} KB/s`);
      break;
    case "slow-slave":
      ck("SI High seen (retries > 0)", ls.siRetryTotal > 0, ls.siRetryTotal);
      ck("0 start overlaps under slow-slave", ls.overlap === 0, ls.overlap);
      ck("streaming >= 2 KB/s", kbps >= 2, `${kbps.toFixed(2)} KB/s`);
      ck("no state change after SESSION", ls.stateChanges === 2, ls.stateChanges);
      break;
    case "noisy":
      ck("noise injected (llm-sio noisyFlips > 0)", sio.noisyFlips > 0, sio.noisyFlips);
      ck("errors detected and recovered", ls.crcErr + ls.lenErr + ls.magicErr + ls.gapRx + ls.invalRx + ls.statusRejected + ls.dupRx > 0,
        `crc ${ls.crcErr} len ${ls.lenErr} magic ${ls.magicErr} gap ${ls.gapRx} inval ${ls.invalRx} dup ${ls.dupRx}`);
      ck("no UI change: no state change after SESSION", ls.stateChanges === 2, ls.stateChanges);
      ck("no RESYNC / LINK_LOST / NO_DEVICE", ls.resyncs === 0 && ls.linkLost === 0 && ls.nodevEnter === 0, `${ls.resyncs}/${ls.linkLost}/${ls.nodevEnter}`);
      ck("both link test runs done", r.runs >= 2, r.runs);
      break;
    case "stale":
      ck("stale words injected (llm-sio staleRepeats > 0)", sio.staleRepeats > 0, sio.staleRepeats);
      ck("duplicates dropped by WSEQ (dupRx > 0)", ls.dupRx > 0, ls.dupRx);
      ck("no UI change: no state change after SESSION", ls.stateChanges === 2, ls.stateChanges);
      ck("no RESYNC / LINK_LOST / NO_DEVICE", ls.resyncs === 0 && ls.linkLost === 0 && ls.nodevEnter === 0, `${ls.resyncs}/${ls.linkLost}/${ls.nodevEnter}`);
      break;
    case "unplug":
      ck("NO_DEVICE entered once", ls.nodevEnter === 1, ls.nodevEnter);
      ck("NO_DEVICE after exactly 8 x 0xFFFFFFFF", ls.nodevWords === 8, ls.nodevWords);
      // §8.6: same epoch = reconnect of the same ROM run -> the host resumes its existing
      // session (same host_session), so HostLink.sessions stays 1 by design. Judge the host by
      // HELLOs answered and the app's new/resumed split instead.
      ck("re-HELLO -> 2nd session", ls.sessions === 2 && host.hellos === 2 && app.sessionsNew === 1 && app.sessionsResumed === 1,
        `rom ${ls.sessions} host hellos ${host.hellos} new ${app.sessionsNew} resumed ${app.sessionsResumed}`);
      ck("same epoch resumed", app.lastResumed === true && app.sessionsResumed === 1 && app.lastEpoch === ls.epoch, `resumed ${app.lastResumed} epoch ${app.lastEpoch} vs ${ls.epoch}`);
      ck("offline message queued", r.chatQueued === 1, r.chatQueued);
      ck("queued message accepted exactly once", app.accepted.length === 1 && new Set(app.accepted).size === 1 && ls.oqCount === 0 && ls.oqAccepted === 1,
        `accepted ${JSON.stringify(app.accepted)} rx ${app.chatRx} dup ${app.chatDup} oq ${ls.oqCount}`);
      break;
    case "host-stall":
      ck("pump stalled (count > 0)", d.pump.stalls.count > 0, JSON.stringify(d.pump.stalls));
      ck("no LINK_LOST on ROM (T_SILENT not hit)", ls.linkLost === 0 && ls.nodevEnter === 0, `${ls.linkLost}/${ls.nodevEnter}`);
      // Spec §8.5.6/§8.5.8: ROM T_RTO 20 f, 5 in a row -> RESYNC (~1.7 s). The profile stalls
      // the pump 0.5-3 s, so a stall > 1.7 s with packets in flight must RESYNC by spec. The
      // M2 criterion 4 bar is "link not broken, resumes": RESYNC recovered every time, still
      // the same session, no LINK_LOST (T_SILENT 300 f), and nothing else changed state.
      ck("every RESYNC recovered, same session", ls.resyncs === ls.resyncOk && ls.sessions === 1 && host.sessions === 1,
        `resync ${ls.resyncOk}/${ls.resyncs} sessions ${ls.sessions}/${host.sessions}`);
      ck("no other state change (2 + 2 per RESYNC)", ls.stateChanges === 2 + 2 * ls.resyncs, `${ls.stateChanges} (resyncs ${ls.resyncs})`);
      ck("both link test runs done", r.runs >= 2, r.runs);
      break;
  }
  const ok = checks.every((c) => c.ok);
  if (!ok) failed++;
  results[n] = {
    ok, checks,
    numbers: {
      kbps: +kbps.toFixed(3), rtt: { n: r.rttN, min: r.rttMin, max: r.rttMax, avg: +(r.rttSum / Math.max(1, r.rttN)).toFixed(2) },
      isrUsPerWord: +isrUs.toFixed(2), isrCyclesMax: ls.isrCyclesMax, words: ls.wordsTotal,
      siRetry: ls.siRetryTotal, siBurstEnd: ls.siBurstEnd, crcErr: ls.crcErr, naks: ls.naksTx + ls.naksRx, dupRx: ls.dupRx, gapRx: ls.gapRx,
      bgm: (r.reserved >>> 31) === 1, framesLate: (r.reserved >>> 16) & 0x7FFF, sndTickMax: r.reserved & 0xFFFF,
      sndTickAvg: snd.tickAvg, sndMixMax: snd.mixMax, sndVoicesMax: snd.voicesMax, mixRate: snd.mixRate,
      rewinds: ls.rewinds, hostRewinds: host.rewinds, statusRejected: ls.statusRejected, hostCrcErr: host.crcErr,
      noisyFlips: sio.noisyFlips, staleRepeats: sio.staleRepeats, stalls: d.pump.stalls, fps: d.fps,
    },
  };
}

for (const [n, r] of Object.entries(results)) {
  console.log(`${r.ok ? "PASS" : "FAIL"}  ${n}`);
  for (const c of r.checks) console.log(`   ${c.ok ? "ok  " : "FAIL"} ${c.name}${c.val !== undefined ? `  [${typeof c.val === "object" ? JSON.stringify(c.val) : c.val}]` : ""}`);
  if (r.numbers) console.log(`   numbers ${JSON.stringify(r.numbers)}`);
}
fs.writeFileSync(path.join(dir, "summary.json"), JSON.stringify(results, null, 1));
console.log(failed ? `== T7: ${failed} profile(s) FAILED` : "== T7: all PASSED");
process.exit(failed ? 1 : 0);
