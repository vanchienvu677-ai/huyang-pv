//! 第 4A 批综合单元测试：标准驱动表单引擎 + 法兰 10 项 bug 修复 + 7 字段落位 + 腿座 B 组 L1–L3 + 管板三区端面弹窗

use pv_model::{
    AssemblyPoint, Attachment, AttachmentExtraSpec, AttachmentKind, HxFaceSpec, JacketKind,
    LegType, LiftingLugKind, MainComponent, MainComponentKind, MainPartExtraMeta, MfgStatus,
    NozzleFlangeSpec, Orientation, PartVisual, TubesheetEdgeConnection, TubesheetFaceSpec,
};
use pv_standards::{
    FlangeStandard, FlangeType, TubeBundleGrade, VesselFlangeCurrentValues,
    VesselFlangeDetailDerived, VesselFlangeType, find_floating_head_hook_ring,
    find_gb151_tubesheet_hole_tolerance, find_gb29465_cover_flange, find_gb29465_shell_flange,
    find_tema_tubesheet_hole_tolerance, vessel_flange_full_field_spec_group,
};

use super::flange_cascade::{
    cascade_gasket_stud_summary, class_rating_to_equivalent_mpa, merge_vessel_flange_details,
    parse_persisted_vessel_flange_type, resolve_pipe_series_od_mm, restore_vessel_flange_meta,
};
use super::support_detail_widgets::{
    is_ear_lug_series_b, is_sp_side_or_tail_lug, leg_support_records_for_type,
    resolve_sp_lug_combo_strict,
};
use super::tubesheet_face_rules::{partition_groove_for_passes, validate_tubesheet_face};
use super::*;

// ---------------------------------------------------------------------------
// 1. 法兰弹窗 10 项缺陷回归测试
// ---------------------------------------------------------------------------

/// Bug 5：HG/T 20623A 与 20623B 精确区分；未写明 A/B 的模糊 20623 不得静默回退到 A
#[test]
fn hgt20623_a_b_parsed_strictly_and_ambiguous_rejected() {
    assert_eq!(
        resolve_pipe_flange_standard_strict("HG/T 20623B-2009"),
        PipeFlangeStdResolution::Matched {
            canonical_code: "HG/T 20623B-2009",
            standard: FlangeStandard::Hgt20623B_2009,
            is_class: true,
        }
    );
    assert_eq!(
        resolve_pipe_flange_standard_strict("HG/T 20623-B"),
        PipeFlangeStdResolution::Matched {
            canonical_code: "HG/T 20623B-2009",
            standard: FlangeStandard::Hgt20623B_2009,
            is_class: true,
        }
    );
    assert_eq!(
        resolve_pipe_flange_standard_strict("HG/T 20623A-2009"),
        PipeFlangeStdResolution::Matched {
            canonical_code: "HG/T 20623A-2009",
            standard: FlangeStandard::Hgt20623A_2009,
            is_class: true,
        }
    );
    assert!(matches!(
        resolve_pipe_flange_standard_strict("HG/T 20623-2009"),
        PipeFlangeStdResolution::AmbiguousHgt20623 { .. }
    ));
}

/// Bug 1 & 4：Class 磅级只读等效 MPa 单向派生，以及配管系列 A/B 实时外径（DN100: A=114.3, B=108.0）
#[test]
fn class_equivalent_mpa_and_pipe_series_od_dn100() -> Result<(), String> {
    assert!((class_rating_to_equivalent_mpa(150) - 2.0).abs() < 1e-6);
    assert!((class_rating_to_equivalent_mpa(300) - 5.0).abs() < 1e-6);
    assert!((class_rating_to_equivalent_mpa(600) - 11.0).abs() < 1e-6);

    let (_, od_a) = resolve_pipe_series_od_mm(100, "A", false);
    let (_, od_b) = resolve_pipe_series_od_mm(100, "B", false);
    let a = od_a.ok_or("DN100 A 系列外径应命中表值")?;
    let b = od_b.ok_or("DN100 B 系列外径应命中表值")?;
    assert!(
        (a - 114.3).abs() < 0.2,
        "DN100 A(I) 系列应为 114.3 mm，实际 {a}"
    );
    assert!(
        (b - 108.0).abs() < 0.2,
        "DN100 B(II) 系列应为 108.0 mm，实际 {b}"
    );
    Ok(())
}

