//! ISO 10303-44 三级装配树、AP214 上色、中文属性树与万管 `InstancedTubeBatch` 原型复用

use crate::dto::{ExportStats, ExportTechSummary};
use crate::error::ExportError;
use crate::step::analytic_brep::{
    try_write_main_component_brep, write_analytic_hollow_cylinder, write_analytic_solid_cylinder,
    write_placement_from_mat4,
};
use crate::step::encoding::quote_step_string;
use crate::step::mesh_clean::{CleanedMesh, clean_cad_mesh, write_faceted_brep};
use crate::step::writer::{StepId, StepWriter};
use crate::step::{StepExportMode, StepExportOptions, StepUpAxis};
use glam::{Mat4, Quat, Vec3};
use pv_kernel::{EvaluatedScene, InstancedTubeBatch};
use pv_model::{
    AssemblyPoint, AttachmentKind, MainComponentKind, MfgStage, NodeId, PartVisual, PvDocument,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// STEP AP214 共享上下文 ID 集合
struct StepContextIds {
    app_context: StepId,
    product_context: StepId,
    prod_def_context: StepId,
    geom_context: StepId,
    origin_placement: StepId,
}

/// 构建填充完成的 `StepWriter` 装配实体流（供字符串导出与零拷贝流式写盘共用）
pub(crate) fn build_step_assembly_writer(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<(StepWriter, String, ExportStats, Vec<String>), ExportError> {
    if doc.assemblies.is_empty() || scene.parts.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档不包含任何可导出的主构件或装配点".to_string(),
        ));
    }
    // P0 回归：非法焊接容差会让所有网格清洗失败；必须在入口直接拒绝，
    // 绝不能清洗失败后被 filter_map 吞掉、最终交出一个空壳 STEP。
    if !options.mesh_weld_tolerance_mm.is_finite() || options.mesh_weld_tolerance_mm <= 0.0 {
        return Err(ExportError::InvalidParameter(format!(
            "网格焊接容差必须为正有限数，当前 {}",
            options.mesh_weld_tolerance_mm
        )));
    }

    // 按三角面数量预估字节容量，减少大体积导出时缓冲反复倍增拷贝
    let est_bytes = if options.mode == StepExportMode::PipingSimplified {
        256 * 1024
    } else {
        scene
            .summary
            .triangle_count
            .saturating_mul(120)
            .clamp(64 * 1024, 128 * 1024 * 1024)
    };
    let mut writer = StepWriter::with_capacity(est_bytes);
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

    let mut part_map: HashMap<NodeId, Vec<(usize, &pv_kernel::RenderPart)>> = HashMap::new();
    for (idx, p) in scene.parts.iter().enumerate() {
        part_map.entry(p.node_id).or_default().push((idx, p));
    }
    let mut precleaned = preclean_faceted_parts(doc, scene, &part_map, options);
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
            let skip_bolts_gaskets =
                options.hide_bolts_gaskets || options.mode == StepExportMode::PipingSimplified;
            let skip_internals =
                options.hide_internals || options.mode == StepExportMode::PipingSimplified;
            if skip_bolts_gaskets && matches!(mc.kind, MainComponentKind::Gasket { .. }) {
                continue;
            }

            let mc_spec = doc.main_component_spec_description(mc);
            let mc_label = format!("{} [{}]", mc.name, mc_spec);
            let mc_body_solid = if options.prefer_analytic_brep {
                try_write_main_component_brep(&mut writer, &mc.name, &mc.kind, local_to_world)
            } else {
                None
            };
            let mc_items: Vec<StepId> = match mc_body_solid {
                Some(id) => vec![id],
                None => {
                    let mut items = Vec::new();
                    if let Some(parts) = part_map.get(&mc.id) {
                        for &(part_idx, rp) in parts {
                            if should_skip_subpart(rp, skip_bolts_gaskets) {
                                continue;
                            }
                            if let Some(sid) = export_part_solid_cached(
                                &mut writer,
                                rp,
                                precleaned.get_mut(part_idx).and_then(Option::take),
                                options.mesh_weld_tolerance_mm,
                            )? {
                                items.push(sid);
                            }
                        }
                    }
                    items
                }
            };

            let mc_color = resolve_rgb(mc.visual, mc.mfg.stage, options.use_workshop_colors);
            for &sid in &mc_items {
                write_styled_item(&mut writer, sid, mc_color);
            }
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
                    ("规格描述", mc_spec),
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
                if skip_internals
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
                            let hw_parts: Vec<&pv_kernel::RenderPart> = part_map
                                .get(&att.id)
                                .map(|list| list.iter().map(|&(_, rp)| rp).collect())
                                .unwrap_or_default();
                            let (proto_cnt, inst_cnt) = export_tube_bundle(
                                &mut writer,
                                &ctx,
                                &mut nauo_seq,
                                mc_pd,
                                mc_sr,
                                att,
                                batch,
                                &hw_parts,
                                options,
                                &mut warnings,
                            )?;
                            tube_prototype_count += proto_cnt;
                            instanced_tube_count += inst_cnt;
                        }
                    }
                    _ => {
                        let mut att_items: Vec<StepId> = Vec::new();
                        if let Some(parts) = part_map.get(&att.id) {
                            for &(part_idx, rp) in parts {
                                if should_skip_subpart(rp, skip_bolts_gaskets) {
                                    continue;
                                }
                                if options.mode == StepExportMode::PipingSimplified
                                    && matches!(
                                        rp.sub_part_key.as_deref(),
                                        Some("管法兰" | "法兰盖(BL)" | "接管" | "人孔筒节")
                                    )
                                    && let Some(sid) =
                                        try_write_simplified_cylinder_brep(&mut writer, rp)
                                {
                                    att_items.push(sid);
                                    continue;
                                }
                                if let Some(sid) = export_part_solid_cached(
                                    &mut writer,
                                    rp,
                                    precleaned.get_mut(part_idx).and_then(Option::take),
                                    options.mesh_weld_tolerance_mm,
                                )? {
                                    att_items.push(sid);
                                }
                            }
                        }

                        let att_color =
                            resolve_rgb(att.visual, att.mfg.stage, options.use_workshop_colors);
                        for &sid in &att_items {
                            write_styled_item(&mut writer, sid, att_color);
                        }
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
    let stats = ExportStats {
        byte_len: 0,
        entity_count: writer.entity_count(),
        instanced_tube_count,
        tube_prototype_count,
    };
    Ok((writer, file_title, stats, warnings))
}

