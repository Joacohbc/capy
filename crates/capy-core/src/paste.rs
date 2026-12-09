//! Clipboard images pasted into terminals of SSH spaces: the agent there cannot read the user's
//! clipboard, so capy writes the image on that machine and pastes its path instead.

/// Largest image accepted from the clipboard (pixels), so a huge screenshot cannot balloon the
/// upload or the UI process memory.
pub const MAX_PASTE_PIXELS: u64 = 64 * 1024 * 1024;

/// Encodes an RGBA buffer as PNG. Fails on empty, oversized or inconsistent input.
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_PASTE_PIXELS {
        return Err("La imagen del portapapeles está vacía o es demasiado grande".into());
    }
    if rgba.len() as u64 != pixels * 4 {
        return Err("La imagen del portapapeles tiene un formato inesperado".into());
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Largest file a browser may upload for an agent (pasted image, dropped or attached file).
pub const MAX_UPLOAD_BYTES: usize = 20 * 1024 * 1024;

/// A name an uploaded file can be written under: the last path component, only
/// `[A-Za-z0-9._-]` (anything else becomes `_`), no leading dot, at most 80 characters, and
/// `file` when nothing is left. Agents get its path typed into the terminal, so it must be inert
/// in a shell too.
pub fn upload_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect();
    let clean = clean.trim_start_matches('.');
    let mut out: String = clean.chars().take(80).collect();
    if out.trim_matches(['_', '.']).is_empty() {
        out = "file".into();
    }
    out
}

/// File name for a pasted image, unique per millisecond (`paste-<ms>.png`).
pub fn paste_file_name(unix_millis: u128) -> String {
    format!("paste-{unix_millis}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_rgba_as_a_decodable_png() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        let bytes = encode_png(&rgba, 2, 1).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(&buf[..info.buffer_size()], &rgba);
    }

    #[test]
    fn rejects_empty_oversized_or_mismatched_buffers() {
        assert!(encode_png(&[], 0, 0).is_err());
        assert!(encode_png(&[0; 4], 1, 2).is_err());
        assert!(encode_png(&[0; 4], 1 << 16, 1 << 11).is_err());
    }

    #[test]
    fn names_are_plain_png_files() {
        assert_eq!(paste_file_name(1_733_200_000_123), "paste-1733200000123.png");
    }

    #[test]
    fn uploaded_names_are_one_inert_path_component() {
        assert_eq!(upload_file_name("Captura de pantalla 2026-12-09.png"), "Captura_de_pantalla_2026-12-09.png");
        assert_eq!(upload_file_name("../../etc/passwd"), "passwd");
        assert_eq!(upload_file_name("C:\\Users\\a\\b.pdf"), "b.pdf");
        assert_eq!(upload_file_name(".bashrc"), "bashrc");
        assert_eq!(upload_file_name("$(rm -rf ~).png"), "__rm_-rf___.png");
        assert_eq!(upload_file_name(""), "file");
        assert_eq!(upload_file_name("..."), "file");
        assert_eq!(upload_file_name(&"a".repeat(200)).len(), 80);
    }
}
