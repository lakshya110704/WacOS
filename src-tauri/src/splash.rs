//! Full-screen "hello" splash shown while WacOS loads. The dock page says when the shell is up (`splash_done`);
//! the splash page asks (`splash_ready`), keeps itself on top, and closes its window when it has faded out.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

static READY: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn splash_done() {
    READY.store(true, Ordering::Relaxed);
}

/// Polled by the splash page.
#[tauri::command]
pub fn splash_ready() -> bool {
    READY.load(Ordering::Relaxed)
}

/// Keeps the splash in front of the bar and dock, which load behind it, until it closes. Moves it to the front of the
/// always-on-top band without un-topping it first (that made the bar flash). Call once from setup.
pub fn start(app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE},
        };
        while !CLOSED.load(Ordering::Relaxed) {
            if let Some(raw) = app.get_webview_window("splash").and_then(|w| w.hwnd().ok()) {
                unsafe {
                    let _ = SetWindowPos(HWND(raw.0 as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    });
    #[cfg(not(windows))]
    let _ = app;
}

#[tauri::command]
pub fn splash_close(app: AppHandle) {
    CLOSED.store(true, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window("splash") {
        let _ = win.close();
    }
}
