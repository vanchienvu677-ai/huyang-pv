//! 独立铭牌支架与独立静电接地板主视图投影（第 2C 批彻底拆分）
//!
//! 三端统一真值：支架外伸 = 显式值，否则保温厚度 + 40 焊脚余量（与 3D/BOM 同源）；
//! 旧 `NameplateAndGround` 组合节点兜底沿用同一绘制核，保温退让保留旧口径
//! `(保温 + 45).clamp(45, 260)` 以维持旧档出图连续性。
//! 左右侧符号复用父模块 `front_view_side_sign`，与接管投影严格同口径。

use crate::dxf::sheet::DrawingSheet;
use pv_model::{AttachmentKind, nameplate_standoff_from_insulation};

/// 铭牌/接地板族主视图投影入口（正视图轴向-半径坐标系经 `to_xy` 映射到图纸）
pub(crate) fn draw_nameplate_family_front<F>(
    sheet: &mut DrawingSheet,
    to_xy: &F,
    cursor: f64,
    parent_r: f64,
    is_vertical: bool,
    kind: &AttachmentKind,
) where
    F: Fn(f64, f64) -> (f64, f64),
{
    match kind {
        AttachmentKind::NameplateBracket {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            standoff_mm,
            ..
        } => {
            let standoff = if *standoff_mm > 0.0 {
                *standoff_mm
            } else {
                nameplate_standoff_from_insulation(*insulation_thickness_mm)
            };
            draw_bracket_plate(
                sheet,
                to_xy,
                cursor + axial_offset_mm,
                super::front_view_side_sign(is_vertical, *angle_deg),
                parent_r,
                standoff,
                70.0,
            );
        }
        AttachmentKind::GroundLug {
            axial_offset_mm,
            angle_deg,
            effective_length_mm,
            ..
        } => {
            let half_len = (effective_length_mm * 0.5).clamp(20.0, 55.0);
            draw_bracket_plate(
                sheet,
                to_xy,
                cursor + axial_offset_mm,
                super::front_view_side_sign(is_vertical, *angle_deg),
                parent_r,
                50.0,
                half_len,
            );
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            ..
        } => {
            // 旧组合节点兜底：保温退让维持旧口径，出图与历史档连续
            let standoff = (*insulation_thickness_mm + 45.0).clamp(45.0, 260.0);
            draw_bracket_plate(
                sheet,
                to_xy,
                cursor + axial_offset_mm,
                super::front_view_side_sign(is_vertical, *angle_deg),
                parent_r,
                standoff,
                70.0,
            );
        }
        _ => {}
    }
}

/// 附属板正视图轮廓：从壳壁沿径向伸出 `standoff`，轴向半宽 `half_len`
fn draw_bracket_plate<F>(
    sheet: &mut DrawingSheet,
    to_xy: &F,
    z_np: f64,
    sign: f64,
    parent_r: f64,
    standoff: f64,
    half_len: f64,
) where
    F: Fn(f64, f64) -> (f64, f64),
{
    let r0 = sign * parent_r;
    let r1 = sign * (parent_r + standoff);
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            to_xy(z_np - half_len, r0),
            to_xy(z_np - half_len, r1),
            to_xy(z_np + half_len, r1),
            to_xy(z_np + half_len, r0),
        ],
        false,
    );
}
