//! CSV 公式注入防护单一权威实现的行为契约（自 pv-calc/pv-desktop 三份逐字副本收敛而来）。
use pv_model::policy::csv_escape;

#[test]
fn formula_prefixes_are_neutralized() {
    assert_eq!(csv_escape("=SUM(A1)"), "'=SUM(A1)");
    assert_eq!(csv_escape("+1|cmd"), "'+1|cmd");
    assert_eq!(csv_escape("@evil"), "'@evil");
    assert_eq!(csv_escape("\ttab"), "'\ttab");
    // 含 CR 的字段同时触发引号包裹（RFC4180）
    assert_eq!(csv_escape("\rcr"), "\"'\rcr\"");
    // 负数不是公式注入（可被 parse::<f64> 解析），保持原样
    assert_eq!(csv_escape("-5"), "-5");
    assert_eq!(csv_escape("-3.14"), "-3.14");
    // 非数值负号开头仍按公式注入处理
    assert_eq!(csv_escape("-abc"), "'-abc");
    assert_eq!(csv_escape("-"), "-");
}

#[test]
fn quoting_and_escaping_preserved() {
    assert_eq!(csv_escape("含,逗号"), "\"含,逗号\"");
    assert_eq!(csv_escape("含\"引号"), "\"含\"\"引号\"");
    assert_eq!(csv_escape("含\n换行"), "\"含\n换行\"");
    // 注入前缀 + 特殊字符：先加单引号，再整体双引号包裹
    assert_eq!(csv_escape("=a,b"), "\"'=a,b\"");
    // 普通文本原样
    assert_eq!(csv_escape("Q345R 筒体"), "Q345R 筒体");
    assert_eq!(csv_escape(""), "");
}
