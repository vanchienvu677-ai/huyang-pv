//! 换热管孔位标签与坐标 CSV 导出（自 tube_layout_dialog.rs 迁出，口径零变更）

use super::*;

/// 孔位类型文字（导出 CSV 与坐标表共用口径）
pub(crate) fn tube_hole_tag(
    idx: usize,
    tc: &pv_kernel::heat_exchanger::TubeCenter,
    disabled: &BTreeSet<usize>,
    tie_rods: &BTreeSet<usize>,
    is_center_excl: &dyn Fn(f32, f32) -> bool,
) -> &'static str {
    if is_center_excl(tc.x_mm, tc.y_mm) {
        "禁布"
    } else if disabled.contains(&idx) {
        "已删"
    } else if tie_rods.contains(&idx) {
        "拉杆"
    } else {
        "管"
    }
}

/// 导出换热管坐标 CSV（UTF-8 BOM，便于 Excel 直接打开）：序号, X(mm), Y(mm), R(mm), 类型
pub(crate) fn tube_layout_to_csv(
    tubes: &[pv_kernel::heat_exchanger::TubeCenter],
    disabled: &BTreeSet<usize>,
    tie_rods: &BTreeSet<usize>,
    is_center_excl: &dyn Fn(f32, f32) -> bool,
) -> String {
    let mut out = String::from("\u{feff}序号,X(mm),Y(mm),R(mm),类型\n");
    for (i, tc) in tubes.iter().enumerate() {
        let r = f64::from(tc.x_mm).hypot(f64::from(tc.y_mm));
        out.push_str(&format!(
            "{},{:.2},{:.2},{:.2},{}\n",
            i + 1,
            tc.x_mm,
            tc.y_mm,
            r,
            tube_hole_tag(i, tc, disabled, tie_rods, is_center_excl)
        ));
    }
    out
}
