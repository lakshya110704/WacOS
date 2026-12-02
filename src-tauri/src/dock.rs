//! The dock: pinned taskbar apps, a separator, running apps that are not pinned, and the Recycle Bin.
//! Pinned apps come from the taskbar's pin folder; running apps from the open top-level windows.
//! Windows only; other platforms get an empty dock.

use serde::Serialize;
use std::sync::Mutex;
use tauri::{ipc::Response, AppHandle, Emitter, Manager, State};

/// Shell name of the Recycle Bin, usable for both its icon and opening it.
const TRASH: &str = "shell:::{645FF040-5081-101B-9F08-00AA002F954E}";

/// What the page sees is `key`, `name`, `pinned` and `running`; the rest stays in Rust, because
/// the webview must only ever name an item by key.
#[derive(Clone, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    pub pinned: bool,
    pub running: bool,
    #[serde(skip)]
    icon: String,
    /// The pin's .lnk file; None for running-only apps.
    #[serde(skip)]
    launch: Option<String>,
    /// Topmost window of the app, when it is running.
    #[serde(skip)]
    hwnd: Option<isize>,
}

#[derive(Default)]
pub struct Dock(Mutex<Vec<Item>>);

fn same(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.key == y.key && x.name == y.name && x.running == y.running)
}

fn find(state: &Dock, key: &str) -> Option<Item> {
    state.0.lock().unwrap().iter().find(|i| i.key == key).cloned()
}

#[tauri::command]
pub fn dock_items(state: State<'_, Dock>) -> Vec<Item> {
    state.0.lock().unwrap().clone()
}

#[tauri::command]
pub async fn dock_icon(key: String, state: State<'_, Dock>) -> Result<Response, String> {
    let name = if key == "trash" { TRASH.to_string() } else { find(&state, &key).ok_or("unknown item")?.icon };
    let png = tauri::async_runtime::spawn_blocking(move || crate::apps::icon_for(&name))
        .await
        .map_err(|e| e.to_string())?;
    png.map(Response::new).ok_or_else(|| "no icon".to_string())
}

/// Brings a running app forward, starts a pinned one, or opens the Recycle Bin.
#[tauri::command]
pub fn dock_click(key: String, state: State<'_, Dock>) -> Result<(), String> {
    if key == "trash" {
        return open("shell:RecycleBinFolder");
    }
    let item = find(&state, &key).ok_or("unknown item")?;
    if let Some(h) = item.hwnd {
        #[cfg(windows)]
        return imp::focus(h);
        #[cfg(not(windows))]
        let _ = h;
    }
    open(&item.launch.ok_or("cannot start this app")?)
}

fn open(target: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer.exe starts a .lnk or a shell: folder; never pass it a web address (it opens Documents).
        std::process::Command::new("explorer.exe")
            .arg(target)
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err("Windows only".into())
    }
}

/// Right-click menu of the Recycle Bin. A native menu: our own glass popup took focus from the dock,
/// and Windows then painted a stray title strip over it.
#[tauri::command]
pub fn dock_menu(app: AppHandle) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem};
    let dock = app.get_webview_window("dock").ok_or("no dock window")?;
    let item = MenuItem::with_id(&app, "empty-trash", "Empty Recycle Bin\u{2026}", true, None::<&str>).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(&app, &[&item]).map_err(|e| e.to_string())?;
    dock.popup_menu(&menu).map_err(|e| e.to_string())
}

/// Empties the Recycle Bin. Windows asks for its own confirmation first.
pub fn empty_trash() -> Result<(), String> {
    #[cfg(windows)]
    {
        std::thread::spawn(|| unsafe {
            use windows::{core::PCWSTR, Win32::UI::Shell::SHEmptyRecycleBinW};
            let _ = SHEmptyRecycleBinW(None, PCWSTR::null(), 0);
        });
        Ok(())
    }
    #[cfg(not(windows))]
    Err("Windows only".into())
}

/// The page reports its size; the window follows it and sits centred just above the taskbar.
#[tauri::command]
pub fn dock_fit(app: AppHandle, w: f64, h: f64) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("dock") {
        imp::fit(&win, w, h);
    }
    let _ = (app, w, h);
}

/// Hides the Windows taskbar (auto-hide) while WacOS runs; `restore_taskbar` undoes it on a normal exit.
/// shortcut: a killed WacOS leaves the taskbar on auto-hide, turn it off in Settings > Personalisation > Taskbar.
pub fn hide_taskbar(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("dock") {
        imp::taskbar_autohide(&win, true);
    }
    let _ = app;
}

pub fn restore_taskbar(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("dock") {
        imp::taskbar_autohide(&win, false);
    }
    let _ = app;
}