/// 将 `PvDocument` + `EvaluatedScene` 序列化为完整 ISO 10303-21 AP214 STEP 正文
pub fn build_step_assembly(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<(String, ExportStats, Vec<String>), ExportError> {
    let (writer, file_title, mut stats, warnings) =
        build_step_assembly_writer(doc, scene, tech, options)?;
    let content = writer.finish(&file_title, "PVStudio", &doc.meta.company_name);
    stats.byte_len = content.len();
    Ok((content, stats, warnings))
}

/// 对将走 `FACETED_BREP` 的多部件网格执行有界并行预清洗（顶点焊接 + 退化面剔除），
/// 保持结果、顺序与错误传播语义与串行路径完全一致。
fn preclean_faceted_parts(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    part_map: &HashMap<NodeId, Vec<(usize, &pv_kernel::RenderPart)>>,
    options: &StepExportOptions,
) -> Vec<Option<Result<CleanedMesh, ExportError>>> {
    let mut results: Vec<Option<Result<CleanedMesh, ExportError>>> =
        (0..scene.parts.len()).map(|_| None).collect();
    let skip_bolts_gaskets =
        options.hide_bolts_gaskets || options.mode == StepExportMode::PipingSimplified;
    let skip_internals = options.hide_internals || options.mode == StepExportMode::PipingSimplified;

    let mut targets: Vec<(usize, &pv_kernel::RenderPart)> = Vec::new();
    let mut total_verts = 0usize;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if skip_bolts_gaskets && matches!(mc.kind, MainComponentKind::Gasket { .. }) {
                continue;
            }
            if !options.prefer_analytic_brep
                && let Some(parts) = part_map.get(&mc.id)
            {
                for &(part_idx, rp) in parts {
                    if !should_skip_subpart(rp, skip_bolts_gaskets)
                        && !rp.mesh.vertices.is_empty()
                        && !rp.mesh.indices.is_empty()
                    {
                        total_verts += rp.mesh.vertices.len();
                        targets.push((part_idx, rp));
                    }
                }
            }
            if options.main_components_only {
                continue;
            }
            for att in &mc.attachments {
                if skip_internals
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
                if matches!(att.kind, AttachmentKind::TubeBundle { .. }) {
                    continue;
                }
                if let Some(parts) = part_map.get(&att.id) {
                    for &(part_idx, rp) in parts {
                        if should_skip_subpart(rp, skip_bolts_gaskets)
                            || rp.mesh.vertices.is_empty()
                            || rp.mesh.indices.is_empty()
                        {
                            continue;
                        }
                        if options.mode == StepExportMode::PipingSimplified
                            && matches!(
                                rp.sub_part_key.as_deref(),
                                Some("管法兰" | "法兰盖(BL)" | "接管" | "人孔筒节")
                            )
                        {
                            continue;
                        }
                        total_verts += rp.mesh.vertices.len();
                        targets.push((part_idx, rp));
                    }
                }
            }
        }
    }

    if targets.len() < 4 || total_verts < 4000 {
        return results;
    }

    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .min(targets.len())
        .clamp(1, 8);
    let next_idx = AtomicUsize::new(0);
    let tol = options.mesh_weld_tolerance_mm;
    let targets_ref = &targets;

    let batches: Vec<Vec<(usize, Result<CleanedMesh, ExportError>)>> =
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            let Some(&(part_idx, rp)) = targets_ref.get(idx) else {
                                break;
                            };
                            local.push((part_idx, clean_cad_mesh(&rp.mesh, tol)));
                        }
                        local
                    })
                })
                .collect();
            let mut out = Vec::with_capacity(handles.len());
            for h in handles {
                if let Ok(local) = h.join() {
                    out.push(local);
                }
            }
            out
        });

    for local in batches {
        for (part_idx, cleaned) in local {
            if let Some(slot) = results.get_mut(part_idx) {
                *slot = Some(cleaned);
            }
        }
    }
    results
}

