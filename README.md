# offhours

An ultra-lightweight, native **Windows/Rust** system-tray Fortnite drag macro. No AutoHotkey runtime and no browser UI.

## Installation

Download **loader.exe** from the [latest release](https://github.com/bIoodling/drag-macro/releases/latest) (or from the most recent **Build offhours Windows installer** workflow artifact). Run it once. It installs the bundled application to:

\`%LOCALAPPDATA%\Programs\offhours\offhours.exe\`

It also creates an **offhours** Start Menu shortcut and launches the app hidden in the system tray. The downloaded installer is not used during normal operation. The installer never downloads code from the Internet.

## Controls

- **Double-click tray icon:** open the minimal dark application window.
- **Minimise (−):** hide the window; macro keeps running.
- **Close (×):** smoothly fade out and quit the program entirely.
- **Right-click tray icon:** show a custom dark menu, with Open, Drag macro, Fortnite only, and Quit. **Quit** exits immediately without the closing animation.
- **Drag macro:** enabled by default.
- **Fortnite only:** enabled by default; outside Fortnite the F key is completely normal.
- **No UI-toggle keyboard shortcuts.**
- **Single instance:** launching offhours.exe twice does not open a second instance.

### Exact source macro

Only \`F macro EDIT.ahk\` was analyzed from the uploaded archive:

\`\`\`ahk
#Persistent

$f::
    Send, {WheelDown}
    Sleep, 8
    Send, {p down}
    While GetKeyState("f", "P")
        Continue
    Sleep, 1  ; Minimal delay to prevent double click
    Send, {p up}
Return
\`\`\`

The Rust port follows **one wheel-down → 8 ms → P down → F release → 1 ms → P up**. It suppresses the captured F key, filters key auto-repeat, and releases P on quit or a focus change. Instead of a CPU-hungry \`While ... Continue\` spin, a condition variable blocks the worker until needed.

**Fortnite-only process check:** exact foreground executable basename \`FortniteClient-Win64-Shipping.exe\` (the actual gameplay client, not the launcher/bootstrapper). No wildcard matching.

### Resources and compatibility

Native Win32 UI drawn with a double-buffered GDI surface. The animation timer runs only while UI fades/toggles are moving; when the UI is hidden, there is no rendering loop. A single low-level keyboard hook and parked worker thread handle the macro. Full CPU, GPU and RAM utilisation should be measured on your own device; no unverified performance figures are claimed.

This uses standard Windows \`SendInput\`. Fortnite anti-cheat or changes to the game may block simulated input, and third-party macros can breach game rules. It has not been runtime-tested against Fortnite.

## Building

Requires Windows, Rust stable and Python with Pillow for generating the supplied ICO.

\`\`\`powershell
python -m pip install pillow
python scripts/make_icon.py
cargo build --release --bin offhours
New-Item -ItemType Directory -Force payload | Out-Null
Copy-Item target\release\offhours.exe payload\offhours.exe
cargo build --release --bin loader
\`\`\`

Build products are \`target\release\offhours.exe\` and \`target\release\loader.exe\`. GitHub Actions builds both automatically and publishes a downloadable artifact.
