use super::*;
use flange_manhole::build_manhole_part_sheet;
use pv_kernel::evaluate_document;
use pv_model::presets;

/// 测试用默认覆盖项（自动图幅/比例、中文图面、按比例加工图）
fn default_overrides() -> PartDrawOverrides {
    PartDrawOverrides {
        paper: None,
        forced_scale: None,
        lang: DrawingLanguage::Chinese,
        machining_mode: MachiningDrawingMode::Proportional,
    }
}

/// 测试用默认归集选项（无图幅/比例覆盖、中文、按比例加工图）
fn default_collect_options() -> PartDrawingCollectOptions {
    PartDrawingCollectOptions {
        language: DrawingLanguage::Chinese,
        paper_overrides: Default::default(),
        scale_overrides: Default::default(),
        machining_mode: MachiningDrawingMode::Proportional,
    }
}

/// 构造 4 筒节同规格 + 3 鞍座（2 固定 F 圆孔 + 1 滑动 S 长圆孔）的卧式容器文档
fn build_quad_shell_triple_saddle_doc() -> PvDocument {
    use pv_model::{
        AssemblyPoint, Attachment, MainComponent, Orientation, PartVisual, SaddleDetailSpec,
        WorkMode,
    };
    use pv_model::{LiningSpec, MainComponentKind, MfgStatus, ProjectMeta};

    let mut doc = PvDocument {
        schema_version: 1,
        title: "V-900_四筒节卧式储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "V-900".to_string(),
            equipment_name: "四筒节卧式储罐".to_string(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 9000,
        standard_snapshot: None,
    };

    let saddle_ids = [doc.alloc_id(), doc.alloc_id(), doc.alloc_id()];
    let mk_saddle = |id: NodeId, name: &str, sliding: bool| Attachment {
        id,
        name: name.to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Saddle {
            axial_offset_mm: 0.0,
            center_height_mm: 1100.0,
            wrap_angle_deg: 120.0,
            width_mm: 320.0,
            spec: SaddleDetailSpec {
                is_sliding: sliding,
                ..SaddleDetailSpec::default()
            },
        },
        visual: PartVisual::rgb(120, 120, 120),
        mfg: MfgStatus::default(),
    };

    let mut main_chain = Vec::new();
    for i in 0..4 {
        let attachments = if i == 1 {
            vec![
                mk_saddle(saddle_ids[0], "鞍座1(固定端F)", false),
                mk_saddle(saddle_ids[1], "鞍座2(固定端F)", false),
                mk_saddle(saddle_ids[2], "鞍座3(滑动端S)", true),
            ]
        } else {
            Vec::new()
        };
        main_chain.push(MainComponent {
            id: doc.alloc_id(),
            name: format!("筒体{}", i + 1),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2000.0,
                thickness_mm: 12.0,
                length_mm: 2500.0,
            },
            visual: PartVisual::rgba(82, 178, 224, 210),
            mfg: MfgStatus::default(),
            attachments,
        });
    }

    let ap_id = doc.alloc_id();
    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain,
    });
    doc
}

