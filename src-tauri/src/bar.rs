//! The top bar: a window docked to the top of the primary monitor (the shell reserves its space, like the
//! macOS menu bar), plus the data it shows: the front app's name, battery, network and Bluetooth.
//! Windows only; other platforms get an empty status.

use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State};

/// Logical pixels, scaled by the monitor's DPI when docking.
pub const BAR_HEIGHT: f64 = 28.0;
/// Width of the menu popup (matches the "menu" window in tauri.conf.json).
const MENU_WIDTH: f64 = 250.0;
/// Tallest menu (logical px), used to size the screen snapshot behind it.
const MENU_MAX_H: f64 = 330.0;

#[derive(Clone, Serialize, Default, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Serialize, Default, PartialEq)]
pub struct Status {
    /// Name of the app in front. Our own windows never replace it, so the name survives opening the launcher.
    pub app: String,
    /// None on a PC without a battery.
    pub battery: Option<Battery>,
    /// "wifi", "ethernet" or "offline".
    pub net: String,
    /// None when there is no Bluetooth radio.
    pub bluetooth: Option<bool>,
    /// Whether the Deskflow client runs, so the Mac can control this PC. None when Deskflow is not installed.
    pub deskflow: Option<bool>,
    /// Movie mode (see movie.rs).
    pub movie: bool,
    /// The app in front is maximised: the bar turns solid black, like on macOS.
    pub full: bool,
}

#[derive(Default)]
struct MenuState {
    /// Which menu is open ("logo" or "app").
    shown: Option<String>,
    /// The menu that closed last and when: a click on its own button must close it, not reopen it.
    hidden: Option<(String, Instant)>,
    /// Network names listed in the open Wi-Fi menu, so a click can name one by index only.
    wifi: Vec<String>,
}

#[derive(Default)]
pub struct BarState {
    status: Mutex<Status>,
    /// Window of the app in front, for the app menu's Hide and Quit. None for the desktop and the taskbar.
    target: Mutex<Option<isize>>,
    menu: Mutex<MenuState>,
}

/// The app in front. `hwnd` is None for the desktop and taskbar, which the app menu must never close.
pub struct Front {
    pub name: String,
    pub hwnd: Option<isize>,
}

#[tauri::command]
pub fn get_status(state: State<'_, BarState>) -> Status {
    state.status.lock().unwrap().clone()
}

/// Where Deskflow lives on the home PC.
/// shortcut: hard-coded to this PC's portable install, make it a setting if it moves.
#[cfg(windows)]
const DESKFLOW_DIR: &str = r"C:\Tools\Deskflow\deskflow-1.27.0-win-x64-portable";

fn deskflow_now() -> Option<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if !std::path::Path::new(DESKFLOW_DIR).exists() {
            return None;
        }
        let out = std::process::Command::new("tasklist")
            .args(["/fi", "imagename eq deskflow-core.exe", "/nh"])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).to_lowercase().contains("deskflow-core.exe"))
    }
    #[cfg(not(windows))]
    None
}

/// Top bar button: turns Deskflow on or off here, which decides whether the Mac can control this PC
/// (Gaming Mode = off, Productivity Mode = on). The Mac's own server is switched separately.
#[tauri::command]
pub fn toggle_deskflow(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let on = deskflow_now().ok_or("Deskflow is not installed")?;
        if on {
            for image in ["deskflow-core.exe", "deskflow.exe"] {
                let _ = std::process::Command::new("taskkill")
                    .args(["/f", "/im", image])
                    .creation_flags(NO_WINDOW)
                    .status();
            }
        } else {
            // Same start as the Productivity Mode script: the background client, no window.
            std::process::Command::new(format!("{DESKFLOW_DIR}\\deskflow-core.exe"))
                .args(["client", "--settings", &format!("{DESKFLOW_DIR}\\settings\\Deskflow.conf")])
                .current_dir(DESKFLOW_DIR)
                .creation_flags(NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        publish(&app, |s| s.deskflow = Some(!on));
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Windows only".into())
    }
}

#[tauri::command]
pub fn show_launcher(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        crate::show(&win);
    }
}

#[derive(Serialize, Clone)]
struct MenuItem {
    id: String,
    label: String,
    danger: bool,
    separator: bool,
    disabled: bool,
    /// Some: the row is a switch in this position.
    toggle: Option<bool>,
}

