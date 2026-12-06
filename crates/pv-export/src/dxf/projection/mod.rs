//! GB/T 14692 第一角正交解析投影器（主视图 + 管口方位图 + 可选展开排板图）
//!
//! - 主构件采用解析投影生成纯净工程线（零三角网格杂线）；
//! - 换热管束仅绘外包络边界线 + 折流板分布示意线 + 中心线，绝不逐根投影 20,000 根管。

mod aux_views;
mod front_view;
mod nameplate_ground_front;

pub use aux_views::{
    AnchorBoltTemplateSpec, project_anchor_bolt_template_view, project_nozzle_orientation_view,
    project_unfold_plate_layout,
};

use crate::dxf::layout::NativeDimensionSpec;
use crate::dxf::sheet::DrawingSheet;
use front_view::project_assembly_front_view;
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument};

/// 超长设备断开缩短画法映射（HG/T 20580 塔器/长卧罐断开表达）
///
/// 图面轴向坐标经 `axial()` 分段线性压缩：断开区间内大幅缩短显示，
/// 两端保留段与断开段外的真实毫米值不变；总长/标高标注文本始终写真实值。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakViewPlan {
    /// 真实轴向断开起点（mm）
    pub break_start_mm: f64,
    /// 真实轴向断开终点（mm）
    pub break_end_mm: f64,
    /// 断开段在图面上显示的长度（mm）
    pub drawn_span_mm: f64,
}

impl BreakViewPlan {
    /// 真实轴向坐标 → 图面绘制坐标（分段线性映射）
    #[must_use]
    pub fn axial(&self, z: f64) -> f64 {
        if z <= self.break_start_mm {
            z
        } else if z >= self.break_end_mm {
            z - (self.break_end_mm - self.break_start_mm) + self.drawn_span_mm
        } else {
            self.break_start_mm
                + (z - self.break_start_mm)
                    * (self.drawn_span_mm / (self.break_end_mm - self.break_start_mm).max(1.0))
        }
    }

    /// 断开后的图面绘制总长
    #[must_use]
    pub fn total_drawn_len(&self, total_len_mm: f64) -> f64 {
        total_len_mm - (self.break_end_mm - self.break_start_mm) + self.drawn_span_mm
    }
}

/// 按长径比阈值（默认 `L/D > 8.0`）或手动开关判定是否启用断开缩短画法，
/// 并选最长筒节中部作为断开区间
#[must_use]
pub fn decide_break_view_plan(
    total_len_mm: f64,
    max_shell_od_mm: f64,
    force_enabled: bool,
    auto_ld_ratio: f64,
    keep_ratio: f64,
) -> Option<BreakViewPlan> {
    let ld = total_len_mm / max_shell_od_mm.max(1.0);
    if !(force_enabled || ld > auto_ld_ratio.max(1.0)) {
        return None;
    }
    // 在最长筒节段中部取断开区间；两端各保留 keep_ratio 比例
    let keep = (keep_ratio.clamp(0.05, 0.45) * total_len_mm).max(200.0);
    let b0 = keep;
    let b1 = total_len_mm - keep;
    if b1 - b0 < 600.0 {
        return None;
    }
    let drawn_span = (max_shell_od_mm * 0.9).clamp(300.0, b1 - b0 - 200.0);
    Some(BreakViewPlan {
        break_start_mm: b0,
        break_end_mm: b1,
        drawn_span_mm: drawn_span,
    })
}

/// 主视图与方位图尺寸测量摘要（用于自动图幅/比例计算）
#[derive(Debug, Clone, Copy)]
pub struct VesselEnvelope2D {
    /// 沿主轴方向总长（mm）
    pub axial_length_mm: f64,
    /// 最大外径含接管外伸（mm）
    pub radial_span_mm: f64,
    /// 最大壳体直径（mm）
    pub max_shell_od_mm: f64,
    /// 是否立式布置
    pub is_vertical: bool,
}

