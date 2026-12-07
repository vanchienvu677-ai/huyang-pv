//! 工艺与通用附属件六弹窗的无头路由认领冒烟测试
//!
//! 覆盖 `attachments_process.rs` 中支腿 / 吊耳 / 塔内件 / 铭牌接地 / 液位计 / 手孔
//! 六个弹窗分支：弹窗打开时处理器必须认领路由并整帧渲染不 panic
//! （D1 路由回归口径，同 `attachments_sight_glass` 试点测试写法）。

use super::*;

/// 构造无头渲染用的弹窗帧状态
fn frame_state() -> DialogFrameState {
    DialogFrameState {
        shell_mat: Some("Q345R".to_string()),
        design_p: 0.6,
        design_t: 100.0,
        corr_a: 2.0,
        weld_phi: 0.85,
        keep_open: true,
        close_clicked: false,
        submit_cmd: None,
        extra_cmds: Vec::new(),
        apply_bg: None,
        apply_scheme: None,
    }
}

/// 单帧无头渲染：断言处理器认领路由且不 panic
fn render_one_frame(dlg: &mut ActiveDialog) -> bool {
    let mut app = PvStudioApp::new_for_test();
    let ctx = Context::default();
    let mut state = frame_state();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut claimed = false;
    let mut out = ctx.run_ui(raw, |_ui| {
        claimed = attachments_process::try_show_process_attachment_dialog(
            dlg, &mut app, &ctx, &mut state,
        );
    });
    out.textures_delta.clear();
    claimed
}

/// 支腿弹窗：打开时必须认领路由
#[test]
fn support_leg_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::SupportLeg {
        edit_id: None,
        name: "腿式支座 A1×4".to_string(),
        material: "Q235B".to_string(),
        leg_type: LegType::TypeA,
        count: 4,
        leg_height_mm: 1000.0,
        section_size_mm: 100.0,
        axial_offset_mm: 800.0,
        start_angle_deg: 45.0,
        has_repad: true,
        extra_spec: pv_model::AttachmentExtraSpec::default(),
    };
    assert!(
        render_one_frame(&mut dlg),
        "支腿弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 吊耳弹窗：打开时必须认领路由（含实时校核路径渲染）
#[test]
fn lifting_lug_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::LiftingLug {
        edit_id: None,
        name: "板式吊耳 SP-10t".to_string(),
        material: "Q345R".to_string(),
        lug_kind: LiftingLugKind::PlateSide,
        count: 2,
        rated_load_ton: 10.0,
        axial_offset_mm: 1200.0,
        start_angle_deg: 90.0,
        projection_mm: 250.0,
        sling_angle_deg: 15.0,
        device_dn_mm: 2000.0,
        head_thk_mm: 14.0,
        pin_shaft_dia_mm: 50.0,
        head_kind_idx: 0,
        extra_spec: pv_model::AttachmentExtraSpec::default(),
    };
    assert!(
        render_one_frame(&mut dlg),
        "吊耳弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 塔内件弹窗：打开时必须认领路由
#[test]
fn tower_internal_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::TowerInternal {
        edit_id: None,
        name: "塔盘1".to_string(),
        material: "S30408".to_string(),
        internal_kind: TowerInternalKind::SieveTray,
        axial_start_mm: 2000.0,
        layer_count: 10,
        tray_spacing_mm: 450.0,
        layer_thickness_mm: 20.0,
        diameter_mm: 1600.0,
        tray_start_no: 1,
        tray_no_step: 1,
        support_ring_width_mm: 50.0,
        support_ring_thickness_mm: 8.0,
        downcomer_thickness_mm: 4.0,
        packing_material: String::new(),
        packing_bulk_density_kg_m3: 0.0,
    };
    assert!(
        render_one_frame(&mut dlg),
        "塔内件弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 铭牌座与静电接地极弹窗：打开时必须认领路由
#[test]
fn nameplate_ground_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::NameplateAndGround {
        edit_id: None,
        name: "铭牌座1".to_string(),
        material: "S30408".to_string(),
        axial_offset_mm: 1500.0,
        angle_deg: 120.0,
        insulation_thickness_mm: 80.0,
        has_ground_lug: true,
    };
    assert!(
        render_one_frame(&mut dlg),
        "铭牌接地弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 独立铭牌支架弹窗：打开时必须认领路由
#[test]
fn nameplate_bracket_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::NameplateBracket {
        edit_id: None,
        name: "铭牌支架1".to_string(),
        material: "S30408".to_string(),
        axial_offset_mm: 1500.0,
        angle_deg: 120.0,
        insulation_thickness_mm: 80.0,
        plate_width_mm: 200.0,
        plate_height_mm: 140.0,
        standoff_mm: 0.0,
    };
    assert!(
        render_one_frame(&mut dlg),
        "独立铭牌支架弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 独立静电接地板弹窗：打开时必须认领路由
#[test]
fn ground_lug_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::GroundLug {
        edit_id: None,
        name: "静电接地板1".to_string(),
        material: "S30408".to_string(),
        axial_offset_mm: 900.0,
        angle_deg: 60.0,
        count: 2,
        effective_length_mm: 110.0,
        plate_width_mm: 50.0,
        plate_thickness_mm: 10.0,
        bolt_spec: "M10×30".to_string(),
        insulation_thickness_mm: 60.0,
    };
    assert!(
        render_one_frame(&mut dlg),
        "独立静电接地板弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 液位计弹窗：打开时必须认领路由
#[test]
fn level_gauge_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::LevelGauge {
        edit_id: None,
        name: "液位计1".to_string(),
        material: "S30408".to_string(),
        dn_mm: 25.0,
        center_distance_mm: 1000.0,
        projection_mm: 350.0,
        axial_offset_mm: 600.0,
        angle_deg: 210.0,
        pn_mpa: 1.6,
        is_magnetic: true,
        has_drain_valve: true,
        has_heat_tracing: false,
        has_remote_transmitter: true,
    };
    assert!(
        render_one_frame(&mut dlg),
        "液位计弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 手孔弹窗：表清空（未命中标准原表）态下也必须认领路由并渲染披露横幅路径不 panic
#[test]
fn handhole_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::Handhole {
        edit_id: None,
        name: "手孔1".to_string(),
        material: "Q345R".to_string(),
        dn_mm: 150.0,
        projection_mm: 350.0,
        axial_offset_mm: 700.0,
        angle_deg: 60.0,
        pn_mpa: 1.6,
        is_quick_open: false,
    };
    assert!(
        render_one_frame(&mut dlg),
        "手孔弹窗打开时处理器必须认领路由"
    );
    // 快开型式分支同样整帧渲染不 panic
    if let ActiveDialog::Handhole { is_quick_open, .. } = &mut dlg {
        *is_quick_open = true;
    }
    assert!(render_one_frame(&mut dlg), "手孔快开型式分支必须认领路由");
    Ok(())
}
