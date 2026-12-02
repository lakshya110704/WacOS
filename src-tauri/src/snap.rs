//! Screenshot of the screen area behind the launcher, so the page can draw its own rounded glass.
//! (Windows' built-in backdrop only has small fixed corners.) Windows only; elsewhere it returns None.

/// PNG data URL of the physical-pixel rectangle (x, y, w, h), or None on failure.
pub fn capture(x: i32, y: i32, w: i32, h: i32) -> Option<String> {
    #[cfg(windows)]
    {
        let px = capture_rgba(x, y, w, h)?;
        let out = encode_png(&px, w as u32, h as u32, png::Compression::Fast)?;
        return Some(format!("data:image/png;base64,{}", base64(&out)));
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, w, h);
        None
    }
}

/// PNG bytes of straight RGBA pixels.
#[cfg(windows)]
pub fn encode_png(px: &[u8], w: u32, h: u32, level: png::Compression) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(level);
    enc.write_header().ok()?.write_image_data(px).ok()?;
    Some(out)
}

/// RGBA pixels (w * h * 4 bytes, opaque) of the physical-pixel rectangle (x, y, w, h), or None on failure.
#[cfg(windows)]
pub fn capture_rgba(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    {
        use std::mem::size_of;
        use windows::Win32::Graphics::Gdi::*;
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        let ok = unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(dc, bmp.into());
            let copied = BitBlt(dc, 0, 0, w, h, Some(screen), x, y, SRCCOPY).is_ok();
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let rows = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            copied && rows == h
        };
        if !ok {
            return None;
        }
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2); // BGRA to RGBA
            p[3] = 255;
        }
        Some(px)
    }
}

#[cfg(windows)]
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Captures the screen around a window-sized rectangle (physical px: x, y, w, h, with `margin` logical px added on
/// every side for the blur) and builds the "backdrop" event payload the page expects.
pub fn payload(scale: f64, x: i32, y: i32, w: i32, h: i32, margin: f64) -> Option<serde_json::Value> {
    let m = (margin * scale).round() as i32;
    let (cw, ch) = (w + 2 * m, h + 2 * m);
    let url = capture(x - m, y - m, cw, ch)?;
    Some(serde_json::json!({ "url": url, "w": cw as f64 / scale, "h": ch as f64 / scale, "m": margin }))
}