/// Bug 1：按标准/型式/压力动态过滤可用 DN 列表与垫片螺柱联动摘要
#[test]
fn available_dns_and_gasket_stud_cascade_summary() -> Result<(), String> {
    let dns = available_standard_dns("HG/T 20592-2009", FlangeType::WeldNeck, 16.0);
    assert!(dns.contains(&100), "HG/T 20592 PN16 WN 应包含 DN100");
    let rec = pv_standards::StandardsCatalog::find_flange_by_standard_name(
        "HG/T 20592-2009",
        FlangeType::WeldNeck,
        16.0,
        100.0,
    )
    .ok_or("应命中 DN100 PN16 WN")?
    .record;
    let summary = cascade_gasket_stud_summary(Some(rec), "RF", false, 150, 100);
    assert!(
        summary.contains(&rec.bolt_spec),
        "摘要应含螺栓规格: {summary}"
    );
    assert!(summary.contains("推荐垫片"), "摘要应含垫片推荐: {summary}");
    Ok(())
}

/// Bug 8：设备法兰编辑态原样从 `MainPartExtraMeta` 还原型式、垫片厚与 `paired_with_gasket`（禁止猜型式与默认覆盖）
#[test]
fn vessel_flange_edit_restores_persisted_extra_meta_without_guessing() {
    let meta = MainPartExtraMeta {
        flange_type_label: "乙型平焊".to_string(),
        flange_standard: "NB/T 47022-2012".to_string(),
        flange_bolt_dia_mm: Some(27.0),
        flange_gasket_thickness_mm: Some(3.2),
        flange_paired_with_gasket: Some(true),
        flange_ring_thickness_mm: Some(38.0),
        flange_facing_d_mm: Some(860.0),
        flange_facing_f1_mm: Some(4.0),
        flange_stud_length_mm: Some(150.0),
        ..Default::default()
    };
    let restored = restore_vessel_flange_meta(&meta, VesselFlangeType::LongWeldNeck, 24.0);
    assert!(restored.from_persisted_type, "应标记为来自持久化型式");
    assert_eq!(restored.flange_type, VesselFlangeType::TypeBFlatWeld);
    assert!(
        restored.paired_with_gasket,
        "应还原 paired_with_gasket = true"
    );
    assert!((restored.gasket_thickness_mm - 3.2).abs() < 1e-6);
    assert!((restored.bolt_dia_mm - 27.0).abs() < 1e-6);
    assert_eq!(restored.ring_thickness_mm, Some(38.0));
    assert_eq!(restored.facing_d_mm, Some(860.0));
    assert_eq!(restored.stud_length_mm, Some(150.0));
}

/// Bug 10：设备法兰校验报错必须明确阻断保存（Do <= Di、盘厚 > 总高、名称为空、范围越界）
#[test]
fn vessel_flange_validation_blocks_invalid_dimensions() {
    let group = vessel_flange_full_field_spec_group(
        VesselFlangeType::LongWeldNeck,
        16,
        600,
        &VesselFlangeCurrentValues {
            do_mm: 580.0,
            height_mm: 40.0,
            bolt_count: 16,
            bolt_dia_mm: 24.0,
        },
        &VesselFlangeDetailDerived {
            ring_thickness_mm: 55.0,
            neck_height_h2_mm: 20.0,
            straight_height_h1_mm: 10.0,
            fillet_r_mm: 8.0,
            facing_d_mm: 650.0,
            facing_f1_mm: 3.0,
            facing_f2_mm: 0.0,
            facing_f3_mm: 0.0,
            stud_length_mm: 120.0,
        },
    );
    let form = SpecFormState::new(&group);
    let errs = validate_vessel_flange_dialog("", 600.0, 580.0, 40.0, 55.0, &group, &form);
    assert!(
        errs.iter().any(|e| e.contains("名称")),
        "缺名称阻断: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("外径 Do")),
        "缺 Do>Di 阻断: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.contains("盘厚 C")),
        "缺 C<=H 阻断: {errs:?}"
    );
}

