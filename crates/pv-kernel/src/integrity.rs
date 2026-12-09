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

    // 换热管束拉杆规格与 GB/T 151-2026 最低标准校核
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
                        "换热管束「{}」拉杆配置（{eff_count}根 Φ{eff_dia:.0}）低于 GB/T 151-2026 最低要求（至少 {}根 Φ{:.0}）",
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
        check_tubesheet_bundle_consistency(ap, &mut warnings);
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            check_main_component_dimensions(mc, &mut warnings);
            check_nozzle_bounds_on_parent(mc, &mut warnings);

            if idx > 0 {
                let prev = &ap.main_chain[idx - 1];
                // 下封头套入裙座搭接焊属于合法塔器结构，不按常规端面对接判错
                if pv_model::is_skirt_nested_bottom_head(Some(prev), mc) {
                    continue;
                }
                // 浮头式等变径配对设备法兰（如 DN500 壳体法兰 + DN600 外头盖法兰）：外径与螺栓孔数匹配即合法配对
                let is_paired_stepped_flange = matches!(
                    (&prev.kind, &mc.kind),
                    (
                        MainComponentKind::EquipmentFlange {
                            outer_diameter_mm: od1,
                            bolt_count: n1,
                            ..
                        },
                        MainComponentKind::EquipmentFlange {
                            outer_diameter_mm: od2,
                            bolt_count: n2,
                            ..
                        },
                    ) if (od1 - od2).abs() <= 5.0 && n1 == n2 && *n1 >= 4
                );
                if is_paired_stepped_flange {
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
            && !part.mesh.is_closed_solid()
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

/// Checks persisted tubesheet fields against the generated tube-hole table in the same chain.
fn check_tubesheet_bundle_consistency(
    assembly: &pv_model::AssemblyPoint,
    warnings: &mut Vec<ModelingWarning>,
) {
    let bundles: Vec<_> = assembly
        .main_chain
        .iter()
        .flat_map(|component| component.attachments.iter())
        .filter_map(|attachment| {
            let spec = pv_model::tube_hole_table::TubeHoleTableSpec::from_bundle(&attachment.kind)?;
            let table = pv_model::tube_hole_table::build_tube_hole_table(&spec);
            Some((attachment, spec, table))
        })
        .collect();

    for tubesheet in &assembly.main_chain {
        let MainComponentKind::Tubesheet {
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
            ..
        } = &tubesheet.kind
        else {
            continue;
        };
        let Some((bundle, spec, table)) = bundles.first() else {
            continue;
        };

        let od_mismatch = (tube_od_mm - spec.tube_od_mm).abs() > 1e-6;
        let pitch_mismatch = (tube_pitch_mm - spec.pitch_mm).abs() > 1e-6;
        let count_mismatch = *hole_count as usize != table.tube_pass_count();
        if od_mismatch || pitch_mismatch || count_mismatch {
            let mut conflicts = Vec::new();
            if od_mismatch {
                conflicts.push(format!(
                    "管外径管板 {:.2} mm / 管束 {:.2} mm",
                    tube_od_mm, spec.tube_od_mm
                ));
            }
            if pitch_mismatch {
                conflicts.push(format!(
                    "管心距管板 {:.2} mm / 管束 {:.2} mm",
                    tube_pitch_mm, spec.pitch_mm
                ));
            }
            if count_mismatch {
                conflicts.push(format!(
                    "孔数管板 {} / 孔表 {}",
                    hole_count,
                    table.tube_pass_count()
                ));
            }
            warnings.push(ModelingWarning {
                node_id: Some(tubesheet.id),
                part_name: tubesheet.name.clone(),
                code: "TUBESHEET_BUNDLE_MISMATCH",
                message: format!(
                    "管板「{}」与同装配链管束「{}」数据不一致：{}。请依据批准图核定后统一节点参数",
                    tubesheet.name,
                    bundle.name,
                    conflicts.join("；")
                ),
                severity: ModelingWarningSeverity::Error,
            });
        }
        if table.has_negative_ligament() {
            warnings.push(ModelingWarning {
                node_id: Some(tubesheet.id),
                part_name: tubesheet.name.clone(),
                code: "TUBESHEET_HOLE_LIGAMENT_INVALID",
                message: format!(
                    "管板「{}」共享孔表最小孔桥为 {:.2} mm，成孔直径 Φ{:.2} mm 与孔位布局发生重叠",
                    tubesheet.name, table.min_ligament_mm, table.drilled_dia_mm
                ),
                severity: ModelingWarningSeverity::Error,
            });
        }
        let limit_r = spec.outer_limit_dia_mm.max(0.0) * 0.5;
        let outside_layout = table.entries.iter().any(|entry| {
            entry.x_mm.hypot(entry.y_mm) + entry.drilled_dia_mm * 0.5 > limit_r + 1e-6
        });
        if outside_layout {
            warnings.push(ModelingWarning {
                node_id: Some(tubesheet.id),
                part_name: tubesheet.name.clone(),
                code: "TUBESHEET_HOLE_LAYOUT_OUTSIDE_LIMIT",
                message: format!(
                    "管板「{}」共享孔表存在超出布管限定圆 {:.2} mm 的孔位",
                    tubesheet.name, spec.outer_limit_dia_mm
                ),
                severity: ModelingWarningSeverity::Error,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluate_document;
    use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_v1101_vertical_ptfe_tank};

    #[test]
    fn builtin_presets_have_no_geometry_integrity_errors() {
        let doc = preset_v1101_vertical_ptfe_tank();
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

    #[test]
    fn detects_tubesheet_bundle_pitch_and_hole_count_mismatch() {
        let mut doc = preset_3e_128_kettle_exchanger();
        for component in doc
            .assemblies
            .iter_mut()
            .flat_map(|assembly| assembly.main_chain.iter_mut())
        {
            if let MainComponentKind::Tubesheet {
                tube_pitch_mm,
                hole_count,
                ..
            } = &mut component.kind
            {
                *tube_pitch_mm = 36.0;
                *hole_count = 680;
            }
        }
        let scene = evaluate_document(&doc);
        let warnings: Vec<_> = scene
            .modeling_warnings
            .iter()
            .filter(|warning| warning.code == "TUBESHEET_BUNDLE_MISMATCH")
            .collect();

        assert_eq!(warnings.len(), 2, "TS1 和 TS2 均应发现管板与管束参数冲突");
        for warning in warnings {
            assert_eq!(warning.severity, ModelingWarningSeverity::Error);
            assert!(
                warning
                    .message
                    .contains("管心距管板 36.00 mm / 管束 44.00 mm")
            );
            assert!(warning.message.contains("孔数管板 680 / 孔表 637"));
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

    #[test]
    fn floating_head_paired_stepped_flanges_exempt_mismatch_and_generate_bolts() {
        use pv_model::{AssemblyPoint, MfgStatus, Orientation, PartVisual};

        let mut doc = pv_model::presets::empty_document(0);
        doc.assemblies.clear();
        let f1_id = doc.alloc_id();
        let f2_id = doc.alloc_id();
        let ap_id = doc.alloc_id();
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "浮头异径法兰段".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![
                MainComponent {
                    id: f1_id,
                    name: "壳程非标法兰(DN500)".to_string(),
                    material: "20II".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EquipmentFlange {
                        inner_diameter_mm: 500.0,
                        outer_diameter_mm: 795.0,
                        height_mm: 75.0,
                        bolt_count: 20,
                        facing: "RF".to_string(),
                        pn_mpa: 1.6,
                        flipped: true,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                MainComponent {
                    id: f2_id,
                    name: "外头盖法兰(DN600)".to_string(),
                    material: "20II".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EquipmentFlange {
                        inner_diameter_mm: 600.0,
                        outer_diameter_mm: 795.0,
                        height_mm: 75.0,
                        bolt_count: 20,
                        facing: "RF".to_string(),
                        pn_mpa: 1.6,
                        flipped: false,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
            ],
        });

        let scene = evaluate_document(&doc);
        assert!(
            !scene
                .modeling_warnings
                .iter()
                .any(|w| w.code == "MAIN_CHAIN_DIAMETER_MISMATCH"),
            "外径与螺栓孔数匹配的浮头异径非标配对法兰不应触发 MAIN_CHAIN_DIAMETER_MISMATCH"
        );
        assert_eq!(
            scene.instanced_fasteners.len(),
            1,
            "浮头异径配对法兰应生成 1 组贯通螺栓"
        );
        assert_eq!(scene.instanced_fasteners[0].instances.len(), 20);
    }

    #[test]
    fn flange_extended_tubesheet_generates_perforated_bolt_ring() {
        use pv_model::{AssemblyPoint, MfgStatus, Orientation, PartVisual};

        let mut doc = pv_model::presets::empty_document(0);
        doc.assemblies.clear();
        let f_id = doc.alloc_id();
        let g_id = doc.alloc_id();
        let ts_id = doc.alloc_id();
        let ap_id = doc.alloc_id();
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "兼作法兰管板段".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![
                MainComponent {
                    id: f_id,
                    name: "管箱法兰".to_string(),
                    material: "20II".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::EquipmentFlange {
                        inner_diameter_mm: 500.0,
                        outer_diameter_mm: 660.0,
                        height_mm: 65.0,
                        bolt_count: 20,
                        facing: "RF".to_string(),
                        pn_mpa: 1.6,
                        flipped: true,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                MainComponent {
                    id: g_id,
                    name: "管程垫片".to_string(),
                    material: "缠绕垫".to_string(),
                    density_kg_m3: 2200.0,
                    kind: MainComponentKind::Gasket {
                        inner_diameter_mm: 520.0,
                        outer_diameter_mm: 560.0,
                        thickness_mm: 4.5,
                        radial_expand_mm: 0.0,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
                MainComponent {
                    id: ts_id,
                    name: "固定管板".to_string(),
                    material: "16MnIII".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Tubesheet {
                        outer_diameter_mm: 660.0,
                        thickness_mm: 44.0,
                        tube_od_mm: 19.0,
                        tube_pitch_mm: 25.0,
                        hole_count: 203,
                    },
                    attachments: Vec::new(),
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                },
            ],
        });

        let scene = evaluate_document(&doc);
        let ts_part = scene.parts.iter().find(|p| p.node_id == ts_id);
        assert!(ts_part.is_some(), "固定管板应生成渲染件");
        if let Some(part) = ts_part {
            assert!(
                part.mesh.vertices.len() > 1000,
                "兼作法兰管板应生成带真实螺栓通孔的网格，实际顶点数 {}",
                part.mesh.vertices.len()
            );
        }
    }
}
