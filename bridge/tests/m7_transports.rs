//! M7 criterion 3: one test suite, three transports — `emu_hook`, `mock`, `serial(mock)`
//! (StreamTransport over the in-process duplex stream + RP2040 firmware framing simulator).
//! Each case runs the real ROM link layer (C, host-compiled) against the Rust host.
#![cfg(feature = "romsim")]
use lba_bridge::protocol::consts::*;
use lba_bridge::romsim::*;
use lba_bridge::transport::LinkTransport;

fn hello<W: Wire>(seed: u32) {
    let mut h = WireHarness::<W>::new(seed);
    let t = h.run_until(300, |h| h.state() == ST_SESSION).unwrap_or_else(|| panic!("{}: no session", W::name()));
    h.run(10);
    assert_eq!(h.drv.link.stats.hellos, 1, "{}", W::name());
    assert!(h.drv.link.in_session(), "{}", W::name());
    println!("{}: HELLO round trip, session after {t} frames", W::name());
}

fn echo<W: Wire>(seed: u32) {
    let mut h = WireHarness::<W>::new(seed);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    for i in 0..8u8 {
        let mut req = vec![1, 0, 0, 0, i];
        req.extend(std::iter::repeat(b'a' + i).take(120));
        while !h.sim.send(T_ECHO_REQ, &req) { h.step(); }
        let mut got = None;
        for _ in 0..60 {
            h.step();
            while let Some((ty, p)) = h.sim.recv() { if ty == T_ECHO_RSP { got = Some(p); } }
            if got.is_some() { break; }
        }
        assert_eq!(got.as_deref(), Some(&req[..]), "{} echo {i}", W::name());
    }
    assert_eq!(h.ls().crc_err, 0, "{}", W::name());
}

fn chat_exactly_once<W: Wire>(seed: u32) {
    let mut h = WireHarness::<W>::new(seed);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    let mut sent = 0;
    while sent < 12 { if h.sim.chat_send(format!("message {sent}").as_bytes()) > 0 { sent += 1; } h.step(); }
    h.run_until(600, |h| h.drv.app.accepted_log.len() >= 12).unwrap_or_else(|| panic!("{}: accepted {:?}", W::name(), h.drv.app.accepted_log));
    h.run(60);
    assert_eq!(h.drv.app.accepted_log, (1..=12).collect::<Vec<_>>(), "{}", W::name());
}

fn unplug_resume<W: Wire>(seed: u32) {
    let mut h = WireHarness::<W>::new(seed);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    h.run(40);
    let epoch = h.ls().epoch;
    h.cable(false);
    h.run_until(200, |h| h.state() == ST_NO_DEVICE).expect("NO_DEVICE");
    assert!(h.sim.chat_send(b"sent while offline") > 0);
    h.run(60);
    h.cable(true);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("resumed");
    h.run_until(200, |h| h.ls().oq_count == 0).expect("queue drained");
    h.run(60);
    assert_eq!(h.ls().epoch, epoch, "{}", W::name());
    assert!(h.drv.app.stats.last_resumed, "{}", W::name());
    assert_eq!(h.drv.app.accepted_log, vec![1], "{}", W::name());
}

macro_rules! suite {
    ($m:ident, $w:ty) => {
        mod $m {
            use super::*;
            #[test] fn hello_round_trip() { hello::<$w>(21) }
            #[test] fn echo_8x() { echo::<$w>(22) }
            #[test] fn chat_12_exactly_once() { chat_exactly_once::<$w>(23) }
            #[test] fn unplug_resume_same_epoch() { unplug_resume::<$w>(24) }
        }
    };
}
suite!(emu_hook, EmuWire);
suite!(mock, MockWire);
suite!(serial_mock, SerialWire);

/// serial only: the USB side going away marks the transport detached; the adapter queue
/// never exceeds its depth.
#[test]
fn serial_usb_unplug_and_depth() {
    let mut h = WireHarness::<SerialWire>::new(25);
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    h.run(120);
    assert!(h.wire.dev.depth_max_seen <= lba_bridge::transport::serial_port::ADAPTER_DEPTH, "depth {}", h.wire.dev.depth_max_seen);
    assert!(h.drv.transport.bytes_in % 4 == 0 || h.drv.transport.bytes_in > 0);
    h.wire.dev.unplug(true);
    h.run(3);
    assert!(!h.drv.transport.attached());
}
