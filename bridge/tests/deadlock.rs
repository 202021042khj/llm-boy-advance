//! Spec §8.10 deadlock table: one reproduction test per row, run against the real
//! ROM link layer (C, host-compiled) and the Rust host. Each test drives the
//! condition and asserts that the link keeps moving (bounded recovery).
// Needs the host-compiled C link layer (feature "romsim", a C compiler): skipped otherwise.
#![cfg(feature = "romsim")]
mod common;
use common::Harness;
use lba_bridge::protocol::consts::*;
use lba_bridge::romsim::*;

fn up(seed: u32) -> Harness {
    let mut h = Harness::new(seed);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    h.run(40); // STATE_SYNC etc. settle
    h
}

fn drain_rom(h: &mut Harness) -> Vec<(u8, Vec<u8>)> {
    let mut v = vec![];
    while let Some(x) = h.sim.recv() {
        v.push(x);
    }
    v
}

/// #1 host has data, ROM has nothing to send: ROM still clocks >= POLL_MIN words every frame.
#[test]
fn d01_rom_clocks_without_own_traffic() {
    let mut h = up(1);
    for i in 0..60u8 {
        h.drv.link.send(0x70, vec![i; 40]);
    }
    let mut got = 0;
    let mut min_words = u32::MAX;
    for _ in 0..200 {
        let w0 = h.hw().words;
        h.step();
        min_words = min_words.min(h.hw().words - w0);
        got += drain_rom(&mut h).iter().filter(|p| p.0 == 0x70).count();
    }
    assert_eq!(got, 60);
    assert!(min_words >= POLL_MIN_WORDS, "frame with {min_words} words");
}
const POLL_MIN_WORDS: u32 = 4;

/// #2 ROM RX full (main loop stalled) -> host credit 0, yet LINK words (STATUS/PONG) still flow
/// and the host never overruns the ROM ring.
#[test]
fn d02_zero_credit_link_words_still_flow() {
    let mut h = up(2);
    for i in 0..40u8 {
        h.drv.link.send(0x70, vec![i; 300]);
    }
    h.sim.stall_main(40);
    let s0 = h.drv.link.stats;
    h.run(40);
    let s1 = h.drv.link.stats;
    assert!(s1.credit_stalls > s0.credit_stalls, "host hit zero credit");
    assert!(s1.host_words > s0.host_words, "host kept sending");
    assert_eq!(h.ls().rx_overflow, 0, "ROM ring never overran");
    let mut got = 0;
    for _ in 0..600 {
        h.step();
        got += drain_rom(&mut h).iter().filter(|p| p.0 == 0x70).count();
    }
    assert_eq!(got, 40);
}

/// #3 packets the ROM cannot use are ACKed and dropped: the host window empties.
#[test]
fn d03_unknown_packets_acked_and_dropped() {
    let mut h = up(3);
    for i in 0..100u8 {
        h.drv.link.send(0x7E, vec![i; 20]);
    }
    h.run_until(600, |h| h.drv.link.backlog() == 0).expect("all acked");
    assert_eq!(h.ls().pkts_rx as usize >= 100, true);
}

/// #4 both windows full at once: cumulative ACKs in LINK STATUS keep both moving.
#[test]
fn d04_both_windows_full() {
    let mut h = up(4);
    let mut rom_sent = 0u32;
    for i in 0..80u8 {
        h.drv.link.send(0x70, vec![i; 200]);
    }
    let mut host_got = 0;
    let mut rom_got = 0;
    for _ in 0..1500 {
        while rom_sent < 80 && h.sim.can_send() {
            assert!(h.sim.send(0x71, &[rom_sent as u8; 200]));
            rom_sent += 1;
        }
        h.step();
        rom_got += drain_rom(&mut h).iter().filter(|p| p.0 == 0x70).count();
        host_got = h.drv.app.other.iter().filter(|p| p.0 == 0x71).count();
        if rom_got == 80 && host_got == 80 {
            break;
        }
    }
    assert_eq!((rom_got, host_got), (80, 80));
}

