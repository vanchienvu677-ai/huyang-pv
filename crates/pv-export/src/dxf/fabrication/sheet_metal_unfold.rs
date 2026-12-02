//! 高频钣金展开（fabrication）：正圆台 / 直偏心圆台 / 斜截圆柱 /
//! 偏心马鞍分支管 / 圆管斜交正锥台，输出素线族放样数据并生成展开图幅。
//!
//! 全部展开公式为纯 Rust 解析几何推导（注释内给出推导过程），
//! 不依赖任何外部软件数据；放样结果可直接绘入 `DrawingSheet` 并导出 DXF。

use crate::dxf::sheet::DrawingSheet;

/// 展开放样点（放样图坐标，mm）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnfoldPoint {
    /// 展开图横向坐标（弧长累计或弦长累计）
    pub x_mm: f64,
    /// 展开图纵向坐标（素线实长 / 高度）
    pub y_mm: f64,
}

/// 正圆台（同轴锥台）展开扇环参数
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConeUnfold {
    /// 展开扇环外半径（大端所在圆弧，mm）
    pub outer_radius_mm: f64,
    /// 展开扇环内半径（小端所在圆弧，mm）
    pub inner_radius_mm: f64,
    /// 扇心角（度；<360° 可整扇下料，≥360° 时须整圆并另出补料说明）
    pub sector_angle_deg: f64,
    /// 素线实长（母线，mm）
    pub slant_mm: f64,
}

/// 正圆台展开：素线实长 `L = sqrt((R1-R2)² + h²)`（勾股定理）；
/// 展开扇环半径按相似比缩放 `R̂ = R·L/(R1-R2)`（锥顶处半径收缩为零的
/// 完整圆锥展开半径）；扇心角 `θ = 2π·R1/R̂1`（大端圆周按展开半径折算弧角）。
#[must_use]
pub fn unfold_right_cone(r_large_mm: f64, r_small_mm: f64, height_mm: f64) -> Option<ConeUnfold> {
    if r_large_mm <= 0.0 || height_mm <= 0.0 || r_large_mm <= r_small_mm + 1e-9 {
        return None; // 参数不构成收缩锥台（大端须大于小端且高度为正）
    }
    let dr = r_large_mm - r_small_mm;
    let slant = (dr * dr + height_mm * height_mm).sqrt();
    let outer = r_large_mm * slant / dr;
    let inner = r_small_mm * slant / dr;
    let angle_rad = std::f64::consts::TAU * r_large_mm / outer;
    Some(ConeUnfold {
        outer_radius_mm: outer,
        inner_radius_mm: inner,
        sector_angle_deg: angle_rad.to_degrees(),
        slant_mm: slant,
    })
}

/// 直偏心圆台三角线法素线族放样：
/// 底圆与顶圆同相位 `n` 等分，第 `i` 条素线连接底圆点 `(R1cosφi, R1sinφi)`
/// 与顶圆点 `(R2cosφi + e, R2sinφi)`（顶圆沿 X 向偏心 `+e`，物理口径）。
/// 实现中 `dx` 取 `(R1-R2)·cosφi - e`，与解析式 `dx_解析 = (R2-R1)·cosφi + e`
/// 互为取负镜像（平方后实长不变），等价于以 `-e` 偏心、相位镜像 `φ→φ+π`
/// 的展开图——两镜像展开下料等价（评审 P3-2：注释符号与实现口径如实对应）。
/// 实长 `ℓi = sqrt(dx² + dy² + h²)`；放样横向按底圆相邻等分点弦长
/// `p = 2·R1·sin(π/n)` 逐段累计（三角线法拼合口径）。
#[must_use]
pub fn unfold_eccentric_cone_stub_lines(
    r_large_mm: f64,
    r_small_mm: f64,
    height_mm: f64,
    eccentric_mm: f64,
    sample_count: u32,
) -> Vec<UnfoldPoint> {
    let n = sample_count.max(8);
    let chord_step = 2.0 * r_large_mm * (std::f64::consts::PI / f64::from(n)).sin();
    let mut pts = Vec::with_capacity(usize::try_from(n).unwrap_or(1) + 1);
    let mut x_acc = 0.0_f64;
    for i in 0..=n {
        let phi = std::f64::consts::TAU * (i % n) as f64 / f64::from(n);
        let dx = (r_large_mm - r_small_mm) * phi.cos() - eccentric_mm;
        let dy = (r_large_mm - r_small_mm) * phi.sin();
        let slant = (dx * dx + dy * dy + height_mm * height_mm).sqrt();
        pts.push(UnfoldPoint {
            x_mm: x_acc,
            y_mm: slant,
        });
        x_acc += chord_step;
    }
    pts
}

