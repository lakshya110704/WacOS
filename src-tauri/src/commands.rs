//! System commands (sleep, lock, restart, shut down, sign out). A fixed table: the webview sends an id,
//! never a command line, and `run_command` only runs ids from this table.

use serde::Serialize;

#[derive(Serialize)]
pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub keywords: &'static str,
    /// Loses unsaved work if apps are not saved, so the launcher asks for a second Enter first.
    pub danger: bool,
}

const COMMANDS: &[Command] = &[
    Command { id: "sleep", name: "Sleep", keywords: "suspend standby", danger: false },
    Command { id: "lock", name: "Lock Screen", keywords: "lock pc windows l", danger: false },
    Command { id: "restart", name: "Restart", keywords: "reboot", danger: true },
    Command { id: "shutdown", name: "Shut Down", keywords: "power off turn off", danger: true },
    Command { id: "signout", name: "Sign Out", keywords: "log out logoff", danger: true },
];

#[tauri::command]
pub fn list_commands() -> &'static [Command] {
    COMMANDS
}

/// No `/f`: Windows still asks apps with unsaved work to close, so nothing is thrown away silently.
#[tauri::command]
pub fn run_command(id: String) -> Result<(), String> {
    if !COMMANDS.iter().any(|c| c.id == id) {
        return Err("unknown command".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = match id.as_str() {
            "lock" => {
                let mut c = std::process::Command::new("rundll32.exe");
                c.args(["user32.dll,LockWorkStation"]);
                c
            }
            // SetSuspendState through rundll32 hibernates on some setups; this call sleeps.
            "sleep" => {
                let mut c = std::process::Command::new("powershell");
                c.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Add-Type -AssemblyName System.Windows.Forms; \
                     [System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)",
                ]);
                c
            }
            "restart" => {
                let mut c = std::process::Command::new("shutdown.exe");
                c.args(["/r", "/t", "0"]);
                c
            }
            "shutdown" => {
                let mut c = std::process::Command::new("shutdown.exe");
                c.args(["/s", "/t", "0"]);
                c
            }
            _ => {
                let mut c = std::process::Command::new("shutdown.exe");
                c.args(["/l"]);
                c
            }
        };
        cmd.creation_flags(NO_WINDOW).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Windows only".into())
    }
}
