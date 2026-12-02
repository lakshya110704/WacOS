//! Windows Settings pages that can be opened from the launcher. The list lives here, not in the webview,
//! so `open_setting` only ever opens a page from this table.

use serde::Serialize;

#[derive(Serialize)]
pub struct Setting {
    pub name: &'static str,
    /// Extra words that should find the page ("wifi" finds Network, "dark mode" finds Colors).
    pub keywords: &'static str,
    pub uri: &'static str,
}

const fn s(name: &'static str, keywords: &'static str, uri: &'static str) -> Setting {
    Setting { name, keywords, uri }
}

const SETTINGS: &[Setting] = &[
    s("Wi-Fi", "wifi wireless internet network", "ms-settings:network-wifi"),
    s("Ethernet", "network cable lan", "ms-settings:network-ethernet"),
    s("VPN", "network private", "ms-settings:network-vpn"),
    s("Airplane mode", "flight wireless", "ms-settings:network-airplanemode"),
    s("Mobile hotspot", "tethering share internet", "ms-settings:network-mobilehotspot"),
    s("Proxy", "network", "ms-settings:network-proxy"),
    s("Bluetooth & devices", "bluetooth pair device", "ms-settings:bluetooth"),
    s("Printers & scanners", "printer print scan", "ms-settings:printers"),
    s("Mouse", "pointer cursor click", "ms-settings:mousetouchpad"),
    s("Touchpad", "trackpad gestures scroll", "ms-settings:devices-touchpad"),
    s("Typing", "keyboard autocorrect spelling", "ms-settings:typing"),
    s("Display", "screen resolution brightness scale monitor", "ms-settings:display"),
    s("Night light", "display warm blue light", "ms-settings:nightlight"),
    s("Sound", "volume audio speaker output input", "ms-settings:sound"),
    s("Notifications", "alerts banners", "ms-settings:notifications"),
    s("Focus", "do not disturb quiet", "ms-settings:quiethours"),
    s("Power & sleep", "battery sleep screen timeout", "ms-settings:powersleep"),
    s("Battery", "power saver", "ms-settings:batterysaver"),
    s("Storage", "disk space cleanup", "ms-settings:storagesense"),
    s("Multitasking", "snap windows desktops", "ms-settings:multitasking"),
    s("Clipboard", "copy paste", "ms-settings:clipboard"),
    s("About", "pc name specs version device", "ms-settings:about"),
    s("Personalization", "theme appearance", "ms-settings:personalization"),
    s("Background", "wallpaper desktop picture", "ms-settings:personalization-background"),
    s("Colors", "dark mode light mode accent theme", "ms-settings:personalization-colors"),
    s("Themes", "appearance", "ms-settings:themes"),
    s("Lock screen", "personalization", "ms-settings:lockscreen"),
    s("Taskbar", "start bar icons", "ms-settings:taskbar"),
    s("Start", "menu personalization", "ms-settings:personalization-start"),
    s("Installed apps", "apps features uninstall programs", "ms-settings:appsfeatures"),
    s("Default apps", "open with file type browser", "ms-settings:defaultapps"),
    s("Startup apps", "boot login autostart", "ms-settings:startupapps"),
    s("Your info", "account profile user", "ms-settings:yourinfo"),
    s("Sign-in options", "password pin windows hello fingerprint", "ms-settings:signinoptions"),
    s("Date & time", "clock timezone", "ms-settings:dateandtime"),
    s("Language & region", "keyboard layout locale", "ms-settings:regionlanguage"),
    s("Game mode", "gaming performance", "ms-settings:gaming-gamemode"),
    s("Accessibility", "ease of access", "ms-settings:easeofaccess"),
    s("Privacy & security", "permissions", "ms-settings:privacy"),
    s("Location", "privacy gps", "ms-settings:privacy-location"),
    s("Camera", "privacy webcam", "ms-settings:privacy-webcam"),
    s("Microphone", "privacy mic", "ms-settings:privacy-microphone"),
    s("Windows Update", "updates upgrade patch", "ms-settings:windowsupdate"),
    s("Recovery", "reset this pc restore", "ms-settings:recovery"),
    s("Troubleshoot", "fix problems", "ms-settings:troubleshoot"),
    s("Activation", "license product key", "ms-settings:activation"),
    s("For developers", "developer mode", "ms-settings:developers"),
    s("Optional features", "add windows features", "ms-settings:optionalfeatures"),
];

#[tauri::command]
pub fn list_settings() -> &'static [Setting] {
    SETTINGS
}

#[tauri::command]
pub fn open_setting(uri: String) -> Result<(), String> {
    if !SETTINGS.iter().any(|x| x.uri == uri) {
        return Err("unknown setting".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&uri)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Windows only".into())
    }
}
