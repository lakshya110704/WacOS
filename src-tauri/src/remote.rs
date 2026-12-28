//! Requests from outside (the Mac's Sleep Focus over ssh, Pixi on this PC): the file `%APPDATA%\WacOS\request` holds
//! `sleep`, `wake` or `movie`. WacOS runs in the desktop session, which ssh cannot reach, so it does the work itself.
//! sleep: Movie mode off, mute, lights off, monitor off (no lock, so waking needs no PIN). wake: unmute and monitor on; the lights stay off (needed at night
//! only, the user turns them on). movie: Movie mode on (left alone if it already is).
//! Windows only.

/// What the request file asks for.
#[derive(Debug, PartialEq)]
enum Request {
    Sleep,
    Wake,
    Movie,
}

fn parse(text: &str) -> Option<Request> {
    match text.trim() {
        "sleep" => Some(Request::Sleep),
        "wake" => Some(Request::Wake),
        "movie" => Some(Request::Movie),
        _ => None,
    }
}

/// Start the polling thread. Call once from setup.
pub fn start(app: tauri::AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        let file = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("WacOS").join("request");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let Some(req) = std::fs::read_to_string(&file).ok().as_deref().and_then(parse) else { continue };
            let _ = std::fs::remove_file(&file);
            match req {
                Request::Sleep => sleep(&app),
                Request::Wake => {
                    crate::volume::set_mute(false);
                    wake_monitor();
                }
                Request::Movie => {
                    if !crate::movie::on() {
                        let _ = crate::movie::toggle_movie(app.clone());
                    }
                }
            }
        }
    });
    let _ = app;
}

#[cfg(windows)]
fn quiet(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    let _ = cmd.creation_flags(0x0800_0000).spawn();
}

#[cfg(windows)]
fn sleep(app: &tauri::AppHandle) {
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, WM_SYSCOMMAND},
    };
    // Scale back first: this restarts WacOS 1.5 s later, after the steps below are done.
    if crate::movie::on() {
        let _ = crate::movie::toggle_movie(app.clone());
    }
    crate::volume::set_mute(true);
    quiet(std::process::Command::new("schtasks").args(["/run", "/tn", "WacOS lights off"]));
    // SC_MONITORPOWER (0xF170), 2 = off. Any mouse move or key wakes it.
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(0xF170), LPARAM(2));
    }
}

/// Monitor on (SC_MONITORPOWER -1), plus a zero-size mouse move and a display-required tick in case it ignores that.
#[cfg(windows)]
fn wake_monitor() {
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Power::{SetThreadExecutionState, ES_DISPLAY_REQUIRED},
        UI::{
            Input::KeyboardAndMouse::{mouse_event, MOUSEEVENTF_MOVE},
            WindowsAndMessaging::{PostMessageW, HWND_BROADCAST, WM_SYSCOMMAND},
        },
    };
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(0xF170), LPARAM(-1));
        mouse_event(MOUSEEVENTF_MOVE, 0, 0, 0, 0);
        SetThreadExecutionState(ES_DISPLAY_REQUIRED);
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, Request};

    #[test]
    fn reads_only_known_requests() {
        assert_eq!(parse("sleep \r\n"), Some(Request::Sleep));
        assert_eq!(parse("wake"), Some(Request::Wake));
        assert_eq!(parse("movie"), Some(Request::Movie));
        assert_eq!(parse(""), None);
        assert_eq!(parse("reboot"), None);
    }
}
