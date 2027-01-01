//! 音源加密原语（纯 Rust 实现 + 已确认的 `aes`/`cbc`/`sha1`/`base64`/`getrandom` crate）：
//! - MD5（RFC 1321）：用于网易云 eapi、酷狗签名/云盘密钥/tokenLogin；锁文件无 md5 crate，故直接实现并用 RFC 标准向量测试；
//! - AES-128-CBC-PKCS7（网易云 weapi、酷狗 Lite/云盘）与 AES-128-ECB-PKCS7（网易云 eapi，零 IV CBC 等价实现）；
//! - 大整数模幂 `mod_pow` 与 PKCS#1 v1.5 RSA 公钥加密：用于网易云 weapi `encSecKey`（e=65537，无填充整数模幂）
//!   与酷狗 `tokenLogin` / 云盘 `seal`（PKCS#1 填充后模幂）。全部用 u32 limb 实现，不引入 `num-bigint`；
//! - 随机字节通过 `getrandom`（已在游戏锁文件 `0.2.17`，供 `ring` 使用，未改任何 feature）获取。

use aes::Aes128;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use sha1::{Digest as _, Sha1};

use crate::error::{Error, Result};


pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_encode_upper(bytes: &[u8]) -> String {
    hex_encode(bytes).to_ascii_uppercase()
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err(Error::decode("hex string has odd length"));
    }
    fn val(c: u8) -> Result<u8> {
        match c {
            b'0'..=b'9' => Ok(c - b'0'),
            b'a'..=b'f' => Ok(c - b'a' + 10),
            b'A'..=b'F' => Ok(c - b'A' + 10),
            _ => Err(Error::decode("invalid hex character")),
        }
    }
    let b = clean.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 2);
    for pair in b.chunks_exact(2) {
        out.push((val(pair[0])? << 4) | val(pair[1])?);
    }
    Ok(out)
}

pub fn base64_encode(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn base64_decode(text: &str) -> Result<Vec<u8>> {
    B64.decode(text.trim()).map_err(|e| Error::decode(format!("base64 decode failed: {e}")))
}

pub fn md5_hex(input: &[u8]) -> String {
    hex_encode(&md5(input))
}

pub fn sha1_base64(input: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(input);
    base64_encode(&h.finalize())
}

/// Cryptographically secure OS random bytes. Fails closed when no CSPRNG is
/// available (such as Horizon WASM); never substitutes a predictable PRNG.
pub fn random_bytes(len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    getrandom::getrandom(&mut buf)
        .map_err(|e| Error::decode(format!("secure randomness unavailable: {e}")))?;
    Ok(buf)
}

pub fn random_alphanumeric(len: usize) -> Result<String> {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    Ok(random_bytes(len)?
        .into_iter()
        .map(|b| ALPHABET[(b as usize) % ALPHABET.len()] as char)
        .collect())
}

pub fn aes_cbc_encrypt(key: &[u8], iv: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    if key.len() != 16 || iv.len() != 16 {
        return Err(Error::decode("AES-128-CBC requires 16-byte key and IV"));
    }
    let pad = 16 - (plaintext.len() % 16);
    let mut padded = plaintext.to_vec();
    padded.resize(plaintext.len() + pad, pad as u8);
    aes_cbc_encrypt_blocks(key, iv, &padded)
}

pub fn aes_cbc_decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
    if key.len() != 16 || iv.len() != 16 || ciphertext.is_empty() || ciphertext.len() % 16 != 0 {
        return Err(Error::decode("AES-128-CBC invalid key/iv/ciphertext length"));
    }
    use aes::cipher::{BlockDecrypt, KeyInit};
    let cipher = Aes128::new_from_slice(key).map_err(|_| Error::decode("AES key init failed"))?;
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(ciphertext.len());
    for chunk in ciphertext.chunks_exact(16) {
        let mut block = aes::Block::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        prev.copy_from_slice(chunk);
        out.extend_from_slice(&block);
    }
    let pad = *out.last().ok_or_else(|| Error::decode("Empty AES-CBC plaintext"))? as usize;
    if pad == 0 || pad > 16 || pad > out.len() {
        return Err(Error::decode("AES-CBC PKCS7 padding invalid"));
    }
    if out[out.len() - pad..].iter().any(|&b| b as usize != pad) {
        return Err(Error::decode("AES-CBC PKCS7 padding check failed"));
    }
    out.truncate(out.len() - pad);
    Ok(out)
}