fn entry(id: &str, label: impl Into<String>) -> MenuItem {
    MenuItem { id: id.into(), label: label.into(), danger: false, separator: false, disabled: false, toggle: None }
}

/// Needs a second click because it can lose unsaved work.
fn risky(id: &str, label: &str) -> MenuItem {
    MenuItem { danger: true, ..entry(id, label) }
}

fn separator() -> MenuItem {
    MenuItem { separator: true, ..entry("", "") }
}

/// Wi-Fi and Bluetooth dropdowns: the radio switch, then (Wi-Fi) the networks around, then the Settings page.
fn radio_menu(kind: &str, state: &BarState) -> Vec<MenuItem> {
    let wifi = kind == "wifi";
    let name = if wifi { "Wi-Fi" } else { "Bluetooth" };
    let on = radio_now(wifi);
    let id = if wifi { "radio-wifi" } else { "radio-bluetooth" };
    let mut v = vec![MenuItem { toggle: on, disabled: on.is_none(), ..entry(id, name) }];
    if wifi && on == Some(true) {
        let (current, nets) = wifi_networks();
        v.push(separator());
        for (i, n) in nets.iter().enumerate() {
            let mark = if current.as_deref() == Some(n) { "\u{2713}  " } else { "     " };
            v.push(entry(&format!("wifi:{i}"), format!("{mark}{n}")));
        }
        state.menu.lock().unwrap().wifi = nets;
    }
    v.push(separator());
    v.push(entry(if wifi { "open:wifi" } else { "open:bluetooth" }, format!("{name} Settings\u{2026}")));
    v
}

#[cfg(windows)]
fn radio_now(wifi: bool) -> Option<bool> {
    win_impl::radio_on(wifi)
}
#[cfg(not(windows))]
fn radio_now(_wifi: bool) -> Option<bool> {
    None
}

/// (connected network, networks in range) from netsh. English Windows only, like net_now.
fn wifi_networks() -> (Option<String>, Vec<String>) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let run = |args: &[&str]| {
            std::process::Command::new("netsh")
                .args(args)
                .creation_flags(0x0800_0000)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default()
        };
        let value = |l: &str| l.split_once(':').map(|x| x.1.trim().to_string());
        let current = run(&["wlan", "show", "interfaces"])
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("SSID") && !l.starts_with("SSID name"))
            .and_then(value);
        let mut nets: Vec<String> = Vec::new();
        for l in run(&["wlan", "show", "networks"]).lines().map(str::trim) {
            if l.starts_with("SSID ") {
                if let Some(n) = value(l).filter(|n| !n.is_empty() && !nets.contains(n)) {
                    nets.push(n);
                }
            }
        }
        nets.truncate(12);
        return (current, nets);
    }
    #[cfg(not(windows))]
    (None, Vec::new())
}

fn menu_items(kind: &str, state: &BarState) -> Vec<MenuItem> {
    if kind == "wifi" || kind == "bluetooth" {
        return radio_menu(kind, state);
    }
    if kind == "logo" {
        return vec![
            entry("about", "About This PC"),
            entry("settings", "Settings\u{2026}"),
            separator(),
            entry("sleep", "Sleep"),
            risky("restart", "Restart\u{2026}"),
            risky("shutdown", "Shut Down\u{2026}"),
            separator(),
            entry("lock", "Lock Screen"),
            risky("signout", "Sign Out\u{2026}"),
            separator(),
            entry("quit-wacos", "Quit WacOS"),
        ];
    }
    let app = state.status.lock().unwrap().app.clone();
    let has_target = state.target.lock().unwrap().is_some();
    let mut hide = entry("hide", format!("Hide {app}"));
    let mut quit = risky("quit", &format!("Quit {app}"));
    hide.disabled = !has_target;
    quit.disabled = !has_target;
    vec![hide, quit]
}

