mod apps;
mod bar;
mod commands;
mod deskicons;
mod dock;
mod files;
mod macmode;
mod movie;
mod remote;
mod settings;
mod shot;
mod splash;
mod snap;
mod volume;
mod web;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, PhysicalPosition, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Centre the launcher horizontally on the monitor under the cursor, about a fifth down from the top.
fn place(win: &WebviewWindow) {
    let monitor = win
        .cursor_position()
        .ok()
        .and_then(|p| win.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| win.primary_monitor().ok().flatten());
    if let (Some(m), Ok(size)) = (monitor, win.outer_size()) {
        let (pos, dim) = (m.position(), m.size());
        // Width for this monitor's scale: the window's own size can be stale right after a scale change.
        let width = (size.width as f64 / win.scale_factor().unwrap_or(1.0) * m.scale_factor()).round() as i32;
        let x = pos.x + (dim.width as i32 - width) / 2;
        let y = pos.y + (dim.height as f64 * 0.22) as i32;
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

/// Tallest the launcher can get (logical px) and the extra margin captured around it for the blur.
const SNAP_H: f64 = 540.0;

/// Grabs the screen behind a window before it appears and hands it to that window's page, which draws the glass.
/// `max_h` is the tallest the window can become, in logical px.
pub(crate) fn send_backdrop(win: &WebviewWindow, max_h: f64) {
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { return };
    let s = win.scale_factor().unwrap_or(1.0);
    if let Some(p) = snap::payload(s, pos.x, pos.y, size.width as i32, (max_h * s).round() as i32, 40.0) {
        let _ = win.emit("backdrop", p);
    }
}

pub(crate) fn show(win: &WebviewWindow) {
    place(win);
    send_backdrop(win, SNAP_H);
    let _ = win.show();
    let _ = win.set_focus();
}

pub(crate) fn toggle(win: &WebviewWindow) {
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
    } else {
        show(win);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(apps::Apps::default())
        .manage(files::Files::default())
        .manage(bar::BarState::default())
        .manage(dock::Dock::default())
        .manage(shot::Shot::default())
        .invoke_handler(tauri::generate_handler![
            apps::list_apps,
            apps::launch_app,
            apps::app_icon,
            files::search_files,
            files::open_file,
            commands::list_commands,
            commands::run_command,
            bar::get_status,
            bar::show_launcher,
            bar::show_menu,
            bar::toggle_deskflow,
            movie::toggle_movie,
            dock::dock_menu,
            splash::splash_done,
            splash::splash_ready,
            splash::splash_close,
            shot::shot_open,
            shot::shot_hide,
            shot::shot_fit,
            dock::dock_pin,
            dock::dock_move,
            dock::dock_unpin,
            dock::dock_expand,
            dock::dock_items,
            dock::dock_icon,
            dock::dock_click,
            dock::dock_fit,
            bar::menu_action,
            settings::list_settings,
            settings::open_setting,
            web::web_search
        ])
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Some(win) = app.get_webview_window("main") {
                            toggle(&win);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let win = app.get_webview_window("main").expect("main window missing");

            // Frosted-glass backdrop (Windows 11). Failure only costs the blur, never the launcher.

            // Close the launcher whenever it loses focus, like Spotlight.
            let w = win.clone();
            win.on_window_event(move |e| match e {
                WindowEvent::Focused(false) => {
                    let _ = w.hide();
                }
                _ => {}
            });

            // Alt+Space. PowerToys Run uses it too, so a clash must not crash the app.
            let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
            if let Err(e) = app.global_shortcut().register(shortcut) {
                eprintln!("WacOS: could not register Alt+Space ({e}). Is PowerToys Run using it?");
            }

            // Tray icon: the only way to reach the app when the launcher is hidden.
            let show_item = MenuItem::with_id(app, "show", "Show launcher", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit WacOS", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("no app icon").clone())
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            show(&win);
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            bar::start(app.handle());
            deskicons::arrange_soon();
            dock::start(app.handle().clone());
            dock::hide_taskbar(app.handle());
            splash::start(app.handle().clone());
            macmode::start(app.handle().clone());
            movie::start();
            volume::start(app.handle().clone());
            remote::start(app.handle().clone());
            app.on_menu_event(|app, event| dock::menu_event(app, event.id().as_ref()));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building WacOS")
        .run(|app, event| {
            // Give the top bar's reserved screen space back, or windows stay pushed down.
            if let tauri::RunEvent::Exit = event {
                bar::undock(app);
                dock::restore_taskbar(app);
            }
        });
}
