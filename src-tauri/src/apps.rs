//! Installed-app list, icons and launching. Windows only; other platforms get an empty list.

use serde::{Deserialize, Serialize};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{ipc::Response, State};

/// How long a loaded app list is reused before the next request re-reads it.
const STALE: Duration = Duration::from_secs(300);

#[derive(Clone, Serialize, Deserialize)]
pub struct App {
    #[serde(alias = "Name")]
    pub name: String,
    #[serde(alias = "AppID")]
    pub id: String,
}

#[derive(Default)]
struct Cache {
    list: Vec<App>,
    loaded: Option<Instant>,
}

#[derive(Default)]
pub struct Apps(Mutex<Cache>);

/// Everything the Start menu shows, Store apps included. Costs about a second, so callers cache it.
pub(crate) fn query_start_apps() -> Vec<App> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
                      ConvertTo-Json -Compress -InputObject @(Get-StartApps | Select-Object Name,AppID)";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(NO_WINDOW)
            .output();
        if let Ok(out) = out {
            let text = String::from_utf8_lossy(&out.stdout);
            // Windows PowerShell can prefix UTF-8 output with a byte order mark.
            if let Ok(mut apps) = serde_json::from_str::<Vec<App>>(text.trim_start_matches('\u{feff}')) {
                apps.retain(|a| !a.name.is_empty() && !a.id.is_empty());
                apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                apps.dedup_by(|a, b| a.id == b.id);
                return apps;
            }
        }
    }
    Vec::new()
}

/// Ids come from the webview, so only ever act on ones we listed ourselves.
fn is_known(state: &Apps, id: &str) -> bool {
    state.0.lock().unwrap().list.iter().any(|a| a.id == id)
}

#[tauri::command]
pub async fn list_apps(state: State<'_, Apps>) -> Result<Vec<App>, String> {
    let fresh = state
        .0
        .lock()
        .unwrap()
        .loaded
        .is_some_and(|t| t.elapsed() < STALE);
    if !fresh {
        let list = tauri::async_runtime::spawn_blocking(query_start_apps)
            .await
            .map_err(|e| e.to_string())?;
        let mut cache = state.0.lock().unwrap();
        // An empty result means the query failed, so leave the cache stale and retry next time.
        cache.loaded = (!list.is_empty()).then(Instant::now);
        cache.list = list;
    }
    Ok(state.0.lock().unwrap().list.clone())
}

#[tauri::command]
pub fn launch_app(id: String, state: State<'_, Apps>) -> Result<(), String> {
    if !is_known(&state, &id) {
        return Err("unknown app".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Same route the Start menu uses, so it works for classic and Store apps alike.
        std::process::Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{id}"))
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// PNG bytes of the app's icon, sent to the webview as a raw ArrayBuffer.
#[tauri::command]
pub async fn app_icon(id: String, state: State<'_, Apps>) -> Result<Response, String> {
    if !is_known(&state, &id) {
        return Err("unknown app".into());
    }
    let png = tauri::async_runtime::spawn_blocking(move || icon_for(&format!("shell:AppsFolder\\{id}")))
        .await
        .map_err(|e| e.to_string())?;
    png.map(Response::new).ok_or_else(|| "no icon".to_string())
}

/// PNG of the shell icon for any shell parsing name: `shell:AppsFolder\<id>`, a file path, a `shell:::{CLSID}` folder.
#[cfg(not(windows))]
pub(crate) fn icon_for(_name: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
pub(crate) fn icon_for(name: &str) -> Option<Vec<u8>> {
    use windows::{
        core::HSTRING,
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::DeleteObject,
            System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_ICONONLY,
            },
        },
    };

    /// Balances CoInitializeEx on this pooled thread, but only when we were the ones to initialise it.
    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    unsafe {
        let _com = Com(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
        let path = HSTRING::from(name);
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let png = bitmap_to_png(bitmap);
        let _ = DeleteObject(bitmap.into());
        png
    }
}

/// Converts the shell's premultiplied BGRA bitmap into a straight-alpha RGBA PNG.
#[cfg(windows)]
fn bitmap_to_png(bitmap: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };

    let mut info = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut BITMAP as *mut _),
        )
    };
    if got == 0 || info.bmWidth <= 0 || info.bmHeight <= 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight);

    let mut header = BITMAPINFO::default();
    header.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // negative height = top-down rows
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    // SAFETY: `pixels` holds w*h*4 bytes, exactly what a 32-bit top-down DIB of this size needs.
    let rows = unsafe {
        let dc = GetDC(None);
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr() as *mut _),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        rows
    };
    if rows == 0 {
        return None;
    }

    for px in pixels.chunks_exact_mut(4) {
        let a = px[3] as u32;
        let (b, g, r) = (px[0], px[1], px[2]);
        let straight = |c: u8| if a == 0 { 0 } else { (c as u32 * 255 / a).min(255) as u8 };
        px[0] = straight(r);
        px[1] = straight(g);
        px[2] = straight(b);
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(&pixels).ok()?;
    }
    Some(out)
}
