//! L2 B-Rep 实体求值与 `solidcore-tess` 视口网格/接管适配入口

use super::nozzle::{NozzleSubRole, build_nozzle_bodies, cut_nozzles_on_main_body_with_skip};
use super::primitives::build_main_component_body;
use super::tess::{body_to_cad_mesh_with_diagnostics, measure_body_physical_props_checked};
use pv_geom::{CadMesh, PhysicalProps};
use pv_model::{Attachment, AttachmentKind, MainComponent, MainComponentKind};

/// 判定接管自身是否属于斜插或显著偏心构型
#[must_use]
pub fn attachment_is_complex_nozzle(att: &Attachment) -> bool {
    let AttachmentKind::Nozzle { flange_spec, .. } = &att.kind else {
        return false;
    };
    flange_spec.eccentricity_mm.abs() > 5.0 || (flange_spec.tilt_angle_deg - 90.0).abs() > 2.0
}

/// 判定主构件上是否挂载了偏心或斜插接管（此类接管传统参数化网格较难做到完美相贯与内腔齐平）
#[must_use]
pub fn mc_has_complex_nozzle(mc: &MainComponent) -> bool {
    mc.attachments.iter().any(attachment_is_complex_nozzle)
}

/// 判定该主构件在当前构型下，是否可由 B-Rep 积分直接替代简化解析重量/质心/表面积（模型单一真源）
#[must_use]
fn should_calibrate_props_from_brep(mc: &MainComponent) -> bool {
    matches!(
        mc.kind,
        MainComponentKind::Cylinder { .. }
            | MainComponentKind::EllipticalHead { .. }
            | MainComponentKind::SphericalDishedHead { .. }
            | MainComponentKind::Cone { .. }
            | MainComponentKind::SphereShell { .. }
            | MainComponentKind::FlatCover { .. }
            | MainComponentKind::Tubesheet { .. }
    )
}

/// 构建带真实 B-Rep 布尔开孔、真三维相贯轮廓线与扣孔精算体积重量的主构件（处于父局部坐标）
///
/// 若某参数构型 B-Rep 构建、开孔布尔或网格化受限，安全回退到基线网格 `fallback_mesh` 与 `fallback_props`，
/// 并将全部退化原因通过返回值第四项 `Vec<String>` 显式透传，严禁静默吞错。
pub fn build_main_component_brep(
    mc: &MainComponent,
    precision: u8,
    fallback_mesh: CadMesh,
    fallback_props: PhysicalProps,
) -> (CadMesh, PhysicalProps, usize, Vec<String>) {
    let (mesh, props, cut_count, warnings, _cg_local) =
        build_main_component_brep_with_cg(mc, precision, fallback_mesh, fallback_props, &[]);
    (mesh, props, cut_count, warnings)
}

