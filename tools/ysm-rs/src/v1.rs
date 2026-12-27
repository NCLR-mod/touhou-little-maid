//! V1：逐文件 AES-128-CBC + zlib。
use super::Entry;
use aes::Aes128;
use cbc::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use flate2::read::ZlibDecoder;
use std::io::Read;

type Dec = cbc::Decryptor<Aes128>;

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
    let _file_key = r.take(16)?;
    let mut out = Vec::new();
    while r.left() > 0 {
        let name_len = r.u32be()? as usize;
        if name_len == 0 || name_len > 4096 {
            return Err(format!("文件名长度异常：{name_len}"));
        }
        let name = String::from_utf8_lossy(r.take(name_len)?).into_owned();
        let data_len = r.u32be()? as usize;
        let key = r.take(16)?.to_vec();
        let iv = r.take(16)?.to_vec();
        let enc = r.take(data_len)?;
        let plain = aes_cbc(&key, &iv, enc)?;
        let data = zlib(&plain)?;
        out.push(Entry { name, data });
    }
    Ok(out)
}