/// 换热器浮头法兰 / B 型勾圈 / TEMA 管孔公差选型链均已打通
#[test]
fn heat_exchanger_tables_floating_head_hook_ring_and_tema_connected() -> Result<(), String> {
    let sf = find_gb29465_shell_flange(16, 800).ok_or("应命中 GB/T 29465 表 4 PN16 DN800")?;
    assert!(sf.flange_od_mm > 800.0 && sf.bolt_count > 0);
    let _cf = find_gb29465_cover_flange(16, 1000);
    let hr = find_floating_head_hook_ring(16, 800).ok_or("应命中 B 型勾圈 PN16 DN800")?;
    assert!(hr.hook_ring_od_mm > hr.floating_tubesheet_od_mm);
    let tema = find_tema_tubesheet_hole_tolerance(19.05).ok_or("应命中 TEMA 3/4 英寸管孔")?;
    assert!(tema.standard_fit_hole_mm > tema.close_fit_hole_mm);
    let gb = find_gb151_tubesheet_hole_tolerance(25.0, TubeBundleGrade::GradeII)
        .ok_or("应命中 GB/T 151 Φ25 II 级管孔")?;
    assert!(gb.tubesheet_hole_dia_mm > 25.0);
    Ok(())
}

// ---------------------------------------------------------------------------
// 2. 7 个细部字段与腿座 B 组 L1–L3 回归测试
// ---------------------------------------------------------------------------

/// 腿座 B 组（角钢 L1–L3）与钢管 B1–B5 / 槽钢 A1–A5 共 13 条记录完整可解析
#[test]
fn leg_support_covers_all_three_groups_including_l1_to_l3() -> Result<(), String> {
    let a_group = leg_support_records_for_type(LegType::TypeA);
    let b_group = leg_support_records_for_type(LegType::TypeB);
    let c_group = leg_support_records_for_type(LegType::TypeC);
    assert_eq!(a_group.len(), 3, "角钢组应完整覆盖 L1–L3 共 3 档");
    assert_eq!(b_group.len(), 5, "钢管组应完整覆盖 B1–B5 共 5 档");
    assert_eq!(c_group.len(), 5, "槽钢组应完整覆盖 A1–A5 共 5 档");

    for code in ["L1", "L2", "L3"] {
        assert_eq!(leg_type_from_model_code(code), Some(LegType::TypeA));
        let rec = resolve_leg_support_record(code, LegType::TypeB, 999.0)
            .ok_or_else(|| format!("持久化型号 {code} 应精确命中"))?;
        assert_eq!(rec.model_code, code);
    }
    assert_eq!(leg_type_from_model_code("B3"), Some(LegType::TypeB));
    assert_eq!(leg_type_from_model_code("A4"), Some(LegType::TypeC));
    Ok(())
}

/// 耳座 24 档 A1–C8 精确解析、旧文档按名称回退、仅 B 型判定
#[test]
fn ear_lug_24_models_and_series_b_insulation_gap_visibility() -> Result<(), String> {
    let b6 = resolve_ear_lug_detail("B6", "自定义位号").ok_or("应按 std_model_code 命中 B6")?;
    assert_eq!(b6.model_code, "B6");
    assert!(is_ear_lug_series_b("B6", "自定义位号"));
    assert!(!is_ear_lug_series_b("A4", "耳座 A4"));
    assert!(!is_ear_lug_series_b("C5", "耳座 C5"));
    // 旧文档 std_model_code 为空时回退按名称匹配
    let fallback = resolve_ear_lug_detail("", "耳式支座 B3").ok_or("旧文档应按名称回退命中 B3")?;
    assert_eq!(fallback.model_code, "B3");
    assert!(is_ear_lug_series_b("", "耳式支座 B3"));
    Ok(())
}

/// SP 吊耳单一主下拉精确匹配与超载不静默回退末档
#[test]
fn sp_lifting_lug_strict_match_and_overload_returns_none() -> Result<(), String> {
    assert!(is_sp_side_or_tail_lug(LiftingLugKind::PlateSide));
    assert!(is_sp_side_or_tail_lug(LiftingLugKind::TailLug));
    assert!(!is_sp_side_or_tail_lug(LiftingLugKind::TrunnionShaft));

    let sp = resolve_sp_lug_combo_strict("SP-4-10", 10.0).ok_or("应命中 SP-4-10")?;
    assert!((sp.rated_load_ton - 10.0).abs() < 1e-6);
    assert!(
        resolve_sp_lug_combo_strict("", 50.0).is_none(),
        "超出 SP 组合表上限 30t 时不得静默回退末档"
    );
    Ok(())
}

