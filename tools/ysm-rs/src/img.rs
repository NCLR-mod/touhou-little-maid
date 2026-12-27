//! 贴图转换：老格式裸 RGBA、现代格式 WebP/JPEG/BMP → PNG（模组只吃 PNG）。

use image::{ImageFormat, RgbaImage};

/// 裸 RGBA（老格式 v3 <16 的贴图布局）编码成 PNG。
pub fn rgba_to_png(data: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || data.len() < (w as usize * h as usize * 4) {
        return None;
    }
    let img = RgbaImage::from_raw(w, h, data[..(w as usize * h as usize * 4)].to_vec())?;
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).ok()?;
    Some(out)
}

/// 现代格式贴图（1=BMP 2=PNG 3=JPEG 4=WEBP 5=AVIF）统一转 PNG；失败返回 None。
pub fn to_png(data: &[u8], fmt: u64) -> Option<Vec<u8>> {
    match fmt {
        2 => Some(data.to_vec()),
        1 | 3 | 4 => {
            let img = image::load_from_memory(data).ok()?;
            let mut out = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).ok()?;
            Some(out)
        }
        _ => None,
    }
}
