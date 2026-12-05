//! TSG 21-2016 附件 A 图 A-1/A-2 分界折线（全仓单一真源）。
//!
//! 溯源：官方 PDF（含 2021 年第 1 号修改单）附件 A 第 101 页 400dpi 渲染读图，
//! 粗边界线端点与斜段走向程序化提取（2026-11-30 数字化定版）。
//! 实测折点与「相邻分界段精确交点」最大偏差 ≤9%（手绘图允差内），
//! 折点取段交点精确值：图 A-1 = 5 / 31.25 / 625 / 10⁴ m³，
//! 图 A-2 = 50 / 312.5 / 3125 / 5×10⁴ m³。
//! 规则依据 A1.3.5(1)：坐标点位于分类线上时按较高类别划分。
//! 禁止用 pV 乘积阈值套判定——2026-11-07 中泰高沸塔 0.7 MPa×100 m³
//! 误判Ⅲ类（pV=70≥50 旧口径）的教训即源于此。

/// 图 A-1（第一组介质）Ⅲ/Ⅱ 分界压力 p_b(V)：线上及以上为第Ⅲ类（图 A-1 无Ⅰ类区）。
#[must_use]
pub fn chart_a1_boundary_iii_mpa(v_m3: f64) -> f64 {
    if !(v_m3.is_finite() && v_m3 >= 0.0) {
        return f64::NAN; // 非法输入不参与比较，划类入口按「无法划类」兜底（审计 P1 修正，2026-12-04）
    }
    if v_m3 < 5.0 {
        10.0 // p=10 水平段
    } else if v_m3 < 31.25 {
        50.0 / v_m3 // pV=50 斜段
    } else if v_m3 < 625.0 {
        1.6 // p=1.6 水平段
    } else if v_m3 < 10_000.0 {
        1000.0 / v_m3 // pV=10³ 斜段
    } else {
        0.1 // p=0.1 适用范围底线段（V≥10⁴ 后划类范围内全部为Ⅲ）
    }
}

/// 图 A-1 第一组介质在 (p, V) 处的类别名（非法输入返回「无法划类」，不静默归类）
#[must_use]
pub fn category_group1_name(p_mpa: f64, v_m3: f64) -> &'static str {
    if !p_mpa.is_finite() || !v_m3.is_finite() || p_mpa < 0.0 || v_m3 < 0.0 {
        return "无法划类";
    }
    if p_mpa >= chart_a1_boundary_iii_mpa(v_m3) {
        "第Ⅲ类"
    } else {
        "第Ⅱ类"
    }
}

/// 图 A-2（第二组介质）Ⅱ/Ⅲ 分界压力 p_b(V)：线上及以上为第Ⅲ类。
#[must_use]
pub fn chart_a2_boundary_iii_mpa(v_m3: f64) -> f64 {
    if !(v_m3.is_finite() && v_m3 >= 0.0) {
        return f64::NAN;
    }
    if v_m3 < 50.0 {
        10.0
    } else if v_m3 < 312.5 {
        500.0 / v_m3
    } else if v_m3 < 3125.0 {
        1.6
    } else if v_m3 < 50_000.0 {
        5000.0 / v_m3
    } else {
        0.1
    }
}

/// 图 A-2 Ⅰ/Ⅱ 分界压力 p_b(V)：线上为第Ⅱ类（就高），线下为第Ⅰ类。
/// 注意：Ⅱ 类区仅在 V ≤ 312.5 m³ 存在——V≥312.5 后两条分界在 p=1.6/pV=5000 段重合。
#[must_use]
pub fn chart_a2_boundary_ii_mpa(v_m3: f64) -> f64 {
    if !(v_m3.is_finite() && v_m3 >= 0.0) {
        return f64::NAN;
    }
    if v_m3 < 3125.0 {
        1.6
    } else if v_m3 < 50_000.0 {
        5000.0 / v_m3
    } else {
        0.1
    }
}

/// 图 A-2 第二组介质在 (p, V) 处的类别名
#[must_use]
pub fn category_group2_name(p_mpa: f64, v_m3: f64) -> &'static str {
    if !p_mpa.is_finite() || !v_m3.is_finite() || p_mpa < 0.0 || v_m3 < 0.0 {
        return "无法划类";
    }
    if p_mpa >= chart_a2_boundary_iii_mpa(v_m3) {
        "第Ⅲ类"
    } else if p_mpa >= chart_a2_boundary_ii_mpa(v_m3) {
        "第Ⅱ类"
    } else {
        "第Ⅰ类"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_boundary_anchors_and_segments() {
        // 自检锚点（2026-11-07 用户查图定案）
        assert_eq!(category_group1_name(0.7, 100.0), "第Ⅱ类"); // 中泰高沸塔教训用例
        assert_eq!(category_group1_name(1.77, 100.0), "第Ⅲ类"); // LPG 球罐
        assert_eq!(category_group1_name(2.16, 120.0), "第Ⅲ类"); // 液氨储罐
        assert_eq!(category_group1_name(0.8, 10.0), "第Ⅱ类"); // 天然气缓冲罐（pV=8<50）

        // 折点与线上就高
        assert_eq!(category_group1_name(10.0, 4.0), "第Ⅲ类");
        assert_eq!(category_group1_name(9.99, 4.0), "第Ⅱ类");
        assert_eq!(category_group1_name(1.6, 31.25), "第Ⅲ类");
        assert_eq!(category_group1_name(0.2, 5000.0), "第Ⅲ类");
        assert_eq!(category_group2_name(10.0, 50.0), "第Ⅲ类");
        assert_eq!(category_group2_name(9.99, 50.0), "第Ⅱ类");
        assert_eq!(category_group2_name(1.6, 312.5), "第Ⅲ类");
        assert_eq!(category_group2_name(1.6, 100.0), "第Ⅱ类");
        // Ⅱ 类区 V≥312.5 收口
        assert_eq!(category_group2_name(1.5, 312.5), "第Ⅰ类");
        assert_eq!(category_group2_name(0.51, 10_000.0), "第Ⅲ类");
        assert_eq!(category_group2_name(0.49, 10_000.0), "第Ⅰ类");
        assert_eq!(category_group2_name(0.11, 60_000.0), "第Ⅲ类");
        // 常规空气储罐 0.8 MPa×10 m³（第二组）→ Ⅰ
        assert_eq!(category_group2_name(0.8, 10.0), "第Ⅰ类");
        // 非法输入不静默归类（审计 P1 修正，2026-12-04）
        assert_eq!(category_group1_name(f64::NAN, 100.0), "无法划类");
        assert_eq!(category_group1_name(0.7, f64::NEG_INFINITY), "无法划类");
        assert_eq!(category_group2_name(-0.5, 10.0), "无法划类");
    }
}
