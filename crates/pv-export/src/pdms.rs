//! Phase 3 AVEVA PDMS / E3D / SP3D 工厂配管深度接口导出器（`.mac` PML 宏脚本）
//!
//! 将 `PvDocument` 的设备基础实体（`CYLI` / `DISH` / `CONE` / `SNOUT`）与全部工艺接管（`NOZZ` 含位号、DN、PN、空间坐标与方位）
//! 导出为可直接导入 AVEVA PDMS / E3D 的标准设备建模宏脚本，实现化工装置三维配管提资零手工重绘。

use crate::dto::{ExportReport, ExportStats};
use crate::error::ExportError;
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

/// PDMS / E3D 宏脚本导出配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PdmsExportOptions {
    /// 目标 ZONE 路径（默认 `/EQUI_ZONE`）
    pub target_zone: String,
    /// 法兰规范前缀（默认 `/A150` 或 `/HG20592`）
    pub nozzle_spec_prefix: String,
}

impl Default for PdmsExportOptions {
    fn default() -> Self {
        Self {
            target_zone: "/EQUI_ZONE".to_string(),
            nozzle_spec_prefix: "/HG20592".to_string(),
        }
    }
}

fn sanitize_pdms_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "EQUIP".to_string()
    } else {
        cleaned
    }
}

fn sanitize_pml_desc(raw: &str) -> String {
    raw.replace('\'', "''").replace(['\r', '\n'], " ")
}

