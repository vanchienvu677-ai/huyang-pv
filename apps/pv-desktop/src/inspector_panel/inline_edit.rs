//! 右侧属性栏构件核心几何原地直接编辑与单构件覆盖设计条件 (`ComponentDesignCondition`) 面板

use super::properties::{
    PROP_CUSTOM_ROW_H, PropGridUi, cad_prop_grid, glossary_custom_row, glossary_prop_row,
    key_col_width, track_field_hover,
};
use crate::PvStudioApp;
use egui::{Frame, Margin, RichText, Ui};
use pv_engine::EngineCommand;
use pv_model::{
    AttachmentKind, CladSpec, ComponentDesignCondition, MainComponentKind, MainPlacementOverride,
    NodeId,
};
use pv_ui_kit::theme;

#[derive(Clone, Debug)]
enum InlineTargetDraft {
    Main {
        name: String,
        material: String,
        kind: MainComponentKind,
    },
    Att {
        name: String,
        material: String,
        kind: Box<AttachmentKind>,
    },
}

#[derive(Clone, Debug)]
struct InlineEditState {
    tab_uid: u64,
    revision: u64,
    node_id: NodeId,
    target: InlineTargetDraft,
}

#[derive(Clone, Debug)]
struct DesignCondDraft {
    tab_uid: u64,
    revision: u64,
    node_id: NodeId,
    cond: ComponentDesignCondition,
    clad: CladSpec,
}

/// 表单交互上下文，收敛重复参数列表以满足代码质量规范
struct FieldEditCtx<'a> {
    ak: Option<&'a str>,
    hovered_hint: &'a mut Option<(String, String)>,
    editing: &'a mut bool,
    commit: &'a mut bool,
}

/// 数值拖拽控件范围、步长与精度描述符
struct DragRange {
    min: f64,
    max: f64,
    speed: f64,
    decimals: usize,
}

impl DragRange {
    const fn new(min: f64, max: f64, speed: f64, decimals: usize) -> Self {
        Self {
            min,
            max,
            speed,
            decimals,
        }
    }
}

fn drag_f64_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    val: &mut f64,
    spec: DragRange,
    ctx: &mut FieldEditCtx<'_>,
) {
    glossary_custom_row(
        ui,
        key,
        PROP_CUSTOM_ROW_H,
        ctx.ak,
        ctx.hovered_hint,
        |ui, hovered_hint| {
            let r = ui.add(
                egui::DragValue::new(val)
                    .range(spec.min..=spec.max)
                    .speed(spec.speed)
                    .max_decimals(spec.decimals),
            );
            track_field_hover(&r, key, hovered_hint);
            if r.dragged() || r.has_focus() {
                *ctx.editing = true;
            }
            if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus())
            {
                *ctx.commit = true;
            }
        },
    );
}

fn bool_toggle_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    flag: &mut bool,
    labels: (&str, &str),
    ctx: &mut FieldEditCtx<'_>,
) {
    glossary_custom_row(
        ui,
        key,
        PROP_CUSTOM_ROW_H,
        ctx.ak,
        ctx.hovered_hint,
        |ui, hovered_hint| {
            let lbl = if *flag { labels.0 } else { labels.1 };
            let r = ui.checkbox(flag, lbl);
            track_field_hover(&r, key, hovered_hint);
            if r.changed() {
                *ctx.commit = true;
            }
        },
    );
}

