//! 主构件工艺下料尺寸与制造工艺路线辅助函数

use pv_model::{MainComponentKind, MainPartExtraMeta, SphericalHeadKind};

/// 筒体不等厚对焊削边（GB/T 150.4，1:3 斜度）BOM 备注片段；未配置削边时为空串
#[must_use]
pub(super) fn cylinder_trim_note(meta: &MainPartExtraMeta) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let (Some(l1), Some(d1)) = (
        meta.cyl_trim_start_len_mm.filter(|v| *v > 0.0),
        meta.cyl_trim_start_thk_mm.filter(|v| *v > 0.0),
    ) {
        parts.push(format!("始端削边L{l1:.0}/δ{d1:.0}"));
    }
    if let (Some(l2), Some(d2)) = (
        meta.cyl_trim_end_len_mm.filter(|v| *v > 0.0),
        meta.cyl_trim_end_thk_mm.filter(|v| *v > 0.0),
    ) {
        parts.push(format!("末端削边L{l2:.0}/δ{d2:.0}"));
    }
    parts.join(" ")
}

/// 根据主构件类型与侧表扩展参数生成 BOM 备注片段及需追加的制造工序列表
#[must_use]
pub(super) fn main_component_extra_note_and_route(
    kind: &MainComponentKind,
    meta: &MainPartExtraMeta,
) -> (String, Vec<&'static str>) {
    let mut notes: Vec<String> = Vec::new();
    let mut extra_steps: Vec<&'static str> = Vec::new();
    match kind {
        MainComponentKind::Cylinder { .. } => {
            let trim = cylinder_trim_note(meta);
            if !trim.is_empty() {
                notes.push(trim);
                extra_steps.push("削边");
            }
        }
        MainComponentKind::Cone { .. } => {
            if !meta.cone_kind.trim().is_empty() {
                notes.push(meta.cone_kind.trim().to_string());
            }
            if meta.cone_r1_mm > 0.0 || meta.cone_r2_mm > 0.0 {
                notes.push(format!(
                    "折边r{:.0}/R{:.0}",
                    meta.cone_r1_mm, meta.cone_r2_mm
                ));
                extra_steps.push("压制折边");
            }
            if let Some(az) = meta.cone_eccentric_azimuth_deg
                && (meta.cone_kind.contains("偏心") || az.abs() > 0.0)
            {
                notes.push(format!("偏心方位{az:.0}°"));
            }
            if meta.cone_flipped.unwrap_or(false) {
                notes.push("上下翻转".to_string());
            }
        }
        MainComponentKind::EquipmentFlange { facing, .. } => {
            if !meta.flange_standard.trim().is_empty() {
                notes.push(meta.flange_standard.trim().to_string());
            }
            if !meta.flange_type_label.trim().is_empty() {
                notes.push(meta.flange_type_label.trim().to_string());
            }
            if let Some(d_t) = meta.flange_ring_thickness_mm.filter(|v| *v > 0.0) {
                notes.push(format!("δ={d_t:.0}"));
            }
            if let Some(h1) = meta.flange_straight_height_h1_mm.filter(|v| *v > 0.0) {
                notes.push(format!("h1={h1:.0}"));
            }
            if let Some(h2) = meta.flange_neck_height_h2_mm.filter(|v| *v > 0.0) {
                notes.push(format!("h2={h2:.0}"));
            }
            if let Some(r) = meta.flange_fillet_r_mm.filter(|v| *v > 0.0) {
                notes.push(format!("R={r:.0}"));
            }
            if let Some(fd) = meta.flange_facing_d_mm.filter(|v| *v > 0.0) {
                let f1 = meta.flange_facing_f1_mm.unwrap_or(2.0);
                let mut face = format!("密封面{facing}:d={fd:.0}/f1={f1:.1}");
                if let (Some(f2), Some(f3)) = (
                    meta.flange_facing_f2_mm.filter(|v| *v > 0.0),
                    meta.flange_facing_f3_mm.filter(|v| *v > 0.0),
                ) {
                    face.push_str(&format!("/f2={f2:.1}/f3={f3:.1}"));
                }
                notes.push(face);
            }
            if let Some(stud_l) = meta.flange_stud_length_mm.filter(|v| *v > 0.0) {
                let bolt = if !meta.flange_bolt_spec.trim().is_empty() {
                    meta.flange_bolt_spec.trim().to_string()
                } else if let Some(m) = meta.flange_bolt_dia_mm.filter(|v| *v > 0.0) {
                    format!("M{m:.0}")
                } else {
                    "螺柱".to_string()
                };
                notes.push(format!("螺柱{bolt}×{stud_l:.0}"));
            }
        }
        MainComponentKind::Tubesheet { hole_count, .. } => {
            if !meta.tubesheet_kind.trim().is_empty() {
                notes.push(meta.tubesheet_kind.trim().to_string());
                if meta.tubesheet_kind.contains("浮头") {
                    extra_steps.push("浮头精密车削止口");
                } else if meta.tubesheet_kind.contains("兼作") {
                    extra_steps.push("法兰螺栓孔与密封面车削");
                }
            }
            if !meta.tubesheet_facing.trim().is_empty() {
                notes.push(format!("管程密封面{}", meta.tubesheet_facing.trim()));
            }
            if !meta.tubesheet_grade.trim().is_empty() {
                notes.push(format!("GB/T 151 {}级管孔", meta.tubesheet_grade.trim()));
            }
            if meta.tubesheet_shell_hub_height_mm > 0.0 {
                notes.push(format!(
                    "壳程焊颈h={:.0}",
                    meta.tubesheet_shell_hub_height_mm
                ));
                extra_steps.push("对接缩颈机加工");
            }
            if *hole_count > 0 {
                extra_steps.push("数控管孔钻铰");
            }
        }
        _ => {}
    }
    (notes.join(" "), extra_steps)
}

