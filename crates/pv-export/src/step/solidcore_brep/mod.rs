//! SolidCore 纯 Rust B-Rep 布尔几何内核与 STEP AP242 导出适配器
//!
//! 职责：
//! 1. 直接复用 L2 `pv-kernel::brep` 共享 B-Rep 底座构建承压主构件、接管/人孔、支撑环与管束实体；
//! 2. 对挂载于筒体、锥壳、封头与球壳上的径向、切向偏心及任意倾斜接管执行真实三维 `BooleanOp::Subtract` 开孔布尔；
//! 3. 对全部无内伸径向/偏心/斜接管执行母壳内腔曲面布尔齐平修剪，并为补强圈构建真实马鞍贴合弧面交集实体；
//! 4. 通过 `solidcore_step::write::product::products` 写出符合 ISO 10303-21 AP242、支持 `\X2\` 中文产品树与色彩的工业 STEP 文件。

#[cfg(test)]
mod tests;

use crate::dto::{ExportStats, ExportTechSummary};
use crate::error::ExportError;
use crate::step::{StepExportMode, StepExportOptions, StepUpAxis};
use glam::{Mat4, Vec3};
use pv_kernel::EvaluatedScene;
use pv_kernel::brep::{
    IDENTITY_F64, SolidcoreRecord, assembly_frame_quat_brep,
    build_attachment_bodies_ap242_with_extra, build_main_component_body, build_nozzle_bodies,
    cut_nozzles_on_main_body_for_document, ensure_solidcore_session, make_hollow_cylinder_body,
    mat4_to_rigid_col_major_f64,
};
use pv_model::{AttachmentKind, MainComponentKind, MfgStage, NodeId, PartVisual, PvDocument};
use solidcore_step::write::product::{Colour, ExportBody, ExportProduct, Header, products};
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

fn resolve_colour(visual: PartVisual, stage: MfgStage, use_workshop_colors: bool) -> Colour {
    let rgb = if use_workshop_colors && stage == MfgStage::Completed {
        [0.10_f32, 0.72, 0.32]
    } else {
        [
            f32::from(visual.r) / 255.0,
            f32::from(visual.g) / 255.0,
            f32::from(visual.b) / 255.0,
        ]
    };
    Colour {
        rgb,
        opacity: 1.0,
        name: String::new(),
    }
}

/// 在扁平产品树构建期间暂存拥有所有权的 `Brep` 记录与节点结构
struct PendingBody {
    name: String,
    record: SolidcoreRecord,
    color: Colour,
}

struct PendingProduct {
    name: String,
    bodies: Vec<PendingBody>,
    children: Vec<(usize, [[f64; 4]; 4], String)>,
}

