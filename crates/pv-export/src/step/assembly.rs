//! ISO 10303-44 三级装配树、AP214 上色、中文属性树与万管 `InstancedTubeBatch` 原型复用

use crate::dto::{ExportStats, ExportTechSummary};
use crate::error::ExportError;
use crate::step::analytic_brep::{
    try_write_main_component_brep, write_analytic_hollow_cylinder, write_placement_from_mat4,
};
use crate::step::encoding::quote_step_string;
use crate::step::mesh_clean::{clean_cad_mesh, write_faceted_brep};
use crate::step::writer::{StepId, StepWriter};
use crate::step::{StepExportMode, StepExportOptions, StepUpAxis};
use glam::{Mat4, Quat, Vec3};
use pv_kernel::{EvaluatedScene, InstancedTubeBatch};
use pv_model::{
    AssemblyPoint, AttachmentKind, MainComponentKind, MfgStage, NodeId, PartVisual, PvDocument,
};
use std::collections::HashMap;

/// STEP AP214 共享上下文 ID 集合
struct StepContextIds {
    app_context: StepId,
    product_context: StepId,
    prod_def_context: StepId,
    geom_context: StepId,
    origin_placement: StepId,
}

/// 将 `PvDocument` + `EvaluatedScene` 序列化为完整 ISO 10303-21 AP214 STEP 正文
pub fn build_step_assembly(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<(String, ExportStats, Vec<String>), ExportError> {
    if doc.assemblies.is_empty() || scene.parts.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档不包含任何可导出的主构件或装配点".to_string(),
        ));
    }

    let mut writer = StepWriter::new();
    let mut warnings = Vec::new();
    let mut instanced_tube_count = 0_usize;
    let mut tube_prototype_count = 0_usize;

    let ctx = write_shared_context(&mut writer);

    // 1. 根节点 PRODUCT
    let root_name = format!("{} {}", doc.meta.equipment_tag, doc.meta.equipment_name);
    let (root_pd, root_pds, root_sr) =
        create_product_node(&mut writer, &ctx, &root_name, &doc.meta.equipment_tag, &[]);

    // 挂载根节点中文工程属性树
    let mut root_props: Vec<(&str, String)> = vec![
        ("设备位号", doc.meta.equipment_tag.clone()),
        ("设计规范", doc.meta.design_code.clone()),
        (
            "设计压力(MPa)",
            format!("{:.3}", doc.meta.design_pressure_a_mpa),
        ),
        ("设计温度(℃)", format!("{:.1}", doc.meta.design_temp_a_c)),
        ("介质", doc.meta.medium.clone()),
        ("防腐内衬", doc.lining.kind.label().to_string()),
        (
            "设备净重(kg)",
            format!("{:.1}", scene.summary.dry_weight_kg),
        ),
        (
            "操作重(kg)",
            format!("{:.1}", scene.summary.operating_weight_kg),
        ),
        (
            "水压重(kg)",
            format!("{:.1}", scene.summary.hydro_test_weight_kg),
        ),
    ];
    if let Some(t) = tech {
        root_props.push(("TSG21划类", t.tsg21_category.clone()));
    } else {
        root_props.push(("TSG21划类", scene.summary.tsg21_category.clone()));
    }
    attach_properties(&mut writer, root_pd, &root_props);

    let part_map: HashMap<NodeId, &pv_kernel::RenderPart> =
        scene.parts.iter().map(|p| (p.node_id, p)).collect();
    let batch_map: HashMap<NodeId, &InstancedTubeBatch> = scene
        .instanced_batches
        .iter()
        .map(|b| (b.node_id, b))
        .collect();

    let mut nauo_seq = 1_u32;
    let ap_placement = match options.up_axis {
        StepUpAxis::ZUp => ctx.origin_placement,
        StepUpAxis::YUp => write_placement_from_mat4(
            &mut writer,
            "Y_UP_TRANSFORM",
            Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        ),
    };

    // 2. 遍历装配点 -> 主构件 -> 附属件
    for ap in &doc.assemblies {
        let ap_title = ap.display_title();
        let (ap_pd, _ap_pds, ap_sr) =
            create_product_node(&mut writer, &ctx, &ap_title, &ap.name, &[]);
        link_assembly_child(
            &mut writer,
            &ctx,
            &mut nauo_seq,
            root_pd,
            root_sr,
            ap_pd,
            ap_sr,
            ap_placement,
        );

        let base_rot = assembly_frame_quat(ap);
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

            let mc_label = format!("{} [{}]", mc.name, mc.kind.spec_description());
            let mc_body_solid = if options.prefer_analytic_brep {
                try_write_main_component_brep(&mut writer, &mc.name, &mc.kind, local_to_world)
            } else {
                None
            };
            let mc_solid_id = match mc_body_solid {
                Some(id) => Some(id),
                None => part_map
                    .get(&mc.id)
                    .and_then(|rp| clean_cad_mesh(&rp.mesh, options.mesh_weld_tolerance_mm).ok())
                    .and_then(|cm| write_faceted_brep(&mut writer, &mc.name, &cm).ok()),
            };

            if let Some(sid) = mc_solid_id {
                let color = resolve_rgb(mc.visual, mc.mfg.stage, options.use_workshop_colors);
                write_styled_item(&mut writer, sid, color);
            }

            let mc_items: Vec<StepId> = mc_solid_id.into_iter().collect();
            let (mc_pd, _mc_pds, mc_sr) =
                create_product_node(&mut writer, &ctx, &mc_label, &mc.name, &mc_items);
            link_assembly_child(
                &mut writer,
                &ctx,
                &mut nauo_seq,
                ap_pd,
                ap_sr,
                mc_pd,
                mc_sr,
                ctx.origin_placement,
            );

            let mc_props_phys = scene.props_by_id.get(&mc.id).copied().unwrap_or_default();
            attach_properties(
                &mut writer,
                mc_pd,
                &[
                    ("构件类型", mc.kind.type_label().to_string()),
                    ("规格描述", mc.kind.spec_description()),
                    ("材料牌号", mc.material.clone()),
                    ("单件净重(kg)", format!("{:.2}", mc_props_phys.weight_kg)),
                    (
                        "外表面积(m²)",
                        format!("{:.3}", mc_props_phys.outer_area_m2),
                    ),
                    (
                        "内表面积(m²)",
                        format!("{:.3}", mc_props_phys.inner_area_m2),
                    ),
                    ("制造阶段", mc.mfg.stage.label().to_string()),
                    ("炉批号", mc.mfg.heat_no.clone()),
                ],
            );

            // 附属件导出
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
                    AttachmentKind::TubeBundle { .. } => {
                        if options.mode == StepExportMode::PipingSimplified {
                            // 配管提资精简模式：自动跳过内部管束与折流板
                            continue;
                        }
                        if let Some(batch) = batch_map.get(&att.id) {
                            let (proto_cnt, inst_cnt) = export_tube_bundle(
                                &mut writer,
                                &ctx,
                                &mut nauo_seq,
                                mc_pd,
                                mc_sr,
                                att,
                                batch,
                                part_map.get(&att.id).copied(),
                                options,
                                &mut warnings,
                            )?;
                            tube_prototype_count += proto_cnt;
                            instanced_tube_count += inst_cnt;
                        }
                    }
                    _ => {
                        let att_solid = part_map
                            .get(&att.id)
                            .and_then(|rp| {
                                clean_cad_mesh(&rp.mesh, options.mesh_weld_tolerance_mm).ok()
                            })
                            .and_then(|cm| write_faceted_brep(&mut writer, &att.name, &cm).ok());

                        if let Some(sid) = att_solid {
                            let color =
                                resolve_rgb(att.visual, att.mfg.stage, options.use_workshop_colors);
                            write_styled_item(&mut writer, sid, color);
                        }
                        let att_items: Vec<StepId> = att_solid.into_iter().collect();
                        let att_label = format!("{} [{}]", att.name, att.kind.spec_description());
                        let (att_pd, _att_pds, att_sr) = create_product_node(
                            &mut writer,
                            &ctx,
                            &att_label,
                            &att.name,
                            &att_items,
                        );
                        link_assembly_child(
                            &mut writer,
                            &ctx,
                            &mut nauo_seq,
                            mc_pd,
                            mc_sr,
                            att_pd,
                            att_sr,
                            ctx.origin_placement,
                        );

                        let att_phys = scene.props_by_id.get(&att.id).copied().unwrap_or_default();
                        attach_properties(
                            &mut writer,
                            att_pd,
                            &[
                                ("构件类型", att.kind.type_label().to_string()),
                                ("规格描述", att.kind.spec_description()),
                                ("材料牌号", att.material.clone()),
                                ("单件净重(kg)", format!("{:.2}", att_phys.weight_kg)),
                                ("制造阶段", att.mfg.stage.label().to_string()),
                                ("炉批号", att.mfg.heat_no.clone()),
                            ],
                        );
                    }
                }
            }
        }
    }

    // 保留 root_pds 引用以满足语义完整
    let _ = root_pds;

    let file_title = format!("{}.stp", doc.meta.equipment_tag);
    let content = writer.finish(&file_title, "PVStudio", &doc.meta.company_name);
    let stats = ExportStats {
        byte_len: content.len(),
        entity_count: writer.entity_count(),
        instanced_tube_count,
        tube_prototype_count,
    };
    Ok((content, stats, warnings))
}

