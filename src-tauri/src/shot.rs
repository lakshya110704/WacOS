//! Screenshots with a macOS-style thumbnail: the picture is saved to Pictures\Screenshots and a small preview
//! slides in at the bottom right for a few seconds (click it to open the file). Windows only.

use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Shot(Mutex<Option<String>>);

/// Thumbnail width in physical pixels (the page scales it down to its display size).
#[cfg(windows)]
const THUMB_W: u32 = 360;

/// Opens the last screenshot with its default app. The path is the one Rust saved, never one from the webview.
#[tauri::command]
pub fn shot_open(app: AppHandle, state: State<'_, Shot>) {
    #[cfg(windows)]
    if let Some(path) = state.0.lock().unwrap().clone() {
        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
    }
    #[cfg(not(windows))]
    let _ = &state;
    shot_hide(app);
}

#[tauri::command]
pub fn shot_hide(app: AppHandle) {
    if let Some(win) = app.get_webview_window("shot") {
        let _ = win.hide();
    }
}

/// The page reports the thumbnail's size; the window sits at the bottom right corner without taking focus.
#[tauri::command]
pub fn shot_fit(app: AppHandle, w: f64, h: f64) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("shot") {
        imp::place(&win, w, h);
    }
    let _ = (app, w, h);
}

/// Saves RGBA pixels as `Screenshot <date> at <time>.png` and shows the thumbnail.
#[cfg(windows)]
pub fn save_and_show(app: &AppHandle, rgba: &[u8], w: u32, h: u32) {
    let Some(png) = crate::snap::encode_png(rgba, w, h, png::Compression::Fast) else { return };
    let Some(path) = imp::save(&png) else { return };
    // Box-filter downscale for the preview: sending the full screen through an event would be megabytes.
    let k = (w / THUMB_W).max(1);
    let (tw, th) = (w / k, h / k);
    let mut thumb = vec![255u8; (tw * th * 4) as usize];
    for ty in 0..th {
        for tx in 0..tw {
            let mut sum = [0u32; 3];
            for dy in 0..k {
                for dx in 0..k {
                    let i = (((ty * k + dy) * w + tx * k + dx) * 4) as usize;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as u32;
                    }
                }
            }
            let o = ((ty * tw + tx) * 4) as usize;
            for c in 0..3 {
                thumb[o + c] = (sum[c] / (k * k)) as u8;
            }
        }
    }
    let Some(small) = crate::snap::encode_png(&thumb, tw, th, png::Compression::Fast) else { return };
    *app.state::<Shot>().0.lock().unwrap() = Some(path);
    let url = format!("data:image/png;base64,{}", crate::snap::base64(&small));
    // Show it from here too: a hidden webview may not run the page's own call in time.
    if let Some(win) = app.get_webview_window("shot") {
        imp::place(&win, 196.0, (190.0 * th as f64 / tw as f64).round() + 6.0);
    }
    let _ = app.emit_to("shot", "shot", serde_json::json!({ "url": url, "w": tw, "h": th }));
}

/// After Win+Shift+S: waits for the picked region to land on the clipboard (Snipping Tool puts it there),
/// then saves and shows it. Gives up after a minute (Esc cancels the pick).
#[cfg(windows)]
pub fn watch_clipboard(app: AppHandle, seq_before: u32) {
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if imp::clipboard_seq() != seq_before {
            if let Some((px, w, h)) = imp::clipboard_image() {
                save_and_show(&app, &px, w, h);
            }
            return;
        }
    }
}

#[cfg(windows)]
pub use imp::clipboard_seq;

