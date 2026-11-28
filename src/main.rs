#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("offhours is a Windows-only application.");
}

#[cfg(windows)]
mod macro_engine;

#[cfg(windows)]
mod app {
    use super::macro_engine;
    use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}, sync::atomic::{AtomicIsize, Ordering}};
    use windows_sys::Win32::{
        Foundation::{GetLastError, HWND, HINSTANCE, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        System::Threading::CreateMutexW,
        UI::{
            Shell::{Shell_NotifyIconW, NOTIFYICONDATAW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE},
            WindowsAndMessaging::*,
        },
    };

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: HWND,
            attribute: u32,
            value: *const std::ffi::c_void,
            bytes: u32,
        ) -> i32;
    }

    unsafe fn round_corners(hwnd: HWND) {
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33; DWMWCP_ROUND = 2.
        let preference: i32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd, 33, &preference as *const _ as *const _,
            std::mem::size_of_val(&preference) as u32,
        );
        // DWMWA_BORDER_COLOR = 34; DWMWA_COLOR_NONE = 0xFFFFFFFE.
        let border: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(
            hwnd, 34, &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );
    }

    const WIDTH: i32 = 288;
    const HEIGHT: i32 = 146;
    const MENU_W: i32 = 76;
    const MENU_H: i32 = 32;
    const TRAY_MSG: u32 = WM_APP + 10;
    const ANIM_TIMER: usize = 1;
    const ERROR_ALREADY_EXISTS_CODE: u32 = 183;
    const COLOR_BG: u32 = 0x00111111;
    const COLOR_ROW: u32 = 0x001F1F1F;
    const COLOR_HOVER: u32 = 0x00292929;
    const COLOR_DIVIDER: u32 = 0x00393939;
    const COLOR_TEXT: u32 = 0x00F4F4F4;
    const COLOR_MUTED: u32 = 0x00999999;
    const COLOR_SWITCH_OFF: u32 = 0x00363636;
    const COLOR_SWITCH_ON: u32 = 0x00DADADA;

    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static MENU: AtomicIsize = AtomicIsize::new(0);
    static ICON: AtomicIsize = AtomicIsize::new(0);

    // All these values are accessed on the UI/message-loop thread only.
    static mut FAST_TIMER: windows_sys::Win32::Foundation::HANDLE = null_mut();
    unsafe extern "system" fn fast_tick(_: *mut std::ffi::c_void, _: u8) {
        PostMessageW(hwnd_main(), WM_TIMER, ANIM_TIMER, 0);
    }
    unsafe fn stop_animation() {
        if !FAST_TIMER.is_null() {
            windows_sys::Win32::System::Threading::DeleteTimerQueueTimer(null_mut(), FAST_TIMER, null_mut());
            FAST_TIMER = null_mut();
        }
    }
    static mut ALPHA: i32 = 255;
    static mut CLOSING: bool = false;
    static mut TWEEN_MACRO: f32 = 1.0;
    static mut TWEEN_FORTNITE: f32 = 1.0;
    static mut HOVER_MENU: i32 = -1;
    static mut HOVER_MAIN: i32 = -1;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
    fn hwnd_main() -> HWND { MAIN.load(Ordering::Relaxed) as HWND }
    fn hwnd_menu() -> HWND { MENU.load(Ordering::Relaxed) as HWND }
    fn icon() -> HICON { ICON.load(Ordering::Relaxed) as HICON }
    fn rgb(r: u8, g: u8, b: u8) -> u32 { (r as u32) | ((g as u32) << 8) | ((b as u32) << 16) }

    unsafe fn fill(dc: HDC, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let brush = CreateSolidBrush(color);
        let rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
        FillRect(dc, &rect, brush);
        DeleteObject(brush as _);
    }

    unsafe fn circle(dc: HDC, x: i32, y: i32, diameter: i32, color: u32) {
        let brush = CreateSolidBrush(color);
        let pen = CreatePen(PS_SOLID, 1, color);
        let oldbrush = SelectObject(dc, brush as _);
        let oldpen = SelectObject(dc, pen as _);
        Ellipse(dc, x, y, x + diameter, y + diameter);
        SelectObject(dc, oldbrush);
        SelectObject(dc, oldpen);
        DeleteObject(brush as _);
        DeleteObject(pen as _);
    }

    unsafe fn rounded(dc: HDC, x: i32, y: i32, w: i32, h: i32, radius: i32, color: u32) {
        let brush = CreateSolidBrush(color);
        let pen = CreatePen(PS_SOLID, 1, color);
        let ob = SelectObject(dc, brush as _);
        let op = SelectObject(dc, pen as _);
        RoundRect(dc, x, y, x + w, y + h, radius, radius);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(brush as _);
        DeleteObject(pen as _);
    }

    unsafe fn text(dc: HDC, x: i32, y: i32, value: &str, color: u32, bold: bool, font_height: i32) {
        let font_name = wide("Segoe UI");
        let font = CreateFontW(
            -font_height, 0, 0, 0, if bold { 600 } else { 400 },
            0, 0, 0, DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32, DEFAULT_PITCH as u32,
            font_name.as_ptr(),
        );
        let old = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        let chars: Vec<u16> = value.encode_utf16().collect();
        TextOutW(dc, x, y, chars.as_ptr(), chars.len() as i32);
        SelectObject(dc, old);
        DeleteObject(font as _);
    }

    unsafe fn toggle(dc: HDC, x: i32, y: i32, value: f32) {
        let a = value.clamp(0.0, 1.0);
        let mix = |p: u32, q: u32, t: f32| -> u32 {
            let c = |shift: u32| (((p >> shift & 255) as f32 * (1.0-t) + (q >> shift & 255) as f32 * t).round() as u32) << shift;
            c(0)|c(8)|c(16)
        };
        let bg = mix(COLOR_SWITCH_OFF, COLOR_SWITCH_ON, a);
        let knob = mix(0x00929292, COLOR_BG, a);
        for j in 0..21 { for i in 0..36 {
            let px = i as f32 + 0.5;
            let py = j as f32 + 0.5;
            let dx = px - px.clamp(10.5, 25.5);
            let dy = py - 10.5;
            let cover = (11.0 - (dx*dx+dy*dy).sqrt()).clamp(0.0,1.0);
            let kx = px - (10.5 + 15.0*a);
            let kc = (8.0 - (kx*kx+dy*dy).sqrt()).clamp(0.0,1.0);
            SetPixelV(dc, x+i, y+j, mix(mix(COLOR_BG,bg,cover),knob,kc));
        }}
    }

    unsafe fn paint_buffered(hwnd: HWND, menu: bool) {
        let mut ps: PAINTSTRUCT = zeroed();
        let screen = BeginPaint(hwnd, &mut ps);
        if screen.is_null() { return; }
        let (w, h) = if menu { (MENU_W, MENU_H) } else { (WIDTH, HEIGHT) };
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let oldbitmap = SelectObject(dc, bitmap as _);
        fill(dc, 0, 0, w, h, COLOR_BG);

        if menu {
            if HOVER_MENU == 0 { rounded(dc, 4, 4, MENU_W-8, MENU_H-8, 8, COLOR_HOVER); }
            text(dc, 13, 7, "Exit", COLOR_TEXT, false, 13);
        } else {
            text(dc, 18, 15, "offhours", COLOR_TEXT, true, 14);
            for i in 0..2 {
                let cx = WIDTH - 45 + i*26;
                let cy = 22;
                let hovered = HOVER_MAIN == i;
                if hovered { rounded(dc, cx-12, cy-12, 24, 24, 6, COLOR_TEXT); }
                let pen = CreatePen(PS_SOLID, 1, if hovered { COLOR_BG } else { COLOR_MUTED });
                let old = SelectObject(dc, pen as _);
                if i == 0 {
                    MoveToEx(dc, cx-4, cy, null_mut()); LineTo(dc, cx+5, cy);
                } else {
                    MoveToEx(dc, cx-3, cy-3, null_mut()); LineTo(dc, cx+4, cy+4);
                    MoveToEx(dc, cx+3, cy-3, null_mut()); LineTo(dc, cx-4, cy+4);
                }
                SelectObject(dc, old); DeleteObject(pen as _);
            }
            fill(dc, 0, 44, WIDTH, 1, COLOR_DIVIDER);
            text(dc, 18, 64, "drag macro", COLOR_TEXT, true, 13);
            text(dc, 18, 108, "fortnite only", COLOR_TEXT, true, 13);
            toggle(dc, WIDTH - 56, 62, TWEEN_MACRO);
            toggle(dc, WIDTH - 56, 106, TWEEN_FORTNITE);
        }

        BitBlt(screen, 0, 0, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, oldbitmap);
        DeleteObject(bitmap as _);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }

    unsafe fn animate_tick() {
        let (macro_on, fn_only) = macro_engine::settings();
        let target_macro = if macro_on { 1.0 } else { 0.0 };
        let target_fn = if fn_only { 1.0 } else { 0.0 };
        TWEEN_MACRO += (target_macro - TWEEN_MACRO) * 0.38;
        TWEEN_FORTNITE += (target_fn - TWEEN_FORTNITE) * 0.38;
        if (TWEEN_MACRO - target_macro).abs() < 0.015 { TWEEN_MACRO = target_macro; }
        if (TWEEN_FORTNITE - target_fn).abs() < 0.015 { TWEEN_FORTNITE = target_fn; }
        if !hwnd_main().is_null() { InvalidateRect(hwnd_main(), null(), 0); }
        if !hwnd_menu().is_null() { InvalidateRect(hwnd_menu(), null(), 0); }

        if CLOSING {
            ALPHA = (ALPHA - 24).max(0);
            SetLayeredWindowAttributes(hwnd_main(), 0, ALPHA as u8, LWA_ALPHA);
            if ALPHA == 0 { DestroyWindow(hwnd_main()); return; }
        } else if ALPHA < 255 {
            ALPHA = (ALPHA + 28).min(255);
            SetLayeredWindowAttributes(hwnd_main(), 0, ALPHA as u8, LWA_ALPHA);
        }

        if !CLOSING && ALPHA == 255 && TWEEN_MACRO == target_macro && TWEEN_FORTNITE == target_fn {
            stop_animation();
        }
    }

    unsafe fn animate() {
        let wnd = hwnd_main();
        if !wnd.is_null() && FAST_TIMER.is_null() {
            let mut timer = null_mut();
            windows_sys::Win32::System::Threading::CreateTimerQueueTimer(&mut timer, null_mut(), Some(fast_tick), null_mut(), 0, 5, 0);
            FAST_TIMER = timer;
        }
    }

    unsafe fn toggle_setting(first: bool) {
        let (a, b) = macro_engine::settings();
        if first { macro_engine::configure(!a, b); } else { macro_engine::configure(a, !b); }
        animate();
        InvalidateRect(hwnd_main(), null(), 0);
        InvalidateRect(hwnd_menu(), null(), 0);
    }

    unsafe fn open_main() {
        if hwnd_main().is_null() { return; }
        CLOSING = false;
        ALPHA = 0;
        SetLayeredWindowAttributes(hwnd_main(), 0, 0, LWA_ALPHA);
        ShowWindow(hwnd_main(), SW_SHOWNORMAL);
        SetForegroundWindow(hwnd_main());
        animate();
    }

    unsafe fn quit_animated() {
        if CLOSING { return; }
        CLOSING = true;
        if !hwnd_menu().is_null() { ShowWindow(hwnd_menu(), SW_HIDE); }
        if IsWindowVisible(hwnd_main()) == 0 {
            DestroyWindow(hwnd_main());
        } else {
            animate();
        }
    }

    unsafe fn show_context_menu() {
        if hwnd_menu().is_null() { return; }
        #[repr(C)]
        struct TrayIdentifier { cb_size: u32, hwnd: HWND, id: u32, guid: [u8;16] }
        #[link(name = "shell32")]
        extern "system" { fn Shell_NotifyIconGetRect(id: *const TrayIdentifier, rect: *mut RECT) -> i32; }
        let id = TrayIdentifier { cb_size: size_of::<TrayIdentifier>() as u32, hwnd: hwnd_main(), id: 1, guid: [0;16] };
        let mut rect: RECT = zeroed();
        if Shell_NotifyIconGetRect(&id, &mut rect) < 0 {
            let mut p: POINT = zeroed();
            GetCursorPos(&mut p);
            rect = RECT { left: p.x-8, right: p.x+8, top: p.y-8, bottom: p.y+8 };
        }
        let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        let bounds = info.rcMonitor;
        let x = ((rect.left + rect.right - MENU_W)/2).clamp(bounds.left, (bounds.right-MENU_W).max(bounds.left));
        let y = if rect.top-MENU_H-4 >= bounds.top { rect.top-MENU_H-4 } else { rect.bottom+4 };
        HOVER_MENU = -1;
        SetWindowPos(hwnd_menu(), HWND_TOPMOST, x, y, MENU_W, MENU_H, SWP_SHOWWINDOW);
        SetForegroundWindow(hwnd_menu());
        InvalidateRect(hwnd_menu(), null(), 0);
    }

    unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_PAINT => { paint_buffered(hwnd, false); 0 }
            WM_ERASEBKGND => 1,
            WM_NCHITTEST => {
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                ScreenToClient(hwnd, &mut p);
                if p.y >= 0 && p.y < 43 && p.x >= 0 && p.x < WIDTH - 57 { HTCAPTION as LRESULT }
                else { HTCLIENT as LRESULT }
            }
            WM_MOUSEMOVE => {
                let x = (lp as i16) as i32;
                let y = ((lp >> 16) as i16) as i32;
                let next = if y < 44 && x >= WIDTH-31 { 1 } else if y < 44 && x >= WIDTH-57 { 0 } else { -1 };
                if next != HOVER_MAIN { HOVER_MAIN = next; InvalidateRect(hwnd, null(), 0); }
                let mut track = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT { cbSize: size_of::<windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32, dwFlags: 2, hwndTrack: hwnd, dwHoverTime: 0 };
                windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut track);
                0
            }
            0x02A3 => { HOVER_MAIN = -1; InvalidateRect(hwnd, null(), 0); 0 }
            WM_LBUTTONUP => {
                let x = (lp as i16) as i32;
                let y = ((lp >> 16) as i16) as i32;
                if y < 44 {
                    if x >= WIDTH - 31 { quit_animated(); }
                    else if x >= WIDTH - 57 { ShowWindow(hwnd, SW_HIDE); }
                } else if (50..100).contains(&y) { toggle_setting(true); }
                else if (100..148).contains(&y) { toggle_setting(false); }
                0
            }
            WM_TIMER if wp == ANIM_TIMER => { animate_tick(); 0 }
            WM_CLOSE => { quit_animated(); 0 }
            WM_DESTROY => {
                stop_animation();
                let mut data = tray_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &mut data);
                macro_engine::shutdown();
                PostQuitMessage(0);
                0
            }
            TRAY_MSG => {
                match lp as u32 {
                    WM_LBUTTONDBLCLK => open_main(),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_context_menu(),
                    _ => {}
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    unsafe extern "system" fn menu_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_PAINT => { paint_buffered(hwnd, true); 0 }
            WM_ERASEBKGND => 1,
            WM_MOUSEMOVE => {
                let y = ((lp >> 16) as i16) as i32;
                let next = if (0..MENU_H).contains(&y) { 0 } else { -1 };
                if next != HOVER_MENU {
                    HOVER_MENU = next;
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_LBUTTONUP => {
                let y = ((lp >> 16) as i16) as i32;
                ShowWindow(hwnd, SW_HIDE);
                if (0..MENU_H).contains(&y) { DestroyWindow(hwnd_main()); }
                0
            }
            WM_ACTIVATE => {
                if (wp as u32 & 0xffff) == WA_INACTIVE as u32 { ShowWindow(hwnd, SW_HIDE); }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MSG;
        data.hIcon = icon();
        let tip = wide("offhours • Drag Macro");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }

    unsafe fn register_class(hinst: HINSTANCE, name: &[u16], proc: WNDPROC) -> bool {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
        };
        RegisterClassW(&wc) != 0
    }

    pub fn run() {
        unsafe {
            // Unique across the current desktop/session; launching again does absolutely nothing.
            let mutex_name = wide("Local\\offhours.drag-macro.single-instance.v1");
            let guard = CreateMutexW(null(), 1, mutex_name.as_ptr());
            if guard.is_null() || GetLastError() == ERROR_ALREADY_EXISTS_CODE { return; }

            let hinst = GetModuleHandleW(null());
            let hicon = LoadImageW(hinst, 1usize as *const u16, IMAGE_ICON, 32, 32, LR_DEFAULTCOLOR) as HICON;
            ICON.store(hicon as isize, Ordering::Relaxed);

            let main_class = wide("offhours_drag_main");
            let menu_class = wide("offhours_drag_context");
            if !register_class(hinst, &main_class, Some(main_proc)) ||
                !register_class(hinst, &menu_class, Some(menu_proc)) { return; }

            let title = wide("offhours");
            let x = (GetSystemMetrics(SM_CXSCREEN) - WIDTH) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - HEIGHT) / 2;
            let main = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST,
                main_class.as_ptr(), title.as_ptr(), WS_POPUP,
                x, y, WIDTH, HEIGHT, null_mut(), null_mut(), hinst, null(),
            );
            if main.is_null() { return; }
            MAIN.store(main as isize, Ordering::Relaxed);
            round_corners(main);
            let menu = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                menu_class.as_ptr(), title.as_ptr(), WS_POPUP,
                0, 0, MENU_W, MENU_H, null_mut(), null_mut(), hinst, null(),
            );
            MENU.store(menu as isize, Ordering::Relaxed);
            if !menu.is_null() { round_corners(menu); }
            if menu.is_null() { DestroyWindow(main); return; }

            let (on, fn_only) = macro_engine::settings();
            TWEEN_MACRO = if on { 1.0 } else { 0.0 };
            TWEEN_FORTNITE = if fn_only { 1.0 } else { 0.0 };
            SetLayeredWindowAttributes(main, 0, 255, LWA_ALPHA);

            let mut tray = tray_data(main);
            if Shell_NotifyIconW(NIM_ADD, &mut tray) == 0 { DestroyWindow(main); return; }
            macro_engine::start(hinst);
            // Start in the tray. Double-click the icon to reveal the UI.
            ShowWindow(menu, SW_HIDE);
            open_main();

            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            // The mutex handle is intentionally retained until process termination.
            let _ = guard;
        }
    }
}

#[cfg(windows)]
fn main() { app::run(); }