#[allow(clippy::too_many_arguments)]
fn export_tube_bundle(
    writer: &mut StepWriter,
    ctx: &StepContextIds,
    nauo_seq: &mut u32,
    parent_pd: StepId,
    parent_sr: StepId,
    att: &pv_model::Attachment,
    batch: &InstancedTubeBatch,
    hardware_part: Option<&pv_kernel::RenderPart>,
    options: &StepExportOptions,
    warnings: &mut Vec<String>,
) -> Result<(usize, usize), ExportError> {
    let sub_label = format!("{} [{}]", att.name, att.kind.spec_description());
    let (sub_pd, _sub_pds, sub_sr) = create_product_node(writer, ctx, &sub_label, &att.name, &[]);
    link_assembly_child(
        writer,
        ctx,
        nauo_seq,
        parent_pd,
        parent_sr,
        sub_pd,
        sub_sr,
        ctx.origin_placement,
    );

    // 折流板与拉杆硬件（轻量网格）
    if let Some(hw) = hardware_part
        && let Ok(cm) = clean_cad_mesh(&hw.mesh, options.mesh_weld_tolerance_mm)
        && let Ok(sid) = write_faceted_brep(writer, "折流板与拉杆组", &cm)
    {
        let color = resolve_rgb(att.visual, att.mfg.stage, options.use_workshop_colors);
        write_styled_item(writer, sid, color);
        let (hw_pd, _, hw_sr) =
            create_product_node(writer, ctx, "折流板与拉杆组", "baffles_tierods", &[sid]);
        link_assembly_child(
            writer,
            ctx,
            nauo_seq,
            sub_pd,
            sub_sr,
            hw_pd,
            hw_sr,
            ctx.origin_placement,
        );
    }

    let configured_wall_t = match &att.kind {
        AttachmentKind::TubeBundle {
            tube_wall_thickness_mm,
            ..
        } => *tube_wall_thickness_mm,
        _ => 0.0,
    };
    let total_tubes = batch.instances.len();
    if options.mode == StepExportMode::FullExpanded && total_tubes > 2000 {
        warnings.push(format!(
            "换热管束共 {total_tubes} 根，FullExpanded 模式已超过 2000 根建议阈值，自动截断为前 2000 根以防内存溢爆（推荐使用 AssemblyInstanced 复用模式）"
        ));
    }

    match options.mode {
        StepExportMode::PipingSimplified => Ok((0, 0)),
        StepExportMode::AssemblyInstanced => {
            // 按 (radius_0.1mm, length_0.1mm) 去重分组，共享原型 PRODUCT_DEFINITION_SHAPE
            let mut proto_map: HashMap<(i64, i64), (StepId, StepId)> = HashMap::new();
            let mut placed = 0_usize;

            for inst in &batch.instances {
                let m = Mat4::from_cols_array_2d(&inst.model);
                let (scale, rot, trans) = m.to_scale_rotation_translation();
                let r = f64::from(scale.x.abs().max(1.0));
                let len = f64::from(scale.z.abs().max(10.0));
                let key = ((r * 10.0).round() as i64, (len * 10.0).round() as i64);

                let (proto_pd, proto_sr) = *proto_map.entry(key).or_insert_with(|| {
                    let wall_t =
                        pv_model::effective_tube_wall_thickness_mm(r * 2.0, configured_wall_t);
                    let ri = (r - wall_t).max(r * 0.20);
                    let pname = format!("换热管原型_Φ{:.1}×{:.1}×L{:.0}", r * 2.0, wall_t, len);
                    let solid =
                        write_analytic_hollow_cylinder(writer, &pname, ri, r, len, Mat4::IDENTITY);
                    let rgb = resolve_rgb(att.visual, att.mfg.stage, options.use_workshop_colors);
                    write_styled_item(writer, solid, rgb);
                    let (pd, _, sr) =
                        create_product_node(writer, ctx, &pname, "tube_proto", &[solid]);
                    (pd, sr)
                });

                let rigid_m = Mat4::from_rotation_translation(rot, trans);
                let inst_pl = write_placement_from_mat4(writer, "", rigid_m);
                link_assembly_child(
                    writer, ctx, nauo_seq, sub_pd, sub_sr, proto_pd, proto_sr, inst_pl,
                );
                placed += 1;
            }
            Ok((proto_map.len(), placed))
        }
        StepExportMode::FullExpanded => {
            let cap = total_tubes.min(2000);
            for (idx, inst) in batch.instances.iter().take(cap).enumerate() {
                let m = Mat4::from_cols_array_2d(&inst.model);
                let (scale, rot, trans) = m.to_scale_rotation_translation();
                let r = f64::from(scale.x.abs().max(1.0));
                let len = f64::from(scale.z.abs().max(10.0));
                let rigid_m = Mat4::from_rotation_translation(rot, trans);
                let tname = format!("换热管_{}", idx + 1);
                let wall_t = pv_model::effective_tube_wall_thickness_mm(r * 2.0, configured_wall_t);
                let ri = (r - wall_t).max(r * 0.20);
                let solid = write_analytic_hollow_cylinder(writer, &tname, ri, r, len, rigid_m);
                let (pd, _, sr) = create_product_node(writer, ctx, &tname, "tube", &[solid]);
                link_assembly_child(
                    writer,
                    ctx,
                    nauo_seq,
                    sub_pd,
                    sub_sr,
                    pd,
                    sr,
                    ctx.origin_placement,
                );
            }
            Ok((cap, cap))
        }
    }
}

