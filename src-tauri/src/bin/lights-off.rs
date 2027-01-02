//! Turns the MSI motherboard lighting off. Installed by hand into an admin-only folder (C:\ProgramData\WacOS, next to
//! MSI's MysticLight_SDK_x64.dll) and run as administrator by the task "WacOS lights off", which Movie mode starts.
//! Native on purpose: a script or .NET program run elevated can be hijacked through the user's environment.
//! If MSI's services are stuck (seen as status -3) it restarts them and tries once more in a fresh process.
//! Its only argument, `retry`, marks that second try. Exit code: 0 = off, otherwise the step or SDK status that failed.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    use windows::Win32::System::LibraryLoader::*;
    use windows::core::{BSTR, PCWSTR, s};

    let Some(dll) = std::env::current_exe().ok().map(|p| p.with_file_name("MysticLight_SDK_x64.dll")) else { std::process::exit(100) };
    let path: Vec<u16> = dll.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    let code = unsafe {
        // Dependencies come from the DLL's own locked folder and System32 only.
        let Ok(lib) = LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            std::process::exit(101)
        };
        let (Some(init), Some(set)) = (GetProcAddress(lib, s!("MLAPI_Initialize")), GetProcAddress(lib, s!("MLAPI_SetLedStyle")))
        else {
            std::process::exit(102)
        };
        let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(init);
        let set: unsafe extern "C" fn(*const u16, u32, *const u16) -> i32 = std::mem::transmute(set);
        match init() {
            0 => set(BSTR::from("MSI_MB").as_ptr(), 0, BSTR::from("Off").as_ptr()),
            e => e,
        }
    };
    if code != 0 && std::env::args().nth(1).as_deref() != Some("retry") {
        std::process::exit(restart_and_retry().unwrap_or(code))
    }
    std::process::exit(code)
}

/// Fixed paths and names only: this runs elevated.
#[cfg(windows)]
fn restart_and_retry() -> Option<i32> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let net = |verb, service| {
        let _ = std::process::Command::new(r"C:\Windows\System32\net.exe").args([verb, service]).creation_flags(NO_WINDOW).status();
    };
    net("stop", "Mystic_Light_Service");
    net("stop", "LightKeeperService");
    net("start", "LightKeeperService");
    net("start", "Mystic_Light_Service");
    std::thread::sleep(std::time::Duration::from_secs(15));
    std::process::Command::new(std::env::current_exe().ok()?).arg("retry").status().ok()?.code()
}

#[cfg(not(windows))]
fn main() {}
