//! Full-screen "hello" splash shown while WacOS loads. The dock page says when the shell is up (`splash_done`);
//! the splash page asks (`splash_ready`), keeps itself on top, and closes its window when it has faded out.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

static READY: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn splash_done() {
    READY.store(true, Ordering::Relaxed);
}

/// Polled by the splash page; also re-raises the window above the bar and dock, which are always on top too.
#[tauri::command]
pub fn splash_ready(app: AppHandle) -> bool {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("splash") {
        // Moves it to the front of the always-on-top band without un-topping it first (that made the bar flash).
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE},
        };
        if let Ok(raw) = win.hwnd() {
            unsafe {
                let _ = SetWindowPos(HWND(raw.0 as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    let _ = &app;
    READY.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn splash_close(app: AppHandle) {
    if let Some(win) = app.get_webview_window("splash") {
        let _ = win.close();
    }
}