fn write_shared_context(writer: &mut StepWriter) -> StepContextIds {
    let app_context =
        writer.push("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    let _app_proto = writer.push(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app_context})"
    ));
    let product_context = writer.push(&format!("PRODUCT_CONTEXT('',#{app_context},'mechanical')"));
    let prod_def_context = writer.push(&format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app_context},'design')"
    ));

    let len_unit = writer.push("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))");
    let ang_unit = writer.push("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))");
    let sol_unit = writer.push("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())");
    let uncertainty = writer.push(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0E-4),#{len_unit},'distance_accuracy_value','PVStudio')"
    ));
    let geom_context = writer.push(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{uncertainty})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len_unit},#{ang_unit},#{sol_unit})) REPRESENTATION_CONTEXT('PVStudio','3D'))"
    ));
    let origin_placement =
        writer.axis2_placement_3d("ORIGIN", [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);

    StepContextIds {
        app_context,
        product_context,
        prod_def_context,
        geom_context,
        origin_placement,
    }
}

fn create_product_node(
    writer: &mut StepWriter,
    ctx: &StepContextIds,
    name: &str,
    code: &str,
    geom_items: &[StepId],
) -> (StepId, StepId, StepId) {
    let q_name = quote_step_string(name);
    let q_code = quote_step_string(code);
    let _ = ctx.app_context;
    let prod = writer.push(&format!(
        "PRODUCT({q_code},{q_name},'',(#{}))",
        ctx.product_context
    ));
    let pdf = writer.push(&format!("PRODUCT_DEFINITION_FORMATION('1','',#{prod})"));
    let pd = writer.push(&format!(
        "PRODUCT_DEFINITION('design','',#{pdf},#{})",
        ctx.prod_def_context
    ));
    let pds = writer.push(&format!("PRODUCT_DEFINITION_SHAPE({q_name},'',#{pd})"));

    let mut items = vec![format!("#{}", ctx.origin_placement)];
    for &id in geom_items {
        items.push(format!("#{id}"));
    }
    let items_csv = items.join(",");
    let sr = if geom_items.is_empty() {
        writer.push(&format!(
            "SHAPE_REPRESENTATION({q_name},({items_csv}),#{})",
            ctx.geom_context
        ))
    } else {
        writer.push(&format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION({q_name},({items_csv}),#{})",
            ctx.geom_context
        ))
    };
    let _sdr = writer.push(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{sr})"));
    (pd, pds, sr)
}

