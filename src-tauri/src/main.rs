// No console window on Windows, also in the debug build WacOS runs from (a console would open at every start).
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    wacos_lib::run()
}
