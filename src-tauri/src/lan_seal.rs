//! 局域网传输内容加密（PP1 信封）。
//!
//! 背景：局域网互传走的是 `http://` 明文，配对令牌只挡「未配对设备」，
//! 挡不住同一 Wi-Fi 里抓包的人 —— 而这条链路上跑的恰好是照片、验证码、口令这类最敏感的内容。
//!
//! 手机网页跑在非安全上下文（`http://192.168.x.x`），拿不到 WebCrypto，
//! 所以两端共用的原语只能选「纯 JS 也能实现、且有标准测试向量」的那一套：
//! 以 SHA-256 构造计数器流（PRF）做加密，HMAC-SHA256 做完整性，Encrypt-then-MAC。
//!
//! 信封格式：`nonce(12B) || ciphertext || tag(16B)`。
//! 密钥由配对令牌派生，令牌是 uuid v4（128 bit 随机），本身已是高强度秘密。

use sha2::{Digest, Sha256};

pub(crate) const NONCE_LEN: usize = 12;
pub(crate) const TAG_LEN: usize = 16;

/// 由配对令牌派生的两把子密钥：一把出流，一把验签。
#[derive(Clone)]
pub(crate) struct LanKeys {
    ct: [u8; 32],
    mac: [u8; 32],
}

impl LanKeys {
    /// 信封识别：长度下界。用于区分「已加密」与「旧页面发来的明文」。
    pub(crate) fn looks_sealed(blob: &[u8]) -> bool {
        blob.len() >= NONCE_LEN + TAG_LEN
    }
}

/// HMAC-SHA256，按需拼接多段消息，避免为拼接额外分配。
fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        block[..32].copy_from_slice(&digest);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for (slot, k) in ipad.iter_mut().zip(block.iter()) {
        *slot ^= *k;
    }
    for (slot, k) in opad.iter_mut().zip(block.iter()) {
        *slot ^= *k;
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    for part in parts {
        inner.update(part);
    }
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let digest = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// 计数器流加解密（同一函数即可加可解）：块 = SHA256(key || "|pp-ctr|" || nonce || counter_be32)。
fn keystream_xor(key: &[u8; 32], nonce: &[u8], data: &mut [u8]) {
    let mut counter: u32 = 0;
    let mut offset = 0usize;
    while offset < data.len() {
        let mut hasher = Sha256::new();
        hasher.update(key);
        hasher.update(b"|pp-ctr|");
        hasher.update(nonce);
        hasher.update(counter.to_be_bytes());
        let block = hasher.finalize();
        let take = std::cmp::min(block.len(), data.len() - offset);
        for (dst, src) in data[offset..offset + take].iter_mut().zip(block.iter()) {
            *dst ^= *src;
        }
        offset += take;
        counter = counter.wrapping_add(1);
    }
}

/// 常量时间比较，避免按字节提前返回。
fn eq_ct(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 配对令牌 → 两把子密钥。
pub(crate) fn derive(token: &str) -> LanKeys {
    let secret = token.as_bytes();
    LanKeys {
        ct: hmac_sha256(secret, &[b"pp-lan-ct-v1"]),
        mac: hmac_sha256(secret, &[b"pp-lan-mac-v1"]),
    }
}

/// 明文 → 信封。
pub(crate) fn seal(keys: &LanKeys, plain: &[u8]) -> Vec<u8> {
    let nonce_uuid = uuid::Uuid::new_v4();
    let nonce = &nonce_uuid.as_bytes()[..NONCE_LEN];
    let mut body = plain.to_vec();
    keystream_xor(&keys.ct, nonce, &mut body);
    let tag = hmac_sha256(&keys.mac, &[nonce, &body]);
    let mut out = Vec::with_capacity(NONCE_LEN + body.len() + TAG_LEN);
    out.extend_from_slice(nonce);
    out.extend_from_slice(&body);
    out.extend_from_slice(&tag[..TAG_LEN]);
    out
}

/// 信封 → 明文；验签失败一律拒绝。
pub(crate) fn open(keys: &LanKeys, blob: &[u8]) -> Result<Vec<u8>, String> {
    if blob.len() < NONCE_LEN + TAG_LEN {
        return Err("密文长度不足".to_string());
    }
    let (nonce, rest) = blob.split_at(NONCE_LEN);
    let (body, tag) = rest.split_at(rest.len() - TAG_LEN);
    let expect = hmac_sha256(&keys.mac, &[nonce, body]);
    if !eq_ct(&expect[..TAG_LEN], tag) {
        return Err("密文校验失败：可能是旧页面或令牌已更换".to_string());
    }
    let mut plain = body.to_vec();
    keystream_xor(&keys.ct, nonce, &mut plain);
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn hmac_matches_rfc4231_case2() {
        // RFC 4231 Test Case 2：key="Jefe", data="what do ya want for nothing?"
        let got = hmac_sha256(b"Jefe", &[b"what do ya want for nothing?"]);
        assert_eq!(
            hex(&got),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn matches_web_js_and_python_vectors() {
        // 与手机网页（index.html 内联纯 JS）和独立 Python 实现三方对齐的固定向量：
        // token=0123...cdef, nonce=00..0b, 明文 "hello lan 你好"。
        // 任何一侧改动算法而没同步，这条会先红。
        let keys = derive("0123456789abcdef0123456789abcdef");
        assert_eq!(
            hex(&keys.ct),
            "5a13ab5d47d1e0d663ea0a91390b37de8999ee2553edc30daac315e465322bd2"
        );
        assert_eq!(
            hex(&keys.mac),
            "a019d45b79d13f15c17c0d4b8d6b579108a6812e0d84fb86b7423740f06cc40a"
        );
        let nonce: Vec<u8> = (0..12u8).collect();
        let mut body = "hello lan 你好".as_bytes().to_vec();
        keystream_xor(&keys.ct, &nonce, &mut body);
        assert_eq!(hex(&body), "57a96e9f95799e1f51d891b5bd2a3230");
        let tag = hmac_sha256(&keys.mac, &[&nonce, &body]);
        assert_eq!(hex(&tag[..TAG_LEN]), "03d1c90bbd4f911c0125c8a4190f80b1");
    }

    #[test]
    fn seal_open_roundtrip() {
        let keys = derive("0123456789abcdef0123456789abcdef");
        let plain = "手机拍的照片说明：验证码 834291".as_bytes();
        let sealed = seal(&keys, plain);
        assert_eq!(sealed.len(), plain.len() + NONCE_LEN + TAG_LEN);
        assert_ne!(&sealed[NONCE_LEN..NONCE_LEN + plain.len()], plain);
        assert_eq!(open(&keys, &sealed).unwrap(), plain);
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let keys = derive("token-a");
        let mut sealed = seal(&keys, b"hello lan");
        let last = sealed.len() - 1 - TAG_LEN;
        sealed[last] ^= 0x01;
        assert!(open(&keys, &sealed).is_err());
    }

    #[test]
    fn wrong_token_cannot_open() {
        let sealed = seal(&derive("token-a"), b"secret");
        assert!(open(&derive("token-b"), &sealed).is_err());
    }

    #[test]
    fn empty_payload_still_has_envelope() {
        let keys = derive("token");
        let sealed = seal(&keys, b"");
        assert_eq!(sealed.len(), NONCE_LEN + TAG_LEN);
        assert_eq!(open(&keys, &sealed).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn large_payload_crosses_many_blocks() {
        let keys = derive("token");
        let plain: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let sealed = seal(&keys, &plain);
        assert_eq!(open(&keys, &sealed).unwrap(), plain);
    }
}
