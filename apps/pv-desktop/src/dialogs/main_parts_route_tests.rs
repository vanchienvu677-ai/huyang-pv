//! 主构件弹窗的无头路由认领冒烟测试
//!
//! 覆盖 `main_parts.rs` 中椭圆封头 / 筒体两弹窗分支：弹窗打开时处理器
//! 必须认领路由并整帧渲染不 panic（同组 3 `attachments_route_tests` 写法）。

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

/// 单帧无头渲染：断言主构件处理器认领路由且不 panic
fn render_main_one_frame(dlg: &mut ActiveDialog) -> bool {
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
        claimed = main_parts::try_show_main_part_dialog(dlg, &mut app, &ctx, &mut state);
    });
    out.textures_delta.clear();
    claimed
}

/// 椭圆封头弹窗：打开时必须认领路由（含复合板分支）
#[test]
fn elliptical_head_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_elliptical_head(1600.0);
    assert!(
        render_main_one_frame(&mut dlg),
        "椭圆封头弹窗打开时处理器必须认领路由"
    );
    // 复合板开启后走国标图纸分支,同样整帧渲染不 panic
    if let ActiveDialog::EllipticalHead { clad, .. } = &mut dlg {
        clad.enabled = true;
    }
    assert!(
        render_main_one_frame(&mut dlg),
        "椭圆封头复合板帧必须认领路由"
    );
    Ok(())
}

/// 筒体弹窗：打开时必须认领路由（含插入筒节分支与不等厚削边校核路径）
#[test]
fn cylinder_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_cylinder(2000.0);
    assert!(
        render_main_one_frame(&mut dlg),
        "筒体弹窗打开时处理器必须认领路由"
    );
    // 削边参数非零触发 GB/T 150.4 对焊削边校核分支
    if let ActiveDialog::Cylinder {
        trim_l1_mm,
        trim_d1_mm,
        ..
    } = &mut dlg
    {
        *trim_l1_mm = 60.0;
        *trim_d1_mm = 4.0;
    }
    assert!(
        render_main_one_frame(&mut dlg),
        "筒体削边分支帧必须认领路由"
    );
    // 插入筒节变体（标题与路由同源）同样整帧渲染不 panic
    let mut insert_dlg = ActiveDialog::new_cylinder_insert_before(2000.0, 0, 1);
    assert!(
        render_main_one_frame(&mut insert_dlg),
        "插入筒节帧必须认领路由"
    );
    Ok(())
}

/// 锥壳变径段弹窗：打开时必须认领路由（含偏心与折边联动路径）
#[test]
fn cone_dialog_route_claims_when_open() -> Result<(), String> {
    let mut app = PvStudioApp::new_for_test();
    let ctx = Context::default();
    let mut state = frame_state();
    let mut dlg = ActiveDialog::new_cone(1600.0);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut claimed = false;
    let mut out = ctx.run_ui(raw, |_ui| {
        claimed = main_parts_flange_cone::try_show_cone_or_flange_dialog(
            &mut dlg, &mut app, &ctx, &mut state,
        );
    });
    out.textures_delta.clear();
    assert!(claimed, "锥壳弹窗打开时处理器必须认领路由");
    // 偏心锥分支（互算模式联动）同样整帧渲染不 panic
    if let ActiveDialog::Cone { cone_kind, .. } = &mut dlg {
        *cone_kind = "偏心带折边".to_string();
    }
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut claimed2 = false;
    let mut out2 = ctx.run_ui(raw, |_ui| {
        claimed2 = main_parts_flange_cone::try_show_cone_or_flange_dialog(
            &mut dlg, &mut app, &ctx, &mut state,
        );
    });
    out2.textures_delta.clear();
    assert!(claimed2, "偏心锥分支帧必须认领路由");
    Ok(())
}

/// 设备法兰弹窗：打开时必须认领路由（FieldSpec 骨架播种路径）
#[test]
fn equipment_flange_dialog_route_claims_when_open() -> Result<(), String> {
    let mut app = PvStudioApp::new_for_test();
    let ctx = Context::default();
    let mut state = frame_state();
    let mut dlg = ActiveDialog::new_flange(1600.0);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut claimed = false;
    let mut out = ctx.run_ui(raw, |_ui| {
        claimed = main_parts_flange_cone::try_show_cone_or_flange_dialog(
            &mut dlg, &mut app, &ctx, &mut state,
        );
    });
    out.textures_delta.clear();
    assert!(claimed, "设备法兰弹窗打开时处理器必须认领路由");
    Ok(())
}

/// 单帧无头渲染：断言扩展主构件处理器认领路由且不 panic
fn render_ext_one_frame(dlg: &mut ActiveDialog) -> bool {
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
        claimed = main_parts_ext::try_show_main_part_ext_dialog(dlg, &mut app, &ctx, &mut state);
    });
    out.textures_delta.clear();
    claimed
}

/// 球形/碟形/球冠形封头弹窗：打开时必须认领路由（含型式切换回填路径）
#[test]
fn spherical_dished_head_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_spherical_dished_head(1600.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "球碟封头弹窗打开时处理器必须认领路由"
    );
    // 切换碟形封头触发标准回填分支,同样整帧渲染不 panic
    if let ActiveDialog::SphericalDishedHead { head_kind, .. } = &mut dlg {
        *head_kind = SphericalHeadKind::Torispherical;
    }
    assert!(render_ext_one_frame(&mut dlg), "碟形切换帧必须认领路由");
    Ok(())
}

