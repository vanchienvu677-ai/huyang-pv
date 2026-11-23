//! 跨层共享的 fail-safe 策略单一权威实现。
//!
//! 背景：《优化方向》方向三——hazard 分组、CSV 转义等策略此前在 pv-calc 与 pv-desktop
//! 存在多份逐字副本，调用方可自行取值绕开。收敛到 pv-model（L1，可被 L2+ 全层依赖，
//! 分层合规）后，全仓只允许此一处定义（验收口径：`rg "fn csv_escape"` = 1 处）。

/// CSV 单元格转义（公式注入防护 + RFC4180 引号转义）
///
/// - 以 `=` / `+` / `@` / Tab / CR 开头，或以 `-` 开头且不可解析为数值的文本，
///   前置单引号 `'` 中和 Excel/WPS 公式注入（对齐 OWASP CSV Injection 建议）；
/// - 含 `,` `"` `\n` `\r` 时整体双引号包裹，内部 `"` 翻倍。
#[must_use]
pub fn csv_escape(field: &str) -> String {
    let starts_formula = match field.as_bytes().first() {
        Some(b'=' | b'+' | b'@' | b'\t' | b'\r') => true,
        Some(b'-') => field.len() > 1 && field.trim().parse::<f64>().is_err(),
        _ => false,
    };
    let safe: std::borrow::Cow<'_, str> = if starts_formula {
        std::borrow::Cow::Owned(format!("'{field}"))
    } else {
        std::borrow::Cow::Borrowed(field)
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe.into_owned()
    }
}