/// 父件外盘管检测（控制 `sub_mode` 下拉「外盘管配套接管」启禁用）与 7 字段侧表读写回填
#[test]
fn parent_coil_detection_and_seven_detail_fields_roundtrip() -> Result<(), String> {
    let mut doc = pv_model::presets::empty_document(1);
    let cyl_id = 101_u64;
    doc.assemblies[0].main_chain.push(MainComponent {
        id: cyl_id,
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1200.0,
            thickness_mm: 12.0,
            length_mm: 3000.0,
        },
        visual: PartVisual::default(),
        attachments: Vec::new(),
        mfg: Default::default(),
    });
    assert!(
        !parent_main_has_coil(&doc, cyl_id),
        "未挂盘管时应禁用配套项"
    );

    doc.assemblies[0].main_chain[0]
        .attachments
        .push(Attachment {
            id: 201,
            name: "外半管盘管".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::HalfPipeCoil,
                axial_start_mm: 200.0,
                jacket_length_mm: 2000.0,
                gap_or_pipe_dn_mm: 80.0,
                wall_thickness_mm: 5.0,
                coil_pitch_mm: 150.0,
                half_pipe_dn_mm: Some(80.0),
                jacket_radial_gap_mm: Some(0.0),
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        });
    assert!(
        parent_main_has_coil(&doc, cyl_id),
        "挂盘管后应允许选外盘管配套接管"
    );

    // 7 个细部字段写入 `__att_extra.{id}` 并无损回读
    let extra = AttachmentExtraSpec {
        sub_mode: "coil_nozzle".to_string(),
        std_model_code: "B4".to_string(),
        pad_material: "Q345R".to_string(),
        insulation_gap_mm: 150.0,
        mount_at_head_tangent: true,
        manhole_has_baffle_plate: true,
        repad_tell_hole: true,
        ..Default::default()
    };
    doc.set_attachment_extra(301, &extra);
    let back = doc.get_attachment_extra(301);
    assert_eq!(back, extra, "7 个细部字段经侧表持久化往返必须无损一致");

    // 管口 NozzleFlangeSpec 的 pipe_series / pipe_schedule 持久化与反建检查
    let noz = Attachment {
        id: 302,
        name: "N1".to_string(),
        material: "20#".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 700.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 800.0,
            angle_deg: 0.0,
            has_repad: true,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec: NozzleFlangeSpec {
                pipe_series: "B".to_string(),
                pipe_schedule: "SCH40 / STD".to_string(),
                ..Default::default()
            },
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
    };
    let dlg = crate::dialogs::ActiveDialog::from_attachment(&noz)
        .ok_or("管口 from_attachment 不应返回 None")?;
    let crate::dialogs::ActiveDialog::Nozzle {
        pipe_series,
        pipe_schedule,
        ..
    } = dlg
    else {
        return Err("应返回 ActiveDialog::Nozzle".to_string());
    };
    assert_eq!(pipe_series, "B");
    assert_eq!(pipe_schedule, "SCH40 / STD");
    Ok(())
}

// ---------------------------------------------------------------------------
// 3. 管板三区端面参数化弹窗与拉杆盲孔穿透拦截测试
// ---------------------------------------------------------------------------