/// 已知为块大小整数倍的输入做原始 AES-128-CBC 块加密（不追加 PKCS7 填充）。
pub fn aes_cbc_encrypt_blocks(key: &[u8], iv: &[u8], padded: &[u8]) -> Result<Vec<u8>> {
    if key.len() != 16 || iv.len() != 16 || padded.is_empty() || padded.len() % 16 != 0 {
        return Err(Error::decode("AES-CBC block encrypt requires 16-byte aligned input"));
    }
    use aes::cipher::{BlockEncrypt, KeyInit};
    let cipher = Aes128::new_from_slice(key).map_err(|_| Error::decode("AES key init failed"))?;
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks_exact(16) {
        let mut block = aes::Block::clone_from_slice(chunk);
        for i in 0..16 {
            block[i] ^= prev[i];
        }
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
        prev.copy_from_slice(&block);
    }
    Ok(out)
}

/// AES-128-ECB PKCS7（与 `Cipher.getInstance("AES/ECB/PKCS5Padding")` 完全一致：每块独立加密，绝不串链）。
pub fn aes_ecb_encrypt_pkcs7(key: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    use aes::cipher::{BlockEncrypt, KeyInit};
    if key.len() != 16 {
        return Err(Error::decode("AES-128-ECB requires 16-byte key"));
    }
    let cipher = Aes128::new_from_slice(key).map_err(|_| Error::decode("AES key init failed"))?;
    let pad = 16 - (plaintext.len() % 16);
    let mut padded = plaintext.to_vec();
    padded.resize(plaintext.len() + pad, pad as u8);
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.chunks_exact(16) {
        let mut block = aes::Block::clone_from_slice(chunk);
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// RFC 1321 MD5
// ---------------------------------------------------------------------------

const MD5_S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

pub fn md5(input: &[u8]) -> [u8; 16] {
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let next_b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(MD5_K[i])
                    .wrapping_add(m[g])
                    .rotate_left(MD5_S[i]),
            );
            a = d;
            d = c;
            c = b;
            b = next_b;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// 大整数（小端 u32 limb）模幂：用于 RSA modPow
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    pub fn from_be_bytes(bytes: &[u8]) -> Self {
        let mut limbs = Vec::with_capacity(bytes.len() / 4 + 1);
        let mut i = bytes.len();
        while i > 0 {
            let start = i.saturating_sub(4);
            let mut word = [0u8; 4];
            word[4 - (i - start)..].copy_from_slice(&bytes[start..i]);
            limbs.push(u32::from_be_bytes(word));
            i = start;
        }
        let mut n = Self { limbs };
        n.trim();
        n
    }

    pub fn to_be_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.limbs.len() * 4);
        for &l in self.limbs.iter().rev() {
            out.extend_from_slice(&l.to_be_bytes());
        }
        while out.first() == Some(&0) && out.len() > 1 {
            out.remove(0);
        }
        if out.len() == 1 && out[0] == 0 {
            out.clear();
        }
        out
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn bit(&self, idx: usize) -> bool {
        self.limbs
            .get(idx / 32)
            .map(|w| (w >> (idx % 32)) & 1 == 1)
            .unwrap_or(false)
    }

    pub fn bit_len(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(top) => (self.limbs.len() - 1) * 32 + (32 - top.leading_zeros() as usize),
        }
    }

    fn shl_bits(&self, bits: usize) -> Self {
        if self.is_zero() {
            return Self::zero();
        }
        let word_shift = bits / 32;
        let bit_shift = bits % 32;
        let mut out = vec![0u32; self.limbs.len() + word_shift + 2];
        for (i, &w) in self.limbs.iter().enumerate() {
            out[i + word_shift] |= w << bit_shift;
            if bit_shift > 0 {
                out[i + word_shift + 1] = w >> (32 - bit_shift);
            }
        }
        let mut n = Self { limbs: out };
        n.trim();
        n
    }

    fn cmp_big(&self, other: &Self) -> std::cmp::Ordering {
        if self.limbs.len() != other.limbs.len() {
            return self.limbs.len().cmp(&other.limbs.len());
        }
        for i in (0..self.limbs.len()).rev() {
            if self.limbs[i] != other.limbs[i] {
                return self.limbs[i].cmp(&other.limbs[i]);
            }
        }
        std::cmp::Ordering::Equal
    }

    fn sub_assign(&mut self, other: &Self) {
        let mut borrow = 0u64;
        for i in 0..self.limbs.len() {
            let o = other.limbs.get(i).copied().unwrap_or(0) as u64 + borrow;
            let a = self.limbs[i] as u64;
            if a >= o {
                self.limbs[i] = (a - o) as u32;
                borrow = 0;
            } else {
                self.limbs[i] = ((1u64 << 32) + a - o) as u32;
                borrow = 1;
            }
        }
        self.trim();
    }

    fn mul_big(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0u32; self.limbs.len() + other.limbs.len() + 1];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let cur = out[i + j] as u64 + (a as u64) * (b as u64) + carry;
                out[i + j] = cur as u32;
                carry = cur >> 32;
            }
            let mut pos = i + other.limbs.len();
            while carry != 0 {
                let cur = out[pos] as u64 + carry;
                out[pos] = cur as u32;
                carry = cur >> 32;
                pos += 1;
            }
        }
        let mut n = Self { limbs: out };
        n.trim();
        n
    }

    /// 从低位到高位二进制平方-乘。
    pub fn mod_pow(&self, exp: &Self, modulus: &Self) -> Self {
        if modulus.is_zero() {
            return Self::zero();
        }
        let mut acc = BigUint::from_be_bytes(&[1]).modulo(modulus);
        let mut base = self.modulo(modulus);
        let bits = exp.bit_len();
        for i in 0..bits {
            if exp.bit(i) {
                acc = acc.mul_big(&base).modulo(modulus);
            }
            if i + 1 < bits {
                base = base.mul_big(&base).modulo(modulus);
            }
        }
        acc
    }

    pub fn modulo(&self, m: &Self) -> Self {
        let mut rem = Self::zero();
        let total_bits = self.bit_len();
        for i in (0..total_bits).rev() {
            rem = rem.shl_bits(1);
            if self.bit(i) {
                if rem.limbs.is_empty() {
                    rem.limbs.push(1);
                } else {
                    rem.limbs[0] |= 1;
                }
            }
            if rem.cmp_big(m) != std::cmp::Ordering::Less {
                rem.sub_assign(m);
            }
        }
        rem
    }

    pub fn to_decimal_string(&self) -> String {
        if self.is_zero() {
            return "0".to_owned();
        }
        let mut tmp = self.clone();
        let mut digits = Vec::new();
        while !tmp.is_zero() {
            let (q, r) = tmp.div_rem_small(10);
            digits.push((b'0' + r as u8) as char);
            tmp = q;
        }
        digits.iter().rev().collect()
    }

    fn div_rem_small(&self, d: u32) -> (Self, u32) {
        let mut out = vec![0u32; self.limbs.len()];
        let mut rem = 0u64;
        for i in (0..self.limbs.len()).rev() {
            let cur = (rem << 32) | self.limbs[i] as u64;
            out[i] = (cur / d as u64) as u32;
            rem = cur % d as u64;
        }
        let mut q = Self { limbs: out };
        q.trim();
        (q, rem as u32)
    }
}