#[allow(clippy::too_many_arguments)]
fn link_assembly_child(
    writer: &mut StepWriter,
    ctx: &StepContextIds,
    seq: &mut u32,
    parent_pd: StepId,
    parent_sr: StepId,
    child_pd: StepId,
    child_sr: StepId,
    child_placement: StepId,
) {
    let id_str = quote_step_string(&format!("NAUO-{:05}", *seq));
    *seq += 1;
    let nauo = writer.push(&format!(
        "NEXT_ASSEMBLY_USAGE_OCCURRENCE({id_str},'','',#{parent_pd},#{child_pd},$)"
    ));
    let pds_rel = writer.push(&format!("PRODUCT_DEFINITION_SHAPE('','',#{nauo})"));
    let xform = writer.push(&format!(
        "ITEM_DEFINED_TRANSFORMATION('','',#{},#{child_placement})",
        ctx.origin_placement
    ));
    let rel_rep = writer.push(&format!(
        "(REPRESENTATION_RELATIONSHIP('','',#{child_sr},#{parent_sr}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{xform}) SHAPE_REPRESENTATION_RELATIONSHIP())"
    ));
    let _cds = writer.push(&format!(
        "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rel_rep},#{pds_rel})"
    ));
}

fn write_styled_item(writer: &mut StepWriter, solid_id: StepId, rgb: [f64; 3]) {
    let col = writer.push(&format!(
        "COLOUR_RGB('',{:.4},{:.4},{:.4})",
        rgb[0], rgb[1], rgb[2]
    ));
    let fill = writer.push(&format!("FILL_AREA_STYLE_COLOUR('',#{col})"));
    let fill_style = writer.push(&format!("FILL_AREA_STYLE('',(#{fill}))"));
    let surf_fill = writer.push(&format!("SURFACE_STYLE_FILL_AREA(#{fill_style})"));
    let surf_side = writer.push(&format!("SURFACE_SIDE_STYLE('',(#{surf_fill}))"));
    let surf_usage = writer.push(&format!("SURFACE_STYLE_USAGE(.BOTH.,#{surf_side})"));
    let psa = writer.push(&format!("PRESENTATION_STYLE_ASSIGNMENT((#{surf_usage}))"));
    let _si = writer.push(&format!("STYLED_ITEM('',(#{psa}),#{solid_id})"));
}