#[test]
fn test_part_drawings_counts_three_saddles_and_four_shells_accurately() {
    let doc = build_quad_shell_triple_saddle_doc();
    let scene = evaluate_document(&doc);
    let parts = collect_part_drawings(&doc, &scene);

    // 4 个同规格筒节必须合并为 1 张下料图，数量=4（真实数量，不再截断为 2）
    let shell_parts: Vec<_> = parts
        .iter()
        .filter(|p| p.kind == PartDrawingKind::ShellOrHead && p.title.contains("筒节"))
        .collect();
    assert_eq!(
        shell_parts.len(),
        1,
        "同规格筒节应合并为一张下料图，实际 {:?}",
        parts
            .iter()
            .map(|p| (&p.title, p.quantity))
            .collect::<Vec<_>>()
    );
    assert_eq!(shell_parts[0].quantity, 4, "4 个同规格筒节真实数量应为 4");
    assert_eq!(
        shell_parts[0].master_item_no, 1,
        "筒节图号绑定首件总图件号 1"
    );
    assert_eq!(shell_parts[0].part_no, "V-900-01");
    assert!(
        (shell_parts[0].total_weight_kg - shell_parts[0].unit_weight_kg * 4.0).abs() < 1e-6,
        "总重 = 单重 × 真实数量"
    );

    // 3 个鞍座：2 固定(F 圆孔) + 1 滑动(S 长圆孔) → 按孔型指纹拆 2 张独立图号，数量 2 与 1
    let saddle_parts: Vec<_> = parts
        .iter()
        .filter(|p| p.kind == PartDrawingKind::Support && p.title.contains("鞍"))
        .collect();
    assert_eq!(
        saddle_parts.len(),
        2,
        "固定 F 与滑动 S 鞍座应拆为两张独立部件图，实际 {:?}",
        saddle_parts
            .iter()
            .map(|p| (&p.title, p.quantity))
            .collect::<Vec<_>>()
    );
    let mut saddle_qty: Vec<u32> = saddle_parts.iter().map(|p| p.quantity).collect();
    saddle_qty.sort_unstable();
    assert_eq!(
        saddle_qty,
        vec![1, 2],
        "鞍座真实数量应为 2（固定）与 1（滑动）"
    );
    assert!(
        saddle_parts.iter().any(|p| p.title.contains('F')),
        "固定端鞍座图名应带 F 端标注"
    );
    assert!(
        saddle_parts.iter().any(|p| p.title.contains('S')),
        "滑动端鞍座图名应带 S 端标注"
    );

    // 全部图号统一 {设备位号}-{总图件号} 且唯一
    let mut seen = BTreeSet::new();
    for p in &parts {
        assert!(
            p.part_no.starts_with("V-900-"),
            "图号 {pno} 应绑定设备位号",
            pno = p.part_no
        );
        assert!(
            seen.insert(p.part_no.clone()),
            "图号 {} 不应重复",
            p.part_no
        );
        assert!(p.master_item_no >= 1, "总图件号应有效");
    }
}

/// 缺陷回归（同源业务口径）：
/// 1. 双鞍座均未显式滑动端时，零件图集应与基础提资图（foundation.rs）同源兜底——
///    默认轴向末座为滑动端 S，拆 F/S 两张独立图号、数量各 1，不吞并滑动端长圆孔图；
/// 2. 底板下料尺寸查 NB/T 47065.1-2018 原表（DN2000 命中 BI-2000-120：
///    底板 1420×220×16），不再使用包角包络自算值，与提资图逐字一致。
#[test]
fn dual_saddle_without_explicit_sliding_splits_f_and_s_with_standard_base_plate() {
    use pv_model::{AssemblyPoint, Attachment, MainComponent, Orientation, PartVisual, WorkMode};
    use pv_model::{LiningSpec, MainComponentKind, MfgStatus, ProjectMeta, SaddleDetailSpec};

    let mut doc = PvDocument {
        schema_version: 1,
        title: "V-901_双鞍座卧式储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "V-901".to_string(),
            equipment_name: "双鞍座卧式储罐".to_string(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 9100,
        standard_snapshot: None,
    };
    let saddle_ids = [doc.alloc_id(), doc.alloc_id()];
    let mk_saddle = |id: NodeId, name: &str, axial: f64| Attachment {
        id,
        name: name.to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Saddle {
            axial_offset_mm: axial,
            center_height_mm: 1100.0,
            wrap_angle_deg: 120.0,
            width_mm: 320.0,
            spec: SaddleDetailSpec::default(),
        },
        visual: PartVisual::rgb(120, 120, 120),
        mfg: MfgStatus::default(),
    };
    let main_chain = vec![MainComponent {
        id: doc.alloc_id(),
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 2000.0,
            thickness_mm: 12.0,
            length_mm: 5000.0,
        },
        visual: PartVisual::rgba(82, 178, 224, 210),
        mfg: MfgStatus::default(),
        attachments: vec![
            mk_saddle(saddle_ids[0], "鞍座1", 800.0),
            mk_saddle(saddle_ids[1], "鞍座2", 4200.0),
        ],
    }];
    let ap_id = doc.alloc_id();
    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain,
    });

    let scene = evaluate_document(&doc);
    let parts = collect_part_drawings(&doc, &scene);
    let saddle_parts: Vec<_> = parts
        .iter()
        .filter(|p| p.kind == PartDrawingKind::Support && p.title.contains("鞍"))
        .collect();
    assert_eq!(
        saddle_parts.len(),
        2,
        "全未显式滑动端的双鞍座应兜底拆 F/S 两张独立部件图，实际 {:?}",
        saddle_parts
            .iter()
            .map(|p| (&p.title, p.quantity))
            .collect::<Vec<_>>()
    );
    let mut saddle_qty: Vec<u32> = saddle_parts.iter().map(|p| p.quantity).collect();
    saddle_qty.sort_unstable();
    assert_eq!(saddle_qty, vec![1, 1], "F/S 两端应各出 1 件");
    assert!(
        saddle_parts.iter().any(|p| p.title.contains('F')),
        "固定端鞍座图名应带 F 端标注"
    );
    assert!(
        saddle_parts.iter().any(|p| p.title.contains('S')),
        "兜底滑动端鞍座图名应带 S 端标注"
    );
    // 底板口径与提资图同源：DN2000 命中 BI-2000-120（b2=1420 / b1=220 / s2=16）
    for p in &saddle_parts {
        assert!(
            p.cutting_size.contains("1420×220×16"),
            "底板下料尺寸应为 NB/T 47065.1 查表值，实际「{}」",
            p.cutting_size
        );
        assert!(
            !p.cutting_size.contains("1700"),
            "不应再出现包角包络自算底板尺寸（0.85×2024≈1700），实际「{}」",
            p.cutting_size
        );
    }
}

