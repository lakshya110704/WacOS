//! Movie mode, for using the monitor from across the room: 200% display scale and the screen stays on.

/// Windows' scale steps. The undocumented DisplayConfig DPI calls count in steps from the recommended one.
const STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const PERCENT: u32 = 200;

/// Relative step for `percent`, given the reported range (`min` is how far the recommended step is above 100%).
fn step(percent: u32, min: i32, max: i32) -> i32 {
    let want = STEPS.iter().position(|&s| s == percent).unwrap_or(0) as i32;
    (want + min).clamp(min, max)
}

/// The file holds the scale step to go back to; it exists exactly while movie mode is on, across restarts.
fn saved() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("WacOS").join("movie")
}

pub fn on() -> bool {
    saved().exists()
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::LUID;

    #[repr(C)]
    struct Get {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        min: i32,
        cur: i32,
        max: i32,
    }

    #[repr(C)]
    struct Set {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        rel: i32,
    }

    /// Adapter and source of the first active screen (the PC has one monitor).
    fn source() -> Option<(LUID, u32)> {
        unsafe {
            let (mut np, mut nm) = (0u32, 0u32);
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).ok().ok()?;
            let p = paths.first().filter(|_| np > 0)?;
            Some((p.sourceInfo.adapterId, p.sourceInfo.id))
        }
    }

    fn header<T>(kind: i32, (adapter, id): (LUID, u32)) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
        DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
            size: size_of::<T>() as u32,
            adapterId: adapter,
            id,
        }
    }

    /// (min, current, max) scale steps.
    pub fn scale() -> Option<(i32, i32, i32)> {
        let mut g = Get { header: header::<Get>(-3, source()?), min: 0, cur: 0, max: 0 };
        (unsafe { DisplayConfigGetDeviceInfo(&mut g.header) } == 0).then_some((g.min, g.cur, g.max))
    }

    pub fn set_scale(rel: i32) -> Result<(), String> {
        let s = Set { header: header::<Set>(-4, source().ok_or("no screen found")?), rel };
        match unsafe { DisplayConfigSetDeviceInfo(&s.header) } {
            0 => Ok(()),
            e => Err(format!("Windows refused the scale change ({e})")),
        }
    }

    pub fn keep_awake() {
        use windows::Win32::System::Power::*;
        // The request belongs to the thread that made it, so one thread makes and clears it.
        std::thread::spawn(|| loop {
            let extra = if super::on() { ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { EXECUTION_STATE(0) };
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | extra) };
            std::thread::sleep(std::time::Duration::from_secs(2));
        });
    }
}

pub fn start() {
    #[cfg(windows)]
    imp::keep_awake();
}

#[tauri::command]
pub fn toggle_movie(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        let file = saved();
        if let Ok(old) = std::fs::read_to_string(&file) {
            imp::set_scale(old.trim().parse().unwrap_or(0))?;
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        } else {
            let (min, cur, max) = imp::scale().ok_or("cannot read the display scale")?;
            std::fs::create_dir_all(file.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
            // Already at the movie scale: "off" must still make things small again, so go back to the recommended step.
            let back = if cur == step(PERCENT, min, max) { 0 } else { cur };
            std::fs::write(&file, back.to_string()).map_err(|e| e.to_string())?;
            if let Err(e) = imp::set_scale(step(PERCENT, min, max)) {
                let _ = std::fs::remove_file(&file);
                return Err(e);
            }
            // Lights off needs administrator rights: a task set up by hand does it (src/bin/lights-off.rs).
            // Without the task this fails quietly, which only means the lights stay as they are.
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("schtasks")
                .args(["/run", "/tn", "WacOS lights off"])
                .creation_flags(0x0800_0000)
                .spawn();
        }
        // Open windows do not all follow a live scale change (the top bar kept its old size), a fresh start does.
        // SAFETY: only this command writes the variable, and the process is about to be replaced.
        unsafe { std::env::set_var(crate::splash::QUIET, "1") };
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            app.request_restart();
        });
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Windows only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::step;

    #[test]
    fn picks_200_percent_relative_to_the_recommended_step() {
        assert_eq!(step(200, 0, 3), 3); // recommended 100%, only goes to 175%
        assert_eq!(step(200, 0, 6), 4); // recommended 100%
        assert_eq!(step(200, -2, 4), 2); // recommended 150%
    }
}
