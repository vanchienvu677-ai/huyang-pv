//! ISO 10303-21 STEP 中文 `\X2\...\X0\` UTF-16BE 编码与解码器
//!
//! 规则：
//! - ASCII 可打印字符（0x20..=0x7E）直出，其中 `'` 转义为 `''`，`\` 转义为 `\\`；
//! - 非 ASCII 字符（含全部中文汉字、Φ、×、℃、° 等）编码为 UTF-16BE 大写十六进制，
//!   相邻非 ASCII 字符合并包裹于同一 `\X2\...\X0\` 块内以压缩体积。

use crate::error::ExportError;
use std::fmt::Write as _;

/// 将 UTF-8 字符串编码为 ISO 10303-21 Part 21 字符串字面量内容（不含外层单引号）
#[must_use]
pub fn encode_step_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    let mut in_x2 = false;

    for ch in input.chars() {
        if ch.is_ascii() && (' '..='~').contains(&ch) {
            if in_x2 {
                out.push_str("\\X0\\");
                in_x2 = false;
            }
            match ch {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(ch),
            }
        } else if ch == '\n' || ch == '\r' || ch == '\t' {
            if in_x2 {
                out.push_str("\\X0\\");
                in_x2 = false;
            }
            out.push(' ');
        } else {
            if !in_x2 {
                out.push_str("\\X2\\");
                in_x2 = true;
            }
            let mut buf = [0_u16; 2];
            for &unit in ch.encode_utf16(&mut buf).iter() {
                let _ = write!(out, "{unit:04X}");
            }
        }
    }

    if in_x2 {
        out.push_str("\\X0\\");
    }
    out
}

/// 生成带单引号包裹的 STEP Part 21 字符串字面量
#[must_use]
pub fn quote_step_string(input: &str) -> String {
    format!("'{}'", encode_step_string(input))
}

/// 解码 ISO 10303-21 Part 21 字符串内容（支持 `\X2\...\X0\`、`''` 与 `\\`）
pub fn decode_step_string(encoded: &str) -> Result<String, ExportError> {
    let mut out = String::with_capacity(encoded.len());
    let bytes = encoded.as_bytes();
    let mut i = 0_usize;

    while i < bytes.len() {
        if bytes[i] == b'\'' && i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
            out.push('\'');
            i += 2;
            continue;
        }
        if bytes[i] == b'\\' {
            if encoded[i..].starts_with("\\X2\\") {
                i += 4;
                let rest = &encoded[i..];
                let Some(end_rel) = rest.find("\\X0\\") else {
                    return Err(ExportError::EncodingFallback(
                        "STEP \\X2\\ 块缺少闭合 \\X0\\ 标记".to_string(),
                    ));
                };
                let hex_str = &rest[..end_rel];
                if !hex_str.len().is_multiple_of(4) {
                    return Err(ExportError::EncodingFallback(format!(
                        "STEP \\X2\\ 十六进制长度非 4 的倍数: {hex_str}"
                    )));
                }
                let mut units = Vec::with_capacity(hex_str.len() / 4);
                let mut j = 0_usize;
                while j < hex_str.len() {
                    let chunk = &hex_str[j..j + 4];
                    let val = u16::from_str_radix(chunk, 16).map_err(|_| {
                        ExportError::EncodingFallback(format!(
                            "STEP \\X2\\ 含非法十六进制码元: {chunk}"
                        ))
                    })?;
                    units.push(val);
                    j += 4;
                }
                let decoded = String::from_utf16(&units).map_err(|_| {
                    ExportError::EncodingFallback("STEP \\X2\\ 含非法 UTF-16 代理对".to_string())
                })?;
                out.push_str(&decoded);
                i += end_rel + 4;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                out.push('\\');
                i += 2;
                continue;
            }
        }
        let Some(ch) = encoded[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_x2_encoding_matches_design_spec_and_roundtrips() -> Result<(), ExportError> {
        let raw = "筒体1 Φ1200×14";
        let enc = encode_step_string(raw);
        assert_eq!(
            enc,
            "\\X2\\7B524F53\\X0\\1 \\X2\\03A6\\X0\\1200\\X2\\00D7\\X0\\14"
        );
        assert_eq!(decode_step_string(&enc)?, raw);

        let tricky = "3E-128 釜式重沸器 'A'\\B 260℃ 90°";
        let enc2 = encode_step_string(tricky);
        assert_eq!(decode_step_string(&enc2)?, tricky);
        Ok(())
    }
}
