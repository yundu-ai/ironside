//! Zero-dependency compliant icon generator and embedder (PNG / Apple ICNS / Windows ICO).

use std::fs;
use std::path::Path;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const ICNS_MAGIC: &[u8; 4] = b"icns";
const ICO_PREFIX: &[u8; 4] = &[0x00, 0x00, 0x01, 0x00];

/// Synthesizes a valid 16x16 RGBA PNG tile with zero external dependencies.
pub(crate) fn minimal_png_bytes() -> Vec<u8> {
    const WIDTH: u32 = 16;
    const HEIGHT: u32 = 16;

    let mut raw = Vec::with_capacity((HEIGHT as usize) * (1 + (WIDTH as usize) * 4));
    for y in 0..HEIGHT {
        raw.push(0); // PNG filter type 0 (None)
        for x in 0..WIDTH {
            let border = !(2..WIDTH - 2).contains(&x) || !(2..HEIGHT - 2).contains(&y);
            let pixel = if border {
                [0x1E, 0x29, 0x3B, 0xFF]
            } else {
                [0x38, 0xBD, 0xF8, 0xFF]
            };
            raw.extend_from_slice(&pixel);
        }
    }

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&WIDTH.to_be_bytes());
    ihdr.extend_from_slice(&HEIGHT.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, deflate, standard filter, non-interlaced

    let idat = zlib_stored(&raw);

    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(PNG_MAGIC);
    append_png_chunk(&mut png, *b"IHDR", &ihdr);
    append_png_chunk(&mut png, *b"IDAT", &idat);
    append_png_chunk(&mut png, *b"IEND", &[]);
    png
}

/// Wraps raw PNG bytes into a valid Apple ICNS container.
pub(crate) fn wrap_png_as_icns(png: &[u8]) -> Result<Vec<u8>, String> {
    let ostype = icns_ostype_for_png(png);
    let elem_len = u32::try_from(8usize.saturating_add(png.len()))
        .map_err(|_| "图标 PNG 体积超出 ICNS u32 限制".to_string())?;
    let total_len = elem_len
        .checked_add(8)
        .ok_or_else(|| "图标体积超出 ICNS 总长度限制".to_string())?;

    let mut out = Vec::with_capacity(total_len as usize);
    out.extend_from_slice(ICNS_MAGIC);
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(&ostype);
    out.extend_from_slice(&elem_len.to_be_bytes());
    out.extend_from_slice(png);
    Ok(out)
}

/// Wraps raw PNG bytes into a valid Windows ICO container (PNG-in-ICO, Vista+).
pub(crate) fn wrap_png_as_ico(png: &[u8]) -> Result<Vec<u8>, String> {
    let size =
        u32::try_from(png.len()).map_err(|_| "图标 PNG 体积超出 ICO u32 限制".to_string())?;
    let (w, h) = png_dimensions(png).unwrap_or((16, 16));
    let w_byte = if w >= 256 { 0 } else { w as u8 };
    let h_byte = if h >= 256 { 0 } else { h as u8 };

    let mut out = Vec::with_capacity(22 + png.len());
    out.extend_from_slice(&[0x00, 0x00, 0x01, 0x00, 0x01, 0x00]); // ICONDIR (1 image)
    out.extend_from_slice(&[w_byte, h_byte, 0, 0, 1, 0, 32, 0]); // ICONDIRENTRY header
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset after 6 + 16 header bytes
    out.extend_from_slice(png);
    Ok(out)
}

/// Embeds a user-provided `.icns`/`.png` icon or writes a generated compliant `.icns`.
pub(crate) fn stage_macos_icns(
    icon: Option<&Path>,
    dst_icns: &Path,
    dry_run: bool,
) -> Result<(), String> {
    if dry_run {
        return Ok(());
    }
    let bytes = match icon {
        Some(src) => {
            let raw = read_icon_file(src)?;
            if raw.starts_with(ICNS_MAGIC) {
                raw
            } else if raw.starts_with(PNG_MAGIC) {
                wrap_png_as_icns(&raw)?
            } else {
                return Err(format!(
                    "macOS 图标魔数校验失败，仅支持真实 `.icns` 或 `.png` 文件: {}",
                    src.display()
                ));
            }
        }
        None => wrap_png_as_icns(&minimal_png_bytes())?,
    };
    write_bytes(dst_icns, &bytes)
}

/// Embeds a user-provided `.ico`/`.png` icon or writes a generated compliant `.ico`.
pub(crate) fn stage_windows_ico(
    icon: Option<&Path>,
    dst_ico: &Path,
    dry_run: bool,
) -> Result<(), String> {
    if dry_run {
        return Ok(());
    }
    let bytes = match icon {
        Some(src) => {
            let raw = read_icon_file(src)?;
            if raw.starts_with(ICO_PREFIX) {
                raw
            } else if raw.starts_with(PNG_MAGIC) {
                wrap_png_as_ico(&raw)?
            } else {
                return Err(format!(
                    "Windows 图标魔数校验失败，仅支持真实 `.ico` 或 `.png` 文件: {}",
                    src.display()
                ));
            }
        }
        None => wrap_png_as_ico(&minimal_png_bytes())?,
    };
    write_bytes(dst_ico, &bytes)
}

/// Resolves bytes for a Linux `.png` icon (user-provided `--icon` or generated PNG).
pub(crate) fn resolve_linux_png(icon: Option<&Path>, dry_run: bool) -> Result<Vec<u8>, String> {
    if dry_run {
        return Ok(Vec::new());
    }
    match icon {
        Some(src) => {
            let raw = read_icon_file(src)?;
            if raw.starts_with(PNG_MAGIC) {
                Ok(raw)
            } else {
                Err(format!(
                    "Linux 图标魔数校验失败，仅支持真实 `.png` 文件: {}",
                    src.display()
                ))
            }
        }
        None => Ok(minimal_png_bytes()),
    }
}

pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录 `{}` 失败: {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("写入 `{}` 失败: {e}", path.display()))
}

fn read_icon_file(src: &Path) -> Result<Vec<u8>, String> {
    if !src.is_file() {
        return Err(format!("指定的图标文件不存在: {}", src.display()));
    }
    fs::read(src).map_err(|e| format!("读取图标文件 `{}` 失败: {e}", src.display()))
}

fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || !png.starts_with(PNG_MAGIC) || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    Some((w, h))
}

fn icns_ostype_for_png(png: &[u8]) -> [u8; 4] {
    match png_dimensions(png).map(|(w, _)| w) {
        Some(16) => *b"icp4",
        Some(32) => *b"icp5",
        Some(64) => *b"icp6",
        Some(128) => *b"ic07",
        Some(256) => *b"ic08",
        Some(512) => *b"ic09",
        Some(1024) => *b"ic10",
        _ => *b"ic07",
    }
}

fn append_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_ieee(&chunk_type, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_ieee(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub(crate) fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 16);
    out.extend_from_slice(&[0x78, 0x01]); // zlib CMF/FLG (no compression, check bits valid)
    if raw.is_empty() {
        out.push(0x01); // BFINAL = 1, BTYPE = 00 (empty stored block)
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    } else {
        let mut offset = 0usize;
        while offset < raw.len() {
            let chunk_len = (raw.len() - offset).min(65535);
            let is_final = offset + chunk_len == raw.len();
            out.push(u8::from(is_final));
            let len_u16 = chunk_len as u16;
            out.extend_from_slice(&len_u16.to_le_bytes());
            out.extend_from_slice(&(!len_u16).to_le_bytes());
            out.extend_from_slice(&raw[offset..offset + chunk_len]);
            offset += chunk_len;
        }
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}
