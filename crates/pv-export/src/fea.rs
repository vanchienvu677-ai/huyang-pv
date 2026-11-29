//! Phase 3 有限元（FEA）抽中面降维前处理导出器（ABAQUS `.inp` 壳单元 S4R/S3R）
//!
//! 沿圆筒、锥壳、2:1 椭圆封头、球壳、罐顶的几何中面（`R_mid = R_in + t/2`）生成结构化中面壳单元，
//! 输出包含 `*NODE`、`*ELEMENT, TYPE=S4R`、`*SHELL SECTION` 与设计压力载荷说明的 `.inp` 文件，
//! 可直接导入 ABAQUS / CalculiX / ANSYS Workbench 进行薄壳强度与屈曲分析。

use crate::dto::{ExportReport, ExportStats};
use crate::error::ExportError;
use pv_model::{MainComponentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write as _;
use std::path::Path;

/// FEA 抽中面网格导出配置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FeaExportOptions {
    /// 周向单元划分数（默认 32）
    pub circumferential_divs: usize,
    /// 轴向参考单元尺寸（mm，默认 250.0）
    pub target_element_size_mm: f64,
}

impl Default for FeaExportOptions {
    fn default() -> Self {
        Self {
            circumferential_divs: 32,
            target_element_size_mm: 250.0,
        }
    }
}

/// 内存生成 ABAQUS `.inp` 中面壳单元前处理文件
pub fn export_fea_inp_to_string(
    doc: &PvDocument,
    options: &FeaExportOptions,
) -> Result<(String, ExportReport), ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无装配点，无法抽取 FEA 中面网格".to_string(),
        ));
    }

    let c_divs = options.circumferential_divs.clamp(12, 128);
    let elem_sz = options.target_element_size_mm.clamp(20.0, 2000.0);

    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut sections: Vec<(String, f64, Vec<[usize; 4]>)> = Vec::new();

    for (ap_idx, ap) in doc.assemblies.iter().enumerate() {
        let mut z_cursor = 0.0_f64;
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let seg_z0 = if nested_in_skirt {
                z_cursor - adv
            } else {
                z_cursor
            };
            let set_name = if ap_idx == 0 {
                format!("SHELL_PART_{}", mc_idx + 1)
            } else {
                format!("AP{}_SHELL_PART_{}", ap_idx + 1, mc_idx + 1)
            };
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let r_mid = inner_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let z_divs = ((*length_mm / elem_sz).ceil() as usize).clamp(2, 64);
                    let quads = emit_revolved_shell(
                        &mut nodes,
                        c_divs,
                        &(0..=z_divs)
                            .map(|j| (r_mid, seg_z0 + length_mm * (j as f64 / z_divs as f64)))
                            .collect::<Vec<_>>(),
                    );
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::Skirt {
                    top_diameter_mm,
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    ..
                } => {
                    let r1 = bottom_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let r2 = top_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let z_divs = ((*height_mm / elem_sz).ceil() as usize).clamp(2, 48);
                    let prof: Vec<(f64, f64)> = (0..=z_divs)
                        .map(|j| {
                            let t = j as f64 / z_divs as f64;
                            (r1 + (r2 - r1) * t, seg_z0 + height_mm * t)
                        })
                        .collect();
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let r1 = d1_mm * 0.5 + thickness_mm * 0.5;
                    let r2 = d2_mm * 0.5 + thickness_mm * 0.5;
                    let z_divs = ((*length_mm / elem_sz).ceil() as usize).clamp(2, 48);
                    let prof: Vec<(f64, f64)> = (0..=z_divs)
                        .map(|j| {
                            let t = j as f64 / z_divs as f64;
                            (r1 + (r2 - r1) * t, seg_z0 + length_mm * t)
                        })
                        .collect();
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    flipped,
                    ..
                } => {
                    let r_mid = inner_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let dome_h = r_mid * 0.5;
                    let total_h = dome_h + straight_flange_mm;
                    let v_divs = 8_usize;
                    let mut prof = Vec::with_capacity(v_divs + 2);
                    let map_z = |lz: f64| {
                        if *flipped {
                            seg_z0 + (total_h - lz)
                        } else {
                            seg_z0 + lz
                        }
                    };
                    if *straight_flange_mm > 1e-3 {
                        prof.push((r_mid, map_z(0.0)));
                    }
                    for j in 0..=v_divs {
                        let phi = (j as f64 / v_divs as f64) * (FRAC_PI_2 * 0.96);
                        prof.push((
                            r_mid * phi.cos(),
                            map_z(straight_flange_mm + dome_h * phi.sin()),
                        ));
                    }
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    flipped,
                    ..
                } => {
                    let r_mid = inner_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let dome_h = pv_model::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    ) + thickness_mm * 0.5;
                    let total_h = dome_h + straight_flange_mm;
                    let v_divs = 8_usize;
                    let mut prof = Vec::with_capacity(v_divs + 2);
                    let map_z = |lz: f64| {
                        if *flipped {
                            seg_z0 + (total_h - lz)
                        } else {
                            seg_z0 + lz
                        }
                    };
                    if *straight_flange_mm > 1e-3 {
                        prof.push((r_mid, map_z(0.0)));
                    }
                    for j in 0..=v_divs {
                        let phi = (j as f64 / v_divs as f64) * (FRAC_PI_2 * 0.96);
                        prof.push((
                            r_mid * phi.cos(),
                            map_z(straight_flange_mm + dome_h * phi.sin()),
                        ));
                    }
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => {
                    let r_mid = inner_diameter_mm * 0.5 + thickness_mm * 0.5;
                    let v_divs = 14_usize;
                    let prof: Vec<(f64, f64)> = (0..=v_divs)
                        .map(|j| {
                            let th = 0.08 + (j as f64 / v_divs as f64) * (PI - 0.16);
                            (r_mid * th.sin(), seg_z0 + r_mid + r_mid * th.cos())
                        })
                        .collect();
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                MainComponentKind::TankRoof {
                    diameter_mm,
                    thickness_mm,
                    rise_height_mm,
                    ..
                } => {
                    let r_mid = diameter_mm * 0.5;
                    let prof = vec![
                        (r_mid, seg_z0),
                        (r_mid * 0.5, seg_z0 + rise_height_mm * 0.65),
                        (r_mid * 0.08, seg_z0 + rise_height_mm),
                    ];
                    let quads = emit_revolved_shell(&mut nodes, c_divs, &prof);
                    sections.push((set_name, *thickness_mm, quads));
                }
                _ => {}
            }
            if !nested_in_skirt {
                z_cursor += adv;
            }
        }
    }

    if nodes.is_empty() || sections.is_empty() {
        return Err(ExportError::DegenerateGeometry(
            "当前文档不包含可抽中面的薄壳主构件".to_string(),
        ));
    }

    let mut out = String::with_capacity(nodes.len() * 48 + 4096);
    out.push_str("*HEADING\n");
    let _ = writeln!(
        out,
        "PVStudio FEA Mid-Surface Shell Mesh: {} ({}) P={:.3}MPa T={:.1}C",
        doc.meta.equipment_tag,
        doc.meta.equipment_name,
        doc.meta.design_pressure_a_mpa,
        doc.meta.design_temp_a_c
    );
    out.push_str("** Units: mm, N, MPa, tonne\n");
    out.push_str("*NODE, NSET=ALL_NODES\n");
    for (idx, p) in nodes.iter().enumerate() {
        let _ = writeln!(out, "{}, {:.4}, {:.4}, {:.4}", idx + 1, p[0], p[1], p[2]);
    }

    let mut elem_id = 1_usize;
    for (set_name, _thk, quads) in &sections {
        let _ = writeln!(out, "*ELEMENT, TYPE=S4R, ELSET={set_name}");
        for q in quads {
            let _ = writeln!(out, "{elem_id}, {}, {}, {}, {}", q[0], q[1], q[2], q[3]);
            elem_id += 1;
        }
    }

    out.push_str("*MATERIAL, NAME=PV_STEEL\n");
    out.push_str("*ELASTIC\n200000.0, 0.3\n");
    out.push_str("*DENSITY\n7.85E-9\n");

    for (set_name, thk, _) in &sections {
        let _ = writeln!(out, "*SHELL SECTION, ELSET={set_name}, MATERIAL=PV_STEEL");
        let _ = writeln!(out, "{thk:.3}, 5");
    }

    let total_elems = elem_id - 1;
    let report = ExportReport {
        format: "FEA Mid-Surface (ABAQUS INP)".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: out.len(),
            entity_count: total_elems,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings: Vec::new(),
    };
    Ok((out, report))
}

