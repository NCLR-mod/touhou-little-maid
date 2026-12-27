//! V3 容器：文本头 + u32 加密算法号 + 密文体 + 尾部 key(32)/iv(24)/CityHash64(8)。
//! 解密流程：魔改 XChaCha20 → MT19937-64 异或 → 跳过 nonce 前缀 → 魔改 zstd 洗白 → zstd 解压。
use crate::chacha::XChaCha;
use crate::city::cityhash64_with_seed;
use crate::mt::Mt19937_64;

pub const SEED_KEY_DERIVATION: u64 = 0xD017CBBA7B5D3581;
pub const SEED_RES_VERIFICATION: u64 = 0xA62B1A2C43842BC3;
pub const SEED_FILE_VERIFICATION: u64 = 0x9E5599DB80C67C29;

pub struct V3Header {
    pub raw: String,
    pub format: u32,
    pub player_models: Vec<String>,
}

impl V3Header {
    /// 头里以 `<tag>` 开头的行，形如 `<player-model> 名字`。
    fn lines_of(&self, tag: &str) -> Vec<String> {
        self.raw
            .lines()
            .filter_map(|l| l.strip_prefix(tag))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}


/// 解析文本头（到第一个 NUL 为止），取 `format`；模型/动画映射留给上层解析。
pub fn parse_header(text: &str) -> Result<V3Header, String> {
    let mut format = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("<format>") {
            format = rest.trim().parse::<u32>().ok();
        }
    }
    // 某些文件写成 <Metadata><format>3</format>…，退化为全文搜索
    let format = format
        .or_else(|| {
            let at = text.find("<format>")?;
            let s = &text[at + 8..];
            let end = s.find('<')?;
            s[..end].trim().parse::<u32>().ok()
        })
        .ok_or("头里没有 <format> 字段")?;

    let mut header = V3Header { raw: text.to_string(), format, player_models: Vec::new() };
    header.player_models = header.lines_of("<player-model>");
    Ok(header)
}