#[cfg(windows)]
pub fn full_screen(app: &AppHandle) {
    if let Some((w, h)) = imp::screen_size() {
        if let Some(px) = crate::snap::capture_rgba(0, 0, w, h) {
            save_and_show(app, &px, w as u32, h as u32);
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use tauri::WebviewWindow;
    use windows::{
        core::PWSTR,
        Win32::{
            Foundation::{HANDLE, HGLOBAL, HWND, RECT},
            System::{
                Com::CoTaskMemFree,
                DataExchange::{CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard},
                Memory::{GlobalLock, GlobalSize, GlobalUnlock},
                SystemInformation::GetLocalTime,
            },
            UI::{
                Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
                WindowsAndMessaging::{
                    GetSystemMetrics, SetWindowPos, SystemParametersInfoW, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN,
                    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
                },
            },
        },
    };

    pub fn screen_size() -> Option<(i32, i32)> {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        (w > 0 && h > 0).then_some((w, h))
    }

    pub fn clipboard_seq() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    /// Writes the PNG into the Pictures folder (which OneDrive may have moved) under Screenshots.
    pub fn save(png: &[u8]) -> Option<String> {
        let pictures = unsafe {
            let p: PWSTR = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s?
        };
        let dir = std::path::Path::new(&pictures).join("Screenshots");
        std::fs::create_dir_all(&dir).ok()?;
        let t = unsafe { GetLocalTime() };
        let name = format!(
            "Screenshot {:04}-{:02}-{:02} at {:02}.{:02}.{:02}.png",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
        let path = dir.join(name);
        std::fs::write(&path, png).ok()?;
        Some(path.to_string_lossy().into_owned())
    }

    /// The bitmap on the clipboard (format CF_DIB = 8) as top-down RGBA, if there is one.
    pub fn clipboard_image() -> Option<(Vec<u8>, u32, u32)> {
        unsafe {
            OpenClipboard(Some(HWND::default())).ok()?;
            let result = (|| {
                let h: HANDLE = GetClipboardData(8).ok()?;
                let g = HGLOBAL(h.0);
                let size = GlobalSize(g);
                let p = GlobalLock(g) as *const u8;
                if p.is_null() || size < 40 {
                    return None;
                }
                let data = std::slice::from_raw_parts(p, size).to_vec();
                let _ = GlobalUnlock(g);
                Some(data)
            })();
            let _ = CloseClipboard();
            dib_to_rgba(&result?)
        }
    }

    /// Reads an uncompressed 24 or 32 bit DIB (header + pixels).
    fn dib_to_rgba(d: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
        let rd = |o: usize| -> Option<i32> { Some(i32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
        let hdr: i32 = rd(0)?;
        let (w, hgt): (i32, i32) = (rd(4)?, rd(8)?);
        let bits = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?) as usize;
        let comp: i32 = rd(16)?;
        let colours: i32 = rd(32)?;
        if w <= 0 || hgt == 0 || !(bits == 24 || bits == 32) || !(comp == 0 || comp == 3) || hdr < 40 {
            return None;
        }
        // Skip the header, the colour table and, for BI_BITFIELDS with a 40 byte header, the 3 masks.
        let mut off = hdr as usize + colours.max(0) as usize * 4;
        if comp == 3 && hdr == 40 {
            off += 12;
        }
        let (w, h) = (w as usize, hgt.unsigned_abs() as usize);
        let stride = (w * bits / 8 + 3) & !3;
        let body = d.get(off..)?;
        if body.len() < stride * h {
            return None;
        }
        let mut out = vec![255u8; w * h * 4];
        for y in 0..h {
            let src_row = if hgt > 0 { h - 1 - y } else { y }; // positive height = bottom-up
            for x in 0..w {
                let i = src_row * stride + x * (bits / 8);
                let o = (y * w + x) * 4;
                out[o] = body[i + 2];
                out[o + 1] = body[i + 1];
                out[o + 2] = body[i];
            }
        }
        Some((out, w as u32, h as u32))
    }

    /// Bottom right corner of the work area (the whole screen while the taskbar is hidden), 20 px in.
    pub fn place(win: &WebviewWindow, w: f64, h: f64) {
        let Ok(raw) = win.hwnd() else { return };
        let hwnd = HWND(raw.0 as *mut c_void);
        let s = win.scale_factor().unwrap_or(1.0);
        let (pw, ph) = ((w * s).round() as i32, (h * s).round() as i32);
        let mut wa = RECT::default();
        unsafe {
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut RECT as *mut c_void), Default::default())
                .is_err()
            {
                return;
            }
            let m = (20.0 * s).round() as i32;
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                wa.right - pw - m,
                wa.bottom - ph - m,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}
