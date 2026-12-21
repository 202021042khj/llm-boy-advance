//! Cross tests: C ROM link layer (host-compiled) <-> Rust host protocol.
// Needs the host-compiled C link layer (feature "romsim", a C compiler): skipped otherwise.
#![cfg(feature = "romsim")]
mod common;
use common::Harness;
use lba_bridge::protocol::consts::*;
use lba_bridge::romsim::*;

#[test]
fn session_and_echo() {
    let mut h = Harness::new(7);
    let t = h.run_until(200, |h| h.state() == ST_SESSION).expect("session");
    println!("session after {t} frames: {:?}", h.ls());
    h.run(5);
    assert!(h.sim.send(T_ECHO_REQ, b"\x01\x00\x00\x00\x01hello"));
    let mut got = None;
    for _ in 0..10 {
        h.step();
        while let Some((ty, p)) = h.sim.recv() {
            if ty == T_ECHO_RSP {
                got = Some(p);
            }
        }
        if got.is_some() {
            break;
        }
    }
    assert_eq!(got.as_deref(), Some(&b"\x01\x00\x00\x00\x01hello"[..]));
}

#[test]
fn exactly_once_seeds() {
    let mut resets = 0;
    let mut tot = (0u32, 0u32, 0u32, 0u32);
    for seed in 1..=60u32 {
        let mut src = ByteSrc::Rng(seed * 7919);
        let r = exactly_once(&mut src, seed, 600, 48).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        if r.resets {
            resets += 1;
        }
        tot.0 += r.got_h2r;
        tot.1 += r.got_r2h;
        tot.2 += r.faults_to_rom.flips + r.faults_to_rom.deletes + r.faults_to_rom.dups + r.faults_to_rom.ff_bursts;
        tot.3 += r.faults_to_host.flips + r.faults_to_host.deletes + r.faults_to_host.dups;
    }
    println!("60 seeds: delivered h2r {} r2h {}, faults to ROM {} to host {}, runs with session reset {resets}", tot.0, tot.1, tot.2, tot.3);
}

/// unplug: NO_DEVICE after exactly 8 x 0xFFFFFFFF, offline message queued, reconnect
/// resumes the same epoch, the message is accepted exactly once.
#[test]
fn unplug_resume_same_epoch_offline_queue() {
    let mut h = Harness::new(11);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    h.run(40);
    let epoch = h.ls().epoch;
    h.sim.set_attached(false);
    h.run_until(200, |h| h.state() == ST_NO_DEVICE).expect("NO_DEVICE");
    assert_eq!(h.ls().nodev_words, 8);
    assert!(h.sim.chat_send(b"sent while offline") > 0);
    h.run(60);
    assert_eq!(h.drv.app.stats.chat_rx, 0);
    h.sim.set_attached(true);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("resumed");
    h.run_until(200, |h| h.ls().oq_count == 0).expect("queue drained");
    h.run(60);
    assert_eq!(h.ls().epoch, epoch);
    assert!(h.drv.app.stats.last_resumed);
    assert_eq!(h.drv.app.accepted_log, vec![1]);
    assert_eq!(h.drv.app.stats.sessions_resumed, 1);
}

/// ROM reboot keeps SRAM: new epoch -> not resumed; queued message survives in SRAM and
/// is delivered once.
#[test]
fn reboot_new_epoch_sram_queue() {
    let mut h = Harness::new(12);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    let e1 = h.ls().epoch;
    h.sim.set_attached(false);
    h.run_until(200, |h| h.state() == ST_NO_DEVICE).expect("NO_DEVICE");
    assert!(h.sim.chat_send(b"survives reboot") > 0);
    h.sim.reboot(12); // same seed: only the SRAM boot counter differs
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session after reboot");
    h.run_until(200, |h| h.ls().oq_count == 0).expect("queue drained");
    assert_ne!(h.ls().epoch, e1);
    assert!(!h.drv.app.stats.last_resumed);
    assert_eq!(h.drv.app.accepted_log, vec![1]);
}

/// slow-slave / rp2040 SI profiles: SI checked before every start, no start overlap.
#[test]
fn si_profiles_no_overlap() {
    for p in [SiProfile::Rp2040, SiProfile::SlowSlave] {
        let mut h = Harness::new(13);
        h.sim.set_si_profile(p);
        h.run_until(400, |h| h.state() == ST_SESSION).expect("session");
        for i in 0..30u32 {
            h.drv.link.send(0x70, vec![i as u8; 500]);
        }
        h.run(300);
        let (ls, hw) = h.sim.stats();
        println!("{p:?}: words {} si_retry {} overlap {} hw_overlap {} start_si_high {}", ls.words_total, ls.si_retry_total, ls.overlap, hw.start_overlap, hw.start_si_high);
        assert_eq!(ls.overlap, 0);
        assert_eq!(hw.start_overlap, 0);
        assert_eq!(hw.start_si_high, 0);
        assert_eq!(h.ls().pkts_rx as usize >= 30, true);
    }
}

/// Host restarted while the ROM stays in SESSION (T7 run-to-run failure: the ROM was resumed
/// from an old state against a fresh host). The fresh host must not answer SYNC, so the ROM
/// goes LINK_LOST -> NO_DEVICE -> re-HELLO and a new session is established.
#[test]
fn host_restart_rom_rehellos() {
    let mut h = Harness::new(21);
    h.run_until(200, |h| h.state() == ST_SESSION).expect("session");
    h.run(30);
    h.drv = lba_bridge::driver::LinkDriver::new(lba_bridge::transport::mock::MockTransport::default());
    let s0 = h.ls().sessions;
    // a packet so the ROM notices the missing acks (RTO -> RESYNC)
    assert!(h.sim.send(T_ECHO_REQ, b"\x01\x00\x00\x00\x01hello"));
    let t = h.run_until(1500, |h| h.ls().sessions > s0 && h.state() == ST_SESSION);
    println!("re-session after {t:?} frames: {:?}", h.ls());
    assert!(t.is_some(), "ROM never re-HELLOed after host restart");
}
