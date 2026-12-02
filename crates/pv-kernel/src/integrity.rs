//! L2 建模几何完整性与真实性自检（模型唯一真源门禁）
//!
//! 在 `evaluate_document_cached` 阶段直接对参数化文档与求值网格执行确定性几何校验：
//! 1. 退化尺寸拦截（零/负/非有限直径、壁厚、长度）；
//! 2. 主构件装配链相邻口径错口检测（识别筒体/封头/锥壳/法兰/膨胀节对接台阶）；
//! 3. 接管/人孔轴向越界检测（识别悬空接管或开孔边缘越出父壳体端面）；
//! 4. 主受压壳体网格水密闭合自检（防止非水密薄片破坏剖切与下游体积/重量真源）。

use crate::{ModelingWarning, ModelingWarningSeverity, RenderPart};
use pv_model::{AttachmentKind, MainComponent, MainComponentKind, PvDocument};

/// 主构件对接端面有效内径（仅对按内径对接的回转壳体/法兰返回 `Some((start_di, end_di))`）
fn butt_joint_inner_diameters_mm(kind: &MainComponentKind) -> Option<(f64, f64)> {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm, ..
        }
        | MainComponentKind::EllipticalHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::EquipmentFlange {
            inner_diameter_mm, ..
        }
        | MainComponentKind::ExpansionJoint {
            inner_diameter_mm, ..
        } => Some((*inner_diameter_mm, *inner_diameter_mm)),
        MainComponentKind::Cone { d1_mm, d2_mm, .. } => Some((*d1_mm, *d2_mm)),
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            ..
        } => Some((*bottom_diameter_mm, *top_diameter_mm)),
        MainComponentKind::Gasket { .. }
        | MainComponentKind::Tubesheet { .. }
        | MainComponentKind::SphereShell { .. }
        | MainComponentKind::FlatCover { .. }
        | MainComponentKind::TankBottom { .. }
        | MainComponentKind::TankRoof { .. } => None,
    }
}

/// 检查单个主构件是否存在零/负/非有限几何尺寸
fn check_main_component_dimensions(mc: &MainComponent, warnings: &mut Vec<ModelingWarning>) {
    let invalid = match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            !inner_diameter_mm.is_finite()
                || *inner_diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
                || !length_mm.is_finite()
                || *length_mm <= 0.0
        }
        MainComponentKind::EllipticalHead {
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
        } => {
            !inner_diameter_mm.is_finite()
                || *inner_diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            !d1_mm.is_finite()
                || *d1_mm <= 0.0
                || !d2_mm.is_finite()
                || *d2_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
                || !length_mm.is_finite()
                || *length_mm <= 0.0
        }
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => {
            !top_diameter_mm.is_finite()
                || *top_diameter_mm <= 0.0
                || !bottom_diameter_mm.is_finite()
                || *bottom_diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
                || !height_mm.is_finite()
                || *height_mm <= 0.0
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            ..
        } => {
            !inner_diameter_mm.is_finite()
                || *inner_diameter_mm <= 0.0
                || !outer_diameter_mm.is_finite()
                || *outer_diameter_mm <= *inner_diameter_mm
                || !height_mm.is_finite()
                || *height_mm <= 0.0
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => {
            !outer_diameter_mm.is_finite()
                || *outer_diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            ..
        } => {
            !inner_diameter_mm.is_finite()
                || *inner_diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
                || !length_mm.is_finite()
                || *length_mm <= 0.0
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            let eff_inner_mm = inner_diameter_mm + radial_expand_mm;
            let eff_outer_mm = outer_diameter_mm + radial_expand_mm;
            !inner_diameter_mm.is_finite()
                || *inner_diameter_mm <= 0.0
                || !outer_diameter_mm.is_finite()
                || !radial_expand_mm.is_finite()
                || eff_outer_mm <= eff_inner_mm
                || eff_inner_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            ..
        } => {
            !diameter_mm.is_finite()
                || *diameter_mm <= 0.0
                || !plate_thickness_mm.is_finite()
                || *plate_thickness_mm <= 0.0
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            ..
        } => {
            !diameter_mm.is_finite()
                || *diameter_mm <= 0.0
                || !thickness_mm.is_finite()
                || *thickness_mm <= 0.0
        }
    };

    if invalid {
        warnings.push(ModelingWarning {
            node_id: Some(mc.id),
            part_name: mc.name.clone(),
            code: "DEGENERATE_GEOMETRY",
            message: format!(
                "主构件「{}」存在非正或非有限几何尺寸（{}），请检查直径、壁厚与长度输入",
                mc.name,
                mc.kind.spec_description()
            ),
            severity: ModelingWarningSeverity::Error,
        });
    }
}

