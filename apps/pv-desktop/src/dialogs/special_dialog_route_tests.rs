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