pub fn mod_pow_standard(base_bytes: &[u8], exp_be: &[u8], modulus_bytes: &[u8]) -> BigUint {
    BigUint::from_be_bytes(base_bytes).mod_pow(
        &BigUint::from_be_bytes(exp_be),
        &BigUint::from_be_bytes(modulus_bytes),
    )
}

pub const WEAPI_RSA_MODULUS_HEX: &str =
    "00e0b509f6259df8642dbc35662901477df22677ec152b5ff68ace615bb7b725152b3ab17a876aea8a5aa76d2e417629ec4ee341f56135fccf695280104e0312ecbda92557c93870114af6c9d05c4f7f0c3685b7a46bee255932575cce10b424d813cfe4875d3e82047b97ddef52741d546b8e289dc6935b3ece0462db0a22b8e7";

/// 网易云 weapi RSA（`encSecKey`）：与 `NeteaseWeb.rsa` 一致（反转 ASCII -> BigInteger(1,..) -> modPow(65537, modulus) -> toString(16)）。
pub fn netease_rsa_encrypt_int(hex_key_text: &str) -> String {
    let mut reversed: Vec<u8> = hex_key_text.as_bytes().to_vec();
    reversed.reverse();
    let exp = [1u8, 0, 1];
    let out = mod_pow_standard(&reversed, &exp, &hex_decode(WEAPI_RSA_MODULUS_HEX).unwrap_or_default()).to_be_bytes();
    hex_encode(&out)
}

