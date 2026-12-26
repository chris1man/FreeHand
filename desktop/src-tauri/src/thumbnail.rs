// Ask the OS for a thumbnail, never launch the file or a document application. Unsupported types stay as icons.
use std::path::Path;

fn eligible(path: &str) -> bool {
    if !(cfg!(target_os = "windows") || cfg!(target_os = "macos")) {
        return false;
    }
    if path.is_empty() || path.contains('\0') || path.starts_with("\\\\") || path.starts_with("//") {
        return false;
    }
    let candidate = Path::new(path);
    if !candidate.is_absolute() {
        return false;
    }
    let extension = candidate.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
    let supported = ["pdf", "xls", "xlsx", "ods", "doc", "docx", "odt", "ppt", "pptx", "odp", "pages", "numbers",
        "key"];
    if !supported.contains(&extension.as_str()) {
        return false;
    }
    match std::fs::metadata(candidate) {
        Ok(metadata) => metadata.is_file() && metadata.len() <= 64_000_000,
        Err(_) => false,
    }
}

pub fn thumbnail(path: &str) -> String {
    if !eligible(path) {
        return String::new();
    }
    native(path).unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn native(path: &str) -> Option<String> {
    use base64::Engine;
    use windows::core::HSTRING;
    use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SIIGBF_THUMBNAILONLY, SHCreateItemFromParsingName};

    let width = 320i32;
    let height = 180i32;
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> Option<String> {
            let name = HSTRING::from(path);
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&name, None).ok()?;
            let bitmap = factory
                .GetImage(windows::Win32::Foundation::SIZE { cx: width, cy: height }, SIIGBF_THUMBNAILONLY)
                .ok()?;
            let pixels = bitmap_to_rgba(&bitmap, width, height);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let pixels = pixels?;
            let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels)?;
            let mut png = std::io::Cursor::new(Vec::new());
            image.write_to(&mut png, image::ImageFormat::Png).ok()?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
            Some(format!("data:image/png;base64,{encoded}"))
        })();
        if initialized {
            CoUninitialize();
        }
        result
    }
}

// Reads the thumbnail bitmap as 32-bit BGRA pixels, bottom-up, and turns them into RGBA, top-down.
#[cfg(target_os = "windows")]
unsafe fn bitmap_to_rgba(
    bitmap: &windows::Win32::Graphics::Gdi::HBITMAP,
    width: i32,
    height: i32,
) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HGDIOBJ,
    };
    let mut info = BITMAP {
        bmWidth: width,
        bmHeight: height,
        ..Default::default()
    };
    if GetObjectW(
        HGDIOBJ(bitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut info as *mut BITMAP as *mut core::ffi::c_void),
    ) == 0
    {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight);
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return None;
    }
    let dc = GetDC(None);
    if dc.is_invalid() {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
    let lines = GetDIBits(
        dc,
        *bitmap,
        0,
        height as u32,
        Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
        &mut header,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, dc);
    if lines == 0 {
        return None;
    }
    // GDI gives BGRA rows bottom-up; the page wants RGBA top-down.
    let row = (width as usize) * 4;
    let mut rgba = vec![0u8; buffer.len()];
    for y in 0..height as usize {
        let source = &buffer[(height as usize - 1 - y) * row..(height as usize - y) * row];
        let target = &mut rgba[y * row..(y + 1) * row];
        for (pixel, out) in source.chunks_exact(4).zip(target.chunks_exact_mut(4)) {
            out[0] = pixel[2];
            out[1] = pixel[1];
            out[2] = pixel[0];
            out[3] = pixel[3];
        }
    }
    Some(rgba)
}

// The macOS thumbnail provider (QuickLook) is not wired into the Tauri shell yet; files keep their icon.
#[cfg(not(target_os = "windows"))]
fn native(_path: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_office_documents_and_pdfs_with_a_regular_local_file_are_asked_for() {
        let dir = std::env::temp_dir().join(format!("freehand-thumb-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("report.pdf");
        std::fs::write(&file, b"not really a pdf").unwrap();
        let other = dir.join("run.exe");
        std::fs::write(&other, b"x").unwrap();
        let text = file.to_string_lossy().into_owned();
        if cfg!(any(target_os = "windows", target_os = "macos")) {
            assert!(eligible(&text));
        } else {
            assert!(!eligible(&text), "unsupported platforms need no native work");
        }
        assert!(!eligible(&other.to_string_lossy()));
        assert!(!eligible("relative.pdf"));
        assert!(!eligible(&format!("{text}\0")));
        assert!(!eligible(r"\\server\share\a.pdf"));
        assert!(!eligible("//server/share/a.pdf"));
        assert!(!eligible("https://example.com/a.pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
