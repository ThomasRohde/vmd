//! Zero-extra-crate Windows clipboard image reader & PNG saver for `Ctrl+V` / `Ctrl+Shift+V`.
//!
//! Reads either raw `"PNG"` clipboard data or `CF_DIB` bitmaps (Windows Snipping Tool / `Win+Shift+S`,
//! browser "Copy Image", etc.) and writes crisp `.png` files into `<target_dir>/assets/`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::ImageEncoder;
use image::codecs::png::PngEncoder;

/// Reads an image from the OS clipboard and encodes it as PNG bytes.
/// Returns `Ok(None)` when the clipboard has no image data.
pub fn read_clipboard_image_png() -> Result<Option<Vec<u8>>, String> {
    platform::read_png()
}

/// Saves PNG bytes into `<base_dir>/assets/pasted-<timestamp>.png` (creating `assets/` if needed).
pub fn save_pasted_png(base_dir: &Path, png_bytes: &[u8]) -> Result<PathBuf, String> {
    let assets_dir = base_dir.join("assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("Failed to create assets folder: {e}"))?;

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = format_utc_compact(secs);

    for attempt in 0..100usize {
        let name = if attempt == 0 {
            format!("pasted-{stamp}.png")
        } else {
            format!("pasted-{stamp}-{attempt}.png")
        };
        let target = assets_dir.join(name);
        if !target.exists() {
            std::fs::write(&target, png_bytes)
                .map_err(|e| format!("Failed to save pasted image: {e}"))?;
            return Ok(crate::state::normalize_path(&target));
        }
    }
    Err("Could not allocate unique filename for pasted image".to_string())
}

fn format_utc_compact(unix_secs: u64) -> String {
    // Civil date conversion (Howard Hinnant's algorithm) -> YYYYMMDD-HHMMSS
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

/// Decodes a Windows `CF_DIB` / `BITMAPINFOHEADER` memory block into PNG bytes.
pub fn dib_bytes_to_png(dib: &[u8]) -> Result<Vec<u8>, String> {
    if dib.len() < 40 {
        return Err("Clipboard DIB header too small".to_string());
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().unwrap()) as usize;
    let width_i32 = i32::from_le_bytes(dib[4..8].try_into().unwrap());
    let height_i32 = i32::from_le_bytes(dib[8..12].try_into().unwrap());
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().unwrap());
    let compression = u32::from_le_bytes(dib[16..20].try_into().unwrap());
    let clr_used = u32::from_le_bytes(dib[32..36].try_into().unwrap()) as usize;

    if width_i32 <= 0 || height_i32 == 0 {
        return Err("Invalid clipboard image dimensions".to_string());
    }
    let width = width_i32 as usize;
    let height = height_i32.unsigned_abs() as usize;
    let bottom_up = height_i32 > 0;
    if width > 16_384 || height > 16_384 {
        return Err("Clipboard image exceeds maximum supported dimensions".to_string());
    }

    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    if compression != BI_RGB && compression != BI_BITFIELDS {
        return Err(format!(
            "Unsupported clipboard DIB compression mode ({compression})"
        ));
    }

    let extra_masks = if compression == BI_BITFIELDS && header_size == 40 {
        12
    } else {
        0
    };
    let palette_bytes = if bit_count <= 8 {
        let entries = if clr_used == 0 {
            1usize << bit_count
        } else {
            clr_used
        };
        entries * 4
    } else {
        clr_used * 4
    };
    let pixels_offset = header_size + extra_masks + palette_bytes;
    if pixels_offset >= dib.len() {
        return Err("Clipboard DIB pixel offset out of range".to_string());
    }
    let pixels = &dib[pixels_offset..];

    let bytes_per_pixel = match bit_count {
        24 => 3usize,
        32 => 4usize,
        other => {
            return Err(format!(
                "Unsupported clipboard bitmap bit depth ({other}-bit)"
            ));
        }
    };
    let row_stride = (width * bytes_per_pixel).div_ceil(4) * 4;
    if pixels.len() < row_stride * height {
        return Err("Clipboard DIB pixel buffer truncated".to_string());
    }

    let mut rgba = vec![0u8; width * height * 4];
    let mut any_non_zero_alpha = false;
    for y in 0..height {
        let src_y = if bottom_up { height - 1 - y } else { y };
        let src_row = &pixels[src_y * row_stride..(src_y + 1) * row_stride];
        let dst_row = &mut rgba[y * width * 4..(y + 1) * width * 4];
        for x in 0..width {
            let s = x * bytes_per_pixel;
            let d = x * 4;
            dst_row[d] = src_row[s + 2]; // R
            dst_row[d + 1] = src_row[s + 1]; // G
            dst_row[d + 2] = src_row[s]; // B
            let a = if bytes_per_pixel == 4 {
                let alpha = src_row[s + 3];
                if alpha != 0 {
                    any_non_zero_alpha = true;
                }
                alpha
            } else {
                255
            };
            dst_row[d + 3] = a;
        }
    }

    // Many Windows apps (including GDI bitmaps) leave the 4th byte as 0 for opaque 32-bit RGBX.
    if bytes_per_pixel == 4 && !any_non_zero_alpha {
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }

    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&rgba, width as u32, height as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out)
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::dib_bytes_to_png;

    type Hwnd = *mut c_void;
    type Handle = *mut c_void;

    const CF_DIB: u32 = 8;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(h_wnd_new_owner: Hwnd) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
        fn GetClipboardData(u_format: u32) -> Handle;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(h_mem: Handle) -> *mut c_void;
        fn GlobalUnlock(h_mem: Handle) -> i32;
        fn GlobalSize(h_mem: Handle) -> usize;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                CloseClipboard();
            }
        }
    }

    unsafe fn read_global_bytes(format: u32) -> Option<Vec<u8>> {
        let handle = unsafe { GetClipboardData(format) };
        if handle.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(handle) };
        if size == 0 {
            return None;
        }
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) }.to_vec();
        unsafe {
            GlobalUnlock(handle);
        }
        Some(bytes)
    }

    pub fn read_png() -> Result<Option<Vec<u8>>, String> {
        let png_name: Vec<u16> = "PNG\0".encode_utf16().collect();
        let cf_png = unsafe { RegisterClipboardFormatW(png_name.as_ptr()) };

        let has_png = cf_png != 0 && unsafe { IsClipboardFormatAvailable(cf_png) != 0 };
        let has_dib = unsafe { IsClipboardFormatAvailable(CF_DIB) != 0 };
        if !has_png && !has_dib {
            return Ok(None);
        }

        if unsafe { OpenClipboard(null_mut()) } == 0 {
            return Err("Could not open Windows clipboard".to_string());
        }
        let _guard = ClipboardGuard;

        if has_png
            && let Some(raw_png) = unsafe { read_global_bytes(cf_png) }
            && raw_png.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Ok(Some(raw_png));
        }

        if has_dib
            && let Some(dib) = unsafe { read_global_bytes(CF_DIB) }
        {
            return dib_bytes_to_png(&dib).map(Some);
        }

        Ok(None)
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn read_png() -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_24bit_bottom_up_dib_to_valid_png() {
        // 2x2 24-bit BGR DIB (row stride = 8 bytes with 2 bytes padding per row)
        let mut dib = vec![0u8; 40 + 16];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
        dib[4..8].copy_from_slice(&2i32.to_le_bytes()); // biWidth
        dib[8..12].copy_from_slice(&2i32.to_le_bytes()); // biHeight (bottom-up)
        dib[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib[14..16].copy_from_slice(&24u16.to_le_bytes()); // biBitCount
        // Bottom row: red (BGR = 0,0,255), green (0,255,0)
        dib[40..46].copy_from_slice(&[0, 0, 255, 0, 255, 0]);
        // Top row: blue (255,0,0), white (255,255,255)
        dib[48..54].copy_from_slice(&[255, 0, 0, 255, 255, 255]);

        let png = dib_bytes_to_png(&dib).expect("DIB should encode to PNG");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() > 40);
    }
}