/// 写出 ABAQUS `.inp` 中面壳单元文件
pub fn export_fea_inp_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    options: &FeaExportOptions,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_fea_inp_to_string(doc, options)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 FEA 导出目录失败: {e}")))?;
    }
    std::fs::write(path_ref, content.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入 FEA .inp 失败: {e}")))?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

fn emit_revolved_shell(
    nodes: &mut Vec<[f64; 3]>,
    c_divs: usize,
    profile: &[(f64, f64)],
) -> Vec<[usize; 4]> {
    let base_idx = nodes.len();
    for &(r, z) in profile {
        for i in 0..c_divs {
            let ang = (i as f64 / c_divs as f64) * TAU;
            nodes.push([r * ang.cos(), r * ang.sin(), z]);
        }
    }

    let mut quads = Vec::with_capacity(profile.len().saturating_sub(1) * c_divs);
    for j in 0..profile.len().saturating_sub(1) {
        let row0 = base_idx + j * c_divs;
        let row1 = base_idx + (j + 1) * c_divs;
        for i in 0..c_divs {
            let i_next = (i + 1) % c_divs;
            // ABAQUS 节点编号从 1 开始
            quads.push([
                row0 + i + 1,
                row0 + i_next + 1,
                row1 + i_next + 1,
                row1 + i + 1,
            ]);
        }
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn fea_midsurface_inp_exports_valid_shell_sections_for_v1101() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let (inp, report) = export_fea_inp_to_string(&doc, &FeaExportOptions::default())?;
        assert!(inp.contains("*NODE, NSET=ALL_NODES"));
        assert!(inp.contains("*ELEMENT, TYPE=S4R"));
        assert!(inp.contains("*SHELL SECTION"));
        assert!(report.stats.entity_count >= 500);
        Ok(())
    }

    #[test]
    fn fea_midsurface_deduplicates_multi_assembly_elsets() -> Result<(), ExportError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        if let Some(ap0) = doc.assemblies.first().cloned() {
            doc.assemblies.push(ap0);
        }
        let (inp, _) = export_fea_inp_to_string(&doc, &FeaExportOptions::default())?;
        assert!(inp.contains("ELSET=SHELL_PART_1"));
        assert!(inp.contains("ELSET=AP2_SHELL_PART_1"));
        Ok(())
    }
}