#[test]
fn unsupported_manhole_size_produces_non_manufacturing_notice() {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let sheet = build_manhole_part_sheet(
        &doc,
        "TEST-01",
        "未收录规格人孔",
        "Q345R",
        1,
        false,
        777.0,
        1.6,
        false,
        "HG/T 21518-2014",
        "RF",
        "RF",
        "垂直左开",
        0.0,
        &default_overrides(),
    );

    let text = sheet
        .entities
        .iter()
        .filter_map(|entity| match entity {
            crate::dxf::sheet::Entity2D::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(text.iter().any(|line| line.contains("未收录标准尺寸")));
    assert!(text.iter().any(|line| line.contains("不可用于制造")));
    assert!(!text.iter().any(|line| line.contains("D=Φ")));
    assert!(
        !sheet
            .entities
            .iter()
            .any(|entity| matches!(entity, crate::dxf::sheet::Entity2D::Circle { .. }))
    );
}

#[test]
fn collects_all_four_part_drawing_categories_across_presets() {
    let hx = presets::preset_3e_128_kettle_exchanger();
    let hx_scene = evaluate_document(&hx);
    let hx_parts = collect_part_drawings(&hx, &hx_scene);
    assert!(
        hx_parts
            .iter()
            .any(|p| p.kind == PartDrawingKind::Tubesheet)
    );
    assert!(hx_parts.iter().any(|p| p.kind == PartDrawingKind::Support));
    assert!(
        hx_parts
            .iter()
            .any(|p| p.kind == PartDrawingKind::ShellOrHead)
    );

    let tank = presets::preset_v1101_vertical_ptfe_tank();
    let tank_scene = evaluate_document(&tank);
    let tank_parts = collect_part_drawings(&tank, &tank_scene);
    assert!(
        tank_parts
            .iter()
            .any(|p| p.kind == PartDrawingKind::Support)
    );
    assert!(
        tank_parts
            .iter()
            .any(|p| p.kind == PartDrawingKind::FlangeOrManhole)
    );
    assert!(
        tank_parts
            .iter()
            .any(|p| p.kind == PartDrawingKind::ShellOrHead)
    );

    let tower = presets::preset_y101_spray_tower();
    let tower_scene = evaluate_document(&tower);
    let tower_parts = collect_part_drawings(&tower, &tower_scene);
    assert!(tower_parts.iter().any(|p| p.title.contains("裙座部件图")));
}

#[test]
fn batch_exports_part_drawings_to_dxf_and_native_dwg() -> Result<(), ExportError> {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let scene = evaluate_document(&doc);
    let out_dir = std::env::temp_dir().join(format!("huyang_pv_parts_test_{}", std::process::id()));

    let rep = export_all_part_drawings(
        &out_dir,
        &doc,
        &scene,
        DxfTextEncoding::AutoCadUnicode,
        true,
        DwgVersion::R2018,
    )?;
    assert!(rep.part_count >= 3);
    for item in &rep.files {
        assert!(Path::new(&item.dxf_path).exists());
        let dwg = item.dwg_path.as_deref().unwrap_or("");
        assert!(!dwg.is_empty() && Path::new(dwg).exists());
    }
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(())
}

#[test]
fn manhole_part_drawing_respects_checkbox_and_selected_export_filters() -> Result<(), ExportError> {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    let scene = evaluate_document(&doc);
    let all_parts = collect_part_drawings(&doc, &scene);
    assert!(
        all_parts.iter().any(|p| p.title.contains("人孔部件详图")),
        "默认应为人孔生成 1:1 人孔部件详图"
    );

    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle {
                    is_manhole: true,
                    flange_spec,
                    ..
                } = &mut att.kind
                {
                    flange_spec.generate_part_drawing = Some(false);
                }
            }
        }
    }
    let scene2 = evaluate_document(&doc);
    let parts_unchecked = collect_part_drawings(&doc, &scene2);
    assert!(
        !parts_unchecked
            .iter()
            .any(|p| p.title.contains("人孔部件详图")),
        "取消勾选后不应生成人孔部件详图"
    );

    if let Some(first) = parts_unchecked.first() {
        let out_dir =
            std::env::temp_dir().join(format!("huyang_pv_parts_sel_test_{}", std::process::id()));
        let selected = vec![first.part_no.clone()];
        let rep = export_selected_part_drawings(
            &out_dir,
            &doc,
            &scene2,
            DxfTextEncoding::AutoCadUnicode,
            false,
            DwgVersion::R2018,
            Some(&selected),
        )?;
        assert_eq!(rep.part_count, 1);
        assert_eq!(rep.files[0].part_no, first.part_no);
        let _ = std::fs::remove_dir_all(&out_dir);
    }
    Ok(())
}