/// 在选中构件属性表下方渲染「参数原地直改」及主构件「单构件设计条件覆盖」模块
pub(super) fn render_inline_node_editors(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    sel_id: NodeId,
    active_hint_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let tab_uid = tab.tab_uid;
    let rev = tab.scene.revision;
    let is_main = tab.doc.find_main(sel_id).is_some();
    let is_att = !is_main && tab.doc.find_attachment(sel_id).is_some();
    if !is_main && !is_att {
        return;
    }

    // 票4 T4-C：按 `(tab_uid, rev, sel_id)` 复用就地编辑草稿，仅缓存失效时克隆一次目标节点，
    // 消除 60fps 主循环中每帧深拷贝 `MainComponent` / `Attachment` 与 `ProjectMeta`
    let draft_id = egui::Id::NULL.with("pv_inline_node_draft");
    let mut state = ui.ctx().data_mut(|d| {
        if let Some(prev) = d.get_temp::<InlineEditState>(draft_id)
            && prev.tab_uid == tab_uid
            && prev.revision == rev
            && prev.node_id == sel_id
        {
            return Some(prev);
        }
        let target = if let Some(mc) = tab.doc.find_main(sel_id) {
            InlineTargetDraft::Main {
                name: mc.name.clone(),
                material: mc.material.clone(),
                kind: mc.kind.clone(),
            }
        } else {
            tab.doc
                .find_attachment(sel_id)
                .map(|att| InlineTargetDraft::Att {
                    name: att.name.clone(),
                    material: att.material.clone(),
                    kind: Box::new(att.kind.clone()),
                })?
        };
        Some(InlineEditState {
            tab_uid,
            revision: rev,
            node_id: sel_id,
            target,
        })
    });

    if let Some(mut st) = state.take() {
        let mut editing = false;
        let mut commit = false;
        let input_w = (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 18.0)
            .clamp(86.0, 175.0);

        ui.add_space(6.0);
        Frame::new()
            .inner_margin(Margin::symmetric(8, 2))
            .show(ui, |ui| {
                egui::CollapsingHeader::new(
                    RichText::new("快捷原地修改 (尺寸 / 位姿 / 材料)")
                        .size(11.0)
                        .family(theme::semibold_family())
                        .color(theme::ACCENT_DARK),
                )
                .id_salt(("pv_inline_edit_hdr", sel_id))
                .default_open(true)
                .show(ui, |ui| {
                    cad_prop_grid(ui, ("pv_inline_edit_grid", sel_id), |ui| {
                        let (name_ref, mat_ref) = match &mut st.target {
                            InlineTargetDraft::Main { name, material, .. }
                            | InlineTargetDraft::Att { name, material, .. } => (name, material),
                        };
                        glossary_custom_row(
                            ui,
                            "元件名称",
                            PROP_CUSTOM_ROW_H,
                            active_hint_key,
                            hovered_hint,
                            |ui, hovered_hint| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(name_ref).desired_width(input_w),
                                );
                                track_field_hover(&r, "元件名", hovered_hint);
                                if r.has_focus() {
                                    editing = true;
                                }
                                if r.lost_focus() {
                                    commit = true;
                                }
                            },
                        );
                        glossary_custom_row(
                            ui,
                            "材料牌号",
                            PROP_CUSTOM_ROW_H,
                            active_hint_key,
                            hovered_hint,
                            |ui, hovered_hint| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(mat_ref).desired_width(input_w),
                                );
                                track_field_hover(&r, "材料", hovered_hint);
                                if r.has_focus() {
                                    editing = true;
                                }
                                if r.lost_focus() {
                                    commit = true;
                                }
                            },
                        );

                        let mut fctx = FieldEditCtx {
                            ak: active_hint_key,
                            hovered_hint,
                            editing: &mut editing,
                            commit: &mut commit,
                        };
                        match &mut st.target {
                            InlineTargetDraft::Main { kind, .. } => {
                                render_main_inline_fields(ui, kind, &mut fctx);
                            }
                            InlineTargetDraft::Att { kind, .. } => {
                                render_att_inline_fields(ui, kind, &mut fctx);
                            }
                        }
                    });
                });
            });

        if commit {
            let pending_cmd = app.engine.current().and_then(|tab| match &st.target {
                InlineTargetDraft::Main {
                    name,
                    material,
                    kind,
                } => tab.doc.find_main(sel_id).and_then(|mc| {
                    let norm_name = if name.trim().is_empty() {
                        mc.name.clone()
                    } else {
                        name.trim().to_string()
                    };
                    let norm_mat = if material.trim().is_empty() {
                        mc.material.clone()
                    } else {
                        material.trim().to_string()
                    };
                    (norm_name != mc.name || norm_mat != mc.material || *kind != mc.kind).then(
                        || {
                            (
                                "原地修改主构件参数",
                                EngineCommand::UpdateMainComponent {
                                    node_id: sel_id,
                                    name: norm_name,
                                    material: norm_mat,
                                    kind: kind.clone(),
                                },
                            )
                        },
                    )
                }),
                InlineTargetDraft::Att {
                    name,
                    material,
                    kind,
                } => tab.doc.find_attachment(sel_id).and_then(|att| {
                    let norm_name = if name.trim().is_empty() {
                        att.name.clone()
                    } else {
                        name.trim().to_string()
                    };
                    let norm_mat = if material.trim().is_empty() {
                        att.material.clone()
                    } else {
                        material.trim().to_string()
                    };
                    (norm_name != att.name || norm_mat != att.material || **kind != att.kind).then(
                        || {
                            (
                                "原地修改附属件参数",
                                EngineCommand::UpdateAttachment {
                                    node_id: sel_id,
                                    name: norm_name,
                                    material: norm_mat,
                                    kind: (**kind).clone(),
                                },
                            )
                        },
                    )
                }),
            });
            if let Some((reason, cmd)) = pending_cmd {
                if app.can_mutate_geometry(reason) {
                    app.dispatch_core_command(cmd);
                    ui.ctx().data_mut(|d| d.remove::<InlineEditState>(draft_id));
                }
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(draft_id, st));
            }
        } else {
            let _keep = editing;
            ui.ctx().data_mut(|d| d.insert_temp(draft_id, st));
        }
    }

    // 2. 主构件「单构件设计条件（覆写总工况）」独立折叠编辑区
    if is_main {
        let mut fctx = FieldEditCtx {
            ak: active_hint_key,
            hovered_hint,
            editing: &mut false,
            commit: &mut false,
        };
        render_design_cond_section(app, ui, sel_id, rev, &mut fctx);
    }
    // 3. 主构件「三维偏心定位覆写」独立折叠编辑区（票1 E4③）
    if is_main {
        let mut fctx = FieldEditCtx {
            ak: active_hint_key,
            hovered_hint,
            editing: &mut false,
            commit: &mut false,
        };
        render_main_placement_section(app, ui, sel_id, rev, &mut fctx);
    }
}

