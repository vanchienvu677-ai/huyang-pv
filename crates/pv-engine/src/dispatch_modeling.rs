//! L4 引擎批量建模、节点复制、管口表回写、复用库插入与参考底模命令处理器

#![allow(clippy::collapsible_if)]

use crate::{PvEngine, ReferenceMeshLayer, lookup_gb150_material, nozzle_schedule};
use pv_calc::{LadderPlatformPlanner, TowerPlatformBatchConfig};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus,
    Orientation, PartVisual, PvDocument,
};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;

impl PvEngine {
    pub(crate) fn handle_batch_add_tower_platforms(
        &mut self,
        parent_main_id: pv_model::NodeId,
        levels: u32,
        start_elevation_mm: f64,
        spacing_mm: f64,
        width_mm: f64,
        standard_code: &str,
    ) {
        if let Some(tab) = self.current_mut() {
            tab.push_undo();
            let plan =
                LadderPlatformPlanner::batch_generate_tower_platforms(&TowerPlatformBatchConfig {
                    levels,
                    start_elevation_mm,
                    level_spacing_mm: spacing_mm,
                    platform_width_mm: width_mm,
                    standard_code: standard_code.to_string(),
                    ..Default::default()
                });
            let mut new_atts = Vec::with_capacity(plan.platforms.len() + plan.ladders.len());
            for p in plan.platforms {
                let id = tab.doc.alloc_id();
                new_atts.push(Attachment {
                    id,
                    name: p.name,
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Platform {
                        elevation_mm: p.elevation_mm,
                        start_angle_deg: p.start_angle_deg,
                        sweep_angle_deg: p.sweep_angle_deg,
                        width_mm: p.width_mm,
                        guardrail_height_mm: p.guardrail_height_mm,
                        is_horizontal_vessel: false,
                    },
                    visual: PartVisual::rgb(172, 198, 56),
                    mfg: MfgStatus::default(),
                });
            }
            for l in plan.ladders {
                let id = tab.doc.alloc_id();
                new_atts.push(Attachment {
                    id,
                    name: l.name,
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Ladder {
                        start_elevation_mm: l.start_elevation_mm,
                        end_elevation_mm: l.end_elevation_mm,
                        angle_deg: l.angle_deg,
                        width_mm: l.width_mm,
                        is_spiral: false,
                        has_safety_cage: l.has_safety_cage,
                    },
                    visual: PartVisual::rgb(232, 178, 48),
                    mfg: MfgStatus::default(),
                });
            }
            let added = new_atts.len();
            if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                mc.attachments.extend(new_atts);
                tab.doc.dirty = true;
                tab.rebuild_scene();
                self.status_message = format!(
                    "已按 {standard_code} 批量挂载 {levels} 层塔器平台与交错直梯（共 {added} 件）"
                );
            } else {
                self.status_message = "请先选中一个主筒体再批量生成梯子平台".to_string();
            }
        }
    }

    pub(crate) fn handle_duplicate_node(&mut self, node_id: pv_model::NodeId) {
        if let Some(tab) = self.current_mut() {
            let main_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                ap.main_chain
                    .iter()
                    .position(|m| m.id == node_id)
                    .map(|mi| (ai, mi, ap.main_chain[mi].clone()))
            });
            if let Some((ai, mi, mut cloned)) = main_loc {
                tab.push_undo();
                let new_id = tab.doc.alloc_id();
                cloned.id = new_id;
                cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                for att in &mut cloned.attachments {
                    att.id = tab.doc.alloc_id();
                }
                let new_name = cloned.name.clone();
                if let Some(ap) = tab.doc.assemblies.get_mut(ai) {
                    ap.main_chain.insert(mi + 1, cloned);
                }
                tab.doc.dirty = true;
                tab.selected_node = Some(new_id);
                tab.rebuild_scene();
                self.status_message = format!("已复制主构件「{new_name}」并顺接至后方");
            } else {
                let att_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                    ap.main_chain.iter().enumerate().find_map(|(mi, mc)| {
                        mc.attachments
                            .iter()
                            .find(|a| a.id == node_id)
                            .map(|a| (ai, mi, a.clone()))
                    })
                });
                if let Some((ai, mi, mut cloned)) = att_loc {
                    tab.push_undo();
                    let new_id = tab.doc.alloc_id();
                    cloned.id = new_id;
                    cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                    match &mut cloned.kind {
                        AttachmentKind::Nozzle {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::Saddle {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::SupportLug {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::StiffeningRing {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::NameplateAndGround {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::LevelGauge {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::Handhole {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::InternalBaffleOrPipe {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::BracketSupport {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::SafetyReliefDevice {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::BreatherAndArrestor {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::DrainAndVentSet {
                            axial_offset_mm, ..
                        }
                        | AttachmentKind::CustomPart {
                            axial_offset_mm, ..
                        } => {
                            *axial_offset_mm += 300.0;
                        }
                        AttachmentKind::InsulationSupportRing { axial_start_mm, .. }
                        | AttachmentKind::ExternalJacketOrCoil { axial_start_mm, .. }
                        | AttachmentKind::CathodicAnode { axial_start_mm, .. } => {
                            *axial_start_mm += 300.0;
                        }
                        AttachmentKind::Platform { elevation_mm, .. } => {
                            *elevation_mm += 1500.0;
                        }
                        _ => {}
                    }
                    let new_name = cloned.name.clone();
                    if let Some(mc) = tab
                        .doc
                        .assemblies
                        .get_mut(ai)
                        .and_then(|ap| ap.main_chain.get_mut(mi))
                    {
                        mc.attachments.push(cloned);
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(new_id);
                    tab.rebuild_scene();
                    self.status_message = format!("已复制附属件「{new_name}」（已自动错位 300mm）");
                }
            }
        }
    }

    pub(crate) fn handle_batch_attach_nozzles(
        &mut self,
        parent_main_id: pv_model::NodeId,
        nozzles: Vec<crate::BatchNozzleSpec>,
    ) {
        if let Some(tab) = self.current_mut() {
            if nozzles.is_empty() {
                self.status_message = "批量管口列表为空，未添加管口".to_string();
            } else if tab.doc.find_main(parent_main_id).is_some() {
                tab.push_undo();
                let palette = [
                    (46, 198, 92),
                    (228, 134, 52),
                    (68, 198, 214),
                    (172, 102, 224),
                    (218, 86, 86),
                    (168, 212, 42),
                ];
                let mut added_atts = Vec::with_capacity(nozzles.len());
                for (i, nz) in nozzles.into_iter().enumerate() {
                    let id = tab.doc.alloc_id();
                    let (r, g, b) = palette[i % palette.len()];
                    let mat_density =
                        lookup_gb150_material(&nz.material, nz.wall_thickness_mm, 20.0)
                            .density_kg_m3;
                    added_atts.push(Attachment {
                        id,
                        name: nz.name,
                        material: nz.material,
                        density_kg_m3: mat_density,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: nz.dn_mm,
                            projection_mm: nz.projection_mm,
                            wall_thickness_mm: nz.wall_thickness_mm,
                            axial_offset_mm: nz.axial_offset_mm,
                            angle_deg: nz.angle_deg,
                            has_repad: nz.has_repad,
                            pn_mpa: nz.pn_mpa,
                            is_manhole: nz.is_manhole,
                            flange_spec: nz.flange_spec,
                        },
                        visual: PartVisual::rgb(r, g, b),
                        mfg: MfgStatus::default(),
                    });
                }
                let count = added_atts.len();
                if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                    mc.attachments.extend(added_atts);
                }
                tab.doc.dirty = true;
                tab.rebuild_scene();
                self.status_message = format!("已一次性批量挂载 {count} 个工艺管口并完成干涉检查");
            } else {
                self.status_message = "请先选中一个主构件后再批量导入管口".to_string();
            }
        }
    }

    pub(crate) fn handle_apply_nozzle_schedule(
        &mut self,
        rows: Vec<nozzle_schedule::NozzleScheduleRow>,
    ) {
        if let Some(tab) = self.current_mut() {
            if rows.is_empty() {
                self.status_message = "管口表为空，未执行回写".to_string();
            } else {
                // 先在克隆上试算：确认无拒绝/无未匹配且确有变更后，
                // 才对真文档应用并推撤销栈。
                // （push_undo 快照的是调用时的文档，若先改后推，撤销将退化为空操作）
                let mut probe = tab.doc.clone();
                let outcome = nozzle_schedule::apply_nozzle_schedule(&mut probe, &rows);
                if !outcome.rejected.is_empty() || !outcome.unmatched.is_empty() {
                    // 真文档未被触碰，不推撤销栈
                    self.status_message = outcome.summary();
                } else if outcome.updated.is_empty() {
                    self.status_message =
                        "管口表回写完成：所有指定参数与模型一致，无变更".to_string();
                } else {
                    tab.push_undo();
                    let applied = nozzle_schedule::apply_nozzle_schedule(&mut tab.doc, &rows);
                    debug_assert_eq!(applied.updated, outcome.updated, "试算与实盘结果必须一致");
                    tab.rebuild_scene();
                    self.status_message = applied.summary();
                }
            }
        }
    }

    pub(crate) fn handle_insert_reusable_component(
        &mut self,
        item: pv_model::ReusableComponentItem,
        parent_main_id: Option<pv_model::NodeId>,
    ) {
        if let Some(tab) = self.current_mut() {
            match item.payload {
                pv_model::ReusableComponentPayload::Main {
                    name,
                    material,
                    density_kg_m3,
                    kind,
                    visual,
                    clad,
                    design_cond,
                } => {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    if tab.doc.assemblies.is_empty() {
                        let ap_id = tab.doc.alloc_id();
                        tab.doc.assemblies.push(AssemblyPoint {
                            id: ap_id,
                            name: "装配点1".to_string(),
                            origin_mm: [0.0; 3],
                            orientation: Orientation::Vertical,
                            custom_frame: None,
                            main_chain: Vec::new(),
                        });
                    }
                    let density = if density_kg_m3 > 0.0 {
                        density_kg_m3
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    };
                    // 优先插入当前选中节点所在的装配点，未选中则顺接至首个装配点
                    let target_ap_idx = tab
                        .selected_node
                        .and_then(|sel| {
                            tab.doc.assemblies.iter().position(|ap| {
                                ap.main_chain.iter().any(|m| {
                                    m.id == sel || m.attachments.iter().any(|a| a.id == sel)
                                })
                            })
                        })
                        .unwrap_or(0);
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_ap_idx) {
                        ap.main_chain.push(MainComponent {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: density,
                            kind,
                            visual,
                            mfg: MfgStatus::default(),
                            attachments: Vec::new(),
                        });
                    }
                    if let Some(c) = clad {
                        tab.doc.set_clad(id, &c);
                    }
                    if let Some(dc) = design_cond {
                        tab.doc.set_design_cond(id, &dc);
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(id);
                    tab.rebuild_scene();
                    self.status_message =
                        format!("已从企业复用库插入主构件「{name}」（编码 {}）", item.code);
                }
                pv_model::ReusableComponentPayload::Attachment {
                    name,
                    material,
                    density_kg_m3,
                    kind,
                    visual,
                    platform_spec,
                } => {
                    let resolved_parent = parent_main_id
                        .filter(|pid| tab.doc.find_main(*pid).is_some())
                        .or_else(|| {
                            tab.selected_node
                                .filter(|sid| tab.doc.find_main(*sid).is_some())
                        })
                        .or_else(|| {
                            tab.doc.assemblies.first().and_then(|a| {
                                a.main_chain
                                    .iter()
                                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                                    .or_else(|| a.main_chain.first())
                                    .map(|m| m.id)
                            })
                        });
                    if let Some(pid) = resolved_parent {
                        tab.push_undo();
                        let id = tab.doc.alloc_id();
                        let density = if density_kg_m3 > 0.0 {
                            density_kg_m3
                        } else {
                            CARBON_STEEL_DENSITY_KG_M3
                        };
                        if let Some(mc) = tab.doc.find_main_mut(pid) {
                            mc.attachments.push(Attachment {
                                id,
                                name: name.clone(),
                                material,
                                density_kg_m3: density,
                                kind,
                                visual,
                                mfg: MfgStatus::default(),
                            });
                        }
                        if let Some(ps) = platform_spec {
                            tab.doc.set_platform_spec(id, &ps);
                        }
                        tab.doc.dirty = true;
                        tab.selected_node = Some(id);
                        tab.rebuild_scene();
                        self.status_message =
                            format!("已从企业复用库挂载附属件「{name}」（编码 {}）", item.code);
                    } else {
                        self.status_message =
                            "当前设备无可用主构件，请先添加筒体后再插入附属件".to_string();
                    }
                }
                pv_model::ReusableComponentPayload::Composite {
                    reference_parent_di_mm,
                    attachments,
                } => {
                    let resolved_parent = parent_main_id
                        .filter(|pid| tab.doc.find_main(*pid).is_some())
                        .or_else(|| {
                            tab.selected_node
                                .filter(|sid| tab.doc.find_main(*sid).is_some())
                        })
                        .or_else(|| {
                            tab.doc.assemblies.first().and_then(|a| {
                                a.main_chain
                                    .iter()
                                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                                    .or_else(|| a.main_chain.first())
                                    .map(|m| m.id)
                            })
                        });
                    if let Some(pid) = resolved_parent {
                        let target_di = tab
                            .doc
                            .find_main(pid)
                            .map(|m| m.kind.end_diameter_mm())
                            .unwrap_or(reference_parent_di_mm);
                        tab.push_undo();
                        let mut added_count = 0_usize;
                        let mut last_id = None;
                        let mut pending_pspecs = Vec::new();
                        let mut new_atts = Vec::with_capacity(attachments.len());
                        for member in attachments {
                            let id = tab.doc.alloc_id();
                            let density = if member.density_kg_m3 > 0.0 {
                                member.density_kg_m3
                            } else {
                                CARBON_STEEL_DENSITY_KG_M3
                            };
                            let adapted_kind = if reference_parent_di_mm > 1.0
                                && (target_di - reference_parent_di_mm).abs() > 1.0
                            {
                                member
                                    .kind
                                    .with_parent_diameter_change(reference_parent_di_mm, target_di)
                                    .unwrap_or(member.kind)
                            } else {
                                member.kind
                            };
                            if let Some(ps) = member.platform_spec {
                                pending_pspecs.push((id, ps));
                            }
                            new_atts.push(Attachment {
                                id,
                                name: member.name,
                                material: member.material,
                                density_kg_m3: density,
                                kind: adapted_kind,
                                visual: member.visual,
                                mfg: MfgStatus::default(),
                            });
                            last_id = Some(id);
                            added_count += 1;
                        }
                        if let Some(mc) = tab.doc.find_main_mut(pid) {
                            mc.attachments.extend(new_atts);
                        }
                        for (id, ps) in pending_pspecs {
                            tab.doc.set_platform_spec(id, &ps);
                        }
                        tab.doc.dirty = true;
                        if let Some(id) = last_id {
                            tab.selected_node = Some(id);
                        }
                        tab.rebuild_scene();
                        self.status_message = format!(
                            "已从企业复用库整套挂载组合模块「{}」（共 {added_count} 件，已按目标直径 Di={target_di:.0}mm 自动适配）",
                            item.name
                        );
                    } else {
                        self.status_message =
                            "当前设备无可用主构件，请先添加筒体后再插入组合模块".to_string();
                    }
                }
            }
        }
    }

    pub(crate) fn handle_apply_material_to_all_shells(
        &mut self,
        material: String,
        density_kg_m3: f64,
    ) {
        if let Some(tab) = self.current_mut() {
            tab.push_undo();
            let mut count = 0_usize;
            for ap in &mut tab.doc.assemblies {
                for mc in &mut ap.main_chain {
                    if matches!(
                        mc.kind,
                        MainComponentKind::Cylinder { .. }
                            | MainComponentKind::EllipticalHead { .. }
                            | MainComponentKind::SphericalDishedHead { .. }
                            | MainComponentKind::Cone { .. }
                            | MainComponentKind::SphereShell { .. }
                            | MainComponentKind::ExpansionJoint { .. }
                    ) {
                        mc.material = material.clone();
                        mc.density_kg_m3 = density_kg_m3;
                        count += 1;
                    }
                }
            }
            tab.doc.dirty = true;
            tab.rebuild_scene();
            self.status_message = format!(
                "已将全机 {count} 件主承压壳体统一换材为 {material}（ρ={density_kg_m3:.0}）"
            );
        }
    }

    pub(crate) fn handle_load_reference_mesh(&mut self, path: String, scale: f32) {
        let p = std::path::Path::new(&path);
        match pv_geom::load_reference_mesh_file(p) {
            Ok(raw_mesh) => {
                let tri_cnt = raw_mesh.indices.len() / 3;
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("参考底模")
                    .to_string();
                if let Some(tab) = self.current_mut() {
                    let had_valid_aabb = tab.scene.total_aabb.is_valid();
                    tab.reference_meshes.push(ReferenceMeshLayer {
                        name: name.clone(),
                        source_path: path.clone(),
                        raw_mesh,
                        scale,
                        offset_mm: [0.0, 0.0, 0.0],
                        visible: true,
                        alpha: 135,
                    });
                    tab.rebuild_scene();
                    if !had_valid_aabb {
                        let aabb = tab.scene.total_aabb;
                        tab.viewport.camera.fit_aabb(&aabb);
                    }
                    self.status_message = format!(
                        "已叠加只读参考底模「{name}」（{tri_cnt} 三角面，比例 {scale}×，不计入设备重量与 BOM）"
                    );
                }
            }
            Err(err) => {
                self.status_message = format!("加载参考底模失败：{err}");
            }
        }
    }
}

/// 生成防重名的递增节点名称（例如：`筒体1` → `筒体2`，`N1` → `N2`，`鞍座` → `鞍座2`）
fn next_unique_node_name(doc: &PvDocument, current: &str) -> String {
    let mut existing = std::collections::HashSet::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            existing.insert(mc.name.as_str());
            for att in &mc.attachments {
                existing.insert(att.name.as_str());
            }
        }
    }
    let trimmed = current.trim();
    let prefix = trimmed.trim_end_matches(|c: char| c.is_ascii_digit());
    if !prefix.is_empty() && !prefix.contains('×') {
        let start_idx: u32 = trimmed[prefix.len()..].parse::<u32>().unwrap_or(1) + 1;
        let mut idx = start_idx;
        loop {
            let cand = format!("{prefix}{idx}");
            if !existing.contains(cand.as_str()) {
                return cand;
            }
            idx += 1;
        }
    }
    let mut idx = 2_u32;
    loop {
        let cand = format!("{trimmed}#{idx}");
        if !existing.contains(cand.as_str()) {
            return cand;
        }
        idx += 1;
    }
}