/// 魔改底座还原：把 YSM 私有 zstd 块头映射回标准 zstd 块头。
pub fn wash_zstd(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 5 {
        return Err("zstd 数据过短".into());
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if magic != 0xFD2F_B528 {
        return Err(format!("不是 zstd 魔数（{magic:#X}）"));
    }
    let mut out = data.to_vec();
    let fhd = out[4];
    out[4] = fhd & 0xFB; // 去掉 checksum 标志

    let fcs_bits = (fhd >> 6) & 3;
    let single = (fhd >> 5) & 1 == 1;
    let dict_bits = fhd & 3;
    let fcs = match fcs_bits {
        0 => {
            if single {
                1
            } else {
                0
            }
        }
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let dict = match dict_bits {
        1 => 1,
        2 => 2,
        _ => 0,
    };
    let window = if single { 0 } else { 1 };
    let mut off = 4 + 1 + window + dict + fcs;

    while off + 3 <= out.len() {
        let b0 = out[off] as u32;
        let b1 = out[off + 1] as u32;
        let b2 = out[off + 2] as u32;
        let last = (b0 >> 7) & 1;
        let ysm_type = (b0 >> 5) & 3;
        let raw_size = ((b0 & 0x1F) << 16) | b1 | (b2 << 8);
        let c_size = raw_size ^ 0xD4E9;
        let std_type = match ysm_type {
            0 => 2, // compressed
            1 => 1, // rle
            2 => 3, // reserved
            _ => 0, // raw
        };
        let std_header = last | (std_type << 1) | (c_size << 3);
        out[off] = (std_header & 0xFF) as u8;
        out[off + 1] = ((std_header >> 8) & 0xFF) as u8;
        out[off + 2] = ((std_header >> 16) & 0xFF) as u8;
        let block_data = if std_type == 1 { 1 } else { c_size as usize };
        off += 3 + block_data;
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

pub struct V3Payload {
    /// 调试用中间产物：chacha 解后 / MT 异或后的整段数据。
    pub stage_chacha: Vec<u8>,
    pub stage_mt: Vec<u8>,
    pub header: V3Header,
    /// 解密+解压后的完整二进制模型流（deserialize 的输入）。
    pub decompressed: Vec<u8>,
}

/// 校验并解密整个 V3 文件。
pub fn open(bytes: &[u8]) -> Result<V3Payload, String> {
    let nul = bytes
        .iter()
        .position(|&b| b == 0)
        .ok_or("找不到头部结束符")?;
    let text = String::from_utf8_lossy(&bytes[..nul]).into_owned();
    let header = parse_header(&text)?;

    if bytes.len() < 8 + 24 + 32 + 8 {
        return Err("文件过短".into());
    }
    let tail = bytes.len() - 64;
    let key: [u8; 32] = bytes[tail..tail + 32].try_into().unwrap();
    let iv: [u8; 24] = bytes[tail + 32..tail + 56].try_into().unwrap();
    let file_hash = u64::from_le_bytes(bytes[tail + 56..tail + 64].try_into().unwrap());

    let mut at = nul + 1;
    let crypto = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    at += 4;
    if crypto != 3 {
        return Err(format!("不支持的加密算法号 {crypto}"));
    }

    let actual = cityhash64_with_seed(&bytes[..bytes.len() - 8], SEED_FILE_VERIFICATION);
    if actual != file_hash {
        return Err(format!("文件校验失败（期望 {file_hash:#018X}，实际 {actual:#018X}）"));
    }

    let mut body = bytes[at..tail].to_vec();

    // 1. 魔改 XChaCha20
    let mut key_iv = [0u8; 56];
    key_iv[..32].copy_from_slice(&key);
    key_iv[32..].copy_from_slice(&iv);
    let mut hash = cityhash64_with_seed(&key_iv, SEED_RES_VERIFICATION);
    let stage_binary = body.clone();
    let mut chacha = XChaCha::new(&key, &iv, 10 * (hash % 3) as u32 + 10);
    let mut next = (((hash & 0x3F) | 0x40) << 6) as usize;
    let mut pos = 0;
    while pos < body.len() {
        let len = next.min(body.len() - pos);
        let chunk = &mut body[pos..pos + len];
        chacha.apply(chunk);
        hash = cityhash64_with_seed(chunk, SEED_RES_VERIFICATION);
        next = chacha.inject(hash);
        pos += len;
    }

    let stage_chacha = body.clone();

    // 2. MT19937-64 掩码
    Mt19937_64::new(cityhash64_with_seed(&key_iv, SEED_KEY_DERIVATION)).xor(&mut body);

    // 3. 去掉 nonce 前缀
    if body.len() < 2 {
        return Err("数据过短".into());
    }
    let n = ((body[0] as usize) | ((body[1] as usize) << 8)) & 0x3FF;
    if 2 + n >= body.len() {
        return Err(format!("nonce 长度 {n} 越界"));
    }
    let stage_mt = body.clone();
    if let Ok(dir) = std::env::var("YSM_DEBUG_DIR") {
        let d = std::path::Path::new(&dir);
        std::fs::create_dir_all(d).ok();
        std::fs::write(d.join("_dbg_binary.bin"), &stage_binary).ok();
        std::fs::write(d.join("_dbg_chacha.bin"), &stage_chacha).ok();
        std::fs::write(d.join("_dbg_mt.bin"), &stage_mt).ok();
    }
    let compressed = &body[2 + n..];

    // 4. 洗白 + zstd 解压
    let washed = wash_zstd(compressed)?;
    let mut out = Vec::new();
    use std::io::Read;
    let mut dec = ruzstd::StreamingDecoder::new(washed.as_slice())
        .map_err(|e| format!("zstd 流初始化失败：{e}"))?;
    dec.read_to_end(&mut out)
        .map_err(|e| format!("zstd 解压失败：{e}"))?;

    let _ = stage_binary;
    Ok(V3Payload { header, decompressed: out, stage_chacha, stage_mt })
}
