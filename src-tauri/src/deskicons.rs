//! Keeps the desktop icons in the same order, counted from the right edge like on a Mac, whatever the screen size:
//! games first (rightmost), then apps, then folders and files, each group starting a new column. Runs at start and
//! after a screen change, so icons moved by hand go back. Nothing on disk is moved. The positions found the very
//! first time are kept in %APPDATA%\WacOS\desktop-icons.before.txt. Does nothing while Auto arrange is on.

/// Arrange once Explorer has finished its own reshuffle.
pub fn arrange_soon() {
    #[cfg(windows)]
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(5));
        if let Err(e) = imp::arrange() {
            eprintln!("WacOS: could not arrange the desktop icons ({e})");
        }
    });
}

/// Grid cell of each item, as (columns from the right, row). `groups` must be sorted.
fn cells(groups: &[u8], rows: usize) -> Vec<(usize, usize)> {
    let (mut col, mut row) = (0, 0);
    let mut out = Vec::with_capacity(groups.len());
    for (i, g) in groups.iter().enumerate() {
        if i > 0 && (*g != groups[i - 1] || row == rows) {
            col += 1;
            row = 0;
        }
        out.push((col, row));
        row += 1;
    }
    out
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use windows::core::{Interface, Result};
    use windows::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
            Variant::VARIANT,
        },
        UI::{
            Shell::{
                Common::{ITEMIDLIST, STRRET}, IFolderView, IShellBrowser, IShellFolder, IShellWindows, SID_STopLevelBrowser,
                ShellWindows, StrRetToBufW, SHGDN_FORPARSING, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH,
            },
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA},
        },
    };

    /// 0 game, 1 app, 2 folder, 3 file.
    fn group(path: &str) -> u8 {
        let p = std::path::Path::new(path);
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if p.is_dir() {
            return 2;
        }
        match ext.as_str() {
            "url" => 0, // Steam and Epic game shortcuts
            "lnk" => {
                // Riot games start the Riot client with --launch-product.
                let needle: Vec<u8> = "--launch-product".encode_utf16().flat_map(u16::to_le_bytes).collect();
                let data = std::fs::read(p).unwrap_or_default();
                u8::from(!data.windows(needle.len()).any(|w| w == needle))
            }
            _ if path.starts_with("::") => 1, // Recycle Bin and friends
            _ => 3,
        }
    }

    pub fn arrange() -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = run();
            CoUninitialize();
            result
        }
    }

    unsafe fn run() -> Result<()> {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let empty = VARIANT::default();
        let mut hwnd = 0i32;
        let desktop = windows.FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IFolderView = browser.QueryActiveShellView()?.cast()?;
        // The raw call: the wrapper folds S_FALSE (off) into Ok.
        if (Interface::vtable(&view).GetAutoArrange)(view.as_raw()).0 == 0 {
            return Ok(()); // S_OK: Explorer arranges them itself
        }
        let folder: IShellFolder = view.GetFolder()?;

        let mut items: Vec<(u8, String, *mut ITEMIDLIST)> = Vec::new();
        let mut before = String::new();
        for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            let id = view.Item(i)?;
            let mut name = STRRET::default();
            let mut buf = [0u16; 1024];
            folder.GetDisplayNameOf(id, SHGDN_FORPARSING, &mut name)?;
            StrRetToBufW(&mut name, Some(id), &mut buf)?;
            let path = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]);
            let at = view.GetItemPosition(id)?;
            before.push_str(&format!("{}\t{}\t{path}\n", at.x, at.y));
            items.push((group(&path), path, id));
        }
        if let Ok(dir) = std::env::var("APPDATA") {
            let backup = std::path::Path::new(&dir).join("WacOS").join("desktop-icons.before.txt");
            if !backup.exists() {
                let _ = std::fs::write(backup, before);
            }
        }
        items.sort_by_key(|(g, path, _)| (*g, path.rsplit('\\').next().unwrap_or("").to_lowercase()));

        let mut space = POINT::default();
        let _ = view.GetSpacing(&mut space);
        // The spacing comes back unscaled (96 DPI), while positions are real pixels.
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let dpi = dpi as i32;
        space = POINT { x: space.x * dpi / 96, y: space.y * dpi / 96 };
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut RECT as *mut c_void), Default::default())?;
        if space.x > 0 && space.y > 0 && !items.is_empty() {
            let rows = (((area.bottom - area.top) / space.y) as usize).max(1);
            // Folders and files share a group, so they do not take a column each.
            let groups: Vec<u8> = items.iter().map(|(g, _, _)| (*g).min(2)).collect();
            let width = area.right - area.left;
            let points: Vec<POINT> = super::cells(&groups, rows)
                .into_iter()
                .map(|(col, row)| POINT { x: width - (col as i32 + 1) * space.x, y: row as i32 * space.y })
                .collect();
            let ids: Vec<*const ITEMIDLIST> = items.iter().map(|(_, _, id)| *id as *const _).collect();
            // Park everything on the left first: Explorer bumps an icon aside when its target cell is still taken.
            let parked: Vec<POINT> =
                (0..ids.len()).map(|i| POINT { x: (i / rows) as i32 * space.x, y: (i % rows) as i32 * space.y }).collect();
            for at in [&parked, &points] {
                view.SelectAndPositionItems(ids.len() as u32, ids.as_ptr(), Some(at.as_ptr()), SVSI_POSITIONITEM.0 as u32)?;
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            let mut log = format!("grid {}x{} rows {rows} width {width}\n", space.x, space.y);
            for ((g, path, id), want) in items.iter().zip(&points) {
                let got = view.GetItemPosition(*id as *const _).unwrap_or_default();
                log.push_str(&format!("{g} want {},{} got {},{} {path}\n", want.x, want.y, got.x, got.y));
            }
            if let Ok(dir) = std::env::var("APPDATA") {
                let _ = std::fs::write(std::path::Path::new(&dir).join("WacOS").join("desktop-icons.log"), log);
            }
        }
        for (_, _, id) in items {
            CoTaskMemFree(Some(id as *const c_void));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn groups_start_new_columns_and_long_groups_wrap() {
        assert_eq!(super::cells(&[0, 0, 0, 1, 2], 2), vec![(0, 0), (0, 1), (1, 0), (2, 0), (3, 0)]);
    }
}
