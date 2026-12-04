//! 特种与安全附属件弹窗的无头路由认领冒烟测试
//!
//! 覆盖 `attachments_special.rs` 中支承式支座弹窗分支：弹窗打开时处理器
//! 必须认领路由并整帧渲染不 panic（同组 3 `attachments_route_tests` 写法）。

use super::*;

/// 构造无头渲染用的弹窗帧状态
fn frame_state() -> DialogFrameState {
    DialogFrameState {
        shell_mat: Some("Q235B".to_string()),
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
fn render_special_one_frame(dlg: &mut ActiveDialog) -> bool {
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
        claimed = attachments_special::try_show_special_attachment_dialog(
            dlg, &mut app, &ctx, &mut state,
        );
    });
    out.textures_delta.clear();
    claimed
}

/// 支承式支座弹窗：打开时必须认领路由（新建模式，参数按就近匹配路径）
#[test]
fn bracket_support_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::BracketSupport {
        edit_id: None,
        name: "支承式支座 A1".to_string(),
        material: "Q235B".to_string(),
        count: 4,
        support_height_mm: 200.0,
        base_width_mm: 160.0,
        axial_offset_mm: 900.0,
        start_angle_deg: 45.0,
        has_repad: true,
    };
    assert!(
        render_special_one_frame(&mut dlg),
        "支承式支座弹窗打开时处理器必须认领路由"
    );
    // 改高度/底板宽度触发就近匹配命中变化后同样整帧渲染不 panic
    if let ActiveDialog::BracketSupport {
        support_height_mm,
        base_width_mm,
        ..
    } = &mut dlg
    {
        *support_height_mm = 800.0;
        *base_width_mm = 400.0;
    }
    assert!(
        render_special_one_frame(&mut dlg),
        "支承式支座就近匹配帧必须认领路由"
    );
    Ok(())
}

/// 安全阀/爆破片弹窗：打开时必须认领路由（含串联型式分支）
#[test]
fn safety_relief_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::SafetyReliefDevice {
        edit_id: None,
        name: "SV1".to_string(),
        material: "S30408".to_string(),
        device_kind: SafetyReliefKind::SafetyValve,
        dn_mm: 50.0,
        outlet_dn_mm: 50.0,
        set_pressure_mpa: 0.8,
        projection_mm: 400.0,
        axial_offset_mm: 1200.0,
        angle_deg: 90.0,
        axial_datum: AxialDatum::ComponentStart,
    };
    assert!(
        render_special_one_frame(&mut dlg),
        "安全阀弹窗打开时处理器必须认领路由"
    );
    // 串联总成型式分支同样整帧渲染不 panic
    if let ActiveDialog::SafetyReliefDevice { device_kind, .. } = &mut dlg {
        *device_kind = SafetyReliefKind::ValveAndDisc;
    }
    assert!(render_special_one_frame(&mut dlg), "串联总成帧必须认领路由");
    Ok(())
}

/// 呼吸阀/阻火器弹窗：打开时必须认领路由（含成套阻火器分支）
#[test]
fn breather_arrestor_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::BreatherAndArrestor {
        edit_id: None,
        name: "BV1".to_string(),
        material: "S30408".to_string(),
        dn_mm: 80.0,
        outlet_dn_mm: 80.0,
        projection_mm: 400.0,
        axial_offset_mm: 6000.0,
        angle_deg: 0.0,
        has_flame_arrestor: true,
        axial_datum: AxialDatum::ComponentStart,
    };
    assert!(
        render_special_one_frame(&mut dlg),
        "呼吸阀弹窗打开时处理器必须认领路由"
    );
    // 关闭阻火器（单独呼吸阀查表路径）同样整帧渲染不 panic
    if let ActiveDialog::BreatherAndArrestor {
        has_flame_arrestor, ..
    } = &mut dlg
    {
        *has_flame_arrestor = false;
    }
    assert!(
        render_special_one_frame(&mut dlg),
        "单独呼吸阀帧必须认领路由"
    );
    Ok(())
}

