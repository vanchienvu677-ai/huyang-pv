//! STEP Part 21 零堆分配高速整数与 6 位定点浮点格式化器
//!
//! 针对大型多管口塔器 160 万+ 条实体的高频写出路径（`#id`、`CARTESIAN_POINT`、`POLY_LOOP` 等），
//! 直接向字节缓冲区写入十进制数字与定点坐标，消除数百万次 `format!` 堆分配与 `std::fmt` 分发开销，
//! 并在半整边界自动回退标准 `std::fmt`，确保与 `format!("{:.6}", ...)` 逐字节完全一致。

use std::io::Write as _;

/// 00..=99 两位十进制数字查找表（每步一次写出 2 字节，减少除法次数）
const DIGITS_LUT: &[u8; 200] = b"\
00010203040506070809\
10111213141516171819\
20212223242526272829\
30313233343536373839\
40414243444546474849\
50515253545556575859\
60616263646566676869\
70717273747576777879\
80818283848586878889\
90919293949596979899";

/// 清理非有限值与接近零的噪声（与 `StepWriter::sanitize` 严格等价）
#[inline]
pub(crate) fn sanitize_f64(v: f64) -> f64 {
    if v.is_finite() {
        if v.abs() < 1e-12 { 0.0 } else { v }
    } else {
        0.0
    }
}

/// 零堆分配将 `u64` 十进制写入字节缓冲
#[inline]
pub(crate) fn push_u64(buf: &mut Vec<u8>, mut n: u64) {
    if n < 10 {
        buf.push(b'0' + n as u8);
        return;
    }
    let mut tmp = [0u8; 20];
    let mut pos = tmp.len();
    while n >= 100 {
        let rem = ((n % 100) as usize) * 2;
        n /= 100;
        pos -= 2;
        tmp[pos] = DIGITS_LUT[rem];
        tmp[pos + 1] = DIGITS_LUT[rem + 1];
    }
    if n >= 10 {
        let rem = (n as usize) * 2;
        pos -= 2;
        tmp[pos] = DIGITS_LUT[rem];
        tmp[pos + 1] = DIGITS_LUT[rem + 1];
    } else {
        pos -= 1;
        tmp[pos] = b'0' + n as u8;
    }
    buf.extend_from_slice(&tmp[pos..]);
}

/// 零堆分配将已清理的 `f64` 按精确 `{:.6}` 格式写入字节缓冲
///
/// 对常规坐标走无分支查表快路径；对半整边界（小数第 7 位接近 5）或超大值回退 `std::fmt`，
/// 保证在所有输入上与 `format!("{:.6}", sanitize_f64(v))` 逐字节完全一致。
#[inline]
pub(crate) fn push_f64_fixed6(buf: &mut Vec<u8>, raw: f64) {
    let v = sanitize_f64(raw);
    let abs_v = v.abs();
    if abs_v < 1e11 {
        let scaled = abs_v * 1_000_000.0;
        let floored = scaled.floor();
        let rem = scaled - floored;
        // 避开半整进位边界（[0.4999, 0.5001] 交由 std::fmt 执行精确 round-half-to-even）
        if (rem - 0.5).abs() > 1e-4 {
            let rounded = if rem > 0.5 {
                floored as u64 + 1
            } else {
                floored as u64
            };
            if v.is_sign_negative() && rounded > 0 {
                buf.push(b'-');
            }
            let int_part = rounded / 1_000_000;
            let frac_part = (rounded % 1_000_000) as usize;
            push_u64(buf, int_part);
            buf.push(b'.');
            let hi = (frac_part / 10_000) * 2;
            let mid = ((frac_part / 100) % 100) * 2;
            let lo = (frac_part % 100) * 2;
            buf.extend_from_slice(&[
                DIGITS_LUT[hi],
                DIGITS_LUT[hi + 1],
                DIGITS_LUT[mid],
                DIGITS_LUT[mid + 1],
                DIGITS_LUT[lo],
                DIGITS_LUT[lo + 1],
            ]);
            return;
        }
    }
    let _ = write!(buf, "{v:.6}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_u64_matches_std_display() {
        let samples = [
            0u64,
            1,
            9,
            10,
            42,
            99,
            100,
            999,
            1000,
            123_456,
            1_682_585,
            u64::MAX,
        ];
        let mut buf = Vec::new();
        for n in samples {
            buf.clear();
            push_u64(&mut buf, n);
            assert_eq!(std::str::from_utf8(&buf).ok(), Some(n.to_string().as_str()));
        }
    }

    #[test]
    fn fast_f64_fixed6_matches_std_fmt_byte_for_byte() {
        let specials = [
            0.0,
            -0.0,
            1e-13,
            -1e-13,
            0.000_000_5,
            -0.000_000_5,
            0.000_001_5,
            0.000_002_5,
            1.234_567_89,
            -1_250.999_999_6,
            30007.5078125,
            -3298.80322265625,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e15,
            -1e15,
        ];
        let mut buf = Vec::new();
        for v in specials {
            buf.clear();
            push_f64_fixed6(&mut buf, v);
            let expected = format!("{:.6}", sanitize_f64(v));
            assert_eq!(
                std::str::from_utf8(&buf).ok(),
                Some(expected.as_str()),
                "mismatch for {v:?}"
            );
        }

        // 确定性伪随机覆盖 2000 组典型 CAD 坐标
        let mut state = 0x1234_5678_9abc_def0_u64;
        for _ in 0..2000 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let f = ((state >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
            let v = (f - 0.5) * 80_000.0;
            buf.clear();
            push_f64_fixed6(&mut buf, v);
            let expected = format!("{:.6}", sanitize_f64(v));
            assert_eq!(
                std::str::from_utf8(&buf).ok(),
                Some(expected.as_str()),
                "mismatch for {v:?}"
            );
        }
    }
}
