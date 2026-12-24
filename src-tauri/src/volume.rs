//! macOS-style volume overlay. A low-level keyboard hook takes the volume and mute keys (so Windows draws no
//! flyout), sets the volume itself in 16 steps like macOS and shows a glass slider under the bar. In a fullscreen
//! app, or if the audio device cannot be reached, the keys go to Windows untouched. Windows only.
//! shortcut: while one of WacOS's own windows has focus the hook is not called (WebView/raw input), so Windows
//! handles the key with its own flyout; move the hook to a helper process if that ever matters.

/// Start the hook and overlay threads. Call once from setup.
pub fn start(app: tauri::AppHandle) {
    #[cfg(windows)]
    imp::start(app);
    let _ = app;
}

/// The next of 16 volume steps above or below `cur` (0.0 to 1.0).
#[cfg_attr(not(windows), allow(dead_code))]
fn step(cur: f32, up: bool) -> f32 {
    ((cur * 16.0).round() + if up { 1.0 } else { -1.0 }).clamp(0.0, 16.0) / 16.0
}

/// Mutes or unmutes the default output device.
pub fn set_mute(muted: bool) {
    #[cfg(windows)]
    imp::set_mute(muted);
    let _ = muted;
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
    use std::sync::{mpsc, OnceLock};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
        UI::WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, GetSystemMetrics, SetWindowPos, SetWindowsHookExW, HWND_TOPMOST,
            KBDLLHOOKSTRUCT, MSG, SM_CXSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, WH_KEYBOARD_LL, WM_KEYDOWN,
            WM_SYSKEYDOWN,
        },
    };

    const MUTE: u32 = 0xAD;
    const UP: u32 = 0xAF;

    static KEYS: OnceLock<mpsc::Sender<u32>> = OnceLock::new();
    static READY: AtomicBool = AtomicBool::new(false);
    /// Keys whose press was swallowed, so the release is swallowed too.
    static HELD: AtomicU8 = AtomicU8::new(0);

    pub fn start(app: AppHandle) {
        let (tx, rx) = mpsc::channel();
        let _ = KEYS.set(tx);
        if let Some(win) = app.get_webview_window("volume") {
            let _ = win.set_ignore_cursor_events(true);
        }
        std::thread::spawn(move || overlay(app, rx));
        std::thread::spawn(|| unsafe {
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).is_err() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        });
    }

    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            let vk = unsafe { (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode };
            if (MUTE..=UP).contains(&vk) {
                let bit = 1u8 << (vk - MUTE);
                if matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                    if READY.load(Relaxed) && !crate::dock::fullscreen() {
                        if let Some(tx) = KEYS.get() {
                            if tx.send(vk).is_ok() {
                                HELD.fetch_or(bit, Relaxed);
                                return LRESULT(1);
                            }
                        }
                    }
                } else if HELD.fetch_and(!bit, Relaxed) & bit != 0 {
                    return LRESULT(1);
                }
            }
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }

    /// The default output device, looked up each time so a switch of headphones or speakers is followed.
    fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)
        }
    }

    pub fn set_mute(muted: bool) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // already initialised on this thread is fine
            if let Ok(e) = endpoint() {
                let _ = e.SetMute(muted, std::ptr::null());
            }
        }
    }

    /// Applies one key and returns (volume, muted).
    fn apply(vk: u32) -> windows::core::Result<(f32, bool)> {
        unsafe {
            let e = endpoint()?;
            let mut volume = e.GetMasterVolumeLevelScalar()?;
            let mut muted = e.GetMute()?.as_bool();
            if vk == MUTE {
                muted = !muted;
                e.SetMute(muted, std::ptr::null())?;
            } else {
                volume = super::step(volume, vk == UP);
                e.SetMasterVolumeLevelScalar(volume, std::ptr::null())?;
                if muted {
                    muted = false;
                    e.SetMute(false, std::ptr::null())?;
                }
            }
            Ok((volume, muted))
        }
    }

    fn overlay(app: AppHandle, rx: mpsc::Receiver<u32>) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        READY.store(endpoint().is_ok(), Relaxed);
        let mut shown = false;
        loop {
            let vk = if shown {
                match rx.recv_timeout(Duration::from_millis(1500)) {
                    Ok(vk) => vk,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let _ = app.emit_to("volume", "volume-hide", ());
                        // A key during the fade brings it straight back.
                        match rx.recv_timeout(Duration::from_millis(220)) {
                            Ok(vk) => vk,
                            Err(_) => {
                                if let Some(win) = app.get_webview_window("volume") {
                                    let _ = win.hide();
                                }
                                shown = false;
                                continue;
                            }
                        }
                    }
                    Err(_) => return,
                }
            } else {
                match rx.recv() {
                    Ok(vk) => vk,
                    Err(_) => return,
                }
            };
            // A failure hands the keys back to Windows until WacOS restarts.
            let Ok((volume, muted)) = apply(vk) else {
                READY.store(false, Relaxed);
                continue;
            };
            let Some(win) = app.get_webview_window("volume") else { continue };
            let _ = app.emit_to("volume", "volume", (volume, muted));
            if !shown {
                show(&win);
                shown = true;
            }
        }
    }

    /// Top right, under the bar, without taking focus. The screen behind is grabbed first, for the glass.
    fn show(win: &WebviewWindow) {
        let Ok(raw) = win.hwnd() else { return };
        let hwnd = HWND(raw.0 as *mut std::ffi::c_void);
        let s = win.scale_factor().unwrap_or(1.0);
        let px = |v: f64| (v * s).round() as i32;
        let (w, h) = (px(260.0), px(64.0));
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_CXSCREEN) - w - px(12.0), px(28.0 + 8.0));
            if let Some(p) = crate::snap::payload(s, x, y, w, h, 40.0) {
                let _ = win.emit("backdrop", p);
            }
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn steps_in_sixteenths_and_stops_at_the_ends() {
        assert_eq!(super::step(0.5, true), 9.0 / 16.0);
        assert_eq!(super::step(0.5, false), 7.0 / 16.0);
        assert_eq!(super::step(0.51, true), 9.0 / 16.0);
        assert_eq!(super::step(1.0, true), 1.0);
        assert_eq!(super::step(0.0, false), 0.0);
    }
}
