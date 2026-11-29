//! 管口方位图、地脚螺栓孔模板图与筒体展开排板辅助视图投影

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_geom::formulas::elliptical_head_blank_diameter_mm;
use pv_kernel::{EvaluatedScene, bolt_hole_angle_deg};
use pv_model::{AttachmentKind, MainComponentKind, PvDocument};
use std::f64::consts::PI;

/// 绘制管口方位图 / 端视图（中心位于 `(cx, cy)`）
pub fn project_nozzle_orientation_view(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    cx: f64,
    cy: f64,
    shell_radius_mm: f64,
    text_h: f64,
) {
    let r = shell_radius_mm.max(150.0);
    sheet.add_circle("PV_OUTLINE", cx, cy, r);
    sheet.add_circle("PV_HIDDEN", cx, cy, (r - 12.0).max(r * 0.92));

    // SEC-18: 360° 管口方位分度刻度盘（每 10° 刻度线、每 30° 主刻度与角度标注）
    let r_dial = r + text_h * 1.35;
    sheet.add_circle("PV_CENTER", cx, cy, r_dial);
    for deg_i in (0..360).step_by(10) {
        let rad = (f64::from(deg_i)).to_radians();
        let dx = rad.sin();
        let dy = rad.cos();
        let is_major = deg_i % 30 == 0;
        let tick_len = if is_major {
            text_h * 0.65
        } else {
            text_h * 0.35
        };
        sheet.add_line(
            "PV_CENTER",
            cx + dx * r_dial,
            cy + dy * r_dial,
            cx + dx * (r_dial + tick_len),
            cy + dy * (r_dial + tick_len),
        );
        if is_major && deg_i % 90 != 0 {
            let lbl_r = r_dial + text_h * 1.45;
            sheet.add_text(
                "PV_TEXT",
                cx + dx * lbl_r,
                cy + dy * lbl_r,
                text_h * 0.62,
                0.0,
                TextAlign::Center,
                format!("{deg_i}°"),
            );
        }
    }

    // 0° / 90° / 180° / 270° 十字中心线
    let ext = r + text_h * 3.0;
    sheet.add_line("PV_CENTER", cx - ext, cy, cx + ext, cy);
    sheet.add_line("PV_CENTER", cx, cy - ext, cx, cy + ext);
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + ext + text_h * 0.8,
        text_h * 0.9,
        0.0,
        TextAlign::Center,
        "0°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx + ext + text_h * 1.4,
        cy,
        text_h * 0.9,
        0.0,
        TextAlign::Left,
        "90°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 1.4,
        text_h * 0.9,
        0.0,
        TextAlign::Center,
        "180°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx - ext - text_h * 1.4,
        cy,
        text_h * 0.9,
        0.0,
        TextAlign::Right,
        "270°",
    );

    // 收集全部径向接管/仪表口，按方位角 2° 容差分组合并，同方位沿射线依次错位堆叠防重叠
    let mut items: Vec<(f64, f64, String)> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                let radial_item = match att.kind {
                    AttachmentKind::Nozzle {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::SightGlass {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::Handhole {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::LevelGauge {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::SafetyReliefDevice {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::BreatherAndArrestor {
                        angle_deg, dn_mm, ..
                    }
                    | AttachmentKind::DrainAndVentSet {
                        angle_deg, dn_mm, ..
                    } => Some((angle_deg.rem_euclid(360.0), dn_mm)),
                    _ => None,
                };
                if let Some((angle_deg, dn_mm)) = radial_item {
                    items.push((angle_deg, dn_mm, att.name.clone()));
                }
            }
        }
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut groups: Vec<Vec<(f64, f64, String)>> = Vec::new();
    for item in items {
        if let Some(last_grp) = groups.last_mut()
            && let Some(first) = last_grp.first()
            && (item.0 - first.0).abs() <= 2.0
        {
            last_grp.push(item);
        } else {
            groups.push(vec![item]);
        }
    }
    // 处理 359° 与 0° 跨零点合并
    if groups.len() >= 2 {
        let wrap_close = groups
            .first()
            .and_then(|g| g.first())
            .zip(groups.last().and_then(|g| g.first()))
            .is_some_and(|(a, b)| (360.0 - b.0 + a.0) <= 2.0);
        if wrap_close
            && let Some(last_grp) = groups.pop()
            && let Some(first_grp) = groups.first_mut()
        {
            first_grp.extend(last_grp);
        }
    }

    for grp in groups {
        let Some(rep) = grp.first() else {
            continue;
        };
        // 0° 为正上方(+Y)，顺时针旋转
        let rad = (90.0 - rep.0).to_radians();
        let dx = rad.cos();
        let dy = rad.sin();
        let base_r_end = r + text_h * 4.2;
        let step = text_h * 2.7;
        let outer_tag_r = base_r_end + text_h * 1.5 + (grp.len().saturating_sub(1) as f64) * step;
        sheet.add_line(
            "PV_CENTER",
            cx + dx * r * 0.85,
            cy + dy * r * 0.85,
            cx + dx * (outer_tag_r - text_h * 1.1),
            cy + dy * (outer_tag_r - text_h * 1.1),
        );
        for (stack_idx, (_ang, dn_mm, name)) in grp.iter().enumerate() {
            let tag_r = base_r_end + text_h * 1.5 + (stack_idx as f64) * step;
            let tag_x = cx + dx * tag_r;
            let tag_y = cy + dy * tag_r;
            sheet.add_circle("PV_NOZZLE_TAG", tag_x, tag_y, text_h * 1.1);
            sheet.add_text(
                "PV_NOZZLE_TAG",
                tag_x,
                tag_y - text_h * 0.35,
                text_h * 0.82,
                0.0,
                TextAlign::Center,
                format!("{name}({dn_mm:.0})"),
            );
        }
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 4.0,
        text_h * 1.2,
        0.0,
        TextAlign::Center,
        "管口方位图",
    );
}

/// 裙座地脚螺栓孔方位图绘制参数（`NB/T 47041-2014` 基础环模板）
#[derive(Debug, Clone, Copy)]
pub struct AnchorBoltTemplateSpec<'a> {
    /// 裙座外径（mm）
    pub skirt_od_mm: f64,
    /// 基础环外径（mm）
    pub base_ring_od_mm: f64,
    /// 地脚螺栓中心圆直径 BCD（mm）
    pub bcd_mm: f64,
    /// 地脚螺栓数量
    pub bolt_count: u32,
    /// 螺栓规格名称（如 `"M48"`）
    pub bolt_size: &'a str,
    /// 可选图面最大外轮廓绘制半径上限（超出时按比例缩放图面几何并保留真实尺寸标注，防止大设备侵入邻近视图）
    pub max_draw_radius: Option<f64>,
}

/// 绘制塔器裙座地脚螺栓孔方位图（NB/T 47041-2014 《塔式容器》基础环模板）
pub fn project_anchor_bolt_template_view(
    sheet: &mut DrawingSheet,
    cx: f64,
    cy: f64,
    spec: &AnchorBoltTemplateSpec<'_>,
    text_h: f64,
) {
    let real_r_skirt = (spec.skirt_od_mm * 0.5).max(150.0);
    let real_r_br_out = (spec.base_ring_od_mm * 0.5).max(real_r_skirt + 60.0);
    let real_r_br_in =
        (real_r_skirt - (real_r_br_out - real_r_skirt).clamp(40.0, 140.0)).max(real_r_skirt * 0.84);
    let real_r_bcd = if spec.bcd_mm > spec.skirt_od_mm {
        spec.bcd_mm * 0.5
    } else {
        0.5 * (real_r_skirt + real_r_br_out)
    };

    let draw_scale = match spec.max_draw_radius {
        Some(max_r) if max_r > 10.0 && real_r_br_out > max_r => max_r / real_r_br_out,
        _ => 1.0,
    };
    let r_skirt = real_r_skirt * draw_scale;
    let r_br_out = real_r_br_out * draw_scale;
    let r_br_in = real_r_br_in * draw_scale;
    let r_bcd = real_r_bcd * draw_scale;

    sheet.add_circle("PV_OUTLINE", cx, cy, r_br_out);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_skirt);
    sheet.add_circle("PV_HIDDEN", cx, cy, r_br_in);
    sheet.add_circle("PV_CENTER", cx, cy, r_bcd);

    let ext = r_br_out + text_h * 3.0;
    sheet.add_line("PV_CENTER", cx - ext, cy, cx + ext, cy);
    sheet.add_line("PV_CENTER", cx, cy - ext, cx, cy + ext);
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + ext + text_h * 0.7,
        text_h * 0.85,
        0.0,
        TextAlign::Center,
        "0°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx + ext + text_h * 1.2,
        cy,
        text_h * 0.85,
        0.0,
        TextAlign::Left,
        "90°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 1.2,
        text_h * 0.85,
        0.0,
        TextAlign::Center,
        "180°",
    );
    sheet.add_text(
        "PV_TEXT",
        cx - ext - text_h * 1.2,
        cy,
        text_h * 0.85,
        0.0,
        TextAlign::Right,
        "270°",
    );

    let n = spec.bolt_count.clamp(4, 64);
    let hole_r = (text_h * 0.45).clamp(16.0, 40.0);
    for i in 0..n {
        // 跨中心线均布（SEC-17：避开 0°/90°/180°/270° 主轴）
        let deg = bolt_hole_angle_deg(n, i);
        let rad = (90.0 - deg).to_radians();
        let bx = cx + r_bcd * rad.cos();
        let by = cy + r_bcd * rad.sin();
        sheet.add_circle("PV_OUTLINE", bx, by, hole_r);
        sheet.add_line("PV_CENTER", bx - hole_r * 1.5, by, bx + hole_r * 1.5, by);
        sheet.add_line("PV_CENTER", bx, by - hole_r * 1.5, bx, by + hole_r * 1.5);
    }

    let size_lbl = if spec.bolt_size.is_empty() {
        "M36"
    } else {
        spec.bolt_size
    };
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 3.8,
        text_h * 1.15,
        0.0,
        TextAlign::Center,
        "地脚螺栓孔方位图",
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ext - text_h * 5.6,
        text_h * 0.85,
        0.0,
        TextAlign::Center,
        format!(
            "{n}-{size_lbl} 跨中均布  BCD Φ{:.0}  基础环 Φ{:.0}",
            real_r_bcd * 2.0,
            real_r_br_out * 2.0
        ),
    );
}