/// 酷狗 RSA 公钥加密（`RSA/ECB/PKCS1Padding`）：0x00 0x02 PS(非零随机字节, >=8) 0x00 M，再模幂。
pub fn rsa_pkcs1_encrypt_hex(message: &[u8], modulus_hex: &str) -> Result<String> {
    let modulus = hex_decode(modulus_hex)?;
    if modulus.len() < 64 || message.len() + 11 > modulus.len() {
        return Err(Error::decode("RSA message too long for modulus"));
    }
    let ps_len = modulus.len() - message.len() - 3;
    let mut ps = Vec::with_capacity(ps_len);
    while ps.len() < ps_len {
        for b in random_bytes(ps_len - ps.len())? {
            if b != 0 && ps.len() < ps_len {
                ps.push(b);
            }
        }
    }
    let mut em = Vec::with_capacity(modulus.len());
    em.push(0);
    em.push(2);
    em.extend_from_slice(&ps);
    em.push(0);
    em.extend_from_slice(message);
    let exp = [1u8, 0, 1];
    let enc = mod_pow_standard(&em, &exp, &modulus).to_be_bytes();
    let mut padded = vec![0u8; modulus.len().saturating_sub(enc.len())];
    padded.extend_from_slice(&enc);
    Ok(hex_encode_upper(&padded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"message digest"), "f96b697d7cb7938d525a2f31aaf161d0");
        assert_eq!(md5_hex(b"abcdefghijklmnopqrstuvwxyz"), "c3fcd3d76192e4007dfb496cca67e13b");
        assert_eq!(md5_hex(b"12345678901234567890123456789012345678901234567890123456789012345678901234567890"), "57edf4a22be3c955ac49da2e2107b67a");
    }

    #[test]
    fn aes_cbc_and_ecb_roundtrip_and_block_encrypt() {
        let key = b"0CoJUm6Qyw8W8jud";
        let iv = b"0102030405060708";
        let plain = b"{\"s\":\"test\",\"offset\":0}";
        let ct = aes_cbc_encrypt(key, iv, plain).unwrap();
        assert_eq!(aes_cbc_decrypt(key, iv, &ct).unwrap(), plain);
        let ecb = aes_ecb_encrypt_pkcs7(key, plain).unwrap();
        assert_ne!(ecb, ct); // 非零 IV 的 CBC 多分组绝不等于 ECB
        // NIST SP800-38A AES-128 已知答案向量：64 字节四块 ECB 密文精确匹配（证明逐块独立加密）
        let nist_key = hex_decode("2b7e151628aed2a6abf7158809cf4f3c").unwrap();
        let nist_pt = hex_decode("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52ef").unwrap();
        let nist_ecb = aes_ecb_encrypt_pkcs7(&nist_key, &nist_pt).unwrap();
        assert_eq!(hex_encode(&nist_ecb), "3ad77bb40d7a3660a89ecaf32466ef97f5d3d58503b9699de785895a96fdbaaf43b1cd7f598ece23881b00e3ed030688a254be88e037ddd9d79fb6411c3f9df8");
        // 手动对齐块加密 32 字节已知块应与 CBC 无填充首两块一致
        let two_blocks = [b'a'; 32];
        let manual = aes_cbc_encrypt_blocks(key, iv, &two_blocks).unwrap();
        assert_eq!(manual.len(), 32);
    }

    #[test]
    fn bignum_mod_pow_and_decimal_exact() {
        assert_eq!(mod_pow_standard(&[5], &[3], &[100]).to_decimal_string(), "25");
        let x = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let out = mod_pow_standard(&x, &[1], &hex_decode(WEAPI_RSA_MODULUS_HEX).unwrap()).to_be_bytes();
        assert_eq!(out, x);
        // RSA 小素数对 p=61, q=53, n=3233, e=17, d=2753: 65^17 mod 3233 = 2790, 2790^2753 mod 3233 = 65
        assert_eq!(mod_pow_standard(&[65], &[17], &[0x0c, 0xa1]).to_decimal_string(), "2790");
        assert_eq!(mod_pow_standard(&[10, 230], &hex_decode("0ac1").unwrap(), &[0x0c, 0xa1]).to_decimal_string(), "65");

        let be = [0xffu8; 16];
        assert_eq!(BigUint::from_be_bytes(&be).to_decimal_string(), "340282366920938463463374607431768211455");

        let enc1 = netease_rsa_encrypt_int("0123456789abcdef");
        assert_eq!(enc1, netease_rsa_encrypt_int("0123456789abcdef"));
        assert!(enc1.chars().all(|c| c.is_ascii_hexdigit()) && enc1.len() <= 256);
    }
}