/// 检查挂载在筒体/锥壳/裙座上的径向接管与开孔件是否越出父壳体有效长度
fn check_nozzle_bounds_on_parent(mc: &MainComponent, warnings: &mut Vec<ModelingWarning>) {
    let parent_len_mm = match &mc.kind {
        MainComponentKind::Cylinder { length_mm, .. }
        | MainComponentKind::Cone { length_mm, .. } => *length_mm,
        MainComponentKind::Skirt { height_mm, .. } => *height_mm,
        _ => return,
    };
    if !parent_len_mm.is_finite() || parent_len_mm <= 0.0 {
        return;
    }

    for att in &mc.attachments {
        let (dn_mm, axial_offset_mm, wall_thk_opt) = match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                wall_thickness_mm,
                ..
            } => (*dn_mm, *axial_offset_mm, Some(*wall_thickness_mm)),
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                ..
            }
            | AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                ..
            }
            | AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                ..
            }
            | AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                ..
            } => (*dn_mm, *axial_offset_mm, None),
            _ => continue,
        };

        if !dn_mm.is_finite()
            || dn_mm <= 0.0
            || wall_thk_opt.is_some_and(|t| !t.is_finite() || t <= 0.0)
        {
            warnings.push(ModelingWarning {
                node_id: Some(att.id),
                part_name: att.name.clone(),
                code: "DEGENERATE_GEOMETRY",
                message: format!(
                    "接管/开孔件「{}」公称直径或壁厚无效（DN={dn_mm:.1}mm），无法生成可靠开孔几何",
                    att.name
                ),
                severity: ModelingWarningSeverity::Error,
            });
            continue;
        }

        if !axial_offset_mm.is_finite()
            || axial_offset_mm < -1.0
            || axial_offset_mm > parent_len_mm + 1.0
        {
            warnings.push(ModelingWarning {
                node_id: Some(att.id),
                part_name: att.name.clone(),
                code: "NOZZLE_OUT_OF_BOUNDS",
                message: format!(
                    "接管「{}」轴向定位 {axial_offset_mm:.1}mm 超出父壳体「{}」有效长度范围 [0, {parent_len_mm:.1}]mm，存在悬空/脱焊风险",
                    att.name, mc.name
                ),
                severity: ModelingWarningSeverity::Error,
            });
        } else {
            let half_dn = dn_mm * 0.5;
            if axial_offset_mm - half_dn < -1.0 || axial_offset_mm + half_dn > parent_len_mm + 1.0 {
                warnings.push(ModelingWarning {
                    node_id: Some(att.id),
                    part_name: att.name.clone(),
                    code: "NOZZLE_EDGE_CROSSES_SEAM",
                    message: format!(
                        "接管「{}」(DN{dn_mm:.0}, 轴向 {axial_offset_mm:.1}mm) 开孔边缘超出父壳体「{}」端面 [0, {parent_len_mm:.1}]mm，可能与环焊缝干涉",
                        att.name, mc.name
                    ),
                    severity: ModelingWarningSeverity::Warning,
                });
            }
        }
    }

    // 换热管束拉杆规格与 GB/T 151-2014 最低标准校核
    let parent_di_mm = mc.kind.end_diameter_mm();
    for att in &mc.attachments {
        if let AttachmentKind::TubeBundle {
            tube_od_mm,
            tie_rod_count,
            tie_rod_dia_mm,
            tie_rod_tube_indices,
            ..
        } = &att.kind
            && let Some(std_rod) = pv_standards::find_gb151_tie_rod(*tube_od_mm, parent_di_mm)
        {
            let eff_count = if !tie_rod_tube_indices.is_empty() {
                tie_rod_tube_indices.len() as u32
            } else if *tie_rod_count > 0 {
                *tie_rod_count
            } else {
                std_rod.min_count
            };
            let eff_dia = if *tie_rod_dia_mm > 0.0 {
                *tie_rod_dia_mm
            } else {
                std_rod.tie_rod_dia_mm
            };
            if eff_count < std_rod.min_count || eff_dia + 0.1 < std_rod.tie_rod_dia_mm {
                warnings.push(ModelingWarning {
                    node_id: Some(att.id),
                    part_name: att.name.clone(),
                    code: "TIE_ROD_BELOW_GB151_MIN",
                    message: format!(
                        "换热管束「{}」拉杆配置（{eff_count}根 Φ{eff_dia:.0}）低于 GB/T 151-2014 最低要求（至少 {}根 Φ{:.0}）",
                        att.name, std_rod.min_count, std_rod.tie_rod_dia_mm
                    ),
                    severity: ModelingWarningSeverity::Warning,
                });
            }
        }
    }
}

