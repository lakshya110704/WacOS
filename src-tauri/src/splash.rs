//! Full-screen "hello" splash shown while WacOS loads. The dock page says when the shell is up (`splash_done`);
//! the splash page asks (`splash_ready`), keeps itself on top, and closes its window when it has faded out.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

/// Set for a restart that should not greet again (Movie mode).
pub const QUIET: &str = "WACOS_QUIET";

static READY: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);

/// True until the splash has closed: the dock must not show itself meanwhile.
pub fn covering() -> bool {
    !CLOSED.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn splash_done() {
    READY.store(true, Ordering::Relaxed);
}

/// Polled by the splash page.
#[tauri::command]
pub fn splash_ready() -> bool {
    READY.load(Ordering::Relaxed)
}

/// While the splash is up the bar and dock stay hidden (their pages load meanwhile) and the splash is kept in front
/// (SetWindowPos TOPMOST, not un-topping it first: that made the bar flash). They are shown again when it closes.
/// Call once from setup, after the bar and dock have started.
pub fn start(app: AppHandle) {
    if std::env::var_os(QUIET).is_some() {
        // Already "closed": the thread below goes straight to showing the bar and dock.
        CLOSED.store(true, Ordering::Relaxed);
        if let Some(win) = app.get_webview_window("splash") {
            let _ = win.destroy();
        }
    }
    #[cfg(windows)]
    std::thread::spawn(move || {
        use windows::Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE},
        };
        while !CLOSED.load(Ordering::Relaxed) {
            for label in ["bar", "dock"] {
                if let Some(w) = app.get_webview_window(label) {
                    let _ = w.hide();
                }
            }
            if let Some(raw) = app.get_webview_window("splash").and_then(|w| w.hwnd().ok()) {
                unsafe {
                    let _ = SetWindowPos(HWND(raw.0 as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        if let Some(w) = app.get_webview_window("bar") {
            let _ = w.show();
        }
        crate::dock::reveal(&app);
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