#[test]
fn oblong_manhole_21526_draws_racetrack_top_view_and_bolts() {
    let doc = presets::preset_v1101_vertical_ptfe_tank();
    let sheet = build_manhole_part_sheet(
        &doc,
        "OBLONG-01",
        "长圆形人孔",
        "Q345R",
        1,
        false,
        450.0,
        0.6,
        true,
        "HG/T 21526-2014",
        "GF",
        "GF",
        "垂直右开",
        0.0,
        &default_overrides(),
    );
    let arc_count = sheet
        .entities
        .iter()
        .filter(|e| matches!(e, crate::dxf::sheet::Entity2D::Arc { .. }))
        .count();
    let circle_count = sheet
        .entities
        .iter()
        .filter(|e| matches!(e, crate::dxf::sheet::Entity2D::Circle { .. }))
        .count();
    let texts: Vec<&str> = sheet
        .entities
        .iter()
        .filter_map(|e| match e {
            crate::dxf::sheet::Entity2D::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        arc_count >= 8,
        "长圆形跑道俯视图应包含内外/BCD/密封面共 8 段半圆弧"
    );
    assert!(circle_count >= 16, "450×350 长圆形人孔应绘制 16 个螺栓孔圆");
    assert!(
        texts.iter().any(|t| t.contains("450×350")),
        "应标注 450×350 长圆规格"
    );
}

#[test]
fn part_drawings_compliance_blocks_both_dxf_and_dwg_on_tbd() {
    let mut doc = presets::preset_v1101_vertical_ptfe_tank();
    if let Some(ap) = doc.assemblies.first_mut()
        && let Some(mc) = ap.main_chain.first_mut()
    {
        mc.material = "牌号待定".to_string();
    }
    let scene = evaluate_document(&doc);
    let dir = std::env::temp_dir().join(format!("huyang_pv_part_gate_blk_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let formal = crate::issue_gate::ExportComplianceContext::formal(
        crate::sei_gate::SeiComplianceGate::sample_fully_signed(),
        None,
    );
    let res = export_all_part_drawings_with_compliance(
        &dir,
        &doc,
        &scene,
        DxfTextEncoding::AutoCadUnicode,
        true,
        DwgVersion::R2018,
        &formal,
    );
    assert!(res.is_err(), "含中文待定的部件图集正式签发必须拦截");
    assert!(
        !dir.exists(),
        "部件图集被前置合规拦截后不应遗留 DWG/DXF 目录或脏产物"
    );
}

/// 构造 V-600 单筒节卧式储罐 + DN200 PN2.5 带颈对焊接管 N1
fn build_single_shell_nozzle_doc() -> PvDocument {
    use pv_model::{
        Attachment, AttachmentKind, MainComponent, MainComponentKind, NozzleFlangeSpec,
        Orientation, PartVisual, WorkMode,
    };

    let mut doc = PvDocument {
        schema_version: 1,
        title: "V-600_单筒节卧式储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: pv_model::ProjectMeta {
            equipment_tag: "V-600".to_string(),
            equipment_name: "单筒节卧式储罐".to_string(),
            ..pv_model::ProjectMeta::default()
        },
        lining: pv_model::LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 6000,
        standard_snapshot: None,
    };
    let ap_id = doc.alloc_id();
    let nozzle_id = doc.alloc_id();
    let main_chain = vec![MainComponent {
        id: doc.alloc_id(),
        name: "筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 600.0,
            thickness_mm: 10.0,
            length_mm: 2000.0,
        },
        visual: PartVisual::rgb(90, 90, 90),
        mfg: pv_model::MfgStatus::default(),
        attachments: vec![Attachment {
            id: nozzle_id,
            name: "N1(物料入口)".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 200.0,
                projection_mm: 300.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 700.0,
                angle_deg: 90.0,
                has_repad: false,
                pn_mpa: 2.5,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    standard: "HG/T 20592-2009".to_string(),
                    flange_type: "WN".to_string(),
                    // 普通接管显式取消常规零件图：非标时仍应自动出加工图
                    generate_part_drawing: Some(false),
                    ..NozzleFlangeSpec::default()
                },
            },
            visual: PartVisual::rgb(60, 180, 90),
            mfg: pv_model::MfgStatus::default(),
        }],
    }];
    doc.assemblies.push(pv_model::AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain,
    });
    doc
}

