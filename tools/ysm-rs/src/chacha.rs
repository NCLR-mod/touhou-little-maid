//! YSM 魔改 XChaCha20：轮数随哈希变化（10/20/30），并且每块解密后把哈希 XOR 进 state[4..16]。
//! 与 external/xchacha20 + algorithms/CryptoAlgorithms.cpp 的 ModifiedChaChaDecrypt 对齐。

#[inline]
fn qr(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    x[a] = x[a].wrapping_add(x[b]);
    x[d] ^= x[a];
    x[d] = x[d].rotate_left(16);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] ^= x[c];
    x[b] = x[b].rotate_left(12);
    x[a] = x[a].wrapping_add(x[b]);
    x[d] ^= x[a];
    x[d] = x[d].rotate_left(8);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] ^= x[c];
    x[b] = x[b].rotate_left(7);
}

fn round_pairs(x: &mut [u32; 16], rounds: u32) {
    let mut i = rounds;
    while i > 0 {
        qr(x, 0, 4, 8, 12);
        qr(x, 1, 5, 9, 13);
        qr(x, 2, 6, 10, 14);
        qr(x, 3, 7, 11, 15);
        qr(x, 0, 5, 10, 15);
        qr(x, 1, 6, 11, 12);
        qr(x, 2, 7, 8, 13);
        qr(x, 3, 4, 9, 14);
        i -= 2;
    }
}

fn hchacha20(key: &[u8; 32], nonce16: &[u8], rounds: u32) -> [u32; 8] {
    let mut x = [0u32; 16];
    x[0] = 0x61707865;
    x[1] = 0x3320646e;
    x[2] = 0x79622d32;
    x[3] = 0x6b206574;
    for i in 0..8 {
        x[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    for i in 0..4 {
        x[12 + i] = u32::from_le_bytes(nonce16[i * 4..i * 4 + 4].try_into().unwrap());
    }
    round_pairs(&mut x, rounds);
    [x[0], x[1], x[2], x[3], x[12], x[13], x[14], x[15]]
}

pub struct XChaCha {
    state: [u32; 16],
    rounds: u32,
}

impl XChaCha {
    pub fn new(key: &[u8; 32], iv: &[u8; 24], rounds: u32) -> Self {
        let sub = hchacha20(key, &iv[0..16], rounds);
        let mut state = [0u32; 16];
        state[0] = 0x61707865;
        state[1] = 0x3320646e;
        state[2] = 0x79622d32;
        state[3] = 0x6b206574;
        state[4..12].copy_from_slice(&sub);
        state[12] = 0;
        state[13] = 0;
        state[14] = u32::from_le_bytes(iv[16..20].try_into().unwrap());
        state[15] = u32::from_le_bytes(iv[20..24].try_into().unwrap());
        Self { state, rounds }
    }

    /// 原地加/解密（同一运算）。
    pub fn apply(&mut self, data: &mut [u8]) {
        let mut off = 0;
        while off < data.len() {
            let mut w = self.state;
            round_pairs(&mut w, self.rounds);
            for i in 0..16 {
                w[i] = w[i].wrapping_add(self.state[i]);
            }
            let n = (data.len() - off).min(64);
            let mut ks = [0u8; 64];
            for i in 0..16 {
                ks[i * 4..i * 4 + 4].copy_from_slice(&w[i].to_le_bytes());
            }
            for i in 0..n {
                data[off + i] ^= ks[i];
            }
            off += n;
            // 计数器 +1（state[12] 低位、state[13] 高位）
            let ctr = (self.state[12] as u64) | ((self.state[13] as u64) << 32);
            let ctr = ctr.wrapping_add(1);
            self.state[12] = ctr as u32;
            self.state[13] = (ctr >> 32) as u32;
        }
    }

    /// 用块明文哈希更新 state，返回下一个块的字节长度。
    pub fn inject(&mut self, hash: u64) -> usize {
        self.rounds = 10 * (hash % 3) as u32 + 10;
        let lo = hash as u32;
        let hi = (hash >> 32) as u32;
        for i in 4..16 {
            self.state[i] ^= if i % 2 == 0 { lo } else { hi };
        }
        (((hash & 0x3F) | 0x40) << 6) as usize
    }
}