/// 计算整机（含多装配点组合设备）在主视图中的 2D 包络范围
#[must_use]
pub fn measure_primary_envelope(doc: &PvDocument) -> VesselEnvelope2D {
    let Some(first_ap) = doc.assemblies.first() else {
        return VesselEnvelope2D {
            axial_length_mm: 2000.0,
            radial_span_mm: 1200.0,
            max_shell_od_mm: 1000.0,
            is_vertical: true,
        };
    };

    let is_vertical = matches!(first_ap.orientation, Orientation::Vertical);
    let base_o = first_ap.origin_mm;
    let mut max_axial = 0.0_f64;
    let mut max_od = 0.0_f64;
    let mut max_radial = 0.0_f64;

    for ap in &doc.assemblies {
        let mut axial = 0.0_f64;
        let dx = (ap.origin_mm[0] - base_o[0]).abs();
        let dy = (ap.origin_mm[1] - base_o[1]).abs();
        let dz = (ap.origin_mm[2] - base_o[2]).abs();
        let radial_shift = if is_vertical { dx.max(dy) } else { dy.max(dz) };
        let axial_shift = if is_vertical { dz } else { dx };
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            if !pv_model::is_skirt_nested_bottom_head(prev, mc) {
                axial += mc.kind.axial_advance_mm();
            }
            let od = main_outer_diameter_mm(&mc.kind);
            max_od = max_od.max(od);
            max_radial = max_radial.max(od * 0.5 + radial_shift);
            if let MainComponentKind::Skirt {
                base_ring_od_mm, ..
            } = mc.kind
            {
                max_radial = max_radial.max(base_ring_od_mm * 0.5 + radial_shift);
            }
            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle { projection_mm, .. } => {
                        max_radial = max_radial.max(projection_mm + radial_shift);
                    }
                    AttachmentKind::Saddle {
                        center_height_mm, ..
                    } => {
                        max_radial = max_radial.max(center_height_mm + radial_shift);
                    }
                    AttachmentKind::Platform { width_mm, .. } => {
                        max_radial = max_radial.max(od * 0.5 + width_mm + radial_shift);
                    }
                    AttachmentKind::Ladder {
                        width_mm,
                        end_elevation_mm,
                        ..
                    } => {
                        max_radial = max_radial.max(od * 0.5 + width_mm + 350.0 + radial_shift);
                        max_axial = max_axial.max(*end_elevation_mm + axial_shift);
                    }
                    AttachmentKind::SupportLeg {
                        leg_height_mm,
                        section_size_mm,
                        ..
                    } => {
                        max_radial =
                            max_radial.max(od * 0.5 + section_size_mm * 1.2 + radial_shift);
                        axial = axial.max(*leg_height_mm);
                    }
                    AttachmentKind::SphereColumns {
                        column_od_mm,
                        drop_height_mm,
                        ..
                    } => {
                        max_radial = max_radial.max(od * 0.5 + column_od_mm * 0.5 + radial_shift);
                        axial = axial.max(*drop_height_mm + od * 0.5);
                    }
                    _ => {}
                }
            }
        }
        max_axial = max_axial.max(axial + axial_shift);
    }

    VesselEnvelope2D {
        axial_length_mm: max_axial.max(500.0),
        radial_span_mm: (max_radial * 2.0).max(max_od).max(500.0),
        max_shell_od_mm: max_od.max(400.0),
        is_vertical,
    }
}

/// 动态件号引线防重叠 1D 排布求解器（GB/T 4458.2 风格）
///
/// 输入同侧件号的 `(anchor_z, item_no)` 列表，返回按轴向排序且任意相邻球标间距
/// `>= min_gap` 的 `(label_z, item_no)` 列表，确保高密构件件号球标互不重叠。
#[must_use]
pub fn resolve_balloon_positions(anchors: &[(f64, u32)], min_gap: f64) -> Vec<(f64, u32)> {
    if anchors.is_empty() {
        return Vec::new();
    }
    let gap = min_gap.max(1.0);
    let mut out: Vec<(f64, u32)> = anchors.to_vec();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));

    for i in 1..out.len() {
        if out[i].0 < out[i - 1].0 + gap {
            out[i].0 = out[i - 1].0 + gap;
        }
    }
    let orig_mean = anchors.iter().map(|(z, _)| *z).sum::<f64>() / anchors.len() as f64;
    let new_mean = out.iter().map(|(z, _)| *z).sum::<f64>() / out.len() as f64;
    let shift = orig_mean - new_mean;
    if shift.abs() > 1e-3 {
        for item in &mut out {
            item.0 += shift;
        }
    }
    out
}

