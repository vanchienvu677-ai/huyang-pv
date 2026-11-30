//! L0 纯文本转义工具单一真源
//!
//! 供计算书、报价单、BOM、CAPP、离线交付包等 HTML 生成方共用，
//! 避免各 crate 各写一份实现导致转义口径漂移。

/// HTML 文本转义（覆盖 `& < > " '` 五个字符，含属性上下文所需的单引号）。
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// JS 字符串字面量转义（嵌入 `<script>` 内 JSON 字符串值时使用）。
///
/// 除常规引号/反斜杠外，还拦截 `</script>` 逃逸向量（`<` `>`）、换行/回车、
/// 其余 C0 控制字符与 U+2028/U+2029 行终止符，防止载荷跨出字符串或 script 块。
#[must_use]
pub fn escape_js(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '\n' => out.push(' '),
            '\r' => {}
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{escape_html, escape_js};

    #[test]
    fn escape_html_covers_five_entities() {
        assert_eq!(
            escape_html(r#"<a href='x'>&"#),
            "&lt;a href=&#39;x&#39;&gt;&amp;"
        );
    }

    #[test]
    fn escape_js_neutralizes_control_chars_and_line_separators() {
        let input = "<\"\u{0001}a\nb\u{2028}\u{2029}c\\'";
        assert_eq!(
            escape_js(input),
            "\\u003c\\\"\\u0001a b\\u2028\\u2029c\\\\\\'"
        );
    }
}