#[test]
fn test_modified_flange_auto_generates_a4_machining_drawing() -> Result<(), String> {
    let mut doc = build_single_shell_nozzle_doc();
    // 对 N1 管口法兰塞非标覆写：外径较 HG/T 20592 标准表 +25mm，触发 ModifiedFromStandard
    let nozzle_id = doc.assemblies[0].main_chain[0].attachments[0].id;
    let std_rec = StandardsCatalog::find_flange_by_standard_name(
        "HG/T 20592-2009",
        pv_standards::FlangeType::WeldNeck,
        25.0,
        200.0,
    )
    .map(|x| x.record)
    .ok_or_else(|| "WN DN200 PN25 应能从统一表精确命中".to_string())?;
    let std_od = std_rec.flange_od;
    doc.set_standard_override(
        nozzle_id,
        Some(&pv_standards::StandardDimOverride {
            outer_diameter_mm: Some(std_od + 25.0),
            ..pv_standards::StandardDimOverride::default()
        }),
    );
    let test_override = doc.get_standard_override(nozzle_id);
    assert!(test_override.is_some(), "法兰尺寸覆写应写入文档侧表");
    let test_conformance = pv_standards::check_pipe_flange_conformance(
        Some(std_rec),
        "",
        test_override.as_ref(),
        false,
    );
    assert!(
        test_conformance.is_modified(),
        "覆写应得到改制状态: {test_conformance:?}"
    );
    let scene = evaluate_document(&doc);
    let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());

    // 1) 非标接管法兰自动生成独立加工图（普通接管未勾选常规零件图）
    let machining: Vec<&PartDrawingEntry> = entries
        .iter()
        .filter(|e| e.kind == PartDrawingKind::Machining)
        .collect();
    assert!(
        !machining.is_empty(),
        "ModifiedFromStandard 管法兰必须自动生成独立加工图，实际条目: {:?}",
        entries
            .iter()
            .map(|e| (e.part_no.as_str(), e.title.as_str()))
            .collect::<Vec<_>>()
    );
    let mach = machining
        .iter()
        .copied()
        .find(|entry| entry.standard_ref.contains("非标(改自 HG/T 20592-2009"))
        .ok_or_else(|| "标准改制法兰应生成对应的非标加工图".to_string())?;
    // 2) 加工图目标图幅为 A4 语义
    assert_eq!(
        mach.paper_target,
        PartPaperTarget::A4,
        "非标加工图应按 A4 语义图幅出图"
    );
    // 2b) A4→A3 回归（评审 P2-1）：基线 PaperSize 无 A4 变体时，
    // A4 语义目标映射相邻图幅 A3（与 to_paper_size 注释一致，非 A2）
    assert_eq!(
        mach.paper_target.to_paper_size(),
        PaperSize::A3,
        "PartPaperTarget::A4 应映射相邻图幅 A3，而非 A2"
    );
    // 3) 非标标注与「非标(改自 …)」标准列
    assert!(mach.is_nonstandard, "加工图条目应标记非标");
    assert!(
        mach.standard_ref.contains("非标(改自"),
        "标准列应为「非标(改自 …)」，实际: {}",
        mach.standard_ref
    );
    assert!(mach.nonstandard_note.is_some(), "加工图应携带偏差明细备注");
    // 4) 图号绑定总图件号且唯一（M 后缀区别常规零件图）
    assert!(
        mach.part_no.starts_with("V-600-") && mach.part_no.ends_with('M'),
        "加工图图号应为 V-600-{{件号}}M 形式（件号为绑定的总图件号），实际: {}",
        mach.part_no
    );
    assert!(mach.master_item_no >= 1, "加工图应绑定有效总图件号");
    // 5) 加工图图幅实体非空（含参数表与非标标题文字）
    assert!(
        !mach.sheet.entities.is_empty(),
        "加工图应包含参数表/视图实体"
    );
    Ok(())
}