fn export_part_solid_cached(
    writer: &mut StepWriter,
    rp: &pv_kernel::RenderPart,
    precleaned: Option<Result<CleanedMesh, ExportError>>,
    weld_tolerance_mm: f64,
) -> Result<Option<StepId>, ExportError> {
    if rp.mesh.vertices.is_empty() || rp.mesh.indices.is_empty() {
        return Ok(None);
    }
    let cleaned = match precleaned {
        Some(res) => res?,
        None => clean_cad_mesh(&rp.mesh, weld_tolerance_mm)?,
    };
    write_faceted_brep(writer, &rp.name, &cleaned).map(Some)
}

fn should_skip_subpart(rp: &pv_kernel::RenderPart, skip_bolts_gaskets: bool) -> bool {
    skip_bolts_gaskets && matches!(rp.sub_part_key.as_deref(), Some("垫片" | "螺柱/螺母组"))
}

/// 导出单个 `RenderPart` 网格为 `FACETED_BREP`。
///
/// 空网格（无顶点/无索引）视为无几何占位，返回 `Ok(None)` 跳过；
/// 非空网格的清洗或写出失败一律向上传播，绝不静默丢件（P0 回归：
/// 原实现用 `filter_map(...ok())` 把错误吞掉，可产出空壳或缺件 STEP 却报成功）。
fn export_part_solid(
    writer: &mut StepWriter,
    rp: &pv_kernel::RenderPart,
    weld_tolerance_mm: f64,
) -> Result<Option<StepId>, ExportError> {
    if rp.mesh.vertices.is_empty() || rp.mesh.indices.is_empty() {
        return Ok(None);
    }
    let cleaned = clean_cad_mesh(&rp.mesh, weld_tolerance_mm)?;
    write_faceted_brep(writer, &rp.name, &cleaned).map(Some)
}