/// 根据主构件几何类型与展开长计算工艺下料尺寸文本（对齐高惠手册第 14/23 页）
pub(super) fn main_component_cutting_size(kind: &MainComponentKind, unfold_len_mm: f64) -> String {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            let unfold = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                std::f64::consts::PI * (inner_diameter_mm + thickness_mm)
            };
            format!("{unfold:.0}×{length_mm:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            blank_thickness_mm,
            straight_flange_mm,
            ..
        } => {
            let dm = inner_diameter_mm + thickness_mm;
            let d0 = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                (1.38 * dm * dm + 4.0 * dm * straight_flange_mm).sqrt()
            };
            format!("Φ{d0:.0}×{blank_thickness_mm:.0}")
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let slant = ((0.5 * (d2_mm - d1_mm)).powi(2) + length_mm * length_mm).sqrt();
            let avg_unfold = std::f64::consts::PI * (0.5 * (d1_mm + d2_mm) + thickness_mm);
            format!("扇形近似 均展{avg_unfold:.0}×斜长{slant:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let d0 = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                let factor = match head_kind {
                    SphericalHeadKind::Hemispherical => std::f64::consts::SQRT_2,
                    SphericalHeadKind::Torispherical => 1.22,
                    SphericalHeadKind::SphericalCap => 1.15,
                };
                inner_diameter_mm * factor
            };
            format!("Φ{d0:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0}"),
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} (管板坯料)"),
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            base_ring_od_mm,
            base_ring_thickness_mm,
            chair_spec,
            ..
        } => {
            let slant = ((0.5 * (bottom_diameter_mm - top_diameter_mm)).powi(2)
                + height_mm * height_mm)
                .sqrt();
            let avg_u = std::f64::consts::PI
                * (0.5 * (top_diameter_mm + bottom_diameter_mm) + thickness_mm);
            let slot_tag = if chair_spec.has_thermal_slot {
                " 带隔热槽"
            } else {
                ""
            };
            if *base_ring_od_mm > 0.0 && *base_ring_thickness_mm > 0.0 {
                let chair_lbl = chair_spec.chair_type.trim();
                let chair_note = if chair_lbl.is_empty() {
                    String::new()
                } else {
                    format!(" ({chair_lbl})")
                };
                format!(
                    "{avg_u:.0}×{slant:.0}×{thickness_mm:.0} + 基础环Φ{base_ring_od_mm:.0}×{base_ring_thickness_mm:.0}{chair_note}{slot_tag}"
                )
            } else {
                format!("{avg_u:.0}×{slant:.0}×{thickness_mm:.0}{slot_tag}")
            }
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => format!("瓜瓣{petal_bands}带 Φ{inner_diameter_mm:.0}×{thickness_mm:.0}"),
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => format!(
            "Φ{diameter_mm:.0} 中幅{plate_thickness_mm:.0}/边缘{annular_ring_thickness_mm:.0}"
        ),
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            ..
        } => format!("Φ{diameter_mm:.0}×{thickness_mm:.0} (排板下料)"),
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            ..
        } => format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{height_mm:.0}"),
        MainComponentKind::Gasket { thickness_mm, .. } => {
            // E2：径扩持久化后 BOM 展示扩径后有效内外径
            let (eff_in, eff_out) = kind.gasket_effective_diameters_mm().unwrap_or((0.0, 0.0));
            format!("Φ{eff_out:.0}/Φ{eff_in:.0}×{thickness_mm:.1}")
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            length_mm,
            wave_count,
            ..
        } => format!("DN{inner_diameter_mm:.0} {wave_count}波 L={length_mm:.0}"),
    }
}

/// 根据主构件类型生成制造工艺路线简码
pub(super) const fn main_component_process_route(kind: &MainComponentKind) -> &'static str {
    match kind {
        MainComponentKind::Cylinder { .. } | MainComponentKind::Skirt { .. } => {
            "下料→卷圆→纵缝焊→校圆"
        }
        MainComponentKind::Cone { .. } => "展开下料→卷锥→纵缝焊→校圆",
        MainComponentKind::EllipticalHead { .. }
        | MainComponentKind::SphericalDishedHead { .. } => "下料→压制成形→坡口→检验",
        MainComponentKind::SphereShell { .. } => "瓜瓣下料→压制→坡口→预组装",
        MainComponentKind::FlatCover { .. } => "下料→机加工→坡口",
        MainComponentKind::Tubesheet { .. } => "锻坯/下料→车削→数控钻孔",
        MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
            "排板下料→坡口→现场组焊"
        }
        MainComponentKind::EquipmentFlange { .. } => "锻件外购→复验→组焊",
        MainComponentKind::Gasket { .. } | MainComponentKind::ExpansionJoint { .. } => {
            "外购入库→复验"
        }
    }
}