/// Open the menu popup under a bar button. `x` is the button's left edge in logical pixels.
#[tauri::command]
pub fn show_menu(app: AppHandle, state: State<'_, BarState>, kind: String, x: f64) -> Result<(), String> {
    let win = app.get_webview_window("menu").ok_or("no menu window")?;
    {
        let mut m = state.menu.lock().unwrap();
        if let Some((k, at)) = m.hidden.take() {
            if k == kind && at.elapsed() < Duration::from_millis(300) {
                return Ok(()); // the click that just closed this menu: leave it closed
            }
        }
        m.shown = Some(kind.clone());
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    let screen_w = win.primary_monitor().ok().flatten().map(|m| m.size().width as i32).unwrap_or(i32::MAX);
    let width = (MENU_WIDTH * scale).round() as i32;
    let px = ((x * scale).round() as i32).min(screen_w - width).max(0);
    let _ = win.set_position(PhysicalPosition::new(px, (BAR_HEIGHT * scale).round() as i32));
    let _ = app.emit_to("menu", "menu-open", menu_items(&kind, &state));
    let _ = app.emit_to("bar", "menu-state", Some(&kind));
    crate::send_backdrop(&win, MENU_MAX_H);
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

fn open_address(uri: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe").arg(uri).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = uri;
        Err("Windows only".into())
    }
}

/// Runs a menu entry. Ids are a fixed set, never command lines.
#[tauri::command]
pub fn menu_action(app: AppHandle, state: State<'_, BarState>, id: String) -> Result<(), String> {
    // A switch stays on screen after it is flipped, like on macOS.
    if let Some(w) = app.get_webview_window("menu").filter(|_| !id.starts_with("radio-")) {
        let _ = w.hide();
    }
    match id.as_str() {
        "about" => open_address("ms-settings:about"),
        "open:wifi" => open_address("ms-settings:network-wifi"),
        "open:bluetooth" => open_address("ms-settings:bluetooth"),
        "radio-wifi" | "radio-bluetooth" => {
            #[cfg(windows)]
            {
                win_impl::toggle_radio(id == "radio-wifi")
            }
            #[cfg(not(windows))]
            Err("Windows only".into())
        }
        _ if id.starts_with("wifi:") => {
            let i: usize = id[5..].parse().map_err(|_| "bad index")?;
            let ssid = state.menu.lock().unwrap().wifi.get(i).cloned().ok_or("network list changed")?;
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                // Only works for networks Windows already knows (saved password); the name is one argument, not shell text.
                std::process::Command::new("netsh")
                    .args(["wlan", "connect", &format!("name={ssid}")])
                    .creation_flags(0x0800_0000)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            #[cfg(not(windows))]
            {
                let _ = ssid;
                Err("Windows only".into())
            }
        }
        "settings" => open_address("ms-settings:"),
        "quit-wacos" => {
            app.exit(0);
            Ok(())
        }
        "hide" | "quit" => {
            let target = (*state.target.lock().unwrap()).ok_or("no app in front")?;
            #[cfg(windows)]
            {
                win_impl::window_op(target, id == "quit")
            }
            #[cfg(not(windows))]
            {
                let _ = target;
                Err("Windows only".into())
            }
        }
        "sleep" | "lock" | "restart" | "shutdown" | "signout" => crate::commands::run_command(id),
        _ => Err("unknown menu entry".into()),
    }
}

/// Dock the bar window, start the data threads. Call once from setup.
pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("bar") {
        let rect = win_impl::dock(&win);
        let _ = win.show();
        if let Some(rect) = rect {
            win_impl::place(&win, rect);
        }
    }
    if let Some(menu) = app.get_webview_window("menu") {
        // Close the menu when it loses focus, and remember which one, so a click on its own button can toggle it.
        let a = app.clone();
        let w = menu.clone();
        menu.on_window_event(move |e| {
            if let tauri::WindowEvent::Focused(false) = e {
                let _ = w.hide();
                let _ = a.emit_to("bar", "menu-state", None::<String>);
                let state = a.state::<BarState>();
                let mut m = state.menu.lock().unwrap();
                if let Some(k) = m.shown.take() {
                    m.hidden = Some((k, Instant::now()));
                }
            }
        });
    }
    spawn_threads(app.clone());
}

/// Give the reserved space back. Call when the app exits.
pub fn undock(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window("bar") {
        win_impl::undock(&win);
    }
    let _ = app;
}

fn publish(app: &AppHandle, change: impl FnOnce(&mut Status)) {
    let state = app.state::<BarState>();
    let mut s = state.status.lock().unwrap();
    let before = s.clone();
    change(&mut s);
    if *s != before {
        let _ = app.emit("status", s.clone());
    }
}

