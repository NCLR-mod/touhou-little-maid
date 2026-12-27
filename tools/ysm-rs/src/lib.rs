//! YSM 容器解析（Rust 移植，源自 MIT 协议的 OpenYSM/YSMParser）。
pub mod chacha;
pub mod city;
pub mod mt;
pub mod v1;
pub mod v2;
pub mod v3;
pub mod img;
pub mod v3geom;

pub const MAGIC: &[u8; 4] = b"YSGP";

/// 解密后的一个文件。
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
}

/// 去掉可能存在的 UTF-8 BOM。
fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    }
}

/// 容器版本：V1/V2 是 `YSGP` + u32BE 版本号；V3 是 `YSGP` + 文本头（返回 3）。
pub fn version(bytes: &[u8]) -> Option<u32> {
    let b = strip_bom(bytes);
    if b.len() < 8 || &b[0..4] != MAGIC {
        return None;
    }
    let v = u32::from_be_bytes([b[4], b[5], b[6], b[7]]);
    if (1..=2).contains(&v) {
        Some(v)
    } else {
        Some(3)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let bytes = strip_bom(bytes);
    match version(bytes) {
        Some(1) => v1::parse(bytes),
        Some(2) => v2::parse(bytes),
        Some(3) => Err("V3 是二进制模型流，请用 v3::open() 解密后交给模型解析层".into()),
        Some(v) => Err(format!("未知的 YSM 容器版本 {v}")),
        None => Err("不是 YSM 文件（缺少 YSGP 头）".into()),
    }
}
