//! Mac-style shortcuts for keys that arrive from the Mac through Deskflow.
//! Deskflow is set to send the Mac's Cmd key as Ctrl (modifierSuper=ctrl in its config), so Cmd+C, V, X, A and Z
//! already work as copy, paste, cut, select all and undo. A low-level keyboard hook adds what Windows has no
//! Ctrl shortcut for: Cmd+Space (launcher), Cmd+Tab (app switcher), Cmd+Q (quit the front app), Cmd+Option+3 (full screenshot), 4 (region) and 5 (Snipping Tool). Screenshots are saved and get a thumbnail (shot.rs).
//! Only keys Deskflow injected are touched; the PC's own keyboard keeps its normal shortcuts (Alt+Space).
//! Windows only.

use std::sync::OnceLock;
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Start the hook thread. Call once from setup.
pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    #[cfg(windows)]
    std::thread::spawn(imp::run);
}

#[cfg(windows)]
mod imp {
    use super::APP;
    use std::{mem::size_of, sync::{atomic::{AtomicBool, Ordering}, Mutex}};
    use tauri::Manager;
    use windows::core::BOOL;
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
                KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
                VK_RSHIFT, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{
                CallNextHookEx, EnumWindows, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, IsWindowVisible,
                PostMessageW, SetWindowsHookExW, ShowWindow, SW_MINIMIZE, WM_CLOSE, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN,
                WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
            },
        },
    };

    /// Marks the keys this module sends itself, so the hook does not react to them again.
    const MARK: usize = 0x5741_434F;
    const LLKHF_INJECTED: u32 = 0x10;
    
    /// Keys whose key-down we swallowed: their key-up is swallowed too.
    static HELD: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    /// True while a Cmd+Tab switcher is open: Windows' Alt is held for it until Cmd is let go.
    static SWITCHER: AtomicBool = AtomicBool::new(false);

    pub fn run() {
        unsafe {
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).is_err() {
                eprintln!("WacOS: could not install the keyboard hook, Mac shortcuts are off");
                return;
            }
            // A low-level hook only runs while its thread pumps messages.
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        }
    }

    fn down(vk: VIRTUAL_KEY) -> bool {
        unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
    }

    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
            if k.flags.0 & LLKHF_INJECTED != 0 && k.dwExtraInfo != MARK {
                let msg = w.0 as u32;
                let mut held = HELD.lock().unwrap();
                if matches!(msg, WM_KEYUP | WM_SYSKEYUP) {
                    // Cmd released: close the switcher by releasing the Alt held for it.
                    if matches!(k.vkCode, 0x11 | 0xA2 | 0xA3) && SWITCHER.swap(false, Ordering::Relaxed) {
                        send(&[key(VK_LMENU.0, true)]);
                    }
                    if let Some(i) = held.iter().position(|v| *v == k.vkCode) {
                        held.remove(i);
                        return LRESULT(1);
                    }
                } else if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) {
                    if held.contains(&k.vkCode) {
                        return LRESULT(1); // auto-repeat of a swallowed key
                    }
                    // Another Tab while the switcher is open: next app.
                    if k.vkCode == 0x09 && SWITCHER.load(Ordering::Relaxed) {
                        held.push(k.vkCode);
                        send(&[key(0x09, false), key(0x09, true)]);
                        return LRESULT(1);
                    }
                    if let Some(action) = shortcut(k.vkCode) {
                        held.push(k.vkCode);
                        if matches!(action, Action::Switcher) {
                            SWITCHER.store(true, Ordering::Relaxed);
                        }
                        std::thread::spawn(move || run_action(action));
                        return LRESULT(1);
                    }
                }
            }
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }

    #[derive(Clone, Copy)]
    enum Action {
        Launcher,
        Screenshot,
        Region,
        SnippingTool,
        LineDelete,
        Switcher,
        QuitApp,
        CloseWindow,
        Minimize,
        LineEdge(u16),
        WordDelete,
    }

    /// The shortcut this key press completes, if Ctrl (the Mac's Cmd) is held and nothing else.
    fn shortcut(vk: u32) -> Option<Action> {
        // Option+Backspace deletes a word on the Mac; Windows wants Ctrl+Backspace for that.
        if vk == 0x08 && down(VK_MENU) && !down(VK_CONTROL) && !down(VK_LWIN) && !down(VK_RWIN) {
            return Some(Action::WordDelete);
        }
        // Cmd+Option+3/4/5: screenshots. Cmd+Shift+3/4/5 stay with the Mac.
        if down(VK_CONTROL) && down(VK_MENU) && !down(VK_SHIFT) && !down(VK_LWIN) && !down(VK_RWIN) {
            return match vk {
                0x33 => Some(Action::Screenshot),
                0x34 => Some(Action::Region),
                0x35 => Some(Action::SnippingTool),
                _ => None,
            };
        }
        if !down(VK_CONTROL) || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN) {
            return None;
        }
        match (vk, down(VK_SHIFT)) {
            (0x20, false) => Some(Action::Launcher),
            (0x08, false) => Some(Action::LineDelete),
            (0x09, _) => Some(Action::Switcher), // Cmd+Tab -> Alt+Tab
            (0x51, false) => Some(Action::QuitApp), // Cmd+Q
        (0x57, false) => Some(Action::CloseWindow), // Cmd+W
        (0x4D, false) => Some(Action::Minimize), // Cmd+M
            (0x25, _) => Some(Action::LineEdge(0x24)), // Cmd+Left -> Home
            (0x27, _) => Some(Action::LineEdge(0x23)), // Cmd+Right -> End
            _ => None,
        }
    }

    fn key(vk: u16, up: bool) -> INPUT {
        // The Windows keys and PrintScreen are "extended" keys; the shell ignores them without the flag and scan code.
        let (scan, ext) = match vk {
            0x5B | 0x5C => (0x5B + (vk - 0x5B), true),
            _ => (0, false),
        };
        let mut flags = if up { KEYEVENTF_KEYUP.0 } else { 0 };
        if ext {
            flags |= KEYEVENTF_EXTENDEDKEY.0;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: KEYBD_EVENT_FLAGS(flags),
                    time: 0,
                    dwExtraInfo: MARK,
                },
            },
        }
    }

    fn send(keys: &[INPUT]) {
        unsafe { SendInput(keys, size_of::<INPUT>() as i32) };
    }

    fn run_action(a: Action) {
        match a {
            Action::Launcher => {
                if let Some(win) = APP.get().and_then(|app| app.get_webview_window("main")) {
                    crate::toggle(&win);
                }
            }
            Action::Screenshot => {
                if let Some(app) = APP.get() {
                    crate::shot::full_screen(app);
                }
            }
            Action::Region => {
                // Let go of Ctrl and Alt first, or Windows sees Ctrl+Alt+Win+Shift+S.
                send(&[key(VK_LCONTROL.0, true), key(VK_RCONTROL.0, true), key(VK_LMENU.0, true), key(VK_RMENU.0, true)]);
                let seq = crate::shot::clipboard_seq();
                // Win+Shift+S: pick a region; the result lands on the clipboard and we show its thumbnail.
                send(&[
                    key(VK_LWIN.0, false),
                    key(VK_LSHIFT.0, false),
                    key(0x53, false),
                    key(0x53, true),
                    key(VK_LSHIFT.0, true),
                    key(VK_LWIN.0, true),
                ]);
                if let Some(app) = APP.get() {
                    crate::shot::watch_clipboard(app.clone(), seq);
                }
            }
            Action::LineDelete => {
                // Cmd+Backspace: delete to the start of the line (Ctrl is released so Shift+Home is a plain selection).
                send(&[key(VK_LCONTROL.0, true), key(VK_RCONTROL.0, true), key(VK_LSHIFT.0, false), key(0x24, false), key(0x24, true), key(VK_LSHIFT.0, true), key(0x2E, false), key(0x2E, true), key(VK_LCONTROL.0, false)]);
            }
            Action::Switcher => {
                // Ctrl (the Cmd) must not be down with Alt+Tab, or Windows opens its sticky Ctrl+Alt+Tab view.
                send(&[key(VK_LCONTROL.0, true), key(VK_RCONTROL.0, true), key(VK_LMENU.0, false), key(0x09, false), key(0x09, true)]);
            }
            Action::QuitApp => quit_front_app(),
            Action::CloseWindow => close_front_window(),
            Action::Minimize => unsafe {
                let fg = GetForegroundWindow();
                if !is_shell(fg) {
                    let _ = ShowWindow(fg, SW_MINIMIZE);
                }
            },
            Action::LineEdge(vk) => {
                // Shift stays as the user holds it, so Cmd+Shift+Left selects to the line start.
                send(&[key(VK_LCONTROL.0, true), key(VK_RCONTROL.0, true), key(vk, false), key(vk, true), key(VK_LCONTROL.0, false)]);
            }
            Action::WordDelete => {
                send(&[key(VK_LMENU.0, true), key(VK_RMENU.0, true), key(VK_LCONTROL.0, false), key(0x08, false), key(0x08, true), key(VK_LCONTROL.0, true)]);
            }
            Action::SnippingTool => {
                use std::os::windows::process::CommandExt;
                // Snipping Tool also records the screen.
                let _ = std::process::Command::new("explorer.exe")
                    .arg("shell:AppsFolder\\Microsoft.ScreenSketch_8wekyb3d8bbwe!App")
                    .creation_flags(0x0800_0000)
                    .spawn();
            }
        }
    }

    fn is_shell(h: HWND) -> bool {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid == 0
            || pid == std::process::id()
            || matches!(crate::bar::win_impl::class_name(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }

    /// Cmd+W: tabbed apps get Ctrl+W (closes the tab, like on the Mac); everything else loses its front window.
    fn close_front_window() {
        unsafe {
            let fg = GetForegroundWindow();
            if is_shell(fg) {
                return;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            let path = crate::bar::win_impl::process_path(pid).unwrap_or_default().to_lowercase();
            let tabbed = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "code.exe", "windowsterminal.exe", "notepad.exe"];
            if tabbed.iter().any(|t| path.ends_with(t)) {
                send(&[key(0x57, false), key(0x57, true)]); // Ctrl is still held
            } else {
                let _ = PostMessageW(Some(fg), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Cmd+Q: asks every window of the front app to close (the app may still ask to save). Leaves WacOS and the
    /// desktop shell alone; for Explorer only the front window closes.
    fn quit_front_app() {
        unsafe {
            let fg = GetForegroundWindow();
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == 0 || pid == std::process::id() {
                return;
            }
            let path = crate::bar::win_impl::process_path(pid).unwrap_or_default().to_lowercase();
            let class = crate::bar::win_impl::class_name(fg);
            if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return;
            }
            if path.ends_with("\\explorer.exe") {
                let _ = PostMessageW(Some(fg), WM_CLOSE, WPARAM(0), LPARAM(0));
                return;
            }
            unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
                let want = *(l.0 as *const u32);
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid == want && IsWindowVisible(h).as_bool() {
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                BOOL(1)
            }
            let _ = EnumWindows(Some(each), LPARAM(&pid as *const u32 as isize));
        }
    }
}