/// 构建主构件的 B-Rep 网格与物理属性，并返回可选的精确三维局部质心（供上层完整变换 X/Y/Z）
pub(crate) fn build_main_component_brep_with_cg(
    mc: &MainComponent,
    precision: u8,
    fallback_mesh: CadMesh,
    fallback_props: PhysicalProps,
    skip_opening_ids: &[pv_model::NodeId],
) -> (CadMesh, PhysicalProps, usize, Vec<String>, Option<[f64; 3]>) {
    let mut warnings = Vec::new();
    let raw_body = match build_main_component_body(mc) {
        Ok(b) => b,
        Err(err) => {
            warnings.push(format!(
                "主构件「{}」B-Rep 实体构造失败，已回退至参数化解析网格：{err}",
                mc.name
            ));
            return (fallback_mesh, fallback_props, 0, warnings, None);
        }
    };
    let (cut_body, cut_count) =
        cut_nozzles_on_main_body_with_skip(mc, raw_body, &mut warnings, skip_opening_ids);

    let mesh = match body_to_cad_mesh_with_diagnostics(&cut_body, precision) {
        Ok((mesh, diagnostics)) if !mesh.vertices.is_empty() && !mesh.indices.is_empty() => {
            if diagnostics.refused_face_count > 0 {
                warnings.push(format!(
                    "主构件「{}」B-Rep 网格化拒绝裁剪面数量 {}：{}",
                    mc.name,
                    diagnostics.refused_face_count,
                    diagnostics.warnings.join("；")
                ));
            }
            mesh
        }
        Ok(_) => {
            warnings.push(format!(
                "主构件「{}」B-Rep 离散化返回空网格，已回退至参数化解析网格",
                mc.name
            ));
            fallback_mesh
        }
        Err(err) => {
            warnings.push(format!(
                "主构件「{}」B-Rep 离散化失败，已回退至参数化解析网格：{err}",
                mc.name
            ));
            fallback_mesh
        }
    };

    let (props, cg_local_opt) = if should_calibrate_props_from_brep(mc) {
        let (calibrated, warn_opt) =
            measure_body_physical_props_checked(&cut_body, mc.density_kg_m3, fallback_props);
        if let Some(msg) = warn_opt {
            warnings.push(format!("主构件「{}」{msg}", mc.name));
            (calibrated, None)
        } else {
            (calibrated, Some(calibrated.cg_world_mm))
        }
    } else {
        (fallback_props, None)
    };

    (mesh, props, cut_count, warnings, cg_local_opt)
}

/// 构建单只接管的真实 B-Rep 管颈（内腔对齐修剪）与贴合母壳马鞍形补强圈网格（位于父主构件局部坐标系中）
///
/// 返回 `(管颈局部网格, 补强圈局部网格, 退化告警列表)`；任一项退化时返回 `None` 并记录告警，交由上层保留对应默认构建器。
#[must_use]
pub fn build_nozzle_brep_meshes(
    mc: &MainComponent,
    att: &Attachment,
    precision: u8,
) -> (Option<CadMesh>, Option<CadMesh>, Vec<String>) {
    let mut warnings = Vec::new();
    let bodies = build_nozzle_bodies(mc, att, &mut warnings);
    let mut pipe_mesh = None;
    let mut repad_mesh = None;

    for (_name, role, body) in bodies {
        match role {
            NozzleSubRole::Pipe => match body_to_cad_mesh_with_diagnostics(&body, precision) {
                Ok((m, diagnostics)) if !m.vertices.is_empty() && !m.indices.is_empty() => {
                    if diagnostics.refused_face_count > 0 {
                        warnings.push(format!(
                            "接管「{}」B-Rep 管颈网格化拒绝裁剪面数量 {}：{}",
                            att.name,
                            diagnostics.refused_face_count,
                            diagnostics.warnings.join("；")
                        ));
                    }
                    pipe_mesh = Some(m);
                }
                Ok(_) => warnings.push(format!(
                    "接管「{}」B-Rep 管颈离散化为空，已回退参数化管颈网格",
                    att.name
                )),
                Err(err) => warnings.push(format!(
                    "接管「{}」B-Rep 管颈离散化失败，已回退参数化管颈网格：{err}",
                    att.name
                )),
            },
            NozzleSubRole::Repad => match body_to_cad_mesh_with_diagnostics(&body, precision) {
                Ok((m, diagnostics)) if !m.vertices.is_empty() && !m.indices.is_empty() => {
                    if diagnostics.refused_face_count > 0 {
                        warnings.push(format!(
                            "接管「{}」B-Rep 补强圈网格化拒绝裁剪面数量 {}：{}",
                            att.name,
                            diagnostics.refused_face_count,
                            diagnostics.warnings.join("；")
                        ));
                    }
                    repad_mesh = Some(m);
                }
                Ok(_) => warnings.push(format!(
                    "接管「{}」B-Rep 补强圈离散化为空，已回退参数化补强圈网格",
                    att.name
                )),
                Err(err) => warnings.push(format!(
                    "接管「{}」B-Rep 补强圈离散化失败，已回退参数化补强圈网格：{err}",
                    att.name
                )),
            },
            NozzleSubRole::Flange => {}
        }
    }

    (pipe_mesh, repad_mesh, warnings)
}