/// 配管提资精简模式下，将高面数管法兰/法兰盖或直管接管网格包络为解析圆柱实体以控制文件体积 (<2MB)
fn try_write_simplified_cylinder_brep(
    writer: &mut StepWriter,
    rp: &pv_kernel::RenderPart,
) -> Option<StepId> {
    let verts = &rp.mesh.vertices;
    let indices = &rp.mesh.indices;
    if verts.is_empty() || indices.len() < 3 {
        return None;
    }

    let mut total_area = 0.0_f64;
    let mut tri_normals: Vec<(f64, Vec3)> = Vec::new();
    // 统计端面法向簇（法兰/盲板端面面积占比大，直管则由圆柱侧面法向围成垂直环）
    let mut buckets: HashMap<(i32, i32, i32), (f64, Vec3)> = HashMap::new();
    for &tri in indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            verts.get(tri[0] as usize),
            verts.get(tri[1] as usize),
            verts.get(tri[2] as usize),
        ) else {
            continue;
        };
        let p0 = Vec3::from(v0.position);
        let p1 = Vec3::from(v1.position);
        let p2 = Vec3::from(v2.position);
        let cross = (p1 - p0).cross(p2 - p0);
        let area2 = cross.length();
        if area2 <= 1e-6 || !area2.is_finite() {
            continue;
        }
        let mut n = cross / area2;
        if n.z < -1e-4 || (n.z.abs() <= 1e-4 && (n.y < -1e-4 || (n.y.abs() <= 1e-4 && n.x < 0.0))) {
            n = -n;
        }
        let area_f64 = f64::from(area2);
        total_area += area_f64;
        tri_normals.push((area_f64, n));
        let key = (
            (n.x * 100.0).round() as i32,
            (n.y * 100.0).round() as i32,
            (n.z * 100.0).round() as i32,
        );
        let entry = buckets.entry(key).or_insert((0.0, Vec3::ZERO));
        entry.0 += area_f64;
        entry.1 += n * area2;
    }
    if total_area <= 1e-6 || tri_normals.is_empty() {
        return None;
    }

    let is_pipe_neck = matches!(rp.sub_part_key.as_deref(), Some("接管" | "人孔筒节"));
    let axis = if !is_pipe_neck {
        let (_, (_, dir_sum)) = buckets.into_iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
        if dir_sum.length_squared() < 1e-8 {
            return None;
        }
        dir_sum.normalize()
    } else {
        // 直管侧面法向均垂直于管轴；任取两组大面积近似正交的侧面法向叉乘即得管轴
        let (_, n0) = *tri_normals.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let n1 = tri_normals
            .iter()
            .filter(|(_, n)| n0.dot(*n).abs() < 0.5)
            .max_by(|a, b| {
                let wa = a.0 * f64::from(1.0 - n0.dot(a.1).abs());
                let wb = b.0 * f64::from(1.0 - n0.dot(b.1).abs());
                wa.total_cmp(&wb)
            })
            .map(|(_, n)| *n)?;
        let cross_axis = n0.cross(n1);
        if cross_axis.length_squared() < 1e-6 {
            return None;
        }
        let cand = cross_axis.normalize();
        // 验证至少 70% 表面积的法向近似垂直于候选管轴（弯头等弯曲件会安全回退为网格）
        let perp_area: f64 = tri_normals
            .iter()
            .filter(|(_, n)| n.dot(cand).abs() < 0.12)
            .map(|(a, _)| *a)
            .sum();
        if perp_area < total_area * 0.70 {
            return None;
        }
        cand
    };
    let ref_vec = if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u = ref_vec.cross(axis).normalize_or_zero();
    let v = axis.cross(u).normalize_or_zero();
    if u.length_squared() < 1e-8 || v.length_squared() < 1e-8 {
        return None;
    }

    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for vert in verts {
        let p = Vec3::from(vert.position);
        min_u = min_u.min(p.dot(u));
        max_u = max_u.max(p.dot(u));
        min_v = min_v.min(p.dot(v));
        max_v = max_v.max(p.dot(v));
        min_z = min_z.min(p.dot(axis));
        max_z = max_z.max(p.dot(axis));
    }
    let height = max_z - min_z;
    if !height.is_finite() || height < 1.0 {
        return None;
    }
    let center_uv = u * (0.5 * (min_u + max_u)) + v * (0.5 * (min_v + max_v));
    let mut max_r = 0.0_f32;
    for vert in verts {
        let p = Vec3::from(vert.position);
        let radial = (p - axis * p.dot(axis)) - center_uv;
        max_r = max_r.max(radial.length());
    }
    if !max_r.is_finite() || max_r < 1.0 {
        return None;
    }

    let base_origin = center_uv + axis * min_z;
    let xform = Mat4::from_cols(
        u.extend(0.0),
        v.extend(0.0),
        axis.extend(0.0),
        base_origin.extend(1.0),
    );
    Some(write_analytic_solid_cylinder(
        writer,
        &rp.name,
        f64::from(max_r),
        f64::from(height),
        xform,
    ))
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
    hardware_parts: &[&pv_kernel::RenderPart],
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
    let mut hw_sids: Vec<StepId> = Vec::new();
    for hw in hardware_parts {
        if let Some(sid) = export_part_solid(writer, hw, options.mesh_weld_tolerance_mm)? {
            hw_sids.push(sid);
        }
    }
    if !hw_sids.is_empty() {
        let color = resolve_rgb(att.visual, att.mfg.stage, options.use_workshop_colors);
        for &sid in &hw_sids {
            write_styled_item(writer, sid, color);
        }
        let (hw_pd, _, hw_sr) =
            create_product_node(writer, ctx, "折流板与拉杆组", "baffles_tierods", &hw_sids);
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

#[cfg(test)]
mod tests {
    use crate::step::{StepExportOptions, export_step_to_string};
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus,
        NozzleFlangeSpec, Orientation, PartVisual, presets,
    };

    #[test]
    fn test_step_export_preserves_all_subparts_of_nozzle() -> Result<(), String> {
        let mut doc = presets::empty_document(1);
        doc.meta.equipment_name = "STEP子零件测试".to_string();
        let mut ap = AssemblyPoint {
            id: doc.alloc_id(),
            name: "卧式主装配".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: Vec::new(),
        };
        let mut shell = MainComponent {
            id: doc.alloc_id(),
            name: "筒体1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                length_mm: 2000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let nozzle_id = doc.alloc_id();
        let nozzle = Attachment {
            id: nozzle_id,
            name: "N1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 150.0,
                projection_mm: 180.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 800.0,
                angle_deg: 90.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    standard: "HG/T 20592-2009".to_string(),
                    flange_type: "WN".to_string(),
                    facing: "RF".to_string(),
                    ..Default::default()
                },
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };
        shell.attachments.push(nozzle);
        ap.main_chain.push(shell);
        doc.assemblies.push(ap);

        let scene = pv_kernel::evaluate_document(&doc);
        let nozzle_parts: Vec<&pv_kernel::RenderPart> = scene
            .parts
            .iter()
            .filter(|p| p.node_id == nozzle_id)
            .collect();
        assert!(
            nozzle_parts.len() >= 3,
            "带法兰+补强圈的接管应产出至少 3 个子件 RenderPart，实际 {}",
            nozzle_parts.len()
        );

        let (step_text, _report) = export_step_to_string(
            &doc,
            &scene,
            None,
            &StepExportOptions {
                prefer_analytic_brep: false,
                use_solidcore_brep: false,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;

        // 每个子件应各自生成 1 个 FACETED_BREP，而不能被 HashMap 覆盖只剩 1 个
        let brep_count = step_text.matches("FACETED_BREP(").count();
        assert!(
            brep_count > nozzle_parts.len(),
            "STEP 装配应保留接管全部 {} 个子件的 FACETED_BREP（实际总数 {brep_count}）",
            nozzle_parts.len()
        );
        Ok(())
    }

    /// P0 回归：非法焊接容差必须在入口报错，而不是清洗失败后静默交出空壳 STEP
    #[test]
    fn invalid_weld_tolerance_fails_export_instead_of_empty_shell() -> Result<(), String> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = pv_kernel::evaluate_document(&doc);
        for bad in [0.0_f64, -1.0, f64::NAN, f64::INFINITY] {
            let res = export_step_to_string(
                &doc,
                &scene,
                None,
                &StepExportOptions {
                    mesh_weld_tolerance_mm: bad,
                    ..Default::default()
                },
            );
            assert!(
                res.is_err(),
                "焊接容差 {bad} 必须报错，不得静默导出空壳或缺件模型"
            );
        }
        // 正常容差仍应成功导出（防止拦截过严）
        let ok = export_step_to_string(&doc, &scene, None, &StepExportOptions::default());
        assert!(ok.is_ok(), "默认容差应正常导出: {ok:?}");
        Ok(())
    }
}