/// 管板三区端面：分程隔板槽随 1/2/4/6 程联动 + 配对法兰查询 + 拉杆盲孔打穿实时拦截
#[test]
fn tubesheet_three_zone_validation_blocks_blind_hole_penetration() -> Result<(), String> {
    assert_eq!(partition_groove_for_passes(1).depth_mm, 0.0);
    assert!(partition_groove_for_passes(2).width_mm >= 10.0);
    assert!(partition_groove_for_passes(4).depth_mm >= 4.0);
    assert!(partition_groove_for_passes(6).depth_mm >= 4.0);

    // 拉杆盲孔打穿管程面（管板厚 40，隔板槽深 5，盲孔深 36 → 余厚 -1 < 0）必须阻断
    let face_penetrate = TubesheetFaceSpec {
        edge_connection: TubesheetEdgeConnection::FlangeIntegral,
        flange_standard_key: "NB/T 47023-2012".to_string(),
        tubeside_facing: "MFM".to_string(),
        tubeside_partition_groove: true,
        tube_joint_kind: "weld".to_string(),
        tube_projection_mm: 2.5,
        tubeside_clad_thk_mm: 3.0,
        shellside_neck_kind: "wn".to_string(),
        neck_height_mm: 45.0,
        neck_fillet_r_mm: 10.0,
        tie_rod_blind_hole_depth_mm: 36.0,
        shellside_clad_thk_mm: 0.0,
    };
    let v_bad = validate_tubesheet_face("管板1", 800.0, 40.0, 25.0, 32.0, &face_penetrate, 5.0);
    assert!(v_bad.blind_hole_penetrates, "打穿管程面时必须触发穿透标志");
    assert!(
        v_bad.errors.iter().any(|e| e.contains("打穿")),
        "应报打穿阻断错误: {:?}",
        v_bad.errors
    );

    // 剩余壁厚 3 mm < 安全底线 5 mm 也必须阻断
    let mut face_thin = face_penetrate.clone();
    face_thin.tie_rod_blind_hole_depth_mm = 32.0;
    let v_thin = validate_tubesheet_face("管板1", 800.0, 40.0, 25.0, 32.0, &face_thin, 5.0);
    assert!(v_thin.blind_hole_penetrates);
    assert!(!v_thin.errors.is_empty());

    // 合规盲孔深 24 mm（余厚 40 - 5 - 24 = 11 mm >= 5 mm）应通过校验
    let mut face_ok = face_penetrate;
    face_ok.tie_rod_blind_hole_depth_mm = 24.0;
    let v_ok = validate_tubesheet_face("管板1", 800.0, 40.0, 25.0, 32.0, &face_ok, 5.0);
    assert!(!v_ok.blind_hole_penetrates);
    assert!(
        v_ok.errors.is_empty(),
        "合规端面参数不应报错: {:?}",
        v_ok.errors
    );

    // `__hx_face.{node_id}` 侧表持久化往返
    let mut doc = pv_model::presets::empty_document(1);
    doc.set_hx_face(
        501,
        &HxFaceSpec {
            tubesheet_face: face_ok.clone(),
            ..Default::default()
        },
    );
    assert_eq!(doc.get_hx_face(501).tubesheet_face, face_ok);

    // 管板三区弹窗 + 双切 2D 矢量简图无头渲染不 panic
    let ctx = egui::Context::default();
    let mut keep_open = true;
    let mut name = "固定管板1".to_string();
    let mut mat = "16MnIII".to_string();
    let mut od = 800.0;
    let mut thk = 40.0;
    let mut tube_od = 25.0;
    let mut pitch = 32.0;
    let mut holes = 168_u32;
    let mut face_ui = face_ok;
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1000.0, 700.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |_ui| {
        let (act, _) = show_tubesheet_three_zone_dialog(
            &ctx,
            &mut keep_open,
            TubesheetDialogArgs {
                assembly_index: 0,
                shell_mat: Some("Q345R"),
                edit_id: Some(501),
                name: &mut name,
                material: &mut mat,
                outer_diameter_mm: &mut od,
                thickness_mm: &mut thk,
                tube_od_mm: &mut tube_od,
                tube_pitch_mm: &mut pitch,
                hole_count: &mut holes,
                face_spec: &mut face_ui,
            },
        );
        assert!(matches!(act, DialogAction::None));
    });
    out.textures_delta.clear();
    Ok(())
}