/// 可选：在图幅空余区域绘制筒节展开排板图与椭圆封头毛坯下料圆（`PV_WELD` 标注纵环焊缝）
pub fn project_unfold_plate_layout(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    origin_x: f64,
    origin_y: f64,
    text_h: f64,
) {
    let mut cursor_x = origin_x;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let unfold_len = scene
                        .props_by_id
                        .get(&mc.id)
                        .map(|p| p.unfold_length_mm)
                        .filter(|&v| v > 1.0)
                        .unwrap_or(PI * (inner_diameter_mm + thickness_mm));
                    sheet.add_rect("PV_OUTLINE", cursor_x, origin_y, unfold_len, *length_mm);
                    // A 类纵缝边线标记
                    sheet.add_line(
                        "PV_WELD",
                        cursor_x,
                        origin_y,
                        cursor_x,
                        origin_y + length_mm,
                    );
                    sheet.add_line(
                        "PV_WELD",
                        cursor_x + unfold_len,
                        origin_y,
                        cursor_x + unfold_len,
                        origin_y + length_mm,
                    );
                    sheet.add_text(
                        "PV_TEXT",
                        cursor_x + unfold_len * 0.5,
                        origin_y + length_mm * 0.5,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 展开 {:.0}×{:.0}", mc.name, unfold_len, length_mm),
                    );
                    cursor_x += unfold_len + 300.0;
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let blank_d = elliptical_head_blank_diameter_mm(
                        *inner_diameter_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );
                    let r = blank_d * 0.5;
                    let cx = cursor_x + r;
                    let cy = origin_y + r;
                    sheet.add_circle("PV_OUTLINE", cx, cy, r);
                    sheet.add_line("PV_CENTER", cx - r - 50.0, cy, cx + r + 50.0, cy);
                    sheet.add_line("PV_CENTER", cx, cy - r - 50.0, cx, cy + r + 50.0);
                    sheet.add_text(
                        "PV_TEXT",
                        cx,
                        cy,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 下料 Φ{blank_d:.0}", mc.name),
                    );
                    cursor_x += blank_d + 300.0;
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let dome_h = pv_model::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    );
                    let r_in = inner_diameter_mm * 0.5;
                    let blank_d = 2.0 * (r_in * r_in + dome_h * dome_h).sqrt()
                        + 2.0 * straight_flange_mm
                        + thickness_mm;
                    let r = blank_d * 0.5;
                    let cx = cursor_x + r;
                    let cy = origin_y + r;
                    sheet.add_circle("PV_OUTLINE", cx, cy, r);
                    sheet.add_line("PV_CENTER", cx - r - 50.0, cy, cx + r + 50.0, cy);
                    sheet.add_line("PV_CENTER", cx, cy - r - 50.0, cx, cy + r + 50.0);
                    sheet.add_text(
                        "PV_TEXT",
                        cx,
                        cy,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 下料 Φ{blank_d:.0}", mc.name),
                    );
                    cursor_x += blank_d + 300.0;
                }
                MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    ..
                } => {
                    let unfold_len = PI * (bottom_diameter_mm + thickness_mm);
                    sheet.add_rect("PV_OUTLINE", cursor_x, origin_y, unfold_len, *height_mm);
                    sheet.add_line(
                        "PV_WELD",
                        cursor_x,
                        origin_y,
                        cursor_x,
                        origin_y + height_mm,
                    );
                    sheet.add_line(
                        "PV_WELD",
                        cursor_x + unfold_len,
                        origin_y,
                        cursor_x + unfold_len,
                        origin_y + height_mm,
                    );
                    sheet.add_text(
                        "PV_TEXT",
                        cursor_x + unfold_len * 0.5,
                        origin_y + height_mm * 0.5,
                        text_h,
                        0.0,
                        TextAlign::Center,
                        format!("{} 展开 {:.0}×{:.0}", mc.name, unfold_len, height_mm),
                    );
                    cursor_x += unfold_len + 300.0;
                }
                _ => {}
            }
        }
    }
}
