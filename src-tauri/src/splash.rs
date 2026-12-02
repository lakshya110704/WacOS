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
    if let Some(win) = app.get_webview_window("splash") {
        // Off and on again puts it at the front of the always-on-top band, above the bar and dock.
        let _ = win.set_always_on_top(false);
        let _ = win.set_always_on_top(true);
    }
    READY.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn splash_close(app: AppHandle) {
    if let Some(win) = app.get_webview_window("splash") {
        let _ = win.close();
    }
}
