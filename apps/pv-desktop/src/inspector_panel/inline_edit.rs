//! 右侧属性栏扩展编辑协调器：摘要状态快捷操作 + 主构件单件设计条件与偏心定位覆写
//!
//! 说明：所有涉及主构件改径联动、标准规格选型、DN/壁厚校验与材料牌号更换的操作
//! 均已收口至对应专业编辑弹窗（经由 `summary_view::render_summary_quick_actions` 跳转），
//! 本模块仅保留走独立专用命令的主构件设计条件覆写与三维偏心定位覆写。

#[path = "inline_edit_rows.rs"]
mod rows;

use rows::{bool_toggle_row, drag_f64_row};

use super::properties::{
    PROP_CUSTOM_ROW_H, PropGridUi, cad_prop_grid, glossary_custom_row, glossary_prop_row,
    key_col_width, track_field_hover,
};
use crate::PvStudioApp;
use egui::{Frame, Margin, RichText, Ui};
use pv_engine::EngineCommand;
use pv_model::{CladSpec, ComponentDesignCondition, MainPlacementOverride, NodeId};
use pv_ui_kit::theme;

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

/// 在选中构件只读属性表下方渲染「摘要状态与快捷操作」及主构件专用高级覆写区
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
    let rev = tab.scene.revision;
    let is_main = tab.doc.find_main(sel_id).is_some();
    let is_att = !is_main && tab.doc.find_attachment(sel_id).is_some();
    if !is_main && !is_att {
        return;
    }

    // 1. 统一的「摘要状态 + 安全位号改名 + 弹窗快捷跳转」收口卡片
    super::summary_view::render_summary_quick_actions(
        app,
        ui,
        sel_id,
        active_hint_key,
        hovered_hint,
    );

    // 2. 主构件「单构件设计条件（覆写总工况）」独立折叠编辑区（走专用命令，不破坏改径联动）
    if is_main {
        let mut editing = false;
        let mut commit = false;
        let mut fctx = FieldEditCtx {
            ak: active_hint_key,
            hovered_hint,
            editing: &mut editing,
            commit: &mut commit,
        };
        render_design_cond_section(app, ui, sel_id, rev, &mut fctx);
    }

    // 3. 主构件「三维偏心定位覆写」独立折叠编辑区（走专用命令）
    if is_main {
        let mut editing = false;
        let mut commit = false;
        let mut fctx = FieldEditCtx {
            ak: active_hint_key,
            hovered_hint,
            editing: &mut editing,
            commit: &mut commit,
        };
        render_main_placement_section(app, ui, sel_id, rev, &mut fctx);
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
                            "设计内压 (MPa)",
                            &mut dstate.cond.design_internal_p_mpa,
                            DragRange::new(-0.1, 40.0, 0.05, 3),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "设计外压 (MPa)",
                            &mut dstate.cond.design_external_p_mpa,
                            DragRange::new(0.0, 10.0, 0.02, 3),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "内压温度 (℃)",
                            &mut dstate.cond.design_internal_t_c,
                            DragRange::new(-196.0, 650.0, 2.0, 1),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "外压温度 (℃)",
                            &mut dstate.cond.design_external_t_c,
                            DragRange::new(-196.0, 650.0, 2.0, 1),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "液柱静压 (MPa)",
                            &mut dstate.cond.liquid_head_mpa,
                            DragRange::new(0.0, 5.0, 0.01, 4),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "钢板负偏差 C1 (mm)",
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
                            "内腐蚀裕量 C2 (mm)",
                            &mut dstate.cond.inner_corr_mm,
                            DragRange::new(0.0, 12.0, 0.5, 2),
                            ctx,
                        );
                        drag_f64_row(
                            ui,
                            "外腐蚀裕量 (mm)",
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

/// 三维偏心定位覆写的就地编辑草稿
#[derive(Clone, Debug)]
struct PlacementDraft {
    tab_uid: u64,
    revision: u64,
    node_id: NodeId,
    placement: MainPlacementOverride,
}

/// 主构件三维偏心与轴向跳变定位覆写就地编辑节——草稿态失焦一次提交撤销，全零自动清理覆写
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
                        "径向偏心 U1 (mm)",
                        &mut pstate.placement.radial_offset_mm[0],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "径向偏心 V1 (mm)",
                        &mut pstate.placement.radial_offset_mm[1],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "轴向间隙 J (mm)",
                        &mut pstate.placement.axial_gap_mm,
                        DragRange::new(-2_000.0, 2_000.0, 2.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "终端偏心 U2 (mm)",
                        &mut pstate.placement.end_radial_offset_mm[0],
                        DragRange::new(-3_000.0, 3_000.0, 5.0, 1),
                        ctx,
                    );
                    drag_f64_row(
                        ui,
                        "终端偏心 V2 (mm)",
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