/// 执行完整的 SolidCore B-Rep 构建与 AP242 STEP 产品装配写出
pub(crate) fn export_step_with_solidcore(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<(String, ExportStats, Vec<String>), ExportError> {
    ensure_solidcore_session();

    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档不包含任何装配点，无法通过 SolidCore B-Rep 导出 STEP".to_string(),
        ));
    }

    let mut warnings = Vec::new();
    let mut products_list: Vec<PendingProduct> = Vec::new();
    let batch_map: HashMap<NodeId, &pv_kernel::InstancedTubeBatch> = scene
        .instanced_batches
        .iter()
        .map(|b| (b.node_id, b))
        .collect();

    let tsg = tech
        .map(|t| t.tsg21_category.as_str())
        .unwrap_or(scene.summary.tsg21_category.as_str());
    let root_name = format!(
        "{} {} [{}]",
        doc.meta.equipment_tag, doc.meta.equipment_name, tsg
    );
    products_list.push(PendingProduct {
        name: root_name,
        bodies: Vec::new(),
        children: Vec::new(),
    });
    let root_idx = 0usize;

    let up_transform = match options.up_axis {
        StepUpAxis::ZUp => IDENTITY_F64,
        StepUpAxis::YUp => mat4_to_rigid_col_major_f64(Mat4::from_rotation_x(-(FRAC_PI_2 as f32))),
    };

    let mut total_cut_nozzles = 0usize;
    let mut instanced_tube_count = 0usize;
    let mut tube_prototype_count = 0usize;
    let mut tube_proto_cache: HashMap<(i64, i64), usize> = HashMap::new();

    for ap in &doc.assemblies {
        let ap_idx = products_list.len();
        products_list.push(PendingProduct {
            name: ap.display_title(),
            bodies: Vec::new(),
            children: Vec::new(),
        });
        products_list[root_idx]
            .children
            .push((ap_idx, up_transform, ap.name.clone()));

        let base_rot = assembly_frame_quat_brep(ap);
        let origin = Vec3::new(
            ap.origin_mm[0] as f32,
            ap.origin_mm[1] as f32,
            ap.origin_mm[2] as f32,
        );
        let axis_dir = base_rot * Vec3::Z;
        let mut cursor_mm = 0.0_f64;

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm
            };
            let seg_origin = origin + axis_dir * (seg_cursor_mm as f32);
            let local_to_world = Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot);
            if !nested_in_skirt {
                cursor_mm += advance;
            }
            if options.hide_bolts_gaskets && matches!(mc.kind, MainComponentKind::Gasket { .. }) {
                continue;
            }

            let mc_idx_prod = products_list.len();
            let mut mc_bodies = Vec::new();
            match build_main_component_body(mc) {
                Ok(raw_body) => {
                    let (cut_body, cuts) =
                        cut_nozzles_on_main_body_for_document(doc, mc, raw_body, &mut warnings);
                    total_cut_nozzles += cuts;
                    match cut_body.to_record() {
                        Ok((record, _)) => mc_bodies.push(PendingBody {
                            name: mc.name.clone(),
                            record,
                            color: resolve_colour(
                                mc.visual,
                                mc.mfg.stage,
                                options.use_workshop_colors,
                            ),
                        }),
                        Err(e) => {
                            warnings.push(format!("主构件 {} 转换 B-Rep 记录失败: {e}", mc.name))
                        }
                    }
                }
                Err(e) => warnings.push(format!("主构件 {} 构建 SolidCore 实体失败: {e}", mc.name)),
            }

            let mc_title = format!("{} [{}]", mc.name, doc.main_component_spec_description(mc));
            products_list.push(PendingProduct {
                name: mc_title,
                bodies: mc_bodies,
                children: Vec::new(),
            });
            let mc_col_m = mat4_to_rigid_col_major_f64(local_to_world);
            products_list[ap_idx]
                .children
                .push((mc_idx_prod, mc_col_m, mc.name.clone()));

            if options.main_components_only {
                continue;
            }

            for att in &mc.attachments {
                if options.hide_internals
                    && matches!(
                        att.kind,
                        AttachmentKind::TubeBundle { .. }
                            | AttachmentKind::TowerInternal { .. }
                            | AttachmentKind::InternalBaffleOrPipe { .. }
                            | AttachmentKind::AgitatorAssembly { .. }
                            | AttachmentKind::CathodicAnode { .. }
                    )
                {
                    continue;
                }

                match &att.kind {
                    AttachmentKind::Nozzle { .. } => {
                        let nbodies = build_nozzle_bodies(mc, att, &mut warnings);
                        let mut att_pending_bodies = Vec::new();
                        let col =
                            resolve_colour(att.visual, att.mfg.stage, options.use_workshop_colors);
                        for (bname, _role, b) in nbodies {
                            if let Ok((record, _)) = b.to_record() {
                                att_pending_bodies.push(PendingBody {
                                    name: bname,
                                    record,
                                    color: col.clone(),
                                });
                            }
                        }
                        if !att_pending_bodies.is_empty() {
                            let att_idx = products_list.len();
                            products_list.push(PendingProduct {
                                name: format!("{} [{}]", att.name, att.kind.spec_description()),
                                bodies: att_pending_bodies,
                                children: Vec::new(),
                            });
                            products_list[mc_idx_prod].children.push((
                                att_idx,
                                IDENTITY_F64,
                                att.name.clone(),
                            ));
                        }
                    }
                    AttachmentKind::TubeBundle {
                        tube_wall_thickness_mm,
                        ..
                    } => {
                        if options.mode == StepExportMode::PipingSimplified {
                            continue;
                        }
                        let Some(batch) = batch_map.get(&att.id) else {
                            continue;
                        };
                        let bundle_idx = products_list.len();
                        products_list.push(PendingProduct {
                            name: format!("{} [{}]", att.name, att.kind.spec_description()),
                            bodies: Vec::new(),
                            children: Vec::new(),
                        });
                        let inv_mc_world = local_to_world.inverse();
                        let total_tubes = batch.instances.len();
                        let cap = match options.mode {
                            StepExportMode::FullExpanded => total_tubes.min(2000),
                            _ => total_tubes,
                        };
                        if options.mode == StepExportMode::FullExpanded && total_tubes > 2000 {
                            warnings.push(format!(
                                "换热管束共 {total_tubes} 根，FullExpanded 模式已截断为前 2000 根"
                            ));
                        }

                        for (t_i, inst) in batch.instances.iter().take(cap).enumerate() {
                            let m = Mat4::from_cols_array_2d(&inst.model);
                            let (scale, rot, trans) = m.to_scale_rotation_translation();
                            let r = f64::from(scale.x.abs().max(1.0));
                            let len = f64::from(scale.z.abs().max(10.0));
                            let key = ((r * 10.0).round() as i64, (len * 10.0).round() as i64);

                            let proto_idx = if let Some(&p) = tube_proto_cache.get(&key) {
                                p
                            } else {
                                let wall_t = pv_model::effective_tube_wall_thickness_mm(
                                    r * 2.0,
                                    *tube_wall_thickness_mm,
                                );
                                let ri = (r - wall_t).max(r * 0.20);
                                if let Ok(tb) = make_hollow_cylinder_body(ri, r, len)
                                    && let Ok((rec, _)) = tb.to_record()
                                {
                                    let idx = products_list.len();
                                    products_list.push(PendingProduct {
                                        name: format!(
                                            "换热管原型_Φ{:.1}×{:.1}×L{:.0}",
                                            r * 2.0,
                                            wall_t,
                                            len
                                        ),
                                        bodies: vec![PendingBody {
                                            name: format!("换热管_Φ{:.1}", r * 2.0),
                                            record: rec,
                                            color: resolve_colour(
                                                att.visual,
                                                att.mfg.stage,
                                                options.use_workshop_colors,
                                            ),
                                        }],
                                        children: Vec::new(),
                                    });
                                    tube_proto_cache.insert(key, idx);
                                    tube_prototype_count += 1;
                                    idx
                                } else {
                                    continue;
                                }
                            };

                            let rigid_world = Mat4::from_rotation_translation(rot, trans);
                            let local_rigid = inv_mc_world * rigid_world;
                            products_list[bundle_idx].children.push((
                                proto_idx,
                                mat4_to_rigid_col_major_f64(local_rigid),
                                format!("Tube_{}", t_i + 1),
                            ));
                            instanced_tube_count += 1;
                        }
                        products_list[mc_idx_prod].children.push((
                            bundle_idx,
                            IDENTITY_F64,
                            att.name.clone(),
                        ));
                    }
                    _ => {
                        let build_result = build_attachment_bodies_ap242_with_extra(
                            mc,
                            att,
                            &doc.get_attachment_extra(att.id),
                        );
                        warnings.extend(
                            build_result
                                .diagnostics
                                .iter()
                                .map(|diagnostic| diagnostic.warning_text()),
                        );
                        let attachment_bodies = build_result.bodies;
                        let mut bodies = Vec::new();
                        for (body_name, body) in attachment_bodies {
                            match body.to_record() {
                                Ok((record, _)) => bodies.push(PendingBody {
                                    name: body_name,
                                    record,
                                    color: resolve_colour(
                                        att.visual,
                                        att.mfg.stage,
                                        options.use_workshop_colors,
                                    ),
                                }),
                                Err(error) => warnings.push(format!(
                                    "AP242 附件 {} 子件 {} 转换 B-Rep 记录失败：{error}",
                                    att.name, body_name
                                )),
                            }
                        }
                        if !bodies.is_empty() {
                            let att_idx = products_list.len();
                            products_list.push(PendingProduct {
                                name: format!("{} [{}]", att.name, att.kind.spec_description()),
                                bodies,
                                children: Vec::new(),
                            });
                            products_list[mc_idx_prod].children.push((
                                att_idx,
                                IDENTITY_F64,
                                att.name.clone(),
                            ));
                        }
                    }
                }
            }
        }
    }

    let export_products: Vec<ExportProduct<'_>> = products_list
        .iter()
        .map(|p| ExportProduct {
            name: p.name.clone(),
            bodies: p
                .bodies
                .iter()
                .map(|b| ExportBody {
                    name: b.name.clone(),
                    record: &b.record,
                    color: Some(b.color.clone()),
                    faces: Vec::new(),
                })
                .collect(),
            children: p.children.clone(),
        })
        .collect();

    let header = Header {
        file_name: format!("{}.stp", doc.meta.equipment_tag),
        time_stamp: String::new(),
        author: "PVStudio".to_string(),
        organization: doc.meta.company_name.clone(),
        description: format!(
            "PVStudio SolidCore B-Rep Export (开孔布尔裁剪 {} 处)",
            total_cut_nozzles
        ),
        preprocessor_version: "PVStudio SolidCore-1.0.1".to_string(),
        originating_system: "PVStudio Pure-Rust Dual-Kernel".to_string(),
    };

    let content = products(&export_products, root_idx, &header)
        .map_err(|e| ExportError::DegenerateGeometry(format!("SolidCore STEP 写出失败: {e}")))?;
    let entity_count = content
        .lines()
        .filter(|l| l.trim_start().starts_with('#'))
        .count();

    let stats = ExportStats {
        byte_len: content.len(),
        entity_count,
        instanced_tube_count,
        tube_prototype_count,
    };
    Ok((content, stats, warnings))
}
