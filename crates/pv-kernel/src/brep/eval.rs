//! L2 B-Rep 实体求值与 `solidcore-tess` 视口网格/接管适配入口

use super::nozzle::{NozzleSubRole, build_nozzle_bodies, cut_nozzles_on_main_body};
use super::primitives::build_main_component_body;
use super::tess::{body_to_cad_mesh, measure_body_physical_props};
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

/// 判定该主构件在当前构型下，是否可由 B-Rep 积分直接替代简化解析重量/质心
#[must_use]
fn should_calibrate_props_from_brep(mc: &MainComponent, cut_count: usize) -> bool {
    if cut_count == 0 {
        return false;
    }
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
/// 若某极少见参数构型 B-Rep 构建或网格化受限，自动安全回退到参数化基线网格 `fallback_mesh` 与 `fallback_props`。
pub fn build_main_component_brep(
    mc: &MainComponent,
    precision: u8,
    fallback_mesh: CadMesh,
    fallback_props: PhysicalProps,
) -> (CadMesh, PhysicalProps, usize) {
    let Ok(raw_body) = build_main_component_body(mc) else {
        return (fallback_mesh, fallback_props, 0);
    };
    let mut warnings = Vec::new();
    let (cut_body, cut_count) = cut_nozzles_on_main_body(mc, raw_body, &mut warnings);

    let mesh = match body_to_cad_mesh(&cut_body, precision) {
        Ok(m) if !m.vertices.is_empty() && !m.indices.is_empty() => m,
        _ => fallback_mesh,
    };

    let props = if should_calibrate_props_from_brep(mc, cut_count) {
        measure_body_physical_props(&cut_body, mc.density_kg_m3, fallback_props)
    } else {
        fallback_props
    };

    (mesh, props, cut_count)
}

/// 构建单只接管的真实 B-Rep 管颈（内腔对齐修剪）与贴合母壳马鞍形补强圈网格（位于父主构件局部坐标系中）
///
/// 返回 `(管颈局部网格, 补强圈局部网格)`；任一项退化时返回 `None`，交由上层保留对应默认构建器。
#[must_use]
pub fn build_nozzle_brep_meshes(
    mc: &MainComponent,
    att: &Attachment,
    precision: u8,
) -> (Option<CadMesh>, Option<CadMesh>) {
    let mut warnings = Vec::new();
    let bodies = build_nozzle_bodies(mc, att, &mut warnings);
    let mut pipe_mesh = None;
    let mut repad_mesh = None;

    for (_name, role, body) in bodies {
        match role {
            NozzleSubRole::Pipe => {
                if let Ok(m) = body_to_cad_mesh(&body, precision)
                    && !m.vertices.is_empty()
                    && !m.indices.is_empty()
                {
                    pipe_mesh = Some(m);
                }
            }
            NozzleSubRole::Repad => {
                if let Ok(m) = body_to_cad_mesh(&body, precision)
                    && !m.vertices.is_empty()
                    && !m.indices.is_empty()
                {
                    repad_mesh = Some(m);
                }
            }
            NozzleSubRole::Flange => {}
        }
    }

    (pipe_mesh, repad_mesh)
}