/// 内存生成 AVEVA PDMS / E3D `.mac` 设备与管口提资宏脚本
pub fn export_pdms_macro_to_string(
    doc: &PvDocument,
    options: &PdmsExportOptions,
) -> Result<(String, ExportReport), ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无装配点，无法生成 PDMS/E3D 宏脚本".to_string(),
        ));
    }

    let eq_name = sanitize_pdms_name(&doc.meta.equipment_tag);
    let mut out = String::with_capacity(4096);
    let mut entity_count = 0_usize;

    let _ = writeln!(out, "$* PVStudio AVEVA PDMS / E3D Equipment Macro (.mac)");
    let _ = writeln!(
        out,
        "$* Equipment: {} ({}) | Code: {}",
        doc.meta.equipment_tag, doc.meta.equipment_name, doc.meta.design_code
    );
    let _ = writeln!(out, "{}", options.target_zone);
    let _ = writeln!(out, "NEW EQUI /{eq_name}");
    let _ = writeln!(
        out,
        "  DESC '{} | P={:.2}MPa T={:.1}C'",
        sanitize_pml_desc(&doc.meta.equipment_name),
        doc.meta.design_pressure_a_mpa,
        doc.meta.design_temp_a_c
    );
    let _ = writeln!(out, "  POS E 0 N 0 U 0");

    for ap in &doc.assemblies {
        let is_horizontal = matches!(ap.orientation, Orientation::Horizontal);
        let mut cursor_mm = 0.0_f64;

        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let adv = mc.kind.axial_advance_mm();
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - adv
            } else {
                cursor_mm
            };
            let mid_z = seg_cursor_mm + adv * 0.5;
            let pos_str = if is_horizontal {
                format!("E {mid_z:.1} N 0 U 0")
            } else {
                format!("E 0 N 0 U {mid_z:.1}")
            };
            let ori_str = if is_horizontal {
                "ORI Y IS U AND Z IS E"
            } else {
                "ORI Y IS N AND Z IS U"
            };

            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let _ = writeln!(out, "  NEW CYLI");
                    let _ = writeln!(out, "    $* Part {}: {}", idx + 1, mc.name);
                    let _ = writeln!(out, "    DIAM {od:.1} HEIG {length_mm:.1}");
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let h = inner_diameter_mm * 0.25 + straight_flange_mm;
                    let _ = writeln!(out, "  NEW DISH");
                    let _ = writeln!(out, "    $* Part {}: {}", idx + 1, mc.name);
                    let _ = writeln!(out, "    DIAM {od:.1} HEIG {h:.1} RADI {:.1}", od * 0.17);
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;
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
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let h = pv_model::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    ) + straight_flange_mm;
                    let kn_r = if *knuckle_radius_mm > 0.0 {
                        *knuckle_radius_mm
                    } else {
                        od * 0.10
                    };
                    let _ = writeln!(out, "  NEW DISH");
                    let _ = writeln!(out, "    $* {} {}: {}", head_kind.label(), idx + 1, mc.name);
                    let _ = writeln!(out, "    DIAM {od:.1} HEIG {h:.1} RADI {kn_r:.1}");
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let _ = writeln!(out, "  NEW CONE");
                    let _ = writeln!(out, "    $* Part {}: {}", idx + 1, mc.name);
                    let _ = writeln!(
                        out,
                        "    DBOT {:.1} DTOP {:.1} HEIG {length_mm:.1}",
                        d1_mm + 2.0 * thickness_mm,
                        d2_mm + 2.0 * thickness_mm
                    );
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => {
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let _ = writeln!(out, "  NEW DISH");
                    let _ = writeln!(out, "    $* SphereShell {}: {}", idx + 1, mc.name);
                    let _ = writeln!(out, "    DIAM {od:.1} HEIG {od:.1}");
                    let _ = writeln!(out, "    POS {pos_str}");
                    entity_count += 1;
                }
                MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    top_diameter_mm,
                    thickness_mm,
                    height_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_size,
                    anchor_bolt_circle_mm,
                    ..
                } => {
                    let _ = writeln!(out, "  NEW CONE");
                    let _ = writeln!(out, "    $* Skirt {}: {}", idx + 1, mc.name);
                    let _ = writeln!(
                        out,
                        "    DBOT {:.1} DTOP {:.1} HEIG {height_mm:.1}",
                        bottom_diameter_mm + 2.0 * thickness_mm,
                        top_diameter_mm + 2.0 * thickness_mm
                    );
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;

                    if *base_ring_od_mm > 0.0 && *base_ring_thickness_mm > 0.0 {
                        let br_mid_z = seg_cursor_mm + base_ring_thickness_mm * 0.5;
                        let br_pos = if is_horizontal {
                            format!("E {br_mid_z:.1} N 0 U 0")
                        } else {
                            format!("E 0 N 0 U {br_mid_z:.1}")
                        };
                        let _ = writeln!(out, "  NEW CYLI");
                        let _ = writeln!(
                            out,
                            "    $* BaseRing {}: OD={base_ring_od_mm:.1} t={base_ring_thickness_mm:.1} Bolts={anchor_bolt_count}-{anchor_bolt_size} BCD={anchor_bolt_circle_mm:.1}",
                            mc.name
                        );
                        let _ = writeln!(
                            out,
                            "    DIAM {base_ring_od_mm:.1} HEIG {base_ring_thickness_mm:.1}"
                        );
                        let _ = writeln!(out, "    POS {br_pos}");
                        let _ = writeln!(out, "    {ori_str}");
                        entity_count += 1;
                    }
                }
                MainComponentKind::TankRoof {
                    diameter_mm,
                    rise_height_mm,
                    ..
                } => {
                    let _ = writeln!(out, "  NEW CONE");
                    let _ = writeln!(out, "    $* TankRoof {}: {}", idx + 1, mc.name);
                    let _ = writeln!(
                        out,
                        "    DBOT {diameter_mm:.1} DTOP 50.0 HEIG {rise_height_mm:.1}"
                    );
                    let _ = writeln!(out, "    POS {pos_str}");
                    let _ = writeln!(out, "    {ori_str}");
                    entity_count += 1;
                }
                _ => {}
            }

            // 导出全部工艺接管及配管接口 NOZZ（含排净/手孔/视镜/安全阀/呼吸阀，确保配管提资零遗漏）
            for att in &mc.attachments {
                let nozz_params: Option<(f64, f64, f64, f64, f64, &str)> = match &att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        pn_mpa,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        *pn_mpa,
                        "",
                    )),
                    AttachmentKind::DrainAndVentSet {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        pn_mpa,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        *pn_mpa,
                        "排净/放空",
                    )),
                    AttachmentKind::Handhole {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        pn_mpa,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        *pn_mpa,
                        "手孔",
                    )),
                    AttachmentKind::SightGlass {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        pn_mpa,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        *pn_mpa,
                        "视镜",
                    )),
                    AttachmentKind::SafetyReliefDevice {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        set_pressure_mpa,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        *set_pressure_mpa,
                        "安全泄放",
                    )),
                    AttachmentKind::BreatherAndArrestor {
                        dn_mm,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => Some((
                        *dn_mm,
                        *projection_mm,
                        *axial_offset_mm,
                        *angle_deg,
                        0.25,
                        "呼吸阀",
                    )),
                    _ => None,
                };
                if let Some((dn_mm, projection_mm, axial_offset_mm, angle_deg, pn_mpa, kind_note)) =
                    nozz_params
                {
                    let noz_tag = sanitize_pdms_name(&att.name);
                    let z_noz = seg_cursor_mm + axial_offset_mm;
                    let ang_rad = angle_deg.to_radians();
                    let dx = projection_mm * ang_rad.cos();
                    let dy = projection_mm * ang_rad.sin();
                    let noz_pos = if is_horizontal {
                        format!("E {z_noz:.1} N {:.1} U {:.1}", -dy, dx)
                    } else {
                        format!("E {dx:.1} N {dy:.1} U {z_noz:.1}")
                    };
                    let _ = writeln!(out, "  NEW NOZZ /{eq_name}-{noz_tag}");
                    if pn_mpa <= 0.0 {
                        let _ = writeln!(
                            out,
                            "    CATREF {}/DN{:.0}_SLEEVE",
                            options.nozzle_spec_prefix, dn_mm
                        );
                    } else {
                        let _ = writeln!(
                            out,
                            "    CATREF {}/DN{:.0}_PN{:.0}",
                            options.nozzle_spec_prefix,
                            dn_mm,
                            pn_mpa * 10.0
                        );
                    }
                    let _ = writeln!(out, "    HEIG {:.1}", (projection_mm * 0.35).max(150.0));
                    let _ = writeln!(out, "    POS {noz_pos}");
                    let suffix = if kind_note.is_empty() {
                        String::new()
                    } else {
                        format!(" [{kind_note}]")
                    };
                    let clean_att_name = sanitize_pml_desc(&att.name);
                    if pn_mpa <= 0.0 {
                        let _ = writeln!(
                            out,
                            "    DESC '{clean_att_name} DN{:.0} 无焊法兰{suffix}'",
                            dn_mm
                        );
                    } else {
                        let _ = writeln!(
                            out,
                            "    DESC '{clean_att_name} DN{:.0} PN{:.1}{suffix}'",
                            dn_mm, pn_mpa
                        );
                    }
                    entity_count += 1;
                } else if let AttachmentKind::CustomPart {
                    shape,
                    axial_offset_mm,
                    angle_deg,
                    radial_offset_mm,
                    ..
                } = &att.kind
                {
                    let z_cp = seg_cursor_mm + axial_offset_mm;
                    let r_base = if *radial_offset_mm > 0.0 {
                        *radial_offset_mm
                    } else {
                        mc.kind.end_diameter_mm() * 0.5 + 120.0
                    };
                    let ang_rad = angle_deg.to_radians();
                    let dx = r_base * ang_rad.cos();
                    let dy = r_base * ang_rad.sin();
                    let cp_pos = if is_horizontal {
                        format!("E {z_cp:.1} N {:.1} U {:.1}", -dy, dx)
                    } else {
                        format!("E {dx:.1} N {dy:.1} U {z_cp:.1}")
                    };
                    let [ex, ey, ez] = shape.bounding_extents_mm();
                    let _ = writeln!(out, "  NEW BOX");
                    let _ = writeln!(out, "    $* CustomPart: {}", sanitize_pml_desc(&att.name));
                    let _ = writeln!(out, "    XLEN {ex:.1} YLEN {ey:.1} ZLEN {ez:.1}");
                    let _ = writeln!(out, "    POS {cp_pos}");
                    entity_count += 1;
                }
            }

            if !nested_in_skirt {
                cursor_mm += adv;
            }
        }
    }

    out.push_str("END\n");

    let report = ExportReport {
        format: "AVEVA PDMS / E3D Macro (.mac)".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: out.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings: Vec::new(),
    };
    Ok((out, report))
}

