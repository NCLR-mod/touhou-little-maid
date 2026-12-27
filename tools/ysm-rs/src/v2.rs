//! V2：文件名 base64；每文件用「JavaRandom 生成的随机 key」再解一层真实 key，AES-128-CBC + zlib。
use super::Entry;
use aes::Aes128;
use base64::Engine;
use cbc::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use flate2::read::ZlibDecoder;
use md5::{Digest, Md5};
use std::io::Read;

type Dec = cbc::Decryptor<Aes128>;

const MULT: u64 = 0x5DEECE66D;
const ADD: u64 = 0xB;
const MASK: u64 = (1u64 << 48) - 1;

/// 与 Java 一致的 48 位随机数发生器。
struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    fn new(seed: u64) -> Self {
        Self { seed: (seed ^ MULT) & MASK }
    }
    fn next(&mut self, bits: u32) -> u32 {
        self.seed = (self.seed.wrapping_mul(MULT).wrapping_add(ADD)) & MASK;
        (self.seed >> (48 - bits)) as u32
    }
    fn next_bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let mut rnd = self.next(32);
            for _ in 0..4 {
                if out.len() == len {
                    break;
                }
                out.push((rnd & 0xFF) as u8);
                rnd >>= 8;
            }
        }
        out
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).ok_or("长度溢出")?;
        if end > self.b.len() {
            return Err(format!("数据在 {:#X} 处被截断", self.at));
        }
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u32be(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn left(&self) -> usize {
        self.b.len() - self.at
    }
}

fn aes_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    if key.len() != 16 || iv.len() != 16 {
        return Err("AES 密钥/IV 长度不是 16".into());
    }
    if data.is_empty() || data.len() % 16 != 0 {
        return Err(format!("密文长度 {} 不是 16 的倍数", data.len()));
    }
    let mut buf = data.to_vec();
    Dec::new(key.into(), iv.into())
        .decrypt_padded_mut::<NoPadding>(&mut buf)
        .map_err(|e| format!("AES 解密失败：{e}"))?;
    Ok(buf)
}

fn zlib(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    ZlibDecoder::new(data)
        .read_to_end(&mut out)
        .map_err(|e| format!("zlib 解压失败：{e}"))?;
    Ok(out)
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let mut r = Reader { b: bytes, at: 8 };
    let _key = r.take(16)?;
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut out = Vec::new();
    while r.left() > 0 {
        let name_len = r.u32be()? as usize;
        if name_len == 0 || name_len > 8192 {
            return Err(format!("文件名长度异常：{name_len}"));
        }
        let name_b64 = String::from_utf8_lossy(r.take(name_len)?).into_owned();
        let name_bytes = b64
            .decode(name_b64.trim())
            .map_err(|e| format!("文件名 base64 解码失败：{e}"))?;
        let name = String::from_utf8_lossy(&name_bytes).into_owned();

        let data_len = r.u32be()? as usize;
        let ek_len = r.u32be()? as usize;
        if ek_len != 0x20 {
            return Err(format!("加密密钥长度应为 32，实际 {ek_len}"));
        }
        let enc_key = r.take(ek_len)?;
        let iv = r.take(16)?.to_vec();
        let enc = r.take(data_len)?;

        let digest = Md5::digest(enc);
        let seed = u64::from_be_bytes([
            digest[8], digest[9], digest[10], digest[11], digest[12], digest[13], digest[14], digest[15],
        ]);
        let random_key = JavaRandom::new(seed).next_bytes(16);
        let real_key_full = aes_cbc(&random_key, &iv, enc_key)?;
        // C++ 侧把 32 字节结果当 AES-128 密钥用，只取前 16 字节
        let real_key = &real_key_full[..16];
        let plain = aes_cbc(real_key, &iv, enc)?;
        let data = zlib(&plain)?;
        out.push(Entry { name, data });
    }
    Ok(out)
}