/// 对整台设备文档与求值后的渲染网格执行几何完整性自检
#[must_use]
pub(crate) fn check_document_geometry_integrity(
    doc: &PvDocument,
    parts: &[RenderPart],
) -> Vec<ModelingWarning> {
    let mut warnings = Vec::new();

    for ap in &doc.assemblies {
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            check_main_component_dimensions(mc, &mut warnings);
            check_nozzle_bounds_on_parent(mc, &mut warnings);

            if idx > 0 {
                let prev = &ap.main_chain[idx - 1];
                // 下封头套入裙座搭接焊属于合法塔器结构，不按常规端面对接判错
                if pv_model::is_skirt_nested_bottom_head(Some(prev), mc) {
                    continue;
                }
                if let (Some((_, prev_end_di)), Some((curr_start_di, _))) = (
                    butt_joint_inner_diameters_mm(&prev.kind),
                    butt_joint_inner_diameters_mm(&mc.kind),
                ) {
                    let diff = (prev_end_di - curr_start_di).abs();
                    if diff > 2.0 {
                        warnings.push(ModelingWarning {
                            node_id: Some(mc.id),
                            part_name: mc.name.clone(),
                            code: "MAIN_CHAIN_DIAMETER_MISMATCH",
                            message: format!(
                                "装配链「{}」相邻主构件口径错口：「{}」末端内径 {prev_end_di:.1}mm 与「{}」起始内径 {curr_start_di:.1}mm 相差 {diff:.1}mm（需补充变径锥壳或统一内径）",
                                ap.name, prev.name, mc.name
                            ),
                            severity: ModelingWarningSeverity::Warning,
                        });
                    }
                }
            }
        }
    }

    // 主壳体水密性检查：可见且不透明的主壳体若非闭合水密实体，剖切封口与体积真源均不可靠
    for part in parts {
        if part.is_shell
            && part.visual.visible
            && part.visual.alpha >= 245
            && !part.mesh.vertices.is_empty()
            && !part.mesh.is_watertight_closed()
        {
            warnings.push(ModelingWarning {
                node_id: Some(part.node_id),
                part_name: part.name.clone(),
                code: "NON_WATERTIGHT_SOLID",
                message: format!(
                    "主壳体「{}」三维网格未闭合水密，剖切封口与实体体积积分可能存在偏差",
                    part.name
                ),
                severity: ModelingWarningSeverity::Warning,
            });
        }
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluate_document;
    use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_v1101_vertical_ptfe_tank};

    #[test]
    fn builtin_presets_have_no_geometry_integrity_errors() {
        for doc in [
            preset_v1101_vertical_ptfe_tank(),
            preset_3e_128_kettle_exchanger(),
        ] {
            let scene = evaluate_document(&doc);
            let errors: Vec<&ModelingWarning> = scene
                .modeling_warnings
                .iter()
                .filter(|w| w.severity == ModelingWarningSeverity::Error)
                .collect();
            assert!(
                errors.is_empty(),
                "预设 {} 不应出现 Error 级几何缺陷，实际：{errors:?}",
                doc.title
            );
        }
    }

    #[test]
    fn detects_main_chain_diameter_mismatch() {
        let mut doc = preset_v1101_vertical_ptfe_tank();
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(cyl) = ap
                .main_chain
                .iter_mut()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            && let MainComponentKind::Cylinder {
                inner_diameter_mm, ..
            } = &mut cyl.kind
        {
            *inner_diameter_mm += 300.0;
        }
        let scene = evaluate_document(&doc);
        assert!(
            scene
                .modeling_warnings
                .iter()
                .any(|w| w.code == "MAIN_CHAIN_DIAMETER_MISMATCH"),
            "相邻主构件内径相差 300mm 必须触发 MAIN_CHAIN_DIAMETER_MISMATCH 告警"
        );
    }

    #[test]
    fn detects_nozzle_axial_out_of_bounds() {
        let mut doc = preset_v1101_vertical_ptfe_tank();
        let mut mutated = false;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { length_mm, .. } = mc.kind {
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle {
                            axial_offset_mm, ..
                        } = &mut att.kind
                        {
                            *axial_offset_mm = length_mm + 500.0;
                            mutated = true;
                            break;
                        }
                    }
                }
                if mutated {
                    break;
                }
            }
            if mutated {
                break;
            }
        }
        assert!(mutated);
        let scene = evaluate_document(&doc);
        assert!(
            scene.modeling_warnings.iter().any(|w| {
                w.code == "NOZZLE_OUT_OF_BOUNDS" && w.severity == ModelingWarningSeverity::Error
            }),
            "接管轴向超出父筒体长度必须触发 Error 级 NOZZLE_OUT_OF_BOUNDS 告警"
        );
    }
}