/// 金属波纹膨胀节弹窗：打开时必须认领路由（标准选型联动路径）
#[test]
fn expansion_joint_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_expansion_joint(500.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "膨胀节弹窗打开时处理器必须认领路由"
    );
    // 改波数/波高触发补偿量重算路径,同样整帧渲染不 panic
    if let ActiveDialog::ExpansionJoint {
        wave_count,
        wave_height_mm,
        ..
    } = &mut dlg
    {
        *wave_count = 6;
        *wave_height_mm = 60.0;
    }
    assert!(render_ext_one_frame(&mut dlg), "膨胀节改波帧必须认领路由");
    Ok(())
}

/// 塔器裙座弹窗：打开时必须认领路由（多页签查表路径）
#[test]
fn skirt_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_skirt(1600.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "裙座弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 平盖封头弹窗：打开时必须认领路由（含厚度参考回填路径）
#[test]
fn flat_cover_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_flat_cover(1600.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "平盖弹窗打开时处理器必须认领路由"
    );
    Ok(())
}

/// 立式常压储罐底板弹窗：打开时必须认领路由（坡度预设联动路径）
#[test]
fn tank_bottom_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_tank_bottom(3000.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "罐底弹窗打开时处理器必须认领路由"
    );
    // 边缘板薄于中幅板触发 GB 50341 警示分支,同样整帧渲染不 panic
    if let ActiveDialog::TankBottom {
        annular_ring_thickness_mm,
        ..
    } = &mut dlg
    {
        *annular_ring_thickness_mm = 6.0;
    }
    assert!(render_ext_one_frame(&mut dlg), "罐底警示帧必须认领路由");
    Ok(())
}

/// 立式常压储罐顶盖弹窗：打开时必须认领路由（拱顶/锥顶两型式分支）
#[test]
fn tank_roof_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_tank_roof(3000.0, TankRoofKind::Dome);
    assert!(
        render_ext_one_frame(&mut dlg),
        "罐顶弹窗打开时处理器必须认领路由"
    );
    // 切自支撑锥顶(面积/容积公式与推荐拱高联动)同样整帧渲染不 panic
    if let ActiveDialog::TankRoof { roof_kind, .. } = &mut dlg {
        *roof_kind = TankRoofKind::Cone;
    }
    assert!(render_ext_one_frame(&mut dlg), "锥顶帧必须认领路由");
    Ok(())
}

/// 球形储罐球壳弹窗：打开时必须认领路由（含壁厚不足警示分支）
#[test]
fn sphere_shell_dialog_route_claims_when_open() -> Result<(), String> {
    let mut dlg = ActiveDialog::new_sphere_shell(6000.0);
    assert!(
        render_ext_one_frame(&mut dlg),
        "球壳弹窗打开时处理器必须认领路由"
    );
    // 壁厚降到推荐值以下触发 GB/T 12337 警示与「套用推荐」按钮分支
    if let ActiveDialog::SphereShell { thickness_mm, .. } = &mut dlg {
        *thickness_mm = 12.0;
    }
    assert!(render_ext_one_frame(&mut dlg), "球壳警示帧必须认领路由");
    Ok(())
}

/// 弹窗路由函数指针（与各 `try_show_*` 处理器同签名）
type DialogRouteFn =
    fn(&mut ActiveDialog, &mut PvStudioApp, &Context, &mut DialogFrameState) -> bool;

/// 宽度回归：筒体 / 设备法兰 / 球壳三弹窗打开两帧后，窗口实测宽度必须 ≤ 720。
///
/// 修复前外壳未钳宽且左栏预留常量偏小，逐帧正反馈把三者分别撑到约 855 / 1480 / 1230；
/// `max_width` 钳制 + 左栏预留修正后必须停在 720（`floating_last_size` 读会话级尺寸记忆）。
#[test]
fn floating_param_dialog_width_stays_within_desired() -> Result<(), String> {
    let ctx = Context::default();
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(900.0, 640.0),
        )),
        ..Default::default()
    };
    let mut app = PvStudioApp::new_for_test();
    let cases: [(&str, ActiveDialog, DialogRouteFn); 3] = [
        (
            "cylinder_param",
            ActiveDialog::new_cylinder(2000.0),
            main_parts::try_show_main_part_dialog,
        ),
        (
            "vessel_flange_param",
            ActiveDialog::new_flange(1600.0),
            main_parts_flange_cone::try_show_cone_or_flange_dialog,
        ),
        (
            "sphere_shell_param",
            ActiveDialog::new_sphere_shell(6000.0),
            main_parts_ext::try_show_main_part_ext_dialog,
        ),
    ];
    for (kind, mut dlg, route) in cases {
        let mut state = frame_state();
        for _ in 0..2 {
            let mut out = ctx.run_ui(raw.clone(), |_ui| {
                route(&mut dlg, &mut app, &ctx, &mut state);
            });
            out.textures_delta.clear();
        }
        let size = crate::dialog_helpers::floating_last_size(&ctx, kind)
            .ok_or_else(|| format!("{kind}: 弹窗两帧内未产出会话级尺寸记忆"))?;
        assert!(
            size.x <= 720.5,
            "{kind}: 窗口实测宽 {:.1}，超过 720 规格（外壳钳宽失效）",
            size.x
        );
    }
    Ok(())
}