/// 排净/放空弹窗：打开时必须认领路由（含弯管条件行分支）
#[test]
fn drain_vent_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::DrainAndVentSet {
        edit_id: None,
        name: "DR1".to_string(),
        material: "Q345R".to_string(),
        dn_mm: 40.0,
        outlet_dn_mm: 0.0,
        projection_mm: 300.0,
        axial_offset_mm: 200.0,
        angle_deg: 180.0,
        pn_mpa: 1.6,
        has_siphon_or_elbow: true,
        elbow_drop_height_mm: 250.0,
        has_skirt_sleeve: false,
        axial_datum: AxialDatum::ComponentStart,
    };
    assert!(
        render_special_one_frame(&mut dlg),
        "排净放空弹窗打开时处理器必须认领路由"
    );
    // 关闭弯管后条件行消失的路径同样整帧渲染不 panic
    if let ActiveDialog::DrainAndVentSet {
        has_siphon_or_elbow,
        ..
    } = &mut dlg
    {
        *has_siphon_or_elbow = false;
    }
    assert!(render_special_one_frame(&mut dlg), "无弯管帧必须认领路由");
    Ok(())
}

/// 保温支承圈弹窗：打开时必须认领路由（新建模式默认 3 圈查表路径）
#[test]
fn insulation_ring_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_insulation_support_ring();
    assert!(
        render_special_one_frame(&mut dlg),
        "保温支承圈弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 入口防冲板/破涡器/液体分布管弹窗：打开时必须认领路由（含型式切换分支）
#[test]
fn internal_baffle_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_internal_baffle();
    assert!(
        render_special_one_frame(&mut dlg),
        "防冲板弹窗打开时处理器必须认领路由"
    );
    // 切换液体分布管型式（示意图与摘要联动）同样整帧渲染不 panic
    if let ActiveDialog::InternalBaffleOrPipe { baffle_kind, .. } = &mut dlg {
        *baffle_kind = InternalBaffleKind::DistributorPipe;
    }
    assert!(render_special_one_frame(&mut dlg), "分布管帧必须认领路由");
    Ok(())
}

/// 整体夹套/外半管盘管弹窗：打开时必须认领路由（含螺距条件行分支）
#[test]
fn jacket_coil_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_external_jacket();
    assert!(
        render_special_one_frame(&mut dlg),
        "夹套盘管弹窗打开时处理器必须认领路由"
    );
    // 切换整体夹套后半管螺距条件行消失,同样整帧渲染不 panic
    if let ActiveDialog::ExternalJacketOrCoil { jacket_kind, .. } = &mut dlg {
        *jacket_kind = JacketKind::OverallJacket;
    }
    assert!(render_special_one_frame(&mut dlg), "整体夹套帧必须认领路由");
    Ok(())
}

/// 顶置搅拌器总成弹窗：打开时必须认领路由（桨径比校核路径）
#[test]
fn agitator_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_agitator(1600.0);
    assert!(
        render_special_one_frame(&mut dlg),
        "搅拌器弹窗打开时处理器必须认领路由"
    );
    // 桨径改大触发 d/Di 越界警示分支,同样整帧渲染不 panic
    if let ActiveDialog::AgitatorAssembly {
        impeller_diameter_mm,
        ..
    } = &mut dlg
    {
        *impeller_diameter_mm = 1400.0;
    }
    assert!(
        render_special_one_frame(&mut dlg),
        "搅拌大桨径帧必须认领路由"
    );
    Ok(())
}

/// 牺牲阳极防腐块组弹窗：打开时必须认领路由（总净重汇总路径）
#[test]
fn cathodic_anode_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_cathodic_anode();
    assert!(
        render_special_one_frame(&mut dlg),
        "牺牲阳极弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 自定义非标部件弹窗：打开时必须认领路由（含圆柱切除条件行分支）
#[test]
fn custom_part_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_custom_part(1600.0);
    assert!(
        render_special_one_frame(&mut dlg),
        "自定义部件弹窗打开时处理器必须认领路由"
    );
    // 切换圆柱/圆管形态(尺寸明细行联动)同样整帧渲染不 panic
    if let ActiveDialog::CustomPart { shape_mode, .. } = &mut dlg {
        *shape_mode = 1;
    }
    assert!(render_special_one_frame(&mut dlg), "圆管形态帧必须认领路由");
    Ok(())
}