/// 按构件名称从 BOM 表反查真实件号（与右下角明细表序号严格同步）
pub(super) fn lookup_bom_item_no(bom: &crate::dto::ExportBomTable, name: &str) -> Option<u32> {
    let key = name.trim();
    if key.is_empty() {
        return None;
    }
    bom.rows
        .iter()
        .find(|r| r.name.trim() == key)
        .map(|r| r.item_no)
}

/// 在图纸上绘制主视图（支持多装配点组合设备，首装配点中心位于 `(center_x, center_y)`）
///
/// `plan` 为可选断开缩短映射；`native_dims` 同步登记原生 DWG 尺寸标注语义；
/// `dim_style` 提供尺寸标注与件号引线样式（箭头/引线长度与排序规则）。
#[allow(clippy::too_many_arguments)]
pub fn project_front_view(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    bom: &crate::dto::ExportBomTable,
    center_x: f64,
    center_y: f64,
    text_h: f64,
    plan: Option<&BreakViewPlan>,
    native_dims: &mut Vec<NativeDimensionSpec>,
    dim_style: &crate::dxf::DimAndBalloonStyle,
) {
    let Some(first_ap) = doc.assemblies.first() else {
        return;
    };
    let base_o = first_ap.origin_mm;
    let primary_vertical = matches!(first_ap.orientation, Orientation::Vertical);
    for (idx, ap) in doc.assemblies.iter().enumerate() {
        let (ox, oy) = if idx == 0 {
            (0.0, 0.0)
        } else if primary_vertical {
            (ap.origin_mm[0] - base_o[0], ap.origin_mm[2] - base_o[2])
        } else {
            let dx = ap.origin_mm[0] - base_o[0];
            let dy = ap.origin_mm[1] - base_o[1];
            let dz = ap.origin_mm[2] - base_o[2];
            (dx, if dz.abs() > dy.abs() { dz } else { dy })
        };
        project_assembly_front_view(
            sheet,
            doc,
            bom,
            ap,
            center_x + ox,
            center_y + oy,
            idx == 0,
            text_h,
            plan,
            native_dims,
            dim_style,
        );
    }
}

/// 径向管口在主视图中的正交投影模式
#[derive(Debug, Clone, Copy, PartialEq)]
enum NozzleFrontMode {
    /// 朝向观察者正面（绘实线同心圆）
    FrontFace,
    /// 背向观察者背面（绘虚线同心圆）
    BackFace,
    /// 朝向左右（立式）或上下（卧式）侧壁投影
    Side(f64),
}

/// 根据立/卧姿态与方位角判定主视图投影模式（立式与管口方位图 0°背/180°正 保持一致）
fn nozzle_front_mode(is_vertical: bool, angle_deg: f64) -> NozzleFrontMode {
    let a = angle_deg.rem_euclid(360.0);
    if is_vertical {
        if a <= 10.0 || a >= 350.0 {
            NozzleFrontMode::BackFace
        } else if (a - 180.0).abs() <= 10.0 {
            NozzleFrontMode::FrontFace
        } else if a > 180.0 {
            NozzleFrontMode::Side(-1.0)
        } else {
            NozzleFrontMode::Side(1.0)
        }
    } else if (a - 90.0).abs() <= 10.0 {
        NozzleFrontMode::FrontFace
    } else if (a - 270.0).abs() <= 10.0 {
        NozzleFrontMode::BackFace
    } else if !(90.0..=270.0).contains(&a) {
        NozzleFrontMode::Side(1.0)
    } else {
        NozzleFrontMode::Side(-1.0)
    }
}

/// 判断接管是否安装在封头/平盖/罐顶轴向中心，返回轴向伸出方向 (`+1.0` 向上/右，`-1.0` 向下/左)
fn is_axial_head_mount(kind: &MainComponentKind, axial_offset_mm: f64) -> Option<f64> {
    if axial_offset_mm.abs() > 80.0 {
        return None;
    }
    match kind {
        MainComponentKind::EllipticalHead { flipped, .. }
        | MainComponentKind::SphericalDishedHead { flipped, .. } => {
            Some(if *flipped { -1.0 } else { 1.0 })
        }
        MainComponentKind::TankRoof { .. } | MainComponentKind::FlatCover { .. } => Some(1.0),
        _ => None,
    }
}