/// 斜截圆柱放样：设轴线与端面夹角 `φ`（斜截角），斜截面沿周向的高度
/// `h(θ) = h0 + (D/2)·tanφ·cosθ`（θ=0 取最高点，推导：斜平面与圆周上
/// 点的高差 = 半径在该方向投影 × tanφ）；放样返回全周素线长度族
/// （整体平移保证非负），横向坐标为弧长 `x = R·θ`。
#[must_use]
pub fn unfold_mitered_cylinder(
    radius_mm: f64,
    base_height_mm: f64,
    miter_angle_deg: f64,
    sample_count: u32,
) -> Vec<UnfoldPoint> {
    let n = sample_count.max(8);
    let amp = radius_mm * miter_angle_deg.to_radians().tan();
    let h0 = (base_height_mm - amp.abs()).max(0.0);
    let mut pts = Vec::with_capacity(usize::try_from(n).unwrap_or(1) + 1);
    let arc_step = std::f64::consts::TAU * radius_mm / f64::from(n);
    let mut x_acc = 0.0_f64;
    for i in 0..=n {
        let theta = std::f64::consts::TAU * (i % n) as f64 / f64::from(n);
        let height = h0 + amp * theta.cos() + amp.abs(); // 平移保证非负
        pts.push(UnfoldPoint {
            x_mm: x_acc,
            y_mm: height,
        });
        x_acc += arc_step;
    }
    pts
}

/// 偏心马鞍（异径偏心正交分支管）支管素线族放样：
/// 主管半径 `R`、支管半径 `r`、偏心 `e`；交线上支管素线长由勾股定理
/// `ℓ(φ) = sqrt(R² - (e + r·cosφ)²)`（主管横截面圆内的弦）给出；
/// `|e + r·cosφ| ≥ R` 的相区间相贯线不存在（分支管超出主管投影），
/// 该相区间将偏移量夹逼至主管投影边界 `±(R−1e-3)`——素线趋近 0 连续收敛，
/// 不再跳点删除，保证放样曲线全周连续闭合（评审 P3-3：裁剪边界跳点修正）；
/// 横向坐标为支管弧长 `x = r·φ`。
#[must_use]
pub fn unfold_eccentric_saddle_branch(
    main_radius_mm: f64,
    branch_radius_mm: f64,
    eccentric_mm: f64,
    sample_count: u32,
) -> Vec<UnfoldPoint> {
    let n = sample_count.max(16);
    let bound = (main_radius_mm - 1e-3).max(1e-3);
    let mut pts = Vec::new();
    for i in 0..=n {
        let phi = std::f64::consts::TAU * (i % n) as f64 / f64::from(n);
        // 偏移量夹逼至主管投影内沿（评审 P3-3）：边界素线趋近 0 而非跳接
        let offset = (eccentric_mm + branch_radius_mm * phi.cos()).clamp(-bound, bound);
        let inner = main_radius_mm * main_radius_mm - offset * offset;
        pts.push(UnfoldPoint {
            x_mm: branch_radius_mm * phi,
            y_mm: inner.sqrt(),
        });
    }
    pts
}

/// 圆管与正圆锥面求交（斜交支管放样基元）：
/// 锥顶 `A`、轴单位向量 `ẑ`（顶点指向锥底方向）、半顶角 `α`（母线与轴夹角），
/// 锥面条件 `r = h·tanα`；由 `r² = |D'|² - h'²`（`D' = P-A`，`h' = D'·ẑ`）
/// 得 `|D'|²·cos²α = h'²`，管轴参数化 `P(t) = P0 + t·d̂` 代入平方展开得
/// 二次式 `a·t² + b·t + c = 0`，取最小正根 `t`；`a≈0` 时退化为线性；
/// 判别式 <0 无交返回 `None`。
#[must_use]
pub fn intersect_line_cone(
    p0_mm: [f64; 3],
    dir: [f64; 3],
    apex_mm: [f64; 3],
    axis_z: [f64; 3],
    half_apex_deg: f64,
) -> Option<f64> {
    let cos_a = half_apex_deg.to_radians().cos();
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let d = [
        p0_mm[0] - apex_mm[0],
        p0_mm[1] - apex_mm[1],
        p0_mm[2] - apex_mm[2],
    ];
    let k = cos_a * cos_a;
    let d_axis = dot(d, axis_z);
    let dir_axis = dot(dir, axis_z);
    let a = dot(dir, dir) * k - dir_axis * dir_axis;
    let b = 2.0 * (dot(d, dir) * k - d_axis * dir_axis);
    let c = dot(d, d) * k - d_axis * d_axis;
    if a.abs() < 1e-12 {
        // 平方展开退化为线性（射线与锥面母线近并行）：b·t + c = 0
        if b.abs() < 1e-12 {
            return None;
        }
        let t = -c / b;
        return (t > 0.0).then_some(t);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let sq = disc.sqrt();
    let cand = [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)]
        .into_iter()
        .filter(|t| *t > 0.0 && t.is_finite())
        .fold(f64::INFINITY, f64::min);
    if cand.is_finite() { Some(cand) } else { None }
}