/// Primary monitor's position, size and scale.
#[cfg(windows)]
fn screen_of(app: &AppHandle) -> Option<(i32, i32, u32, u32, u64)> {
    let m = app.primary_monitor().ok().flatten()?;
    let (p, s) = (m.position(), m.size());
    Some((p.x, p.y, s.width, s.height, m.scale_factor().to_bits()))
}

fn spawn_threads(app: AppHandle) {
    // Fast loop: which app is in front (cheap, so 3 checks a second).
    let a = app.clone();
    std::thread::spawn(move || {
        let mut names = win_names();
        #[cfg(windows)]
        let mut screen = screen_of(&a);
        loop {
            // Resolution or scale changed (remote session, monitor settings): the bar and dock were sized for the old one.
            #[cfg(windows)]
            {
                let now = screen_of(&a);
                if now.is_some() && now != screen {
                    screen = now;
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || {
                        if let Some(win) = b.get_webview_window("bar") {
                            if let Some(rect) = win_impl::dock(&win) {
                                win_impl::place(&win, rect);
                            }
                        }
                        crate::dock::refit(&b);
                    });
                    crate::deskicons::arrange_soon();
                }
            }
            if let Some(front) = names.front_app() {
                *a.state::<BarState>().target.lock().unwrap() = front.hwnd;
                publish(&a, |s| s.app = front.name);
            }
            // Asked every time: the same window can be maximised or restored while it stays in front.
            #[cfg(windows)]
            {
                let full = a.state::<BarState>().target.lock().unwrap().is_some_and(win_impl::maximised);
                publish(&a, |s| s.full = full);
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    });
    // Slow loop: battery, network, Bluetooth (these cost a process or a probe).
    std::thread::spawn(move || {
        win_impl_init();
        loop {
            let battery = battery_now();
            let net = net_now();
            let bt = bluetooth_now();
            let df = deskflow_now();
            publish(&app, |s| {
                s.deskflow = df;
                s.movie = crate::movie::on();
                s.battery = battery;
                s.net = net;
                s.bluetooth = bt;
            });
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}

fn net_now() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        // English Windows only: the "State : connected" line is localised.
        if let Ok(out) = std::process::Command::new("netsh")
            .args(["wlan", "show", "interfaces"])
            .creation_flags(NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            let wifi = text.lines().any(|l| {
                let l = l.trim();
                l.starts_with("State") && l.ends_with("connected") && !l.ends_with("disconnected")
            });
            if wifi {
                return "wifi".into();
            }
        }
    }
    use std::net::{SocketAddr, TcpStream};
    let probe: SocketAddr = "1.1.1.1:53".parse().unwrap();
    if TcpStream::connect_timeout(&probe, std::time::Duration::from_millis(800)).is_ok() {
        "ethernet".into()
    } else {
        "offline".into()
    }
}

#[cfg(windows)]
use win_impl::{battery_now, bluetooth_now, init as win_impl_init, names as win_names};
#[cfg(not(windows))]
fn battery_now() -> Option<Battery> {
    None
}
#[cfg(not(windows))]
fn bluetooth_now() -> Option<bool> {
    None
}
#[cfg(not(windows))]
fn win_impl_init() {}
#[cfg(not(windows))]
struct NoNames;
#[cfg(not(windows))]
impl NoNames {
    fn front_app(&mut self) -> Option<Front> {
        None
    }
}
#[cfg(not(windows))]
fn win_names() -> NoNames {
    NoNames
}

#[cfg(windows)]
pub(crate) mod win_impl {
    use super::{Battery, Front, BAR_HEIGHT};
    use std::{collections::HashMap, ffi::c_void, mem::size_of};
    use tauri::WebviewWindow;
    use windows::{
        core::{PCWSTR, PWSTR},
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, RECT, LRESULT, WPARAM},
            Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
            System::{
                Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
                Threading::{
                    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                    PROCESS_QUERY_LIMITED_INFORMATION,
                },
                WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
            },
            UI::{
                Shell::{DefSubclassProc, SetWindowSubclass, SHAppBarMessage, APPBARDATA},
                WindowsAndMessaging::{
                    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
                    SetWindowLongPtrW, SetWindowPos, IsWindow, PostMessageW, ShowWindow, SW_MINIMIZE, WM_CLOSE, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_FRAMECHANGED,
                    SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
                },
            },
        },
    };

    const ABM_NEW: u32 = 0;
    const ABM_REMOVE: u32 = 1;
    const ABM_SETPOS: u32 = 3;
    const ABE_TOP: u32 = 1;
    const WM_APP_BAR: u32 = 0x8001;

    fn appbar_data(win: &WebviewWindow) -> Option<APPBARDATA> {
        // Tauri may link another `windows` version, so carry the handle across as a raw pointer.
        let raw = win.hwnd().ok()?.0;
        Some(APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: HWND(raw as *mut c_void),
            uCallbackMessage: WM_APP_BAR,
            uEdge: ABE_TOP,
            rc: RECT::default(),
            lParam: LPARAM(0),
        })
    }

    /// Register as an appbar on the top edge of the primary monitor, so maximised windows stop below it.
    /// Returns the rectangle the bar must occupy.
    pub fn dock(win: &WebviewWindow) -> Option<RECT> {
        let mut abd = appbar_data(win)?;
        let m = win.primary_monitor().ok().flatten()?;
        // The monitor's scale, not the window's: the window's lags behind right after a scale change.
        let h = (BAR_HEIGHT * m.scale_factor()).round() as i32;
        let (pos, size) = (m.position(), m.size());
        abd.rc = RECT { left: pos.x, top: pos.y, right: pos.x + size.width as i32, bottom: pos.y + h };
        unsafe {
            SHAppBarMessage(ABM_NEW, &mut abd);
            // No ABM_QUERYPOS: it would move the bar below any reservation a killed bar left behind.
            SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
        Some(abd.rc)
    }

    fn apply(raw: usize, r: RECT) {
        let hwnd = HWND(raw as *mut c_void);
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP.0 | WS_VISIBLE.0) as isize);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    /// Stops Windows painting a classic title strip over the bar ("WacOS Bar" on grey), which it does when the frame
    /// is told to redraw or change activation, even though the window has no caption.
    unsafe extern "system" fn no_frame_paint(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        match msg {
            0x0086 => LRESULT(1),                   // WM_NCACTIVATE
            0x0085 | 0x00AE | 0x00AF => LRESULT(0), // WM_NCPAINT and the two undocumented caption draws
            _ => unsafe { DefSubclassProc(h, msg, w, l) },
        }
    }

    /// Make the window a plain popup (no caption or border styles, no taskbar entry, never activated) and put it
    /// exactly on `r`. A framed window gets pushed into the shrunken work area, which left the bar 28 px too low.
    /// Placed again a few times because Windows can move a window just after it is shown.
    pub fn place(win: &WebviewWindow, r: RECT) {
        let Some(abd) = appbar_data(win) else { return };
        // Safe to repeat: the same procedure and id only update the existing hook. Must run on the window's thread.
        unsafe {
            let _ = SetWindowSubclass(abd.hWnd, Some(no_frame_paint), 1, 0);
        }
        let raw = abd.hWnd.0 as usize;
        apply(raw, r);
        std::thread::spawn(move || {
            // Styles too, not just position: after a scale change the frame comes back late and paints a title strip.
            for ms in [300u64, 700, 1500, 3000] {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                apply(raw, r);
            }
        });
    }

    pub fn undock(win: &WebviewWindow) {
        if let Some(mut abd) = appbar_data(win) {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut abd) };
        }
    }

    /// WinRT calls (Bluetooth) need the thread to join the multithreaded apartment first.
    pub fn init() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
    }

    pub fn battery_now() -> Option<Battery> {
        let mut st = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut st).ok()? };
        // BatteryFlag 128 = no battery, 255 = unknown; percent 255 = unknown.
        if st.BatteryFlag == 128 || st.BatteryFlag == 255 || st.BatteryLifePercent > 100 {
            return None;
        }
        Some(Battery { percent: st.BatteryLifePercent, charging: st.ACLineStatus == 1 })
    }

    pub fn bluetooth_now() -> Option<bool> {
        radio_on(false)
    }

    fn find_radio(wifi: bool) -> Option<windows::Devices::Radios::Radio> {
        use windows::Devices::Radios::{Radio, RadioKind};
        let want = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
        Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind().ok() == Some(want))
    }

    pub fn radio_on(wifi: bool) -> Option<bool> {
        use windows::Devices::Radios::RadioState;
        Some(find_radio(wifi)?.State().ok()? == RadioState::On)
    }

    pub fn toggle_radio(wifi: bool) -> Result<(), String> {
        use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioState};
        let r = find_radio(wifi).ok_or("no such radio")?;
        let access = Radio::RequestAccessAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
        if access != RadioAccessStatus::Allowed {
            return Err("Windows denied radio access".into());
        }
        let next = if r.State().map_err(|e| e.to_string())? == RadioState::On { RadioState::Off } else { RadioState::On };
        r.SetStateAsync(next).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Resolves the name of the app in front, remembering descriptions per exe path.
    pub struct Names {
        last_window: isize,
        last_pid: u32,
        by_path: HashMap<String, String>,
    }

    pub fn names() -> Names {
        Names { last_window: 0, last_pid: 0, by_path: HashMap::new() }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    pub fn window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    pub fn process_path(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// The "File description" from the exe's version info ("Google Chrome", "Visual Studio Code").
    pub fn file_description(path: &str) -> Option<String> {
        let p = wide(path);
        unsafe {
            let size = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, size, data.as_mut_ptr() as *mut c_void).ok()?;
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let key = wide("\\VarFileInfo\\Translation");
            if !VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len < 4 {
                return None;
            }
            let lang = *(ptr as *const [u16; 2]);
            let sub = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]));
            if !VerQueryValueW(data.as_ptr() as *const c_void, PCWSTR(sub.as_ptr()), &mut ptr, &mut len).as_bool() || len == 0 {
                return None;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
            let text = text.trim_end_matches('\0').trim().to_string();
            (!text.is_empty()).then_some(text)
        }
    }

    pub fn stem(path: &str) -> String {
        let f = path.rsplit('\\').next().unwrap_or(path);
        let f = f.strip_suffix(".exe").or_else(|| f.strip_suffix(".EXE")).unwrap_or(f);
        let mut c = f.chars();
        c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }

    impl Names {
        /// Some when the front window changed since the last call, None when it did not (or it is ours).
        pub fn front_app(&mut self) -> Option<Front> {
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.0.is_null() {
                    return None;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == 0 || pid == GetCurrentProcessId() {
                    return None; // our own bar or launcher: keep showing the previous app
                }
                let key = hwnd.0 as isize;
                if key == self.last_window && pid == self.last_pid {
                    return None;
                }
                self.last_window = key;
                self.last_pid = pid;
                let name = self.resolve(hwnd, pid)?;
                let shell = matches!(
                    class_name(hwnd).as_str(),
                    "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                );
                Some(Front { name, hwnd: (!shell).then_some(key) })
            }
        }

        fn resolve(&mut self, hwnd: HWND, pid: u32) -> Option<String> {
            // The desktop and taskbar belong to explorer.exe; macOS calls that Finder.
            match class_name(hwnd).as_str() {
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => return Some("Desktop".into()),
                "CabinetWClass" => return Some("File Explorer".into()),
                _ => {}
            }
            let path = process_path(pid)?;
            // Store apps are drawn inside ApplicationFrameHost; the window title is the app's name.
            if path.to_lowercase().ends_with("applicationframehost.exe") {
                let t = window_title(hwnd);
                return Some(if t.is_empty() { stem(&path) } else { t });
            }
            if let Some(n) = self.by_path.get(&path) {
                return Some(n.clone());
            }
            let name = file_description(&path).unwrap_or_else(|| stem(&path));
            self.by_path.insert(path, name.clone());
            Some(name)
        }
    }

    /// True when that window is maximised and on screen.
    pub fn maximised(hwnd: isize) -> bool {
        let h = HWND(hwnd as *mut c_void);
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible, IsZoomed};
        unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && IsZoomed(h).as_bool() }
    }

    /// Minimise (hide) or ask to close the window of the app in front.
    pub fn window_op(hwnd: isize, close: bool) -> Result<(), String> {
        let h = HWND(hwnd as *mut c_void);
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                return Err("window is gone".into());
            }
            if close {
                PostMessageW(Some(h), WM_CLOSE, Default::default(), Default::default()).map_err(|e| e.to_string())
            } else {
                let _ = ShowWindow(h, SW_MINIMIZE);
                Ok(())
            }
        }
    }
}
