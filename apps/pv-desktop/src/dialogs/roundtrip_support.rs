/// 浮点比较容差（mm/%/°），容忍 `from_* → 提交 → 再反建` 的往返浮点误差
pub(super) const F64_TOL: f64 = 1e-6;

/// 差异清单工具：为空即往返无损
pub(super) type Diffs = Vec<String>;

pub(super) fn feq(a: f64, b: f64) -> bool {
    (a - b).abs() <= F64_TOL.max(a.abs() * F64_TOL)
}

pub(super) fn f64_diff(name: &str, a: f64, b: f64, diffs: &mut Diffs) {
    if !feq(a, b) {
        diffs.push(format!("{name}: {a} ≠ {b}"));
    }
}

pub(super) fn eq_diff<T: PartialEq + std::fmt::Debug>(name: &str, a: &T, b: &T, diffs: &mut Diffs) {
    if a != b {
        diffs.push(format!("{name}: {a:?} ≠ {b:?}"));
    }
}