/// 写出 AVEVA PDMS / E3D `.mac` 宏文件
pub fn export_pdms_macro_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    options: &PdmsExportOptions,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_pdms_macro_to_string(doc, options)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 PDMS 导出目录失败: {e}")))?;
    }
    std::fs::write(path_ref, content.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入 PDMS .mac 失败: {e}")))?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn pdms_macro_exports_equipment_primitives_and_nozzles() -> Result<(), ExportError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let (mac, report) = export_pdms_macro_to_string(&doc, &PdmsExportOptions::default())?;
        assert!(mac.contains("NEW EQUI /3E-128"));
        assert!(mac.contains("NEW CYLI"));
        assert!(mac.contains("NEW NOZZ /3E-128-D1"));
        assert!(report.stats.entity_count >= 15);
        Ok(())
    }

    #[test]
    fn pdms_macro_exports_y101_skirt_base_ring_and_drain_nozzle() -> Result<(), ExportError> {
        let doc = presets::preset_y101_spray_tower();
        let (mac, _report) = export_pdms_macro_to_string(&doc, &PdmsExportOptions::default())?;
        assert!(mac.contains("BaseRing"), "应导出裙座基础环 CYLI 实体");
        assert!(
            mac.contains("DIAM 2824.0 HEIG 28.0"),
            "基础环尺寸应为 Φ2824×28"
        );
        assert!(mac.contains("排净/放空"), "应导出下封头排净弯管口作为 NOZZ");
        Ok(())
    }

    #[test]
    fn pdms_macro_exports_custom_part_box_and_escapes_quotes() -> Result<(), ExportError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.equipment_name = "PTFE'衬氟罐".to_string();
        if let Some(mc) = doc
            .assemblies
            .first_mut()
            .and_then(|a| a.main_chain.get_mut(1))
        {
            mc.attachments.push(pv_model::Attachment {
                id: 99901,
                name: "防爆接线箱".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::CustomPart {
                    part_no: "JB-01".to_string(),
                    shape: pv_model::CustomPartShape::Box {
                        length_mm: 300.0,
                        width_mm: 200.0,
                        height_mm: 150.0,
                    },
                    axial_offset_mm: 500.0,
                    angle_deg: 90.0,
                    radial_offset_mm: 0.0,
                    rot_deg: [0.0; 3],
                    override_weight_kg: None,
                    is_purchased: true,
                    remark: String::new(),
                },
                visual: pv_model::PartVisual::default(),
                mfg: pv_model::MfgStatus::default(),
            });
        }
        let (mac, _) = export_pdms_macro_to_string(&doc, &PdmsExportOptions::default())?;
        assert!(
            mac.contains("PTFE''衬氟罐"),
            "DESC 中的单引号应按 PML 规则转义"
        );
        assert!(mac.contains("NEW BOX"), "自定义部件应导出为 PDMS BOX 包络");
        assert!(mac.contains("XLEN 300.0 YLEN 200.0 ZLEN 150.0"));
        Ok(())
    }
}
