//! Turns the MSI motherboard lighting off. Installed by hand into an admin-only folder (C:\ProgramData\WacOS, next to
//! MSI's MysticLight_SDK_x64.dll) and run as administrator by the task "WacOS lights off", which Movie mode starts.
//! Native on purpose: a script or .NET program run elevated can be hijacked through the user's environment.
//! It takes no arguments and does nothing else. Exit code: 0 = off, otherwise the step or SDK status that failed.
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
    std::process::exit(code)
}

#[cfg(not(windows))]
fn main() {}