/// 保留原 dialog_helpers/mod.rs 轻悬浮实时预览撤销事务单测：取消回滚零 Undo 污染，确定提交只记 1 步 Undo
#[test]
fn floating_live_preview_cancel_rollback_and_confirm_single_undo_step() {
    fn first_shell_material(engine: &pv_engine::PvEngine) -> String {
        engine
            .current()
            .and_then(|t| {
                t.doc
                    .assemblies
                    .iter()
                    .flat_map(|ap| ap.main_chain.iter())
                    .find(|m| {
                        matches!(
                            m.kind,
                            MainComponentKind::Cylinder { .. }
                                | MainComponentKind::EllipticalHead { .. }
                        )
                    })
            })
            .map(|m| m.material.clone())
            .unwrap_or_default()
    }
    let mut engine = pv_engine::PvEngine::new();
    let baseline_mat = first_shell_material(&engine);
    assert!(!baseline_mat.is_empty(), "预载演示文档应含受压壳体主构件");
    let undo_before = engine
        .current()
        .map_or(0, pv_engine::DocumentTab::undo_depth);

    let token = engine.begin_undo_transaction();
    engine.dispatch(pv_engine::EngineCommand::ApplyMaterialToAllShells {
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
    });
    assert_eq!(first_shell_material(&engine), "S30408");
    assert!(token.is_some_and(|tok| engine.rollback_undo_transaction(tok)));
    assert_eq!(first_shell_material(&engine), baseline_mat);
    assert_eq!(
        engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth),
        undo_before
    );

    let token = engine.begin_undo_transaction();
    engine.dispatch(pv_engine::EngineCommand::ApplyMaterialToAllShells {
        material: "S31603".to_string(),
        density_kg_m3: 7980.0,
    });
    engine.dispatch(pv_engine::EngineCommand::ApplyMaterialToAllShells {
        material: "S31603".to_string(),
        density_kg_m3: 7980.0,
    });
    if let Some(tok) = token {
        engine.commit_undo_transaction(tok, true);
    }
    assert_eq!(first_shell_material(&engine), "S31603");
    assert_eq!(
        engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth),
        undo_before + 1
    );
    engine.dispatch(pv_engine::EngineCommand::Undo);
    assert_ne!(first_shell_material(&engine), "S31603");
}

// ---------------------------------------------------------------------------
// 6. 返修复归测试：新建管板端面落库定位 + 设备法兰持久化标签原样还原
// ---------------------------------------------------------------------------

/// 构造最小主构件（只用于节点 ID / 种类定位，几何值无意义）
fn mk_main_component(id: u64, kind: MainComponentKind) -> MainComponent {
    MainComponent {
        id,
        name: format!("节点{id}"),
        material: "Q245R".to_string(),
        density_kg_m3: 7850.0,
        kind,
        visual: PartVisual::rgb(1, 2, 3),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    }
}

fn mk_tubesheet_mc(id: u64) -> MainComponent {
    mk_main_component(
        id,
        MainComponentKind::Tubesheet {
            outer_diameter_mm: 600.0,
            thickness_mm: 40.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: 100,
        },
    )
}

fn mk_unrelated_mc(id: u64) -> MainComponent {
    mk_main_component(
        id,
        MainComponentKind::Gasket {
            inner_diameter_mm: 100.0,
            outer_diameter_mm: 150.0,
            thickness_mm: 3.0,
            radial_expand_mm: 0.0,
        },
    )
}

fn mk_assembly(id: u64, chain: Vec<MainComponent>) -> AssemblyPoint {
    AssemblyPoint {
        id,
        name: format!("装配点{id}"),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: chain,
    }
}

/// 返修 1：新建管板（树上原选中别的零件）时，三区端面必须定位到新生成的管板节点，
/// 绝不污染提交前选中的无关节点
#[test]
fn new_tubesheet_face_targets_new_node_never_previous_selection() {
    // 提交前快照：已有管板 7 与无关卡件 10（当时的选区）
    let before_assemblies = vec![mk_assembly(
        1,
        vec![mk_tubesheet_mc(7), mk_unrelated_mc(10)],
    )];
    let before = collect_tubesheet_node_ids(&before_assemblies);
    assert_eq!(before, vec![7]);

    // 提交后：新管板 11 已追加；若按旧逻辑回退 selected_node=10 就会写错节点
    let after = vec![mk_assembly(
        1,
        vec![mk_tubesheet_mc(7), mk_unrelated_mc(10), mk_tubesheet_mc(11)],
    )];
    let target = find_new_tubesheet_node_id(&before, &after);
    assert_eq!(target, Some(11));
    assert_ne!(target, Some(10), "端面侧表绝不落库到提交前选中的无关节点");

    // 幂等：编辑已有管板（target_opt=Some(id)）不依赖快照定位
    assert_eq!(
        find_new_tubesheet_node_id(&before, &before_assemblies),
        None
    );
}

