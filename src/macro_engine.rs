//! Direct translation of the supplied F macro EDIT.ahk:
 //! F down -> {WheelDown} -> sleep 8ms -> {p down}
 //! physical F up -> sleep 1ms -> {p up}
 //!
 //! Only a keyboard hook and one sleeping worker thread are alive in the tray.
 //! There is NO tight polling loop, artificial repeated click, or AHK runtime.
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Condvar, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HINSTANCE, LPARAM, LRESULT, WPARAM},
    System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::{
        Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
            KBDLLHOOKSTRUCT, LLKHF_INJECTED, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetForegroundWindow, GetWindowThreadProcessId, SetWindowsHookExW,
            UnhookWindowsHookEx, HHOOK, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
            WM_SYSKEYUP,
        },
    },
};

const F_KEY: u32 = 0x46;
const P_KEY: u16 = 0x50;
const WHEEL_DELTA_DOWN: u32 = (-120_i32) as u32;
const GAME_EXE: &str = "FortniteClient-Win64-Shipping.exe";

struct Hold {
    capturing_f: bool,
    queued_press: bool,
    stop: bool,
}
struct Engine {
    enabled: AtomicBool,
    fortnite_only: AtomicBool,
    p_is_down: AtomicBool,
    hold: Mutex<Hold>,
    notify: Condvar,
    hook: AtomicIsize,
}
static ENGINE: OnceLock<Engine> = OnceLock::new();

fn engine() -> &'static Engine {
    ENGINE.get_or_init(|| Engine {
        enabled: AtomicBool::new(true),
        fortnite_only: AtomicBool::new(true), // safety default: no typing interference
        p_is_down: AtomicBool::new(false),
        hold: Mutex::new(Hold { capturing_f: false, queued_press: false, stop: false }),
        notify: Condvar::new(),
        hook: AtomicIsize::new(0),
    })
}

pub fn settings() -> (bool, bool) {
    let e = engine();
    (e.enabled.load(Ordering::Acquire), e.fortnite_only.load(Ordering::Acquire))
}

pub fn configure(enabled: bool, fortnite_only: bool) {
    let e = engine();
    e.enabled.store(enabled, Ordering::Release);
    e.fortnite_only.store(fortnite_only, Ordering::Release);
    if !enabled || (fortnite_only && !is_fortnite_focused()) {
        let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
        hold.capturing_f = false;
        hold.queued_press = false;
        e.notify.notify_all();
    }
}

fn allowed(e: &Engine) -> bool {
    !e.fortnite_only.load(Ordering::Acquire) || is_fortnite_focused()
}

/// Only the actual Fortnite gameplay executable qualifies; no substring matching,
/// launchers, anti-cheat bootstrapper, Discord, Roblox, or explorer.exe.
fn is_fortnite_focused() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() { return false; }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 { return false; }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return false; }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 { return false; }
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        path.rsplit(['\\', '/']).next()
            .map(|exe| exe.eq_ignore_ascii_case(GAME_EXE))
            .unwrap_or(false)
    }
}

unsafe fn send_wheel_down() {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: WHEEL_DELTA_DOWN,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            }
        },
    };
    SendInput(1, &input, size_of::<INPUT>() as i32);
}

unsafe fn send_p_key(up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: P_KEY,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            }
        },
    };
    SendInput(1, &input, size_of::<INPUT>() as i32);
}

fn key_down(e: &Engine) {
    if !e.p_is_down.swap(true, Ordering::AcqRel) {
        unsafe { send_p_key(false); }
    }
}
fn key_up(e: &Engine) {
    if e.p_is_down.swap(false, Ordering::AcqRel) {
        unsafe { send_p_key(true); }
    }
}

fn worker() {
    let e = engine();
    loop {
        let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
        while !hold.queued_press && !hold.stop {
            hold = e.notify.wait(hold).unwrap_or_else(|p| p.into_inner());
        }
        if hold.stop { break; }
        hold.queued_press = false;
        drop(hold);

        // AHK's first Send: precisely one wheel-down event.
        if !e.enabled.load(Ordering::Acquire) || !allowed(e) { continue; }
        unsafe { send_wheel_down(); }
        thread::sleep(Duration::from_millis(8));

        if !e.enabled.load(Ordering::Acquire) || !allowed(e) { continue; }
        key_down(e); // AHK's {p down}

        let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
        while hold.capturing_f && !hold.stop && e.enabled.load(Ordering::Acquire) && allowed(e) {
            let (guard, _) = e.notify.wait_timeout(hold, Duration::from_millis(40))
                .unwrap_or_else(|p| p.into_inner());
            hold = guard;
        }
        hold.capturing_f = false;
        drop(hold);
        thread::sleep(Duration::from_millis(1)); // same anti-double-event delay as AHK
        key_up(e);
    }
    key_up(e);
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(lparam as *const KBDLLHOOKSTRUCT);
        let kind = wparam as u32;
        if k.vkCode == F_KEY && (k.flags & LLKHF_INJECTED) == 0 {
            let e = engine();
            match kind {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
                    if hold.capturing_f { return 1; } // suppress auto-repeat
                    if e.enabled.load(Ordering::Acquire) && allowed(e) {
                        hold.capturing_f = true;
                        hold.queued_press = true;
                        e.notify.notify_one();
                        return 1; // suppress physical F; emulate $f::
                    }
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
                    if hold.capturing_f {
                        hold.capturing_f = false;
                        e.notify.notify_one();
                        return 1;
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

pub fn start(hinstance: HINSTANCE) {
    let e = engine();
    thread::spawn(worker);
    unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), hinstance, 0);
        e.hook.store(hook as isize, Ordering::Release);
    }
}

pub fn shutdown() {
    let e = engine();
    let hook = e.hook.swap(0, Ordering::AcqRel) as HHOOK;
    if !hook.is_null() { unsafe { UnhookWindowsHookEx(hook); } }
    {
        let mut hold = e.hold.lock().unwrap_or_else(|p| p.into_inner());
        hold.capturing_f = false;
        hold.queued_press = false;
        hold.stop = true;
        e.notify.notify_all();
    }
    // Release even if the user quits while holding F; no stuck P.
    key_up(e);
}
