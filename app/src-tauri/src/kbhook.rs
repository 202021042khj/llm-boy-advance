//! W3 (spec §10.9.1, M5 criterion 2c): Windows low-level keyboard hook.
//! While the app window has focus a `WH_KEYBOARD_LL` hook watches key events. A key that
//! the OS marks as injected (`LLKHF_INJECTED`: `SendInput`, `keybd_event`, SendKeys, ...)
//! on one of the joypad keys, while an approval sheet is open, is swallowed (it never
//! reaches the WebView, where it would look `isTrusted`) and reported to the engine with
//! `report_injected_input("llhook:<vk>")`: the open req closes as denied and comes back
//! with a new req_id. Injected keys never approve anything.
//! The hook procedure only reads two atomics and sends on a channel; the engine is touched
//! from a worker thread (LL hooks must return quickly or Windows drops them).
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

/// Virtual keys of the default joypad map (app/src/input.ts KEYMAP): arrows, X=A, Z/Backspace=B,
/// A=L, S=R, Enter=Start, Right Shift=Select (plain VK_SHIFT too: injected shift has no side).
pub const MAPPED_VKS: &[u32] = &[0x25, 0x26, 0x27, 0x28, 0x58, 0x5A, 0x08, 0x41, 0x53, 0x0D, 0xA1, 0x10];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action { Pass, Swallow, SwallowAndReport }

/// Pure decision for one hook event (unit-tested).
pub fn decide(flags: u32, vk: u32, keydown: bool, sheet_open: bool) -> Action {
    if flags & LLKHF_INJECTED == 0 || !sheet_open || !MAPPED_VKS.contains(&vk) { return Action::Pass; }
    if keydown { Action::SwallowAndReport } else { Action::Swallow }
}

static SHEET_OPEN: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static REPORT: OnceLock<Mutex<Sender<u32>>> = OnceLock::new();
/// Test probe: last injected vk the hook saw (any key), 0 = none.
static LAST_INJECTED: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lp != 0 {
        let k = &*(lp as *const KBDLLHOOKSTRUCT);
        let keydown = wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize;
        if k.flags & LLKHF_INJECTED != 0 { LAST_INJECTED.store(k.vkCode, Ordering::SeqCst); }
        match decide(k.flags, k.vkCode, keydown, SHEET_OPEN.load(Ordering::SeqCst)) {
            Action::Pass => {}
            Action::Swallow => return 1,
            Action::SwallowAndReport => {
                if let Some(tx) = REPORT.get() { if let Ok(tx) = tx.lock() { let _ = tx.send(k.vkCode); } }
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}

/// Install the hook on a dedicated thread with its own message loop (idempotent).
pub fn install() {
    if HOOK_THREAD.load(Ordering::SeqCst) != 0 { return; }
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0);
        let tid = GetCurrentThreadId();
        let _ = tx.send(if h.is_null() { 0 } else { tid });
        if h.is_null() { return; }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        UnhookWindowsHookEx(h);
    });
    if let Ok(tid) = rx.recv_timeout(Duration::from_secs(2)) { HOOK_THREAD.store(tid, Ordering::SeqCst); }
}

/// Remove the hook (window lost focus / app exit).
pub fn uninstall() {
    let tid = HOOK_THREAD.swap(0, Ordering::SeqCst);
    if tid != 0 { unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0); } }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn installed() -> bool { HOOK_THREAD.load(Ordering::SeqCst) != 0 }

/// Window focus changed: the hook exists only while the app window has focus.
pub fn on_focus(focused: bool) { if focused { install() } else { uninstall() } }

/// Worker: mirrors "approval sheet open" into the hook's atomic and forwards reports to the engine.
pub fn start(engine: Arc<lba_bridge::chat::ChatEngine>) {
    let (tx, rx) = channel::<u32>();
    if REPORT.set(Mutex::new(tx)).is_err() { return; }
    std::thread::spawn(move || loop {
        SHEET_OPEN.store(engine.approval_open(), Ordering::SeqCst);
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(vk) => engine.report_injected_input(&format!("llhook:{vk:#04x}")),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decision_table() {
        let inj = LLKHF_INJECTED;
        assert_eq!(decide(inj, 0x58, true, true), Action::SwallowAndReport, "injected X (= A) during a sheet");
        assert_eq!(decide(inj, 0x0D, true, true), Action::SwallowAndReport, "injected Enter (= Start)");
        assert_eq!(decide(inj, 0x58, false, true), Action::Swallow, "key-up: swallowed, reported once on key-down");
        assert_eq!(decide(0, 0x58, true, true), Action::Pass, "real key press");
        assert_eq!(decide(inj, 0x58, true, false), Action::Pass, "no sheet open");
        assert_eq!(decide(inj, 0x51, true, true), Action::Pass, "unmapped key (Q)");
        for vk in [0x25, 0x26, 0x27, 0x28, 0x5A, 0x08, 0x41, 0x53, 0xA1] { assert_eq!(decide(inj, vk, true, true), Action::SwallowAndReport, "{vk:#x}"); }
    }

    /// Real hook + SendInput of F24 (unmapped, harmless): the OS marks it LLKHF_INJECTED and
    /// the hook sees it. Skips if the desktop refuses injection (locked session / UIPI).
    #[test]
    fn real_hook_sees_injected_flag() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};
        install();
        assert!(installed(), "SetWindowsHookExW failed");
        std::thread::sleep(Duration::from_millis(100));
        LAST_INJECTED.store(0, Ordering::SeqCst);
        let key = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0x87, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } } };
        let inputs = [key(false), key(true)];
        let n = unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        if n != 2 { eprintln!("SendInput refused ({n}); skipped"); uninstall(); return; }
        let t0 = std::time::Instant::now();
        while LAST_INJECTED.load(Ordering::SeqCst) != 0x87 && t0.elapsed() < Duration::from_secs(3) { std::thread::sleep(Duration::from_millis(10)); }
        uninstall();
        assert_eq!(LAST_INJECTED.load(Ordering::SeqCst), 0x87, "hook did not see the injected F24");
    }
}
