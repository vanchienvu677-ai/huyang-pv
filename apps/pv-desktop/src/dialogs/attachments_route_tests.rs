//! 储罐球罐专有与塔器附件三弹窗的无头路由认领冒烟测试
//!
//! 覆盖 `attachments.rs` 中球罐赤道支柱组 / 外壁预焊件组 / 防风振螺旋破风板
//! 三个弹窗分支：弹窗打开时处理器必须认领路由并整帧渲染不 panic
//! （同组 1 `process_dialog_route_tests` 写法）。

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
        claimed = attachments::try_show_attachment_dialog(dlg, &mut app, &ctx, &mut state);
    });
    out.textures_delta.clear();
    claimed
}

/// 球罐赤道支柱组弹窗：打开时必须认领路由
#[test]
fn sphere_columns_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::SphereColumns {
        edit_id: None,
        name: "球罐支柱10根".to_string(),
        material: "Q345R".to_string(),
        count: 10,
        column_od_mm: 426.0,
        drop_height_mm: 6000.0,
    };
    assert!(
        render_one_frame(&mut dlg),
        "球罐支柱弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 外壁预焊件组弹窗：打开时必须认领路由（角度表达式均布回退路径）
#[test]
fn preweld_clip_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::PreWeldClip {
        edit_id: None,
        name: "预焊件组4件".to_string(),
        material: "Q345R".to_string(),
        count: 4,
        latitude_deg: -35.0,
        clip_width_mm: 120.0,
        clip_height_mm: 80.0,
        azimuth_expr: String::new(),
    };
    assert!(
        render_one_frame(&mut dlg),
        "预焊件组弹窗打开时处理器必须认领路由"
    );
    // 角度表达式分支（指定方位）同样整帧渲染不 panic
    if let ActiveDialog::PreWeldClip { azimuth_expr, .. } = &mut dlg {
        *azimuth_expr = "30*150*270".to_string();
    }
    assert!(render_one_frame(&mut dlg), "预焊件组表达式分支必须认领路由");
    Ok(())
}

/// 防风振螺旋破风板弹窗：打开时必须认领路由
#[test]
fn helical_strake_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::HelicalStrake {
        edit_id: None,
        name: "破风板双头".to_string(),
        material: "Q235B".to_string(),
        axial_start_mm: 1200.0,
        height_mm: 9000.0,
        pitch_mm: 1400.0,
        starts: 2,
        width_mm: 120.0,
        thickness_mm: 6.0,
        start_angle_deg: 90.0,
    };
    assert!(
        render_one_frame(&mut dlg),
        "破风板弹窗打开时处理器必须认领路由"
    );
    Ok(())
}