#[test]
fn test_bes_hx_generates_tubesheet_baffle_floating_head_hook_ring() {
    let mut doc = presets::preset_aes_floating_head_exchanger();
    // 在壳程主筒体之后增补浮头管板（tubesheet_kind = 浮头管板）主构件
    let ft_id = doc.alloc_id();
    let hook_id = doc.alloc_id();
    let imp_id = doc.alloc_id();
    let ts_meta = pv_model::MainPartExtraMeta {
        tubesheet_kind: "浮头管板".to_string(),
        ..pv_model::MainPartExtraMeta::default()
    };
    if let Ok(json) = serde_json::to_string(&ts_meta) {
        doc.meta
            .extra_params
            .insert(format!("__main_extra.{ft_id}"), json);
    }
    let ap = &mut doc.assemblies[0];
    let insert_pos = ap
        .main_chain
        .iter()
        .position(|m| m.name.contains("外头盖设备法兰"))
        .unwrap_or(ap.main_chain.len());
    ap.main_chain.insert(
        insert_pos,
        pv_model::MainComponent {
            id: ft_id,
            name: "浮头管板".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: 1120.0,
                thickness_mm: 60.0,
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: 560,
            },
            visual: pv_model::PartVisual::rgb(200, 60, 90),
            mfg: pv_model::MfgStatus::default(),
            attachments: Vec::new(),
        },
    );
    // 壳程主筒体增补浮头钩圈组件与入口防冲板内部附件
    let shell = ap
        .main_chain
        .iter_mut()
        .find(|m| m.name.contains("壳程主筒体"));
    assert!(shell.is_some(), "preset 应含壳程主筒体");
    let Some(shell) = shell else {
        return;
    };
    shell.attachments.push(pv_model::Attachment {
        id: hook_id,
        name: "B型浮头钩圈".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
            axial_offset_mm: 4520.0,
            angle_deg: 0.0,
            size_mm: 1120.0,
            thickness_mm: 40.0,
        },
        visual: pv_model::PartVisual::rgb(150, 120, 60),
        mfg: pv_model::MfgStatus::default(),
    });
    shell.attachments.push(pv_model::Attachment {
        id: imp_id,
        name: "入口防冲板".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: InternalBaffleKind::ImpingementPlate,
            axial_offset_mm: 380.0,
            angle_deg: 0.0,
            size_mm: 500.0,
            thickness_mm: 12.0,
        },
        visual: pv_model::PartVisual::rgb(120, 150, 60),
        mfg: pv_model::MfgStatus::default(),
    });

    let scene = evaluate_document(&doc);
    let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());
    let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
    let nos = entries
        .iter()
        .map(|e| e.part_no.as_str())
        .collect::<Vec<_>>();

    // 1) 固定管板与浮头管板自动拆为两张独立图号
    let fixed = entries.iter().find(|e| e.title.contains("固定管板"));
    let floating = entries.iter().find(|e| e.title.contains("浮头管板"));
    assert!(
        fixed.is_some() && floating.is_some(),
        "AES 换热器应同时出固定管板与浮头管板零件图，实际标题: {titles:?}"
    );
    let fixed = fixed.unwrap_or(&entries[0]);
    let floating = floating.unwrap_or(&entries[entries.len() - 1]);
    assert_ne!(
        fixed.part_no, floating.part_no,
        "固定/浮头管板按指纹自动拆独立图号"
    );
    // 2) 折流板图
    assert!(
        titles.iter().any(|t| t.contains("折流板")),
        "管束 baffle_count=9 应聚合出折流板图"
    );
    // 3) 浮头钩圈组件图
    assert!(
        titles.iter().any(|t| t.contains("钩圈")),
        "FloatingHeadHookRing 附件应出浮头钩圈图，实际: {titles:?}"
    );
    // 4) 入口防冲板图
    assert!(
        titles.iter().any(|t| t.contains("防冲板")),
        "ImpingementPlate 附件应出防冲板图，实际: {titles:?}"
    );
    // 5) 图号统一 {设备位号}-{总图件号} 且唯一
    for (i, no) in nos.iter().enumerate() {
        assert!(
            no.starts_with("E-208-"),
            "部件图号应绑定设备位号，实际: {no}"
        );
        assert!(
            nos.iter().filter(|n| *n == no).count() == 1,
            "图号必须唯一，第 {i} 张 {no} 重复"
        );
    }
}

