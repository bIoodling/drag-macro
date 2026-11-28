#![cfg_attr(windows, windows_subsystem = "windows")]
// Single-file, offline installer: offhours.exe is embedded in loader.exe at build time.
// No administrator access, network, AHK runtime, or external download is required.

#[cfg(not(windows))]
fn main() { eprintln!("This installer requires Windows."); }

#[cfg(windows)]
fn main() {
    use std::{env, fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
    fn error(message: &str) {
        unsafe {
            let msg = wide(message);
            let title = wide("offhours installer");
            MessageBoxW(std::ptr::null_mut(), msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
        }
    }

    let base = match env::var_os("LOCALAPPDATA") {
        Some(value) => PathBuf::from(value),
        None => { error("Unable to locate LOCALAPPDATA."); return; }
    };
    let directory = base.join("Programs").join("offhours");
    if let Err(err) = fs::create_dir_all(&directory) {
        error(&format!("Unable to create offhours installation folder:\n{err}"));
        return;
    }
    let target = directory.join("offhours-drag-macro.exe");
    let tmp = directory.join("offhours-install.tmp");
    let app = include_bytes!("../../payload/offhours.exe");

    if let Err(err) = fs::write(&tmp, app) {
        error(&format!("Unable to extract offhours.exe:\n{err}"));
        return;
    }
    if target.exists() {
        // Windows refuses to overwrite a running executable. Never force-kill the app.
        if let Err(err) = fs::remove_file(&target) {
            let _ = fs::remove_file(&tmp);
            error(&format!("Close offhours from the system tray first, then rerun loader.exe.\n\n{err}"));
            return;
        }
    }
    if let Err(err) = fs::rename(&tmp, &target) {
        error(&format!("Unable to finish installing offhours.exe:\n{err}"));
        return;
    }

    // Add a normal Start Menu shortcut, without elevation or autorun.
    if let Some(appdata) = env::var_os("APPDATA") {
        let start = PathBuf::from(appdata)
            .join("Microsoft").join("Windows").join("Start Menu")
            .join("Programs").join("offhours.lnk");
        let path = |p: &std::path::Path| p.to_string_lossy().replace("'", "''");
        let script = format!(
            "$shell = New-Object -ComObject WScript.Shell; \
             $lnk = $shell.CreateShortcut('{}'); \
             $lnk.TargetPath = '{}'; \
             $lnk.WorkingDirectory = '{}'; \
             $lnk.IconLocation = '{},0'; \
             $lnk.Description = 'offhours drag macro'; \
             $lnk.Save()",
            path(&start), path(&target), path(&directory), path(&target),
        );
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    // Remove the downloaded loader after it exits, leaving the installed application.
    if let Ok(loader) = env::current_exe() {
        let escaped = loader.to_string_lossy().replace("'", "''");
        let script = format!("Start-Sleep -Milliseconds 800; Remove-Item -LiteralPath '{}' -Force -ErrorAction SilentlyContinue", escaped);
        let _ = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script]).creation_flags(CREATE_NO_WINDOW).spawn();
    }

    // Successful install: launch the tray-only app; loader then exits.
    if let Err(err) = Command::new(&target).current_dir(&directory).spawn() {
        error(&format!("Installed, but could not launch offhours.exe:\n{err}"));
    }
}