fn attach_properties(writer: &mut StepWriter, pd: StepId, props: &[(&str, String)]) {
    for (k, v) in props {
        if v.is_empty() {
            continue;
        }
        let qk = quote_step_string(k);
        let qv = quote_step_string(v);
        let prop_def = writer.push(&format!("PROPERTY_DEFINITION({qk},'',#{pd})"));
        let item = writer.push(&format!("DESCRIPTIVE_REPRESENTATION_ITEM({qk},{qv})"));
        let rep = writer.push(&format!("REPRESENTATION({qk},(#{item}),$)"));
        let _pdr = writer.push(&format!(
            "PROPERTY_DEFINITION_REPRESENTATION(#{prop_def},#{rep})"
        ));
    }
}

fn resolve_rgb(visual: PartVisual, stage: MfgStage, use_workshop_colors: bool) -> [f64; 3] {
    if use_workshop_colors && stage == MfgStage::Completed {
        // GHPV View 完工翠绿色
        return [0.10, 0.72, 0.32];
    }
    [
        f64::from(visual.r) / 255.0,
        f64::from(visual.g) / 255.0,
        f64::from(visual.b) / 255.0,
    ]
}

fn assembly_frame_quat(ap: &AssemblyPoint) -> Quat {
    let (x, y, z) = ap.world_axes();
    let mat = Mat4::from_cols(
        glam::Vec4::new(x[0] as f32, x[1] as f32, x[2] as f32, 0.0),
        glam::Vec4::new(y[0] as f32, y[1] as f32, y[2] as f32, 0.0),
        glam::Vec4::new(z[0] as f32, z[1] as f32, z[2] as f32, 0.0),
        glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
    );
    Quat::from_mat4(&mat)
}