/// 修复轮 RED→GREEN：浮头钩圈附件应成对生成浮头盖独立详图
/// （浮头盖板 + 管板侧止口 + 钩圈连接螺栓孔位，GB/T 151-2014 浮头结构成套拆图）
#[test]
fn test_floating_head_cover_detail_sheet_generated() {
    let mut doc = presets::preset_aes_floating_head_exchanger();
    let hook_id = doc.alloc_id();
    let ap = &mut doc.assemblies[0];
    let shell = ap
        .main_chain
        .iter_mut()
        .find(|m| m.name.contains("壳程主筒体"));
    assert!(shell.is_some(), "preset 应含壳程主筒体");
    let Some(shell) = shell else {
        return;
    };
    shell.attachments.push(pv_model::Attachment {
        id: hook_id,
        name: "B型浮头钩圈".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
            axial_offset_mm: 4520.0,
            angle_deg: 0.0,
            size_mm: 1120.0,
            thickness_mm: 40.0,
        },
        visual: pv_model::PartVisual::rgb(150, 120, 60),
        mfg: pv_model::MfgStatus::default(),
    });
    let scene = evaluate_document(&doc);
    let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());
    let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
    let cover = entries.iter().find(|e| e.title.contains("浮头盖"));
    assert!(
        cover.is_some(),
        "浮头钩圈附件应成对生成浮头盖详图（盖板+管板侧止口+钩圈螺栓孔位），实际标题: {titles:?}"
    );
    let Some(cover) = cover else {
        return;
    };
    assert!(
        cover.sheet.entities.len() >= 12,
        "浮头盖详图应含盖板轮廓/止口/螺栓孔等真实图元，实际 {} 个",
        cover.sheet.entities.len()
    );
    assert!(
        cover.standard_ref.contains("GB/T 151"),
        "浮头盖详图标准依据应为 GB/T 151，实际: {}",
        cover.standard_ref
    );
    assert!(
        cover.title.contains("止口") || cover.title.contains("浮头盖"),
        "浮头盖标题应体现浮头结构语义，实际: {}",
        cover.title
    );
    assert!(
        cover.part_no.ends_with('C'),
        "浮头盖与钩圈共用总图件号，图号应以 C 后缀防同号冲突，实际: {}",
        cover.part_no
    );
}

/// 布管阻断门禁：孔桥为负的文档不返回布管简报，制造布管图随之阻断
#[test]
fn tube_brief_gate_blocks_negative_bridge_bundle() {
    // 合法预置换热器：应能取到布管简报
    let doc = presets::preset_3e_128_kettle_exchanger();
    assert!(
        find_first_tube_bundle(&doc).is_some(),
        "合法预置应返回布管简报"
    );

    // 孔桥为负（管心距 18 < 管外径 25）：不得返回布管简报
    let mut bad = presets::preset_3e_128_kettle_exchanger();
    for att in bad
        .assemblies
        .iter_mut()
        .flat_map(|a| a.main_chain.iter_mut())
        .flat_map(|m| m.attachments.iter_mut())
    {
        if let AttachmentKind::TubeBundle { pitch_mm, .. } = &mut att.kind {
            *pitch_mm = 18.0;
        }
    }
    assert!(
        find_first_tube_bundle(&bad).is_none(),
        "孔桥为负必须阻断制造布管图"
    );
}