fn render_main_inline_fields(
    ui: &mut PropGridUi<'_>,
    kind: &mut MainComponentKind,
    ctx: &mut FieldEditCtx<'_>,
) {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            drag_f64_row(
                ui,
                "内径 Di(mm)",
                inner_diameter_mm,
                DragRange::new(100.0, 15_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "壁厚 δn(mm)",
                thickness_mm,
                DragRange::new(2.0, 300.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "筒长 L(mm)",
                length_mm,
                DragRange::new(50.0, 80_000.0, 20.0, 1),
                ctx,
            );
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            drag_f64_row(
                ui,
                "内径 Di(mm)",
                inner_diameter_mm,
                DragRange::new(100.0, 15_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "壁厚 δn(mm)",
                thickness_mm,
                DragRange::new(2.0, 300.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "直边 h(mm)",
                straight_flange_mm,
                DragRange::new(0.0, 500.0, 2.0, 1),
                ctx,
            );
            bool_toggle_row(ui, "封头朝向", flipped, ("反向(左/下)", "正向(右/上)"), ctx);
        }
        MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            drag_f64_row(
                ui,
                "内径 Di(mm)",
                inner_diameter_mm,
                DragRange::new(100.0, 15_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "壁厚 δn(mm)",
                thickness_mm,
                DragRange::new(2.0, 300.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "球面 Ri(mm)",
                crown_radius_mm,
                DragRange::new(100.0, 25_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "转角 r(mm)",
                knuckle_radius_mm,
                DragRange::new(20.0, 5_000.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "直边 h(mm)",
                straight_flange_mm,
                DragRange::new(0.0, 500.0, 2.0, 1),
                ctx,
            );
            bool_toggle_row(ui, "封头朝向", flipped, ("反向(左/下)", "正向(右/上)"), ctx);
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            drag_f64_row(
                ui,
                "起端 D1(mm)",
                d1_mm,
                DragRange::new(50.0, 15_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "终端 D2(mm)",
                d2_mm,
                DragRange::new(50.0, 15_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "壁厚 δn(mm)",
                thickness_mm,
                DragRange::new(2.0, 300.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴长 L(mm)",
                length_mm,
                DragRange::new(50.0, 20_000.0, 10.0, 1),
                ctx,
            );
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            pn_mpa,
            flipped,
            ..
        } => {
            drag_f64_row(
                ui,
                "法兰内径(mm)",
                inner_diameter_mm,
                DragRange::new(100.0, 10_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "法兰外径(mm)",
                outer_diameter_mm,
                DragRange::new(150.0, 12_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "法兰总高(mm)",
                height_mm,
                DragRange::new(20.0, 600.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "公称压力(MPa)",
                pn_mpa,
                DragRange::new(0.25, 40.0, 0.1, 2),
                ctx,
            );
            bool_toggle_row(ui, "法兰朝向", flipped, ("反向", "正向"), ctx);
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            drag_f64_row(
                ui,
                "垫片内径(mm)",
                inner_diameter_mm,
                DragRange::new(50.0, 10_000.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "垫片外径(mm)",
                outer_diameter_mm,
                DragRange::new(60.0, 11_000.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "径向扩大 ΔD(mm)",
                radial_expand_mm,
                DragRange::new(-200.0, 500.0, 1.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "垫片厚 δ(mm)",
                thickness_mm,
                DragRange::new(1.0, 30.0, 0.5, 1),
                ctx,
            );
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "管板外径(mm)",
                outer_diameter_mm,
                DragRange::new(150.0, 6_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "管板厚度(mm)",
                thickness_mm,
                DragRange::new(10.0, 500.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "管外径(mm)",
                tube_od_mm,
                DragRange::new(10.0, 100.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "管心距 P(mm)",
                tube_pitch_mm,
                DragRange::new(14.0, 150.0, 0.5, 1),
                ctx,
            );
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => {
            drag_f64_row(
                ui,
                "平盖外径(mm)",
                outer_diameter_mm,
                DragRange::new(100.0, 10_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "平盖厚 δ(mm)",
                thickness_mm,
                DragRange::new(6.0, 400.0, 1.0, 1),
                ctx,
            );
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "球壳内径(mm)",
                inner_diameter_mm,
                DragRange::new(1000.0, 30_000.0, 50.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "球壳厚 δn(mm)",
                thickness_mm,
                DragRange::new(6.0, 200.0, 1.0, 1),
                ctx,
            );
        }
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "顶内径(mm)",
                top_diameter_mm,
                DragRange::new(200.0, 12_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "底内径(mm)",
                bottom_diameter_mm,
                DragRange::new(200.0, 12_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "裙座壁厚(mm)",
                thickness_mm,
                DragRange::new(4.0, 80.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "裙座高 H(mm)",
                height_mm,
                DragRange::new(200.0, 15_000.0, 20.0, 1),
                ctx,
            );
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "内径 Di(mm)",
                inner_diameter_mm,
                DragRange::new(100.0, 8_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "壁厚 δn(mm)",
                thickness_mm,
                DragRange::new(1.0, 60.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "总长 L(mm)",
                length_mm,
                DragRange::new(80.0, 5_000.0, 10.0, 1),
                ctx,
            );
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "储罐内径(mm)",
                diameter_mm,
                DragRange::new(1_000.0, 120_000.0, 50.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "中幅板厚(mm)",
                plate_thickness_mm,
                DragRange::new(4.0, 40.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "边缘板厚(mm)",
                annular_ring_thickness_mm,
                DragRange::new(4.0, 60.0, 0.5, 1),
                ctx,
            );
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "顶盖直径(mm)",
                diameter_mm,
                DragRange::new(1_000.0, 120_000.0, 50.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "顶板厚 δ(mm)",
                thickness_mm,
                DragRange::new(4.0, 40.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "拱顶升高(mm)",
                rise_height_mm,
                DragRange::new(0.0, 10_000.0, 20.0, 0),
                ctx,
            );
        }
    }
}

fn render_att_inline_fields(
    ui: &mut PropGridUi<'_>,
    kind: &mut AttachmentKind,
    ctx: &mut FieldEditCtx<'_>,
) {
    match kind {
        AttachmentKind::Nozzle {
            dn_mm,
            wall_thickness_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            flange_spec,
            ..
        } => {
            drag_f64_row(
                ui,
                "公称通径 DN",
                dn_mm,
                DragRange::new(15.0, 3_000.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "管壁厚 δn(mm)",
                wall_thickness_mm,
                DragRange::new(2.0, 120.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸长度 L1",
                projection_mm,
                DragRange::new(80.0, 5_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "内伸长度 L2",
                &mut flange_spec.internal_projection_mm,
                DragRange::new(0.0, 1_500.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-50_000.0, 50_000.0, 15.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角 θ(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "偏心距 E(mm)",
                &mut flange_spec.eccentricity_mm,
                DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "斜接夹角 α(°)",
                &mut flange_spec.tilt_angle_deg,
                DragRange::new(30.0, 150.0, 1.0, 1),
                ctx,
            );
            bool_toggle_row(
                ui,
                "补强圈开关",
                has_repad,
                ("配置马鞍补强圈", "无补强圈"),
                ctx,
            );
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            width_mm,
            spec,
            ..
        } => {
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-50_000.0, 50_000.0, 20.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "中心高(mm)",
                center_height_mm,
                DragRange::new(200.0, 8_000.0, 10.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "底板宽度(mm)",
                width_mm,
                DragRange::new(80.0, 2_000.0, 5.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角(°)",
                &mut spec.angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-50_000.0, 50_000.0, 20.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "加强圈高(mm)",
                height_mm,
                DragRange::new(20.0, 500.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "厚度 δ(mm)",
                thickness_mm,
                DragRange::new(4.0, 80.0, 0.5, 1),
                ctx,
            );
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "安装高度(mm)",
                axial_offset_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始方位角(°)",
                start_angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::TubeBundle {
            tube_od_mm,
            pitch_mm,
            length_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "换热管外径(mm)",
                tube_od_mm,
                DragRange::new(10.0, 100.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "管心距 P(mm)",
                pitch_mm,
                DragRange::new(14.0, 150.0, 0.5, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "直管段长度(mm)",
                length_mm,
                DragRange::new(200.0, 30_000.0, 50.0, 0),
                ctx,
            );
        }
        AttachmentKind::SphereColumns {
            column_od_mm,
            drop_height_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "支柱外径(mm)",
                column_od_mm,
                DragRange::new(100.0, 1_000.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "支柱底端距球心高(mm)",
                drop_height_mm,
                DragRange::new(-5_000.0, 10_000.0, 20.0, 0),
                ctx,
            );
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "平台标高(mm)",
                elevation_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始方位角(°)",
                start_angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "平台包角(°)",
                sweep_angle_deg,
                DragRange::new(30.0, 360.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "走道净宽(mm)",
                width_mm,
                DragRange::new(500.0, 2_000.0, 10.0, 0),
                ctx,
            );
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "起始标高(mm)",
                start_elevation_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "终止标高(mm)",
                end_elevation_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "安装方位角(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "梯宽(mm)",
                width_mm,
                DragRange::new(300.0, 1_200.0, 10.0, 0),
                ctx,
            );
        }
        AttachmentKind::SupportLeg {
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "支腿总高(mm)",
                leg_height_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "型材规格(mm)",
                section_size_mm,
                DragRange::new(50.0, 500.0, 2.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向位置(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始方位角(°)",
                start_angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::LiftingLug {
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "安装位置(mm)",
                axial_offset_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始方位角(°)",
                start_angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸长度(mm)",
                projection_mm,
                DragRange::new(50.0, 2_000.0, 10.0, 0),
                ctx,
            );
        }
        AttachmentKind::SightGlass {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "公称通径 DN",
                dn_mm,
                DragRange::new(50.0, 300.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸高度(mm)",
                projection_mm,
                DragRange::new(200.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角 θ(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::TowerInternal {
            axial_start_mm,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "起始标高(mm)",
                axial_start_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "板间距(mm)",
                tray_spacing_mm,
                DragRange::new(200.0, 3_000.0, 10.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "层厚/床层高(mm)",
                layer_thickness_mm,
                DragRange::new(20.0, 5_000.0, 10.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "塔内件外径(mm)",
                diameter_mm,
                DragRange::new(100.0, 12_000.0, 20.0, 0),
                ctx,
            );
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "安装位置(mm)",
                axial_offset_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "保温层厚(mm)",
                insulation_thickness_mm,
                DragRange::new(0.0, 500.0, 5.0, 0),
                ctx,
            );
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "引出管 DN",
                dn_mm,
                DragRange::new(15.0, 100.0, 1.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "管口中心距 L(mm)",
                center_distance_mm,
                DragRange::new(300.0, 6_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸距离(mm)",
                projection_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "下管口标高(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::Handhole {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "公称通径 DN",
                dn_mm,
                DragRange::new(100.0, 600.0, 10.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸高度(mm)",
                projection_mm,
                DragRange::new(200.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角 θ(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm,
            ring_spacing_mm,
            ring_width_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "首圈位置(mm)",
                axial_start_mm,
                DragRange::new(0.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "圈间距(mm)",
                ring_spacing_mm,
                DragRange::new(500.0, 6_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸宽度(mm)",
                ring_width_mm,
                DragRange::new(30.0, 300.0, 2.0, 0),
                ctx,
            );
        }
        AttachmentKind::HelicalStrake {
            axial_start_mm,
            height_mm,
            pitch_mm,
            width_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "起始位置(mm)",
                axial_start_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "覆罩总高(mm)",
                height_mm,
                DragRange::new(500.0, 80_000.0, 50.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "螺距(mm)",
                pitch_mm,
                DragRange::new(500.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸宽度(mm)",
                width_mm,
                DragRange::new(50.0, 500.0, 5.0, 0),
                ctx,
            );
        }
        AttachmentKind::InternalBaffleOrPipe {
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "安装位置(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "对应方位角(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
            drag_f64_row(
                ui,
                "特征尺寸(mm)",
                size_mm,
                DragRange::new(50.0, 12_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "板厚/壁厚(mm)",
                thickness_mm,
                DragRange::new(2.0, 80.0, 0.5, 1),
                ctx,
            );
        }
        AttachmentKind::BracketSupport {
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "支座高度(mm)",
                support_height_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "底板宽度(mm)",
                base_width_mm,
                DragRange::new(100.0, 1_000.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向位置(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始方位角(°)",
                start_angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::SafetyReliefDevice {
            dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "进口 DN",
                dn_mm,
                DragRange::new(15.0, 300.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "整定压力(MPa)",
                set_pressure_mpa,
                DragRange::new(0.0, 35.0, 0.05, 2),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸高度(mm)",
                projection_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::ExternalJacketOrCoil {
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "起始位置(mm)",
                axial_start_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "覆盖总长(mm)",
                jacket_length_mm,
                DragRange::new(100.0, 50_000.0, 50.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "间隙/半管DN(mm)",
                gap_or_pipe_dn_mm,
                DragRange::new(20.0, 500.0, 2.0, 0),
                ctx,
            );
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            axial_mount_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "搅拌轴径(mm)",
                shaft_diameter_mm,
                DragRange::new(30.0, 300.0, 2.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "插入深度(mm)",
                shaft_length_mm,
                DragRange::new(200.0, 30_000.0, 50.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "桨叶外径(mm)",
                impeller_diameter_mm,
                DragRange::new(100.0, 6_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "安装位置(mm)",
                axial_mount_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "公称通径 DN",
                dn_mm,
                DragRange::new(50.0, 400.0, 10.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸高度(mm)",
                projection_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角 θ(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        AttachmentKind::CathodicAnode {
            anode_length_mm,
            axial_start_mm,
            axial_spacing_mm,
            ..
        } => {
            drag_f64_row(
                ui,
                "阳极块长(mm)",
                anode_length_mm,
                DragRange::new(100.0, 3_000.0, 10.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "起始位置(mm)",
                axial_start_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "布设间距(mm)",
                axial_spacing_mm,
                DragRange::new(100.0, 20_000.0, 20.0, 0),
                ctx,
            );
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            drag_f64_row(
                ui,
                "公称通径 DN",
                dn_mm,
                DragRange::new(15.0, 300.0, 5.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "外伸高度(mm)",
                projection_mm,
                DragRange::new(100.0, 10_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "轴向偏移(mm)",
                axial_offset_mm,
                DragRange::new(-10_000.0, 100_000.0, 20.0, 0),
                ctx,
            );
            drag_f64_row(
                ui,
                "方位角 θ(°)",
                angle_deg,
                DragRange::new(0.0, 360.0, 2.0, 1),
                ctx,
            );
        }
        _ => {}
    }
}

fn render_design_cond_section(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    node_id: NodeId,
    rev: u64,
    ctx: &mut FieldEditCtx<'_>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let tab_uid = tab.tab_uid;
    let dc_id = egui::Id::NULL.with("pv_inline_dcond_draft");

    let mut dstate = ui.ctx().data_mut(|d| {
        if let Some(prev) = d.get_temp::<DesignCondDraft>(dc_id)
            && prev.tab_uid == tab_uid
            && prev.revision == rev
            && prev.node_id == node_id
        {
            return prev;
        }
        DesignCondDraft {
            tab_uid,
            revision: rev,
            node_id,
            cond: tab.doc.get_design_cond(node_id).clone(),
            clad: tab.doc.get_clad(node_id).clone(),
        }
    });
    // 继承态仅读 4 个 Copy 标量，彻底避免每帧克隆整份 ProjectMeta
    let (meta_p, meta_t, meta_c, meta_phi) = (
        tab.doc.meta.design_pressure_a_mpa,
        tab.doc.meta.design_temp_a_c,
        tab.doc.meta.corr_allow_a_mm,
        tab.doc.meta.weld_joint_efficiency,
    );

    let input_w = (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 18.0)
        .clamp(86.0, 175.0);

    ui.add_space(4.0);
    Frame::new()
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            let hdr_lbl = if dstate.cond.override_enabled {
                "单构件设计条件 (已独立覆盖)"
            } else {
                "单构件设计条件 (继承整机)"
            };
            egui::CollapsingHeader::new(
                RichText::new(hdr_lbl)
                    .size(11.0)
                    .family(theme::semibold_family())
                    .color(theme::ACCENT_DARK),
            )
            .id_salt(("pv_dcond_hdr", node_id))
            .default_open(dstate.cond.override_enabled)
            .show(ui, |ui| {
                cad_prop_grid(ui, ("pv_dcond_grid", node_id), |ui| {
                    let was_override = dstate.cond.override_enabled;
                    bool_toggle_row(
                        ui,
                        "启用单件覆盖",
                        &mut dstate.cond.override_enabled,
                        ("覆盖整机工况", "继承整机总工况"),
                        ctx,
                    );
                    if !was_override && dstate.cond.override_enabled {
                        let base = ComponentDesignCondition::from_project_meta(&tab.doc.meta);
                        dstate.cond.design_internal_p_mpa = base.design_internal_p_mpa;
                        dstate.cond.design_internal_t_c = base.design_internal_t_c;
                        dstate.cond.inner_corr_mm = base.inner_corr_mm;
                        dstate.cond.long_weld_phi = base.long_weld_phi;
                        dstate.cond.circ_weld_phi = base.circ_weld_phi;
                    }

                    if !dstate.cond.override_enabled {
                        glossary_prop_row(
                            ui,
                            "当前有效内压",
                            &format!("{meta_p:.2} MPa (继承整机)"),
                            ctx.ak,
                            ctx.hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "当前有效温度",
                            &format!("{meta_t:.0} ℃ (继承整机)"),
                            ctx.ak,
                            ctx.hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "腐蚀裕量 / 焊缝φ",
                            &format!("{meta_c:.1} mm / φ={meta_phi:.2}"),
                            ctx.ak,
                            ctx.hovered_hint,
                        );
                    } else {
                        glossary_custom_row(
                            ui,
                            "材料种类",
                            PROP_CUSTOM_ROW_H,
                            ctx.ak,
                            ctx.hovered_hint,
                            |ui, _| {
                                egui::ComboBox::from_id_salt(("pv_dc_cat", node_id))
                                    .selected_text(&dstate.cond.material_category)
                                    .width(input_w)
                                    .show_ui(ui, |ui| {
                                        for opt in ["板材", "钢管", "锻件"] {
                                            if ui
                                                .selectable_label(
                                                    dstate.cond.material_category == opt,
                                                    opt,
                                                )
                                                .clicked()
                                            {
                                                dstate.cond.material_category = opt.to_string();
                                                *ctx.commit = true;
                                            }
                                        }
                                    });
                            },
                        );
                        glossary_custom_row(
                            ui,
                            "材料执行标准",
                            PROP_CUSTOM_ROW_H,
                            ctx.ak,
                            ctx.hovered_hint,
                            |ui, hovered_hint| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut dstate.cond.material_standard)
                                        .desired_width(input_w),
                                );
                                track_field_hover(&r, "材料执行标准", hovered_hint);
                                if r.has_focus() {
                                    *ctx.editing = true;
                                }
                                if r.lost_focus() {
                                    *ctx.commit = true;
                                }
                            },
                        );
                        glossary_custom_row(
                            ui,
                            "供货状态",
                            PROP_CUSTOM_ROW_H,
                            ctx.ak,
                            ctx.hovered_hint,
                            |ui, hovered_hint| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut dstate.cond.supply_state)
                                        .desired_width(input_w),
                                );
                                track_field_hover(&r, "供货状态", hovered_hint);
                                if r.has_focus() {
                                    *ctx.editing = true;
                                }
                                if r.lost_focus() {
                                    *ctx.commit = true;
                                }
                            },
                        );
                        drag_f64_row(
                            ui,
                            "设计内压(MPa)",
                            &mut dstate.cond.design_internal_p_mpa,
                            DragRange::new(-0.1, 40.0, 0.05, 3),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "设计外压(MPa)",
                            &mut dstate.cond.design_external_p_mpa,
                            DragRange::new(0.0, 10.0, 0.02, 3),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "内压温度(℃)",
                            &mut dstate.cond.design_internal_t_c,
                            DragRange::new(-196.0, 650.0, 2.0, 1),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "外压温度(℃)",
                            &mut dstate.cond.design_external_t_c,
                            DragRange::new(-196.0, 650.0, 2.0, 1),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "液柱静压(MPa)",
                            &mut dstate.cond.liquid_head_mpa,
                            DragRange::new(0.0, 5.0, 0.01, 4),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "钢板负偏差 C1",
                            &mut dstate.cond.mill_tolerance_mm,
                            DragRange::new(0.0, 2.0, 0.05, 2),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "纵缝系数 φL",
                            &mut dstate.cond.long_weld_phi,
                            DragRange::new(0.6, 1.0, 0.05, 2),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "环缝系数 φC",
                            &mut dstate.cond.circ_weld_phi,
                            DragRange::new(0.6, 1.0, 0.05, 2),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "内腐蚀裕量 C2",
                            &mut dstate.cond.inner_corr_mm,
                            DragRange::new(0.0, 12.0, 0.5, 2),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "外腐蚀裕量(mm)",
                            &mut dstate.cond.outer_corr_mm,
                            DragRange::new(0.0, 6.0, 0.25, 2),
                            ctx,
                        );
                    }
                });
            });
        });

    let cond_changed = *ctx.commit
        && app
            .engine
            .current()
            .is_some_and(|t| dstate.cond != t.doc.get_design_cond(node_id));
    if cond_changed {
        if app.can_mutate_geometry("修改单构件设计条件") {
            app.dispatch_core_command(EngineCommand::SetNodeCladAndDesignCond {
                node_id,
                clad: dstate.clad.clone(),
                design_cond: dstate.cond,
            });
            ui.ctx().data_mut(|d| d.remove::<DesignCondDraft>(dc_id));
        }
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(dc_id, dstate));
    }
}

/// 三维偏心定位覆写的就地编辑草稿（票1 E4③）
#[derive(Clone, Debug)]
struct PlacementDraft {
    tab_uid: u64,
    revision: u64,
    node_id: NodeId,
    placement: MainPlacementOverride,
}

/// 票1 E4③：主构件三维偏心与轴向跳变定位覆写（径向偏心 U1/V1、轴向间隙 J、
/// 终端偏心 U2/V2）就地编辑节——草稿态失焦一次提交撤销，全零自动清理覆写
fn render_main_placement_section(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    node_id: NodeId,
    rev: u64,
    ctx: &mut FieldEditCtx<'_>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let tab_uid = tab.tab_uid;
    let live_placement = tab.doc.get_main_placement(node_id);
    let p_id = egui::Id::NULL.with("pv_inline_placement_draft");

    let mut pstate = ui.ctx().data_mut(|d| {
        if let Some(prev) = d.get_temp::<PlacementDraft>(p_id)
            && prev.tab_uid == tab_uid
            && prev.revision == rev
            && prev.node_id == node_id
        {
            return prev;
        }
        PlacementDraft {
            tab_uid,
            revision: rev,
            node_id,
            placement: live_placement,
        }
    });

    ui.add_space(4.0);
    Frame::new()
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            let hdr_lbl = if live_placement.is_empty() {
                "三维偏心定位覆写 (未启用)"
            } else {
                "三维偏心定位覆写 (已生效)"
            };
            egui::CollapsingHeader::new(
                RichText::new(hdr_lbl)
                    .size(11.0)
                    .family(theme::semibold_family())
                    .color(theme::ACCENT_DARK),
            )
            .id_salt(("pv_placement_hdr", node_id))
            .default_open(!live_placement.is_empty())
            .show(ui, |ui| {
                ui.label(
                    RichText::new("常用于釜式换热器径向偏心、阶梯筒节轴向跳变与斜锥终端偏心过渡")
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                );
                cad_prop_grid(ui, ("pv_placement_grid", node_id), |ui| {
                    drag_f64_row(
                        ui,
                        "径向偏心 U1(mm)",
                        &mut pstate.placement.radial_offset_mm[0],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "径向偏心 V1(mm)",
                        &mut pstate.placement.radial_offset_mm[1],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "轴向间隙 J(mm)",
                        &mut pstate.placement.axial_gap_mm,
                        DragRange::new(-2_000.0, 2_000.0, 2.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "终端偏心 U2(mm)",
                        &mut pstate.placement.end_radial_offset_mm[0],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "终端偏心 V2(mm)",
                        &mut pstate.placement.end_radial_offset_mm[1],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                });
            });
        });

    if *ctx.commit && pstate.placement != live_placement {
        if app.can_mutate_geometry("设置三维偏心定位覆写") {
            app.dispatch_core_command(EngineCommand::SetMainPlacementOverride {
                node_id,
                placement: pstate.placement,
            });
            ui.ctx().data_mut(|d| d.remove::<PlacementDraft>(p_id));
        }
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(p_id, pstate));
    }
}
