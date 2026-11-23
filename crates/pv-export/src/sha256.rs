//! 最小化 SHA-256（FIPS 180-4）实现
//!
//! # 为什么内联而不引 `sha2`
//!
//! SEC-28 的存证哈希用于**设计修改追溯日志的防篡改校验**，属于完整性校验而非口令学场景。
//! 内联实现的理由：
//!
//! 1. **零供应链面**：本工作区存在并发编辑，引入 `sha2` 会同时改动 `Cargo.toml` 与
//!    `Cargo.lock`，极易与并行会话产生锁冲突；
//! 2. **可验证**：算法仅约 130 行，且本模块附带 FIPS 180-4 / NIST CAVP 标准测试向量
//!    的已知答案测试（KAT），正确性可被独立复核；
//! 3. `sha2` 已在本机 registry 缓存中，若未来需要更强保证可直接替换，接口不变。
//!
//! # 实现要点
//!
//! * 64 轮压缩函数，`K[0..64]` 为前 64 个素数的立方根小数部分；
//! * 初始哈希值 `H[0..8]` 为前 8 个素数的平方根小数部分；
//! * 消息填充：追加 `0x80`，补 `0x00` 至长度 ≡ 56 (mod 64)，末 8 字节为**比特**长度大端。

/// SHA-256 初始哈希值（前 8 个素数平方根的小数部分，取前 32 位）
const H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// SHA-256 每轮常数（前 64 个素数立方根的小数部分，取前 32 位）
const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// 计算输入数据的 SHA-256 摘要，返回 32 字节。
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = H0;

    // 预处理：填充至 512 比特（64 字节）整数倍，末 8 字节装入比特长度
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    // 逐 64 字节分块压缩
    // clippy 1.100 起 chunks_exact(常量) 建议改用 as_chunks::<N>().0
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        let (mut e, mut f, mut g, mut hh) = (h[4], h[5], h[6], h[7]);

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// 计算 SHA-256 并返回小写十六进制字符串（64 字符）。
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256(data);
    let mut s = String::with_capacity(64);
    for byte in digest {
        s.push(char::from_digit((byte >> 4) as u32, 16).unwrap_or('0'));
        s.push(char::from_digit((byte & 0x0f) as u32, 16).unwrap_or('0'));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NIST FIPS 180-4 / CAVP 标准测试向量（已知答案测试）
    ///
    /// 来源：FIPS PUB 180-4 附录 B.1~B.3 与 NIST SHA-256 CAVP 短消息集。
    /// 任一向量不符即说明压缩函数、消息调度或填充逻辑有误。
    #[test]
    fn sha256_matches_nist_known_answer_vectors() {
        // B.1 空消息
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        // B.2 "abc"
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // B.3 56 字节消息（恰好触及"长度 ≡ 56 (mod 64) 需再加一整块"的填充边界）
        assert_eq!(
            sha256_hex(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            ),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 1,000,000 个 'a'（FIPS 180-4 附录 B.5 长消息向量，压缩函数压力测试）
        let million_a = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256_hex(&million_a),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    /// 跨块边界：验证消息调度在 >55 字节时的多分块行为
    #[test]
    fn sha256_handles_multi_block_messages() {
        // 恰好 56 字节：填充后需追加第二个块
        let m56 = vec![b'x'; 56];
        assert_eq!(sha256(&m56).len(), 32);
        // 与标准库无关的自洽性：相同输入必须得到相同输出
        assert_eq!(sha256(&m56), sha256(&m56));
        // 单比特差异必须雪崩（不同摘要）
        let mut flipped = m56.clone();
        flipped[0] = b'y';
        assert_ne!(sha256(&m56), sha256(&flipped));
    }

    /// 长度扩展边界：0、1、55、56、57、63、64、65 字节的填充逻辑
    #[test]
    fn sha256_padding_boundaries_are_stable() {
        for len in [0usize, 1, 54, 55, 56, 57, 63, 64, 65, 119, 120] {
            let data = vec![b'p'; len];
            let d1 = sha256(&data);
            assert_eq!(d1.len(), 32, "len={len} 摘要长度应恒为 32");
            assert_eq!(d1, sha256(&data), "len={len} 应确定性");
            // 十六进制表示必须恒为 64 字符且全为小写十六进制
            let hex = sha256_hex(&data);
            assert_eq!(hex.len(), 64, "len={len} 十六进制长度应为 64");
            assert!(
                hex.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                "len={len} 应为小写十六进制"
            );
        }
    }
}