/// 将素线族放样点绘制为展开图幅（放样折线 + 首末素线与展宽标注）
#[allow(clippy::too_many_arguments)]
pub fn build_unfold_sheet(
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    points: &[UnfoldPoint],
    title_note: &str,
    language: crate::dxf::DrawingLanguage,
) -> DrawingSheet {
    use crate::dxf::sheet::TextAlign;
    // 放样宽与素线最大实长决定比例（图纸 mm × 比例 = 实体坐标口径）
    let max_x = points.iter().map(|p| p.x_mm).fold(1.0_f64, f64::max);
    let max_y = points.iter().map(|p| p.y_mm).fold(1.0_f64, f64::max);
    let auto_scale = ((max_x.max(max_y) / 220.0).clamp(1.0, 10.0)).ceil();
    let (pw, ph) = (420.0_f64, 297.0_f64); // A3
    let mut sheet = DrawingSheet::new(pw, ph, auto_scale);
    let w = pw * auto_scale;
    let h = ph * auto_scale;
    let th = 3.0 * auto_scale;

    // 简化图框
    sheet.add_rect("PV_FRAME", 0.0, 0.0, w, h);
    let ix0 = 20.0 * auto_scale;
    let iy0 = 12.0 * auto_scale;
    let ix1 = w - 10.0 * auto_scale;
    let iy1 = h - 10.0 * auto_scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 放样区：按图幅等比缩放置中
    let plot_w = (ix1 - ix0) - 60.0 * auto_scale;
    let plot_h = (iy1 - iy0) - 60.0 * auto_scale;
    let sx = if max_x > 0.0 { plot_w / max_x } else { 1.0 };
    let sy = if max_y > 0.0 { plot_h / max_y } else { 1.0 };
    let k = sx.min(sy);
    let px0 = ix0 + 30.0 * auto_scale;
    let py0 = iy0 + 26.0 * auto_scale;
    let poly: Vec<(f64, f64)> = points
        .iter()
        .map(|p| (px0 + p.x_mm * k, py0 + p.y_mm * k))
        .collect();
    if poly.len() >= 2 {
        sheet.add_polyline("PV_UNFOLD", poly, false);
    }
    // 素线上下包络线与等分线（每 6 点一条放样素线示意）
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        let fx = px0 + first.x_mm * k;
        let lx = px0 + last.x_mm * k;
        sheet.add_line("PV_CENTER", fx, py0, fx, py0 + first.y_mm * k);
        sheet.add_line("PV_CENTER", lx, py0, lx, py0 + last.y_mm * k);
        sheet.add_horizontal_dim(
            fx,
            lx,
            py0 - 6.0 * auto_scale,
            py0 - 16.0 * auto_scale,
            th,
            format!("展宽 {max_x:.0}"),
        );
        sheet.add_vertical_dim(
            py0,
            py0 + max_y * k,
            lx + 12.0 * auto_scale,
            lx + 24.0 * auto_scale,
            th,
            format!("最大素线 {max_y:.0}"),
        );
    }
    for p in points.iter().step_by(6) {
        let px = px0 + p.x_mm * k;
        sheet.add_line("PV_TABLE", px, py0, px, py0 + p.y_mm * k);
    }

    // 标题与说明
    let title = match language {
        crate::dxf::DrawingLanguage::English => "Sheet metal unfold layout",
        _ => "钣金展开下料图",
    };
    sheet.add_text(
        "PV_TEXT",
        ix0 + 8.0 * auto_scale,
        iy1 - 10.0 * auto_scale,
        th * 1.15,
        0.0,
        TextAlign::Left,
        format!("{title}  {part_name}  图号 {part_no}"),
    );
    sheet.add_text(
        "PV_TEXT",
        ix0 + 8.0 * auto_scale,
        iy1 - 18.0 * auto_scale,
        th * 0.95,
        0.0,
        TextAlign::Left,
        format!("材质 {material}  数量 {quantity}  比例 1:{auto_scale:.0}  {title_note}"),
    );
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 必过测试 4：偏心圆台与马鞍分支管展开可产出放样点并绘入展开图幅导出 DXF
    #[test]
    fn test_eccentric_cone_and_saddle_branch_unfold_dxf() {
        // 1) 正圆台：勾股 + 相似比扇环
        let cone = unfold_right_cone(500.0, 300.0, 400.0);
        assert!(cone.is_some(), "正圆台参数应可展开");
        let Some(cone) = cone else { return };
        assert!(
            (cone.slant_mm - 447.21359_f64).abs() < 1e-3,
            "素线实长 sqrt(200²+400²)"
        );
        assert!(
            cone.outer_radius_mm > cone.inner_radius_mm,
            "扇环外半径应大于内半径"
        );
        assert!(
            cone.sector_angle_deg > 0.0 && cone.sector_angle_deg < 360.0,
            "扇心角度域"
        );

        // 2) 直偏心圆台：n=24 等分素线族（首尾同相位实长相等、连续可拼合）
        let stub = unfold_eccentric_cone_stub_lines(500.0, 300.0, 400.0, 120.0, 24);
        assert_eq!(stub.len(), 25, "素线族应为首尾闭合的 24+1 点");
        assert!(
            (stub[0].y_mm - stub[24].y_mm).abs() < 1e-9,
            "首尾同相位素线实长应相等"
        );
        let min_stub = stub.iter().map(|p| p.y_mm).fold(f64::INFINITY, f64::min);
        assert!(min_stub > 0.0, "素线实长应恒为正");

        // 3) 斜截圆柱：周向放样全正且首尾相接
        let miter = unfold_mitered_cylinder(400.0, 600.0, 30.0, 36);
        assert_eq!(miter.len(), 37, "斜截圆柱放样 36+1 点");
        let miter_min = miter.iter().map(|p| p.y_mm).fold(f64::INFINITY, f64::min);
        assert!(miter_min > 0.0, "平移后的素线长度应恒为正");

        // 4) 偏心马鞍：支管大部分区间有相贯线，无 NaN / 负值
        let saddle = unfold_eccentric_saddle_branch(600.0, 250.0, 150.0, 72);
        assert!(saddle.len() >= 32, "偏心马鞍应有充分相贯区间");
        for p in &saddle {
            assert!(p.y_mm.is_finite() && p.y_mm > 0.0, "马鞍素线应有限且为正");
        }

        // 4b) 马鞍裁剪边界（评审 P3-3）：超出主管投影的相区间改为偏移量夹逼，
        // 放样曲线全周连续——72+1 点全数保留、边界素线趋近 0 且恒为正
        let clipped = unfold_eccentric_saddle_branch(300.0, 250.0, 100.0, 72);
        assert_eq!(
            clipped.len(),
            73,
            "裁剪边界应夹逼收敛而非跳点（全周 72+1 点连续）"
        );
        for p in &clipped {
            assert!(
                p.y_mm.is_finite() && p.y_mm > 0.0,
                "夹逼后马鞍素线仍应有限且为正"
            );
        }
        let min_clipped = clipped.iter().map(|p| p.y_mm).fold(f64::INFINITY, f64::min);
        assert!(
            min_clipped < 1.0,
            "边界夹逼点素线应趋近 0（连续收敛），实际最小 {min_clipped}"
        );

        // 5) 圆管斜交正锥台求交：沿轴向下打管轴应命中小端锥面
        let hit = intersect_line_cone(
            [300.0, 0.0, 800.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 1200.0],
            [0.0, 0.0, -1.0],
            30.0,
        );
        assert!(hit.is_some(), "同轴下打管轴应命中锥面");
        let Some(t) = hit else { return };
        // 锥面半径 r=(1200-z)·tan30°，命中 r=300 → z=1200-300√3 → t=300√3-400
        assert!(
            (t - (300.0 * 3.0_f64.sqrt() - 400.0)).abs() < 1e-6,
            "同轴命中距离 t"
        );

        // 6) 偏心圆台 + 马鞍放样绘入展开图幅并导出 DXF 文本
        let sheet = build_unfold_sheet(
            "ECC-01",
            "偏心锥台与马鞍分支管展开",
            "Q235B",
            1,
            &stub,
            "三角线法 n=24",
            crate::dxf::DrawingLanguage::Chinese,
        );
        let (dxf_text, dxf_warns) = crate::dxf::r12_writer::write_r12_dxf(
            &sheet,
            crate::dxf::DxfTextEncoding::AutoCadUnicode,
        );
        assert!(!dxf_text.is_empty(), "展开图 DXF 文本不应为空");
        assert!(
            dxf_text.contains("POLYLINE") || dxf_text.contains("LWPOLYLINE"),
            "展开图应含放样折线实体"
        );
        assert!(
            dxf_warns.is_empty() || dxf_warns.len() < 8,
            "DXF 警告应有限"
        );
    }
}