/// 返修 1：提交失败或非管板新增时无新增管板节点，必须返回 None 跳过落库（不回退选区）
#[test]
fn new_tubesheet_face_skips_when_no_tubesheet_added() {
    let before_assemblies = vec![mk_assembly(1, vec![mk_unrelated_mc(10)])];
    let before = collect_tubesheet_node_ids(&before_assemblies);
    assert!(before.is_empty());
    // 即便提交后追加了其它种类构件（如垫片 11），也不得把它当成管板目标
    let after = vec![mk_assembly(
        1,
        vec![mk_unrelated_mc(10), mk_unrelated_mc(11)],
    )];
    assert_eq!(find_new_tubesheet_node_id(&before, &after), None);
}

/// 返修 2：设备法兰自定义改过高度/外径（尺寸更像其它型式）时，保存后重开二次编辑
/// 仍按持久化标准标签原样还原 flange_type 与垫片厚，绝不退回按尺寸猜型式
#[test]
fn vessel_flange_reopens_with_persisted_type_even_when_dims_mimic_other_type() {
    // 用户自定义为 NB/T 47021 甲型平焊 + 6.5 mm 垫片并已保存侧表
    let extra = MainPartExtraMeta {
        flange_type_label: "NB/T 47021 甲型平焊 (A)".to_string(),
        flange_standard: "NB/T 47021-2012".to_string(),
        flange_gasket_thickness_mm: Some(6.5),
        flange_paired_with_gasket: Some(true),
        ..MainPartExtraMeta::default()
    };
    // 二次编辑构造时按尺寸推断回退猜成 47023 长颈（自定义尺寸导致）
    let r = restore_vessel_flange_meta(&extra, VesselFlangeType::LongWeldNeck, 24.0);
    assert_eq!(
        r.flange_type,
        VesselFlangeType::TypeAFlatWeld,
        "持久化标签优先于尺寸推断"
    );
    assert!(r.from_persisted_type);

    let base = crate::dialogs::VesselFlangeDetailDefaults {
        ring_thickness_mm: 26.0,
        neck_height_h2_mm: 60.0,
        straight_height_h1_mm: 0.0,
        fillet_r_mm: 0.0,
        facing_d_mm: 200.0,
        facing_f1_mm: 2.0,
        facing_f2_mm: 0.0,
        facing_f3_mm: 0.0,
        stud_length_mm: 90.0,
    };
    let d = merge_vessel_flange_details(r, base);
    assert_eq!(d.flange_type, VesselFlangeType::TypeAFlatWeld);
    assert_eq!(
        d.gasket_thickness_mm, 6.5,
        "垫片厚必须原样还原持久值而非默认 4.5"
    );
    assert!(d.paired_with_gasket);
}

/// 返修 2：历史旧文档完全没有侧表记录时，才回退按尺寸推断（infer_vessel_flange_type 结果）
#[test]
fn vessel_flange_legacy_doc_without_side_table_falls_back_to_infer() {
    let extra = MainPartExtraMeta::default();
    assert_eq!(parse_persisted_vessel_flange_type(&extra), None);
    let r = restore_vessel_flange_meta(&extra, VesselFlangeType::TypeBFlatWeld, 24.0);
    assert_eq!(
        r.flange_type,
        VesselFlangeType::TypeBFlatWeld,
        "无侧表才回退推断值"
    );
    assert!(!r.from_persisted_type);
    assert_eq!(r.gasket_thickness_mm, 4.5);
    assert!(!r.paired_with_gasket);
}

/// 返修 2：标签反查函数（flange_infer 唯一真源）兼容带年份代号与旧版简写
#[test]
fn vessel_flange_label_reverse_lookup_handles_year_codes() {
    use crate::dialogs::flange_infer::vessel_flange_type_from_stored_label as from_label;
    assert_eq!(
        from_label("NB/T 47021 甲型平焊 (A)", "NB/T 47021-2012"),
        Some(VesselFlangeType::TypeAFlatWeld)
    );
    assert_eq!(
        from_label("NB/T 47022 乙型平焊 (B)", "NB/T 47022-2012"),
        Some(VesselFlangeType::TypeBFlatWeld)
    );
    assert_eq!(
        from_label("", "NB/T 47023-2012"),
        Some(VesselFlangeType::LongWeldNeck)
    );
    assert_eq!(
        from_label("乙型平焊", ""),
        Some(VesselFlangeType::TypeBFlatWeld)
    );
    assert_eq!(
        from_label("长颈对焊", ""),
        Some(VesselFlangeType::LongWeldNeck)
    );
    assert_eq!(from_label("", ""), None, "完全无标签时交回退链处理");
}