/// Start the thread that keeps the item list current. Call once from setup.
pub fn start(app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use std::collections::HashMap;
        imp::init();
        let mut names: HashMap<String, String> = HashMap::new();
        let mut apps = crate::apps::query_start_apps();
        let mut pinned = imp::pinned(&apps);
        let mut tick = 0u32;
        loop {
            if tick % 10 == 0 {
                if apps.is_empty() {
                    apps = crate::apps::query_start_apps();
                }
                pinned = imp::pinned(&apps);
            }
            tick += 1;
            let running = imp::running();
            let mut items: Vec<Item> = Vec::new();
            for (mut it, m) in pinned.iter().cloned() {
                if let Some((_, _, h)) = running.iter().find(|r| m.hits(&r.0)) {
                    it.running = true;
                    it.hwnd = Some(*h);
                }
                items.push(it);
            }
            for (lower, orig, h) in &running {
                if pinned.iter().any(|(_, m)| m.hits(lower)) {
                    continue;
                }
                let name = names
                    .entry(lower.clone())
                    .or_insert_with(|| {
                        crate::bar::win_impl::file_description(orig).unwrap_or_else(|| crate::bar::win_impl::stem(orig))
                    })
                    .clone();
                items.push(Item {
                    key: lower.clone(),
                    name,
                    pinned: false,
                    running: true,
                    icon: orig.clone(),
                    launch: None,
                    hwnd: Some(*h),
                });
            }
            #[cfg(windows)]
            if let Some(win) = app.get_webview_window("dock") {
                imp::reposition(&win);
            }
            let state = app.state::<Dock>();
            let changed = !same(&state.0.lock().unwrap(), &items);
            *state.0.lock().unwrap() = items.clone();
            if changed {
                let _ = app.emit_to("dock", "dock", items);
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
    #[cfg(not(windows))]
    let _ = app;
}

/// How a pinned app is recognised among the running exes.
#[derive(Clone)]
pub enum Matcher {
    /// Lowercase exe path from the shortcut.
    Exe(String),
    /// Store app: its exe lives in `...\windowsapps\<name>_<version>__<publisher id>\`.
    Package(String, String),
}

impl Matcher {
    fn hits(&self, exe_lower: &str) -> bool {
        match self {
            Matcher::Exe(p) => !p.is_empty() && p == exe_lower,
            Matcher::Package(a, b) => exe_lower.contains(a) && exe_lower.contains(b),
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{Item, Matcher};
    use crate::bar::win_impl::{class_name, process_path, window_title};
    use crate::apps::App;
    use std::{ffi::c_void, path::Path};
    use tauri::WebviewWindow;
    use windows::{
        core::{Interface, BOOL, HSTRING},
        Win32::{
            Foundation::{HWND, LPARAM, RECT},
            Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Storage::FileSystem::WIN32_FIND_DATAW,
            System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY},
            System::{
                Com::{
                    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
                    STGM_READ,
                },
                Threading::GetCurrentProcessId,
            },
            UI::{
                Shell::{IShellLinkW, ShellLink},
                WindowsAndMessaging::{
                    EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindow,
                    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
                    GWL_EXSTYLE, GW_OWNER, HWND_TOPMOST, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
                    SW_RESTORE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
                },
            },
        },
    };

    /// Shortcut resolution needs COM on this thread.
    pub fn init() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    /// Where a .lnk points, or None when it has no file target (Store apps).
    fn target_of(lnk: &Path) -> Option<String> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            file.Load(&HSTRING::from(lnk.to_string_lossy().as_ref()), STGM_READ).ok()?;
            let mut buf = [0u16; 520];
            let mut find = WIN32_FIND_DATAW::default();
            link.GetPath(&mut buf, &mut find, 0).ok()?;
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
        }
    }

    /// The taskbar's own pin list (registry blob, in taskbar order): Store-app ids found in it, as package families.
    fn pinned_families() -> Vec<String> {
        let mut buf: Vec<u8> = Vec::new();
        unsafe {
            let key = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
            let val = HSTRING::from("Favorites");
            let mut len = 0u32;
            if RegGetValueW(HKEY_CURRENT_USER, &key, &val, RRF_RT_REG_BINARY, None, None, Some(&mut len)).0 != 0 {
                return Vec::new();
            }
            buf.resize(len as usize, 0);
            let got = RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &val,
                RRF_RT_REG_BINARY,
                None,
                Some(buf.as_mut_ptr() as *mut c_void),
                Some(&mut len),
            );
            if got.0 != 0 {
                return Vec::new();
            }
            buf.truncate(len as usize);
        }
        let text: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut out: Vec<String> = Vec::new();
        for tok in String::from_utf16_lossy(&text).split('\0') {
            // "Name_<13 chars>" or "Name_<13 chars>!App": exactly one underscore, no spaces.
            let fam = tok.split('!').next().unwrap_or("");
            let ok = fam.matches('_').count() == 1
                && fam.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                && fam.rsplit('_').next().is_some_and(|p| p.len() == 13 && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
            if ok && !out.iter().any(|f| f.eq_ignore_ascii_case(fam)) {
                out.push(fam.to_string());
            }
        }
        out
    }

    /// The taskbar's pinned apps: shortcut pins first, then Store-app pins (looked up in the Start app list).
    /// shortcut: not in the taskbar's exact interleaved order, and a Store app added after start shows up only
    /// once the app list reloads (restart).
    pub fn pinned(apps: &[App]) -> Vec<(Item, Matcher)> {
        let dir = format!(
            "{}\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar",
            std::env::var("APPDATA").unwrap_or_default()
        );
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
            .collect();
        files.sort();
        let mut out: Vec<(Item, Matcher)> = files
            .into_iter()
            .map(|f| {
                let lnk = f.to_string_lossy().into_owned();
                let target = target_of(&f).filter(|t| Path::new(t).exists());
                let item = Item {
                    key: lnk.clone(),
                    name: f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    pinned: true,
                    running: false,
                    // The target's own icon: the .lnk's would carry the shortcut arrow.
                    icon: target.clone().unwrap_or_else(|| lnk.clone()),
                    launch: Some(lnk),
                    hwnd: None,
                };
                (item, Matcher::Exe(target.map(|t| t.to_lowercase()).unwrap_or_default()))
            })
            .collect();
        for fam in pinned_families() {
            let prefix = format!("{}!", fam.to_lowercase());
            let Some(app) = apps.iter().find(|a| a.id.to_lowercase().starts_with(&prefix)) else { continue };
            let (name, publisher) = fam.rsplit_once('_').unwrap_or((&fam, ""));
            let uri = format!("shell:AppsFolder\\{}", app.id);
            out.push((
                Item {
                    key: app.id.clone(),
                    name: app.name.clone(),
                    pinned: true,
                    running: false,
                    icon: uri.clone(),
                    launch: Some(uri),
                    hwnd: None,
                },
                Matcher::Package(
                    format!("\\windowsapps\\{}_", name.to_lowercase()),
                    format!("__{}\\", publisher.to_lowercase()),
                ),
            ));
        }
        out
    }

    /// Windows the taskbar would list: visible, unowned, titled, not cloaked, not tool windows.
    fn is_app_window(h: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return false;
            }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
                return false;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 {
                return false;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4);
            if cloaked != 0 || window_title(h).is_empty() {
                return false;
            }
            !matches!(class_name(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        }
    }

    unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        if is_app_window(h) {
            out.push(h);
        }
        BOOL(1)
    }

    /// (lowercase exe path, exe path, topmost window) per running app, topmost app first.
    /// shortcut: Store apps (hosted in ApplicationFrameHost) are left out, their real exe is not on the window.
    pub fn running() -> Vec<(String, String, isize)> {
        let mut wins: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut wins as *mut Vec<HWND> as isize));
        }
        let me = unsafe { GetCurrentProcessId() };
        let mut out: Vec<(String, String, isize)> = Vec::new();
        for h in wins {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid == 0 || pid == me {
                continue;
            }
            let Some(path) = process_path(pid) else { continue };
            let lower = path.to_lowercase();
            if lower.ends_with("applicationframehost.exe") || out.iter().any(|o| o.0 == lower) {
                continue;
            }
            out.push((lower, path, h.0 as isize));
        }
        out
    }

    pub fn focus(h: isize) -> Result<(), String> {
        let h = HWND(h as *mut c_void);
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                return Err("window is gone".into());
            }
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        Ok(())
    }

    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static WAS_AUTOHIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Turn taskbar auto-hide on (remembering whether it already was) or back to what it was.
    pub fn taskbar_autohide(win: &WebviewWindow, on: bool) {
        use windows::Win32::UI::Shell::{SHAppBarMessage, APPBARDATA};
        let Ok(raw) = win.hwnd() else { return };
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: HWND(raw.0 as *mut c_void),
            ..Default::default()
        };
        unsafe {
            let state = SHAppBarMessage(4, &mut abd) as isize; // ABM_GETSTATE
            if on {
                WAS_AUTOHIDE.store(state & 1 != 0, std::sync::atomic::Ordering::Relaxed);
            } else if WAS_AUTOHIDE.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            abd.lParam = LPARAM(if on { state | 1 } else { state & !1 });
            SHAppBarMessage(10, &mut abd); // ABM_SETSTATE
        }
    }

    /// The work area grows when the taskbar hides; move the dock to the new bottom.
    pub fn reposition(win: &WebviewWindow) {
        let last = LAST.load(std::sync::atomic::Ordering::Relaxed);
        if last != 0 {
            fit(win, (last >> 32) as f64, (last & 0xffff_ffff) as f64);
        }
    }

    /// Resize to the page's content and centre above the taskbar. The window keeps Tauri's own styles: turning it
    /// into a never-activated popup made Windows paint a stray title strip over it after the first click.
    pub fn fit(win: &WebviewWindow, w: f64, h: f64) {
        LAST.store(((w.round() as u64) << 32) | h.round() as u64, std::sync::atomic::Ordering::Relaxed);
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
            let x = (wa.left + wa.right - pw) / 2;
            let y = wa.bottom - ph - (8.0 * s).round() as i32;
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}
