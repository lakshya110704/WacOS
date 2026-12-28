//! The dock: pinned apps, a separator, running apps that are not pinned, and the Recycle Bin.
//! Pins are the dock's own list (`%APPDATA%\WacOS\dock.json`, seeded once from the taskbar's pins);
//! running apps come from the open top-level windows.
//! Windows only; other platforms get an empty dock.

use serde::Serialize;
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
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
pub struct Dock {
    items: Mutex<Vec<Item>>,
    /// Pinned targets in dock order: a .lnk or .exe path, or `shell:AppsFolder\<id>` for a Store app. None until loaded.
    pins: Mutex<Option<Vec<String>>>,
    /// Set when the pin list changed, so the next tick rebuilds the pinned items.
    dirty: AtomicBool,
}

fn pins_file() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("WacOS");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("dock.json"))
}

fn load_pins() -> Option<Vec<String>> {
    serde_json::from_str(&std::fs::read_to_string(pins_file()?).ok()?).ok()
}

fn save_pins(pins: &[String]) {
    if let (Some(f), Ok(text)) = (pins_file(), serde_json::to_string_pretty(pins)) {
        let _ = std::fs::write(f, text);
    }
}

/// Runs `change` on the pin list, saves it and tells the thread to rebuild.
fn edit_pins(state: &Dock, change: impl FnOnce(&mut Vec<String>)) {
    let mut guard = state.pins.lock().unwrap();
    let pins = guard.get_or_insert_with(Vec::new);
    change(pins);
    save_pins(pins);
    state.dirty.store(true, Ordering::Relaxed);
}

fn add_pin(state: &Dock, target: &str) {
    edit_pins(state, |p| {
        if !p.iter().any(|t| t.eq_ignore_ascii_case(target)) {
            p.push(target.to_string());
        }
    });
}

/// Pins a file dropped on the dock. The path comes from the webview, so only .lnk and .exe files that exist.
#[tauri::command]
pub fn dock_pin(path: String, state: State<'_, Dock>) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let ok_ext = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("exe"));
    if !ok_ext || !p.is_file() {
        return Err("only shortcuts and programs can be pinned".into());
    }
    add_pin(&state, &path);
    Ok(())
}

/// Moves a pinned item so that it ends up at `index` among the visible pinned items.
#[tauri::command]
pub fn dock_move(key: String, index: usize, state: State<'_, Dock>) {
    let visible: Vec<String> =
        state.items.lock().unwrap().iter().filter(|i| i.pinned && i.key != key).map(|i| i.key.clone()).collect();
    edit_pins(&state, |p| {
        let Some(from) = p.iter().position(|t| *t == key) else { return };
        let moved = p.remove(from);
        let at = match visible.get(index) {
            Some(before) => p.iter().position(|t| t == before).unwrap_or(p.len()),
            None => visible.last().and_then(|l| p.iter().position(|t| t == l)).map_or(p.len(), |i| i + 1),
        };
        p.insert(at, moved);
    });
}

/// Shows the dock again after the startup splash kept it hidden.
pub fn reveal(app: &AppHandle) {
    #[cfg(windows)]
    imp::autohide_once(app.clone());
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("dock") {
        imp::reposition(&win);
    }
    let _ = app;
}

/// Removes a pin (a tile dragged off the dock). The key of a pinned item is its pin target.
#[tauri::command]
pub fn dock_unpin(key: String, state: State<'_, Dock>) {
    edit_pins(&state, |p| p.retain(|t| *t != key));
}

/// While a tile is dragged the transparent dock window covers the work area, so the tile can follow the pointer anywhere.
#[tauri::command]
pub fn dock_expand(app: AppHandle, on: bool) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("dock") {
        imp::expand(&win, on);
    }
    let _ = (app, on);
}

fn same(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.key == y.key && x.name == y.name && x.running == y.running)
}

fn find(state: &Dock, key: &str) -> Option<Item> {
    state.items.lock().unwrap().iter().find(|i| i.key == key).cloned()
}