/// 锥壳与锥形裙座接管按轴向位置线性插值局部外半径，避免小端接管悬空
fn cone_local_outer_radius(kind: &MainComponentKind, axial_offset_mm: f64, fallback_r: f64) -> f64 {
    match kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let t = (axial_offset_mm / length_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (d1_mm + (d2_mm - d1_mm) * t) + thickness_mm
        }
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => {
            let t = (axial_offset_mm / height_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (bottom_diameter_mm + (top_diameter_mm - bottom_diameter_mm) * t) + thickness_mm
        }
        _ => fallback_r,
    }
}

/// 与 `nozzle_front_mode` 统一的主视图左右/上下投影方向
pub(super) fn front_view_side_sign(is_vertical: bool, angle_deg: f64) -> f64 {
    match nozzle_front_mode(is_vertical, angle_deg) {
        NozzleFrontMode::Side(s) => s,
        NozzleFrontMode::FrontFace => 1.0,
        NozzleFrontMode::BackFace => -1.0,
    }
}

/// 判断环形平台在主视图中是否跨越左半球 `(180°~360°)` 与右半球 `(0°~180°)`
fn platform_visible_sides(start_angle_deg: f64, sweep_angle_deg: f64) -> (bool, bool) {
    if sweep_angle_deg >= 359.0 {
        return (true, true);
    }
    let steps = ((sweep_angle_deg.abs() / 10.0).ceil() as usize).clamp(4, 36);
    let mut left = false;
    let mut right = false;
    for i in 0..=steps {
        let a = (start_angle_deg + sweep_angle_deg * (i as f64 / steps as f64)).rem_euclid(360.0);
        if a >= 180.0 {
            left = true;
        } else {
            right = true;
        }
    }
    (left, right)
}

fn draw_symmetric_segment(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    to_xy: &dyn Fn(f64, f64) -> (f64, f64),
    z0: f64,
    z1: f64,
    r0: f64,
    r1: f64,
) {
    let (a0x, a0y) = to_xy(z0, -r0);
    let (a1x, a1y) = to_xy(z1, -r1);
    let (b0x, b0y) = to_xy(z0, r0);
    let (b1x, b1y) = to_xy(z1, r1);
    sheet.add_line(layer, a0x, a0y, a1x, a1y);
    sheet.add_line(layer, b0x, b0y, b1x, b1y);
    sheet.add_line(layer, a0x, a0y, b0x, b0y);
    sheet.add_line(layer, a1x, a1y, b1x, b1y);
}

fn main_outer_diameter_mm(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => inner_diameter_mm + 2.0 * thickness_mm,
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            wave_height_mm,
            ..
        } => inner_diameter_mm + 2.0 * (thickness_mm + wave_height_mm),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            ..
        } => d1_mm.max(*d2_mm) + 2.0 * thickness_mm,
        MainComponentKind::EquipmentFlange {
            outer_diameter_mm, ..
        }
        | MainComponentKind::Gasket {
            outer_diameter_mm, ..
        }
        | MainComponentKind::Tubesheet {
            outer_diameter_mm, ..
        }
        | MainComponentKind::FlatCover {
            outer_diameter_mm, ..
        } => {
            // E2：垫片按径扩后有效外径参与图幅计算
            let base = *outer_diameter_mm;
            if let Some((_, eff_out)) = kind.gasket_effective_diameters_mm() {
                eff_out.max(base)
            } else {
                base
            }
        }
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            ..
        } => top_diameter_mm.max(*bottom_diameter_mm) + 2.0 * thickness_mm,
        MainComponentKind::TankBottom { diameter_mm, .. }
        | MainComponentKind::TankRoof { diameter_mm, .. } => *diameter_mm,
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_balloon_positions;

    #[test]
    fn resolve_balloon_positions_enforces_min_gap_and_preserves_order() {
        let anchors = vec![(100.0, 1), (110.0, 2), (115.0, 3), (400.0, 4)];
        let solved = resolve_balloon_positions(&anchors, 80.0);
        assert_eq!(solved.len(), 4);
        for pair in solved.windows(2) {
            assert!(
                pair[1].0 - pair[0].0 >= 80.0 - 1e-6,
                "adjacent balloons overlapped: {} vs {}",
                pair[0].0,
                pair[1].0
            );
        }
        let ids: Vec<u32> = solved.iter().map(|(_, id)| *id).collect();
        assert_eq!(ids, vec![1, 2, 3, 4]);
    }
}
