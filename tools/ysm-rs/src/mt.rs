//! MT19937-64（与 libstdc++ std::mt19937_64 一致），用于 V3 的第二层异或掩码。

const N: usize = 312;
const M: usize = 156;
const MATRIX_A: u64 = 0xB502_6F5A_A966_19E9;
const UPPER: u64 = 0xFFFF_FFFF_8000_0000;
const LOWER: u64 = 0x0000_0000_7FFF_FFFF;

pub struct Mt19937_64 {
    mt: [u64; N],
    idx: usize,
}

impl Mt19937_64 {
    pub fn new(seed: u64) -> Self {
        let mut mt = [0u64; N];
        mt[0] = seed;
        for i in 1..N {
            mt[i] = 6364136223846793005u64
                .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 62))
                .wrapping_add(i as u64);
        }
        Self { mt, idx: N }
    }

    fn twist(&mut self) {
        for i in 0..N {
            let x = (self.mt[i] & UPPER) | (self.mt[(i + 1) % N] & LOWER);
            let mut xa = x >> 1;
            if x & 1 == 1 {
                xa ^= MATRIX_A;
            }
            self.mt[i] = self.mt[(i + M) % N] ^ xa;
        }
        self.idx = 0;
    }

    pub fn next_u64(&mut self) -> u64 {
        if self.idx >= N {
            self.twist();
        }
        let mut x = self.mt[self.idx];
        self.idx += 1;
        x ^= (x >> 29) & 0x5555_5555_5555_5555;
        x ^= (x << 17) & 0x71D6_7FFF_EDA6_0000;
        x ^= (x << 37) & 0xFFF7_EEE0_0000_0000;
        x ^= x >> 43;
        x
    }

    /// 用密钥流异或数据（加密=解密）。
    pub fn xor(&mut self, data: &mut [u8]) {
        let mut i = 0;
        while i < data.len() {
            let rnd = self.next_u64();
            for j in 0..8 {
                if i >= data.len() {
                    break;
                }
                data[i] ^= ((rnd >> (j * 8)) & 0xFF) as u8;
                i += 1;
            }
        }
    }
}