/// #5 a request without a response does not block the link (the requester's timeout
/// owns the fallback); later traffic still flows both ways.
#[test]
fn d05_unanswered_request_does_not_block() {
    let mut h = up(5);
    h.drv.app.ignore_echo = true;
    assert!(h.sim.send(T_ECHO_REQ, b"\x01\x00\x00\x00\x01abc"));
    h.run(30);
    assert_eq!(h.sim.stats().1.unacked, 0, "request was acked at link level");
    h.drv.app.ignore_echo = false;
    assert!(h.sim.send(T_ECHO_REQ, b"\x02\x00\x00\x00\x01abc"));
    let ok = h.run_until(30, |h| drain_rom(h).iter().any(|p| p.0 == T_ECHO_RSP));
    assert!(ok.is_some());
    assert_eq!(h.state(), ST_SESSION);
}

/// #6 host stalled 1.5 s: ROM keeps clocking (NULLs), no LINK_LOST, data resumes exactly once.
#[test]
fn d06_host_stall() {
    let mut h = up(6);
    for i in 0..20u8 {
        assert!(h.sim.send(0x71, &[i; 100]));
    }
    h.host_stalled = true;
    let w0 = h.hw().words;
    h.run(90);
    assert!(h.hw().words - w0 >= 90 * 4, "ROM kept clocking");
    h.host_stalled = false;
    h.run(200);
    assert_eq!(h.ls().link_lost, 0);
    assert_eq!(h.state(), ST_SESSION);
    let got: Vec<u8> = h.drv.app.other.iter().filter(|p| p.0 == 0x71).map(|p| p.1[0]).collect();
    assert_eq!(got, (0..20).collect::<Vec<u8>>());
}

/// #7 slave keeps SI High: bounded retries, forced NULL probe after 60 f, no hang;
/// detached (SI High + 0xFFFFFFFF) -> NO_DEVICE after exactly 8 words.
#[test]
fn d07_si_stuck_high() {
    let mut h = up(7);
    h.sim.set_si_profile(SiProfile::StuckHigh);
    let w0 = h.hw().words;
    h.run(130);
    let ls = h.ls();
    assert!(ls.si_burst_end > 0 && ls.probes_forced > 0);
    assert!(h.hw().words > w0, "forced probes moved words");
    h.sim.set_si_profile(SiProfile::None);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("back in session");
    // now detach
    h.sim.set_attached(false);
    h.run_until(200, |h| h.state() == ST_NO_DEVICE).expect("NO_DEVICE");
    assert_eq!(h.ls().nodev_words, 8);
}

/// #8 completion IRQ never comes (external clock misconfigured): T_WORD_WD reinitialises SIO.
#[test]
fn d08_watchdog() {
    let mut h = up(8);
    h.sim.set_extclock(true);
    h.run(10);
    assert!(h.ls().wd_resets > 0);
    h.sim.set_extclock(false);
    h.run_until(400, |h| h.state() == ST_SESSION && h.hw().words > 0).expect("recovered");
    assert!(h.sim.send(T_ECHO_REQ, b"\x01\x00\x00\x00\x01x"));
    h.run_until(60, |h| drain_rom(h).iter().any(|p| p.0 == T_ECHO_RSP)).expect("echo after watchdog");
}

/// #9 retransmission/RESYNC cannot loop forever: host words all lost -> RTO x5 -> RESYNC
/// x3 -> LINK_LOST -> re-HELLO once the host is back.
#[test]
fn d09_resync_bounded() {
    let mut h = up(9);
    assert!(h.sim.send(0x71, &[1; 50]));
    h.to_rom = Some(Box::new(|w: &mut Vec<u32>| w.iter_mut().for_each(|x| *x = 0)));
    let t = h.run_until(2000, |h| h.ls().link_lost > 0).expect("LINK_LOST");
    let ls = h.ls();
    assert!(ls.rto >= 5 && ls.resyncs >= 1, "{ls:?}"); // one RESYNC = up to 3 SYNC tries
    println!("LINK_LOST after {t} frames, rto {} resyncs {}", ls.rto, ls.resyncs);
    h.to_rom = None;
    h.run_until(400, |h| h.state() == ST_SESSION).expect("re-HELLO");
    assert_eq!(h.ls().sessions, 2);
}

/// #10 no message-level cyclic wait: the ROM's offline queue does not wait forever for
/// STATE_SYNC (30 f fallback); CHAT_SEND -> CHAT_ACCEPT completes.
#[test]
fn d10_no_cyclic_wait() {
    let mut h = Harness::new(10);
    h.drv.app.suppress_state_sync = true;
    assert!(h.sim.chat_send(b"queued before link") > 0);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    h.run_until(120, |h| h.ls().oq_accepted == 1).expect("accepted without STATE_SYNC");
    assert_eq!(h.drv.app.accepted_log, vec![1]);
}