#[tauri::command]
pub fn dock_items(state: State<'_, Dock>) -> Vec<Item> {
    state.items.lock().unwrap().clone()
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

/// Right-click menu of a tile. A native menu: our own glass popup took focus from the dock,
/// and Windows then painted a stray title strip over it.
#[tauri::command]
pub fn dock_menu(app: AppHandle, key: String, state: State<'_, Dock>) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem};
    let dock = app.get_webview_window("dock").ok_or("no dock window")?;
    let (id, label) = if key == "trash" {
        ("empty-trash".to_string(), "Empty Recycle Bin\u{2026}")
    } else {
        let item = find(&state, &key).ok_or("unknown item")?;
        if item.pinned { (format!("unpin:{key}"), "Remove from Dock") } else { (format!("pin:{key}"), "Keep in Dock") }
    };
    let item = MenuItem::with_id(&app, id, label, true, None::<&str>).map_err(|e| e.to_string())?;
    let menu = Menu::with_items(&app, &[&item]).map_err(|e| e.to_string())?;
    dock.popup_menu(&menu).map_err(|e| e.to_string())
}

/// Runs the entry picked in a tile's menu.
pub fn menu_event(app: &AppHandle, id: &str) {
    let state = app.state::<Dock>();
    if id == "empty-trash" {
        let _ = empty_trash();
    } else if let Some(key) = id.strip_prefix("unpin:") {
        edit_pins(&state, |p| p.retain(|t| t != key));
    } else if let Some(key) = id.strip_prefix("pin:") {
        // A running app's `icon` is its exe path.
        if let Some(item) = find(&state, key).filter(|i| !i.pinned) {
            add_pin(&state, &item.icon);
        }
    }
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
/// Put the dock back where it belongs after the screen changes size or scale.
#[cfg(windows)]
pub fn refit(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("dock") {
        imp::reposition(&win);
    }
}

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

/// True while a game or video covers the primary screen (nothing of WacOS may appear then).
#[cfg(windows)]
pub(crate) fn fullscreen() -> bool {
    imp::fullscreen_front()
}

/// Start the thread that keeps the item list current. Call once from setup.
pub fn start(app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use std::collections::HashMap;
        imp::init();
        let mut names: HashMap<String, String> = HashMap::new();
        let mut apps = crate::apps::query_start_apps();
        let state = app.state::<Dock>();
        // First run: start from what is pinned to the Windows taskbar.
        let first = load_pins().unwrap_or_else(|| {
            let t = imp::taskbar_targets(&apps);
            save_pins(&t);
            t
        });
        *state.pins.lock().unwrap() = Some(first);
        let mut pinned: Vec<(Item, Matcher)> = Vec::new();
        let mut tick = 0u32;
        loop {
            if tick % 20 == 0 || state.dirty.swap(false, Ordering::Relaxed) {
                if apps.is_empty() {
                    apps = crate::apps::query_start_apps();
                }
                let pins = state.pins.lock().unwrap().clone().unwrap_or_default();
                pinned = pins.iter().filter_map(|t| imp::resolve(t, &apps)).collect();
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
            let changed = !same(&state.items.lock().unwrap(), &items);
            *state.items.lock().unwrap() = items.clone();
            if changed {
                let _ = app.emit_to("dock", "dock", items);
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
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
            Foundation::{HWND, LPARAM, POINT, RECT},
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
                    EnumWindows, FindWindowW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
                    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
                    GWL_EXSTYLE, GW_OWNER, HWND_TOPMOST, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
                    SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNA, SW_RESTORE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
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

    /// What is pinned to the Windows taskbar, as pin targets: shortcut files first, then Store apps
    /// (looked up in the Start app list).
    /// shortcut: not in the taskbar's exact interleaved order.
    pub fn taskbar_targets(apps: &[App]) -> Vec<String> {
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
        let mut out: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        for fam in pinned_families() {
            let prefix = format!("{}!", fam.to_lowercase());
            if let Some(app) = apps.iter().find(|a| a.id.to_lowercase().starts_with(&prefix)) {
                out.push(format!("shell:AppsFolder\\{}", app.id));
            }
        }
        out
    }

    /// Turns a pin target into a dock item plus the way to recognise it among running exes.
    pub fn resolve(target: &str, apps: &[App]) -> Option<(Item, Matcher)> {
        let mut item = Item {
            key: target.to_string(),
            name: String::new(),
            pinned: true,
            running: false,
            icon: target.to_string(),
            launch: Some(target.to_string()),
            hwnd: None,
        };
        if let Some(id) = target.strip_prefix("shell:AppsFolder\\") {
            let app = apps.iter().find(|a| a.id.eq_ignore_ascii_case(id))?;
            item.name = app.name.clone();
            let fam = id.split('!').next().unwrap_or(id);
            let (name, publisher) = fam.rsplit_once('_').unwrap_or((fam, ""));
            let m = Matcher::Package(
                format!("\\windowsapps\\{}_", name.to_lowercase()),
                format!("__{}\\", publisher.to_lowercase()),
            );
            return Some((item, m));
        }
        // A Store app pinned by its versioned exe path (a dropped file): use its Start entry, which has a proper
        // icon and survives updates.
        let lower = target.to_lowercase();
        if let Some(rest) = lower.split("\\windowsapps\\").nth(1) {
            let folder = rest.split('\\').next().unwrap_or("");
            if let (Some((name, _)), Some((_, publisher))) = (folder.split_once('_'), folder.split_once("__")) {
                let prefix = format!("{name}_{publisher}!");
                if let Some(app) = apps.iter().find(|a| a.id.to_lowercase().starts_with(&prefix)) {
                    let (mut it, m) = resolve(&format!("shell:AppsFolder\\{}", app.id), apps)?;
                    it.key = target.to_string();
                    return Some((it, m));
                }
            }
        }
        let path = Path::new(target);
        if !path.exists() {
            return None;
        }
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            let exe = target_of(path).filter(|t| Path::new(t).exists());
            item.name = stem;
            // The target's own icon: the .lnk's would carry the shortcut arrow.
            item.icon = exe.clone().unwrap_or_else(|| target.to_string());
            return Some((item, Matcher::Exe(exe.map(|t| t.to_lowercase()).unwrap_or_default())));
        }
        item.name = crate::bar::win_impl::file_description(target).unwrap_or(stem);
        Some((item, Matcher::Exe(target.to_lowercase())))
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

    /// Process of the real app inside an ApplicationFrameHost window (its "Windows.UI.Core.CoreWindow" child).
    fn core_window_pid(frame: HWND) -> Option<u32> {
        use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            let out = unsafe { &mut *(l.0 as *mut u32) };
            if class_name(h) == "Windows.UI.Core.CoreWindow" {
                unsafe { GetWindowThreadProcessId(h, Some(out)) };
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut pid = 0u32;
        unsafe {
            let _ = EnumChildWindows(Some(frame), Some(each), LPARAM(&mut pid as *mut u32 as isize));
        }
        (pid != 0).then_some(pid)
    }

    /// (lowercase exe path, exe path, topmost window) per running app, topmost app first.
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
            let Some(mut path) = process_path(pid) else { continue };
            let mut lower = path.to_lowercase();
            // A Store app's frame window belongs to ApplicationFrameHost; the app itself owns a child window.
            if lower.ends_with("applicationframehost.exe") {
                match core_window_pid(h).and_then(process_path) {
                    Some(real) => {
                        path = real;
                        lower = path.to_lowercase();
                    }
                    None => continue,
                }
            }
            if out.iter().any(|o| o.0 == lower) {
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
            // Hide the taskbar windows outright: auto-hide alone still pops the bar up at the bottom edge, where the dock lives.
            for class in [windows::core::w!("Shell_TrayWnd"), windows::core::w!("Shell_SecondaryTrayWnd")] {
                if let Ok(h) = FindWindowW(class, None) {
                    let _ = ShowWindow(h, if on { SW_HIDE } else { SW_SHOWNA });
                }
            }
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
    static EXPANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    /// The dock is slid away and its window hidden; the cursor at the bottom edge brings it back.
    static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// A game or video covering the whole primary screen. WacOS must not show, move or hide any window then:
    /// a new topmost window over a fullscreen game makes it minimise.
    pub(super) fn fullscreen_front() -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() || IsIconic(fg).as_bool() {
                return false;
            }
            if matches!(crate::bar::win_impl::class_name(fg).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return false;
            }
            let mut r = RECT::default();
            GetWindowRect(fg, &mut r).is_ok()
                && r.left <= 0
                && r.top <= 0
                && r.right >= GetSystemMetrics(SM_CXSCREEN)
                && r.bottom >= GetSystemMetrics(SM_CYSCREEN)
        }
    }

    /// Auto-hide like macOS: the dock slides away when the cursor leaves it and returns at the bottom screen edge.
    pub fn autohide(app: tauri::AppHandle) {
        use std::sync::atomic::Ordering::Relaxed;
        use tauri::{Emitter, Manager};
        std::thread::spawn(move || {
            let mut away = 0u32;
            loop {
                std::thread::sleep(std::time::Duration::from_millis(60));
                let Some(win) = app.get_webview_window("dock") else { continue };
                let Ok(raw) = win.hwnd() else { continue };
                if EXPANDED.load(Relaxed) || crate::splash::covering() {
                    away = 0;
                    continue;
                }
                let hwnd = HWND(raw.0 as *mut c_void);
                if fullscreen_front() {
                    away = 0;
                    if !HIDDEN.swap(true, Relaxed) {
                        let _ = app.emit_to("dock", "dock-visible", false);
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                    continue;
                }
                let (mut p, mut r) = (POINT::default(), RECT::default());
                unsafe {
                    // Explorer shows the auto-hidden taskbar again when the cursor reaches the bottom edge; hide it at once.
                    for class in [windows::core::w!("Shell_TrayWnd"), windows::core::w!("Shell_SecondaryTrayWnd")] {
                        if let Ok(h) = FindWindowW(class, None) {
                            if IsWindowVisible(h).as_bool() {
                                let _ = ShowWindow(h, SW_HIDE);
                            }
                        }
                    }
                    if GetCursorPos(&mut p).is_err() || GetWindowRect(hwnd, &mut r).is_err() {
                        continue;
                    }
                    let hidden = HIDDEN.load(Relaxed);
                    let edge = p.y >= GetSystemMetrics(SM_CYSCREEN) - 2;
                    let over = !hidden && p.x >= r.left - 20 && p.x <= r.right + 20 && p.y >= r.top - 20;
                    // A native right-click menu leaves the dock; closing the window under it would dismiss it.
                    let menu = FindWindowW(windows::core::w!("#32768"), None).is_ok();
                    if edge || over || menu {
                        away = 0;
                        if hidden && edge {
                            HIDDEN.store(false, Relaxed);
                            reposition(&win);
                            let _ = app.emit_to("dock", "dock-visible", true);
                        }
                    } else if !hidden {
                        away += 1;
                        if away >= 8 {
                            HIDDEN.store(true, Relaxed);
                            let _ = app.emit_to("dock", "dock-visible", false);
                            std::thread::sleep(std::time::Duration::from_millis(380));
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
            }
        });
    }

    pub fn autohide_once(app: tauri::AppHandle) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| autohide(app));
    }

    pub fn expand(win: &WebviewWindow, on: bool) {
        EXPANDED.store(on, std::sync::atomic::Ordering::Relaxed);
        if !on {
            reposition(win);
            return;
        }
        let Ok(raw) = win.hwnd() else { return };
        let mut wa = RECT::default();
        unsafe {
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut RECT as *mut c_void), Default::default())
                .is_err()
            {
                return;
            }
            let _ = SetWindowPos(
                HWND(raw.0 as *mut c_void),
                Some(HWND_TOPMOST),
                wa.left,
                wa.top,
                wa.right - wa.left,
                wa.bottom - wa.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn reposition(win: &WebviewWindow) {
        if EXPANDED.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let last = LAST.load(std::sync::atomic::Ordering::Relaxed);
        if last != 0 {
            fit(win, (last >> 32) as f64, (last & 0xffff_ffff) as f64);
        }
    }

    /// Resize to the page's content and centre above the taskbar. The window keeps Tauri's own styles: turning it
    /// into a never-activated popup made Windows paint a stray title strip over it after the first click.
    pub fn fit(win: &WebviewWindow, w: f64, h: f64) {
        LAST.store(((w.round() as u64) << 32) | h.round() as u64, std::sync::atomic::Ordering::Relaxed);
        if EXPANDED.load(std::sync::atomic::Ordering::Relaxed)
            || HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
            || crate::splash::covering()
        {
            return;
        }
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
            // Re-placing an unchanged window every tick closed the right-click menu the moment it opened.
            let mut cur = RECT::default();
            if GetWindowRect(hwnd, &mut cur).is_ok()
                && (cur.left, cur.top, cur.right - cur.left, cur.bottom - cur.top) == (x, y, pw, ph)
                && IsWindowVisible(hwnd).as_bool()
            {
                return;
            }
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
