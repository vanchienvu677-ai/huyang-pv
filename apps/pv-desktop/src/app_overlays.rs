//! 桌面端浮层窗口与上下文菜单（3D 视口短右键菜单、未保存关闭确认弹窗、关于软件说明）

use crate::dialogs::ActiveDialog;
use crate::{PendingCloseAction, PendingDeleteAction, PendingExportAction, PvStudioApp};
use eframe::egui;
use pv_engine::{EngineCommand, ExportCommand};
use pv_ui_kit::theme;

impl PvStudioApp {
    /// 渲染 3D 视口短右键上下文菜单（对齐高惠手册 3.7 & 4.2 节）
    #[allow(deprecated)]
    pub(crate) fn show_viewport_context_menu(&mut self, ctx: &egui::Context) {
        // 同步渲染由菜单/左树触发的独立轻量浮窗（新增装配点 / 快捷键与手势速查）
        self.show_new_assembly_point_modal(ctx);
        self.show_shortcuts_cheatsheet_modal(ctx);

        let Some((hit_id, pos)) = self.ui.viewport_context_menu else {
            return;
        };
        let mut close_menu = false;
        let mut pending_cmd: Option<EngineCommand> = None;
        let mut pending_delete_id: Option<pv_model::NodeId> = None;
        let mut open_edit = false;
        let mut open_review_note = false;
        let mut open_insert: Option<(usize, usize, f64)> = None;
        let mut open_attach: Option<(pv_model::NodeId, ActiveDialog)> = None;
        let mut fit_view = false;
        let mut fit_selected = false;

        let area_resp = egui::Area::new(egui::Id::new("ghpv_3d_context_menu"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(172.0);
                    if let Some(id) = hit_id {
                        let (title, flip_act, main_pos, inherit_mat) = self
                            .engine
                            .current()
                            .map(|tab| {
                                if let Some(mc) = tab.doc.find_main(id) {
                                    let loc = tab.doc.assemblies.iter().enumerate().find_map(
                                        |(ai, ap)| {
                                            ap.main_chain
                                                .iter()
                                                .position(|m| m.id == id)
                                                .map(|mi| (ai, mi, mc.kind.end_diameter_mm()))
                                        },
                                    );
                                    let flip = flip_main_component_action(mc);
                                    (mc.name.clone(), flip, loc, mc.material.clone())
                                } else if let Some(att) = tab.doc.find_attachment(id) {
                                    (att.name.clone(), None, None, att.material.clone())
                                } else {
                                    ("选中构件".to_string(), None, None, "Q345R".to_string())
                                }
                            })
                            .unwrap_or_else(|| {
                                ("选中构件".to_string(), None, None, "Q345R".to_string())
                            });

                        ui.label(
                            egui::RichText::new(title)
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        ui.separator();
                        if self.review.review_mode_active && ui.button("添加审图批注...").clicked()
                        {
                            open_review_note = true;
                            close_menu = true;
                        }
                        if ui.button("编辑详细参数...").clicked() {
                            open_edit = true;
                            close_menu = true;
                        }
                        if let Some((_, _, di)) = main_pos {
                            let mc_di = di.max(300.0);
                            ui.menu_button("在此构件上添加附属件", |ui| {
                                if let Some(dlg) =
                                    crate::ribbon::menu_bar::render_shared_attachment_submenu(
                                        self, ui, mc_di,
                                    )
                                {
                                    open_attach = Some((id, dlg));
                                    close_menu = true;
                                    ui.close();
                                }
                            });
                        }
                        if let Some((ai, mi, di)) = main_pos {
                            ui.menu_button("在此之前插入主构件 ▸", |ui| {
                                match render_insert_main_component_submenu(
                                    ui,
                                    ai,
                                    mi,
                                    di,
                                    &inherit_mat,
                                ) {
                                    Some(InsertBeforeAction::CylinderDialog(loc)) => {
                                        open_insert = Some(loc);
                                        close_menu = true;
                                        ui.close();
                                    }
                                    Some(InsertBeforeAction::Command(cmd)) => {
                                        pending_cmd = Some(*cmd);
                                        close_menu = true;
                                        ui.close();
                                    }
                                    None => {}
                                }
                            });
                        }
                        if ui.button("复制该构件").clicked() {
                            pending_cmd = Some(EngineCommand::DuplicateNode { node_id: id });
                            close_menu = true;
                        }
                        if let Some((flip_label, cmd)) = flip_act
                            && ui.button(flip_label).clicked()
                        {
                            pending_cmd = Some(cmd);
                            close_menu = true;
                        }
                        ui.separator();
                        if ui.button("缩放到选中构件").clicked() {
                            fit_selected = true;
                            close_menu = true;
                        }
                        if ui.button("隐藏此构件 (H)").clicked() {
                            if let Some(mut vis) = self.engine.current().and_then(|t| {
                                t.doc
                                    .find_main(id)
                                    .map(|m| m.visual)
                                    .or_else(|| t.doc.find_attachment(id).map(|a| a.visual))
                            }) {
                                vis.visible = false;
                                pending_cmd = Some(EngineCommand::SetPartVisual {
                                    node_id: id,
                                    visual: vis,
                                });
                            }
                            close_menu = true;
                        }
                        if ui.button("隔离显示此构件").clicked() {
                            pending_cmd = Some(EngineCommand::IsolatePart { node_id: id });
                            close_menu = true;
                        }
                        if ui.button("标记制造完工（变绿）").clicked() {
                            pending_cmd = Some(EngineCommand::SetMfgStage {
                                node_id: id,
                                stage: pv_model::MfgStage::Completed,
                            });
                            close_menu = true;
                        }
                        if ui.button("删除该构件 (Del)").clicked() {
                            pending_delete_id = Some(id);
                            close_menu = true;
                        }
                        ui.separator();
                    }
                    if ui.button("显示全部构件 (Shift+H)").clicked() {
                        pending_cmd = Some(EngineCommand::ShowAllParts);
                        close_menu = true;
                    }
                    if ui.button("缩放适配全机 (F)").clicked() {
                        fit_view = true;
                        close_menu = true;
                    }
                });
            });

        let allow_esc = self.dialogs.pending_export_action.is_none()
            && self.dialogs.pending_delete_action.is_none()
            && self.dialogs.pending_close_action.is_none()
            && !self.dialogs.show_about_dialog
            && !self.dialogs.show_palette;
        if ctx.input_mut(|i| {
            (allow_esc && i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                || (i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area_resp.response.rect.contains(p)))
        }) {
            close_menu = true;
        }

        if close_menu {
            self.ui.viewport_context_menu = None;
        }
        if open_review_note {
            self.ui.show_inspector_panel = true;
            self.ui.inspector_tab = crate::inspector_panel::InspectorTab::NotesCheckpoints;
            self.engine.status_message =
                "请在右侧「审图批注与快照」输入针对该构件的审图意见".to_string();
        }
        if let Some(cmd) = pending_cmd {
            let is_mut = matches!(
                cmd,
                EngineCommand::DuplicateNode { .. }
                    | EngineCommand::FlipEllipticalHead { .. }
                    | EngineCommand::UpdateMainComponent { .. }
                    | EngineCommand::InsertMainComponent { .. }
            );
            if !is_mut || self.can_mutate_geometry("右键修改构件") {
                self.dispatch_core_command(cmd);
            }
        }
        if let Some(del_id) = pending_delete_id
            && self.can_mutate_geometry("删除构件")
        {
            self.request_delete_node(del_id);
        }
        if fit_selected {
            self.engine.fit_selected_node();
        } else if fit_view {
            self.engine.fit_current_view();
        }
        if let Some((parent_id, dlg)) = open_attach {
            if let Some(tab) = self.engine.current_mut() {
                tab.selected_node = Some(parent_id);
            }
            self.open_new_dialog(dlg);
        } else if let Some((ai, mi, di)) = open_insert {
            self.open_new_dialog(ActiveDialog::new_cylinder_insert_before(di, ai, mi));
        } else if open_edit {
            self.open_edit_dialog_for_selected();
        }
    }

    /// 渲染未保存修改关闭标签/退出软件的二次确认保护弹窗
    pub(crate) fn show_pending_close_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.dialogs.pending_close_action else {
            return;
        };
        #[derive(Clone, Copy)]
        enum CloseModalBtn {
            None,
            SaveAndProceed,
            DiscardAndProceed,
            Cancel,
        }
        let mut keep_dialog = true;
        let mut clear_action = false;
        let title_str = match action {
            PendingCloseAction::CloseTab(_) => "关闭未保存文档确认",
            PendingCloseAction::ExitApp => "退出软件 — 未保存文档确认",
        };
        let doc_title = match action {
            PendingCloseAction::CloseTab(idx) => self
                .engine
                .tabs
                .get(idx)
                .map(|t| t.doc.title.clone())
                .unwrap_or_else(|| "当前文档".to_string()),
            PendingCloseAction::ExitApp => String::new(),
        };
        let dirty_titles: Vec<String> = match action {
            PendingCloseAction::CloseTab(_) => Vec::new(),
            PendingCloseAction::ExitApp => self
                .engine
                .tabs
                .iter()
                .filter(|t| t.doc.dirty)
                .map(|t| format!("• {}", t.doc.title))
                .collect(),
        };
        let footer_btn = crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_pending_close",
            title_str,
            [450.0, 210.0],
            &mut keep_dialog,
            |ui| match action {
                PendingCloseAction::CloseTab(_) => {
                    ui.label(
                        egui::RichText::new(format!(
                            "文档「{doc_title}」存在尚未保存的修改，直接关闭将丢失本次编辑内容。"
                        ))
                        .size(12.5),
                    );
                }
                PendingCloseAction::ExitApp => {
                    ui.label(
                        egui::RichText::new("以下文档存在尚未保存的修改，是否确定退出软件？")
                            .size(12.5),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(78.0)
                        .show(ui, |ui| {
                            for line in &dirty_titles {
                                ui.label(
                                    egui::RichText::new(line)
                                        .size(11.5)
                                        .color(theme::ACCENT_DARK),
                                );
                            }
                        });
                }
            },
            |ui| {
                let mut picked = CloseModalBtn::None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        picked = CloseModalBtn::Cancel;
                    }
                    let discard_lbl = match action {
                        PendingCloseAction::CloseTab(_) => "放弃更改并关闭",
                        PendingCloseAction::ExitApp => "放弃更改并退出",
                    };
                    if ui.button(discard_lbl).clicked() {
                        picked = CloseModalBtn::DiscardAndProceed;
                    }
                    let save_lbl = match action {
                        PendingCloseAction::CloseTab(_) => "保存并关闭",
                        PendingCloseAction::ExitApp => "逐个保存并退出",
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(save_lbl).color(egui::Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        picked = CloseModalBtn::SaveAndProceed;
                    }
                });
                picked
            },
        );
        match footer_btn.unwrap_or(CloseModalBtn::None) {
            CloseModalBtn::SaveAndProceed => {
                match action {
                    PendingCloseAction::CloseTab(idx) => {
                        self.engine.active_tab = idx.min(self.engine.tabs.len().saturating_sub(1));
                        if self.quick_save_current_document(ctx) {
                            self.clear_document_dialogs_and_rollback();
                            self.engine.close_tab(idx);
                            self.ui.viewport_context_menu = None;
                        } else {
                            self.dialogs.pending_after_save_close =
                                Some(PendingCloseAction::CloseTab(idx));
                        }
                    }
                    PendingCloseAction::ExitApp => {
                        self.begin_save_all_dirty_and_exit(ctx);
                    }
                }
                clear_action = true;
            }
            CloseModalBtn::DiscardAndProceed => {
                match action {
                    PendingCloseAction::CloseTab(idx) => {
                        self.clear_document_dialogs_and_rollback();
                        self.engine.close_tab(idx);
                        self.ui.viewport_context_menu = None;
                    }
                    PendingCloseAction::ExitApp => {
                        self.dialogs.allow_force_exit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                clear_action = true;
            }
            CloseModalBtn::Cancel => clear_action = true,
            CloseModalBtn::None => {}
        }
        let esc_close = self.dialogs.pending_export_action.is_none()
            && self.dialogs.pending_delete_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !keep_dialog || clear_action || esc_close {
            self.dialogs.pending_close_action = None;
        }
    }

    /// 渲染「关于 PVStudio / 软件说明」弹窗
    pub(crate) fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.dialogs.show_about_dialog {
            return;
        }
        let mut open = self.dialogs.show_about_dialog;
        let version = env!("CARGO_PKG_VERSION");
        let close_btn = crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_about",
            &format!("关于 PVStudio v{version} — 软件说明"),
            [560.0, 440.0],
            &mut open,
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("PVStudio v{version}"))
                            .size(18.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(
                        egui::RichText::new("压力容器三维参数化与数字化交付平台")
                            .size(12.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
                ui.label(
                    egui::RichText::new(
                        "版权所有 © 2026 PVStudio Software. 保留所有权利。（专有商业许可）",
                    )
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
                );
                ui.separator();

                ui.label(
                    egui::RichText::new("一、核心功能模块")
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                for line in [
                    "• 三维参数化建模：筒体、封头、锥壳、设备法兰、接管人孔、鞍座/裙座/支腿、换热器管束（2 万管 GPU 实例化渲染）与梯子平台",
                    "• 2D 工程图、独立部件图与制造排板：自动图幅/比例、主视图、17 类节点放大图、4 类独立部件图集（管板/支座裙座/法兰人孔/筒节封头）、环纵焊缝错缝排板与马鞍开孔展开实时矢量预览，支持 DXF 及原生二进制 AutoCAD 2018 (.dwg) 导出",
                    "• 工程校核与特种防腐：GB/T 150-2024 强度初算、TSG 21 划类、开孔等面积补强与工业特种防腐内衬门禁",
                    "• 报价与制造协同：14 列精细报价、标准化三视图 BOM、CAPP 工艺过程卡、STEP AP214 / FEA / PDMS / 离线 HTML 交付包与双轨插件扩展",
                ] {
                    ui.label(egui::RichText::new(line).size(11.5));
                }

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("二、常用操作与快捷键")
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.label(
                    egui::RichText::new(
                        "鼠标：左键旋转 | 右键上下拖/滚轮缩放 | 中键或 Shift+左键平移 | 单击拾取 | 双击编辑参数\n触摸板：双指捏合缩放 | 双指滑旋转（或 Option+双指）| Shift+双指平移 | Cmd/Ctrl+双指缩放\n快捷键：S 命令面板 | F 适配全机 | X 透视 | W 车间模式 | ⌘/Ctrl+Z/Y 撤销重做 | ⌘/Ctrl+S、Shift+S、O 原生保存打开",
                    )
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
                );

                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(egui::Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(egui::CornerRadius::same(2))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                "工程免责声明：本软件生成的强度计算书、报价测算与 2D 排板图供前期方案设计与成本估算参考；正式压力容器设计及制造须由具备相应特种设备设计资质的单位依据现行国家标准及法定审图程序复核签章。",
                            )
                            .size(10.8)
                            .color(theme::TEXT_MUTED),
                        );
                    });
            },
            |ui| {
                let mut closed = false;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "构建版本 v{version} · 纯 Rust 原生 CAD 渲染引擎"
                        ))
                        .size(10.8)
                        .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("关闭").color(egui::Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            closed = true;
                        }
                    });
                });
                closed
            },
        );
        let esc_close = self.dialogs.pending_export_action.is_none()
            && self.dialogs.pending_delete_action.is_none()
            && self.dialogs.pending_close_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if close_btn == Some(true) || esc_close {
            open = false;
        }
        self.dialogs.show_about_dialog = open;
    }

    /// 渲染破坏性删除二次确认弹窗（含附属件的主构件 / 非空装配点）
    pub(crate) fn show_pending_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.dialogs.pending_delete_action.clone() else {
            return;
        };
        #[derive(Clone, Copy)]
        enum DeleteBtn {
            None,
            Confirm,
            Cancel,
        }
        let mut keep_dialog = true;
        let mut clear_action = false;
        let mut confirm_cmd: Option<EngineCommand> = None;

        let footer_btn = crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_pending_delete",
            "确认删除构件",
            [420.0, 175.0],
            &mut keep_dialog,
            |ui| {
                let msg = match &action {
                    PendingDeleteAction::Node {
                        name, child_count, ..
                    } => format!(
                        "主构件「{name}」下挂有 {child_count} 个附属件，删除后将一并移除（可按 ⌘/Ctrl+Z 撤销）。是否继续？"
                    ),
                    PendingDeleteAction::AssemblyPoint {
                        name, part_count, ..
                    } => format!(
                        "装配点「{name}」包含 {part_count} 个主构件及其附属件，删除后将整体移除（可按 ⌘/Ctrl+Z 撤销）。是否继续？"
                    ),
                };
                ui.label(egui::RichText::new(msg).size(12.2));
            },
            |ui| {
                let mut picked = DeleteBtn::None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        picked = DeleteBtn::Cancel;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("确认删除")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(egui::Color32::from_rgb(198, 38, 38)),
                        )
                        .clicked()
                    {
                        picked = DeleteBtn::Confirm;
                    }
                });
                picked
            },
        );

        match footer_btn.unwrap_or(DeleteBtn::None) {
            DeleteBtn::Confirm => {
                confirm_cmd = Some(match &action {
                    PendingDeleteAction::Node { node_id, .. } => {
                        EngineCommand::DeleteNode { node_id: *node_id }
                    }
                    PendingDeleteAction::AssemblyPoint { index, .. } => {
                        EngineCommand::DeleteAssemblyPoint {
                            assembly_index: *index,
                        }
                    }
                });
                clear_action = true;
            }
            DeleteBtn::Cancel => clear_action = true,
            DeleteBtn::None => {}
        }

        let esc_close = self.dialogs.pending_export_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !keep_dialog || clear_action || esc_close {
            self.dialogs.pending_delete_action = None;
        }
        if let Some(cmd) = confirm_cmd
            && self.dispatch_core_command(cmd)
            && !self
                .engine
                .status_message
                .contains(pv_engine::SHORTCUT_UNDO)
        {
            self.engine
                .status_message
                .push_str(&format!("（{} 可撤销）", pv_engine::SHORTCUT_UNDO));
        }
    }

    /// 渲染全局文件导出二次确认弹窗（展示导出项、可编辑目标路径与覆盖提醒）
    pub(crate) fn show_pending_export_modal(&mut self, ctx: &egui::Context) {
        let Some(mut action) = self.dialogs.pending_export_action.take() else {
            return;
        };
        #[derive(Clone, Copy)]
        enum ExportConfirmBtn {
            None,
            Confirm,
            Cancel,
        }
        let mut keep_dialog = true;
        let (label, has_extra) = match &action {
            PendingExportAction::EngineCommand {
                label, extra_path, ..
            } => (label.clone(), extra_path.is_some()),
            PendingExportAction::TextFile { label, .. } => (label.clone(), false),
        };
        let modal_h = if has_extra { 250.0 } else { 215.0 };
        let target_has_path = std::cell::Cell::new(false);
        let footer_btn = crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_pending_export",
            "确认导出文件",
            [540.0, modal_h],
            &mut keep_dialog,
            |ui| {
                ui.label(
                    egui::RichText::new(format!("即将导出：{label}"))
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.add_space(6.0);
                let (target_ref, extra_ref): (&mut String, Option<&mut String>) = match &mut action
                {
                    PendingExportAction::EngineCommand {
                        target_path,
                        extra_path,
                        ..
                    } => (target_path, extra_path.as_mut()),
                    PendingExportAction::TextFile { target_path, .. } => (target_path, None),
                };
                ui.horizontal(|ui| {
                    ui.label("目标路径:");
                    ui.add(
                        egui::TextEdit::singleline(target_ref)
                            .desired_width((ui.available_width() - 8.0).max(200.0)),
                    );
                });
                let target_exists = !target_ref.trim().is_empty()
                    && std::path::Path::new(target_ref.trim()).exists();
                target_has_path.set(!target_ref.trim().is_empty());
                let mut extra_exists = false;
                if let Some(extra) = extra_ref {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("配套载荷表:");
                        ui.add(
                            egui::TextEdit::singleline(extra)
                                .desired_width((ui.available_width() - 8.0).max(200.0)),
                        );
                    });
                    extra_exists =
                        !extra.trim().is_empty() && std::path::Path::new(extra.trim()).exists();
                }
                if target_exists || extra_exists {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("⚠ 目标路径已存在，确认导出将覆盖原有文件。")
                            .size(11.5)
                            .color(egui::Color32::from_rgb(186, 102, 16)),
                    );
                }
            },
            |ui| {
                let can_confirm = target_has_path.get();
                let mut picked = ExportConfirmBtn::None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        picked = ExportConfirmBtn::Cancel;
                    }
                    if ui
                        .add_enabled(
                            can_confirm,
                            egui::Button::new(
                                egui::RichText::new("确认导出")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        picked = ExportConfirmBtn::Confirm;
                    }
                });
                picked
            },
        );

        let esc_close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        match footer_btn.unwrap_or(ExportConfirmBtn::None) {
            ExportConfirmBtn::Confirm => {
                self.execute_confirmed_export(action);
            }
            ExportConfirmBtn::Cancel => {
                self.engine.status_message = format!("已取消导出：{label}");
            }
            ExportConfirmBtn::None => {
                if !keep_dialog || esc_close {
                    self.engine.status_message = format!("已取消导出：{label}");
                } else {
                    self.dialogs.pending_export_action = Some(action);
                }
            }
        }
    }

    fn execute_confirmed_export(&mut self, action: PendingExportAction) {
        match action {
            PendingExportAction::EngineCommand {
                target_path,
                extra_path,
                mut command,
                ..
            } => {
                let clean_target = target_path.trim().to_string();
                let clean_extra = extra_path.map(|s| s.trim().to_string());
                let is_dir_cmd = matches!(
                    *command,
                    ExportCommand::ExportPartDrawings { .. }
                        | ExportCommand::ExportDeliveryBundle { .. }
                );
                let p = std::path::Path::new(&clean_target);
                if is_dir_cmd {
                    let _ = std::fs::create_dir_all(p);
                    self.io.last_export_dir = Some(p.to_path_buf());
                } else if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                    self.io.last_export_dir = Some(parent.to_path_buf());
                }
                if let Some(ref ep) = clean_extra
                    && let Some(parent) = std::path::Path::new(ep).parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                pv_engine::apply_export_command_target(&mut command, clean_target, clean_extra);
                if let Some(tab_snap) = self.engine.current().cloned() {
                    let kind = match &*command {
                        ExportCommand::ExportStep { .. } => {
                            crate::background_tasks::TaskKind::StepExport
                        }
                        ExportCommand::ExportDxf { .. }
                        | ExportCommand::ExportFabricationDxf { .. }
                        | ExportCommand::ExportVisibleProjectionDxf { .. }
                        | ExportCommand::ExportHlrIsometricDxf { .. } => {
                            crate::background_tasks::TaskKind::DxfExport
                        }
                        ExportCommand::ExportDwg { .. }
                        | ExportCommand::ExportPartDrawings { .. } => {
                            crate::background_tasks::TaskKind::DwgExport
                        }
                        _ => crate::background_tasks::TaskKind::PackageExport,
                    };
                    let uid = tab_snap.tab_uid;
                    let rev = tab_snap.scene.revision;
                    let cmd_box = command;
                    let job_label = kind.display_name().to_string();
                    self.io.bg_pipeline.spawn_job(
                        kind,
                        uid,
                        rev,
                        job_label.clone(),
                        Box::new(move |token, progress| {
                            if token.is_cancelled() {
                                return Err(format!("{job_label} 已取消"));
                            }
                            progress.set_pct(20);
                            let res =
                                pv_engine::PvEngine::run_export_on_tab_snapshot(tab_snap, *cmd_box);
                            if token.is_cancelled() {
                                return Err(format!("{job_label} 已取消"));
                            }
                            progress.set_pct(100);
                            res
                        }),
                    );
                    self.engine.status_message = format!(
                        "已在后台启动{}（可继续建模或点击状态栏取消）",
                        kind.display_name()
                    );
                } else {
                    self.engine.dispatch_export(*command);
                }
            }
            PendingExportAction::TextFile {
                target_path,
                content,
                ..
            } => {
                let clean_target = target_path.trim().to_string();
                if let Some(parent) = std::path::Path::new(&clean_target).parent()
                    && !parent.as_os_str().is_empty()
                {
                    self.io.last_export_dir = Some(parent.to_path_buf());
                }
                self.engine.status_message =
                    crate::project_dialogs::write_utf8_csv(&clean_target, &content);
            }
        }
    }

    /// 渲染右下角非阻塞分级提示 Toast（错误/告警持续 5 秒，避免在窄状态栏被截断忽略）
    pub(crate) fn show_status_toast(&mut self, ctx: &egui::Context) {
        let Some((msg, is_error, created_at)) = self.ui.status_toast.clone() else {
            return;
        };
        if created_at.elapsed().as_secs_f32() >= 5.0 {
            self.ui.status_toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let (bg, border, fg, tag) = if is_error {
            (
                egui::Color32::from_rgb(255, 242, 242),
                egui::Color32::from_rgb(214, 72, 72),
                egui::Color32::from_rgb(176, 28, 28),
                "错误",
            )
        } else {
            (
                egui::Color32::from_rgb(255, 249, 234),
                egui::Color32::from_rgb(218, 152, 42),
                egui::Color32::from_rgb(154, 86, 12),
                "提示",
            )
        };
        let mut dismiss = false;
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("pvstudio_status_toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -34.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(bg)
                    .stroke(egui::Stroke::new(1.0, border))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("[{tag}]"))
                                    .size(11.5)
                                    .strong()
                                    .color(fg),
                            );
                            ui.label(
                                egui::RichText::new(&msg)
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if ui.small_button("×").clicked() {
                                dismiss = true;
                            }
                        });
                    });
            });
        if dismiss {
            self.ui.status_toast = None;
        }
    }

    /// 票4 T4-A：渲染独立「新增装配点」浮窗（立/卧/斜姿态 + 相对活跃装配点偏移，杜绝硬编码首装配点串位）
    pub(crate) fn show_new_assembly_point_modal(&mut self, ctx: &egui::Context) {
        let state_id = egui::Id::NULL.with("pv_new_ap_modal_state");
        let Some(mut state) = ctx.data_mut(|d| d.get_temp::<NewAssemblyPointModal>(state_id))
        else {
            return;
        };
        if !state.open {
            return;
        }

        let mut keep_dialog = true;
        let mut confirm_cmd: Option<EngineCommand> = None;
        let mut cancelled = false;
        let mut should_add = false;

        let target_origin = state.resolved_origin_mm();
        crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_new_assembly_point",
            "新增装配点",
            [450.0, 290.0],
            &mut keep_dialog,
            |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "基准参照：{}（{:.0}, {:.0}, {:.0}）mm",
                        state.base_label,
                        state.base_origin_mm[0],
                        state.base_origin_mm[1],
                        state.base_origin_mm[2],
                    ))
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("设备姿态:");
                    ui.radio_value(
                        &mut state.orientation_mode,
                        crate::dialogs::ApOrientationMode::Vertical,
                        "立式 (+Z)",
                    );
                    ui.radio_value(
                        &mut state.orientation_mode,
                        crate::dialogs::ApOrientationMode::Horizontal,
                        "卧式 (+X)",
                    );
                    ui.radio_value(
                        &mut state.orientation_mode,
                        crate::dialogs::ApOrientationMode::Tilted,
                        "斜式 (倾角)",
                    );
                });
                if state.orientation_mode == crate::dialogs::ApOrientationMode::Tilted {
                    ui.horizontal(|ui| {
                        ui.label("方位角 (°):");
                        ui.add(egui::DragValue::new(&mut state.yaw_deg).speed(1.0));
                        ui.add_space(10.0);
                        ui.label("仰角 (°):");
                        ui.add(
                            egui::DragValue::new(&mut state.pitch_deg)
                                .range(-89.0..=89.0)
                                .speed(1.0),
                        );
                    });
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("相对基准装配点坐标偏移 (mm)")
                        .size(11.5)
                        .strong(),
                );
                ui.horizontal(|ui| {
                    ui.label("ΔX:");
                    ui.add(egui::DragValue::new(&mut state.delta_mm[0]).speed(25.0));
                    ui.label("ΔY:");
                    ui.add(egui::DragValue::new(&mut state.delta_mm[1]).speed(25.0));
                    ui.label("ΔZ:");
                    ui.add(egui::DragValue::new(&mut state.delta_mm[2]).speed(25.0));
                });
                ui.add_space(4.0);
                let live_origin = state.resolved_origin_mm();
                ui.label(
                    egui::RichText::new(format!(
                        "新装配点世界坐标：({:.0}, {:.0}, {:.0}) mm",
                        live_origin[0], live_origin[1], live_origin[2],
                    ))
                    .size(11.0)
                    .color(theme::ACCENT_DARK),
                );
            },
            |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        cancelled = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("确认新增").color(egui::Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        should_add = true;
                    }
                });
            },
        );

        let esc_close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if should_add {
            let orientation = match state.orientation_mode {
                crate::dialogs::ApOrientationMode::Vertical => pv_model::Orientation::Vertical,
                crate::dialogs::ApOrientationMode::Horizontal => pv_model::Orientation::Horizontal,
                crate::dialogs::ApOrientationMode::Tilted => pv_model::Orientation::Tilted {
                    yaw_deg: state.yaw_deg,
                    pitch_deg: state.pitch_deg,
                },
            };
            confirm_cmd = Some(EngineCommand::AddAssemblyPoint {
                orientation,
                origin_mm: target_origin,
            });
            state.open = false;
        } else if !keep_dialog || cancelled || esc_close {
            state.open = false;
        }

        ctx.data_mut(|d| {
            if state.open {
                d.insert_temp(state_id, state);
            } else {
                d.remove::<NewAssemblyPointModal>(state_id);
            }
        });

        if let Some(cmd) = confirm_cmd
            && self.can_mutate_geometry("新增装配点")
        {
            self.dispatch_core_command(cmd);
            if let Some(new_idx) = self
                .engine
                .current()
                .and_then(|t| t.doc.assemblies.len().checked_sub(1))
            {
                self.ui.selected_assembly_idx = Some(new_idx);
            }
        }
    }

    /// 票4 T4-A：渲染独立可读的「快捷键与触控手势速查」窗口（不再把大段文本塞进底部单行状态栏）
    pub(crate) fn show_shortcuts_cheatsheet_modal(&mut self, ctx: &egui::Context) {
        let open_id = egui::Id::NULL.with("pv_shortcuts_cheatsheet_open");
        let open = ctx
            .data_mut(|d| d.get_temp::<bool>(open_id))
            .unwrap_or(false);
        if !open {
            return;
        }

        let mut keep_dialog = true;
        let close_btn = crate::dialog_helpers::cad_modal_dialog(
            ctx,
            "pv_overlay_shortcuts_cheatsheet",
            "快捷键与触控手势速查",
            [560.0, 440.0],
            &mut keep_dialog,
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let cmd_key = if cfg!(target_os = "macos") {
                            "⌘"
                        } else {
                            "Ctrl"
                        };
                        let sections: [(&str, &[(&str, &str)]); 4] = [
                            (
                                "3D 视口导航（鼠标 / 精密触摸板）",
                                &[
                                    ("左键拖动", "三维旋转视角（Orbit）"),
                                    ("右键上下拖 / 滚轮", "以指针为中心无级缩放"),
                                    ("中键 / Shift + 左键", "视口平面平移（Pan）"),
                                    ("双指捏合 / 双指滑动", "触摸板缩放与旋转（Shift+双指平移）"),
                                    ("单击 / 双击模型", "拾取高亮联动左树 / 双击弹出参数框"),
                                ],
                            ),
                            (
                                "常用视图与显示快捷键",
                                &[
                                    ("F", "缩放适配整机模型到视口中央"),
                                    ("Home", "复位为经典等轴测并适配全机"),
                                    ("X / W", "主壳体半透明透视 / 切换车间报工看板模式"),
                                    ("H / Shift+H", "隐藏当前选中构件 / 恢复全部构件显示"),
                                    ("Esc", "退出两点表面测距或取消当前右键菜单"),
                                ],
                            ),
                            (
                                "命令与建模编辑",
                                &[
                                    ("S", "打开全局模糊搜索命令面板"),
                                    ("Delete / Backspace", "删除当前选中构件（含确认保护）"),
                                    (
                                        "Z / Y 搭配修饰键",
                                        "撤销 / 重做建模步骤（支持事务批量回滚）",
                                    ),
                                ],
                            ),
                            (
                                "文件与标准视图",
                                &[
                                    ("New / Open / Save", "新建、打开 .pvdoc/.ghpv、保存与另存为"),
                                    (
                                        "数字键 1 ~ 7 搭配修饰键",
                                        "正/背/左/右/俯/仰/等轴测标准工程视角",
                                    ),
                                ],
                            ),
                        ];
                        for (idx, (header, rows)) in sections.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            ui.label(
                                egui::RichText::new(*header)
                                    .size(12.2)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.add_space(2.0);
                            egui::Grid::new(("pv_shortcuts_grid", idx))
                                .num_columns(2)
                                .spacing([14.0, 4.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    for (key, desc) in *rows {
                                        let formatted = if *key == "Z / Y 搭配修饰键" {
                                            format!("{cmd_key}+Z / {cmd_key}+Shift+Z (或 Y)")
                                        } else if *key == "New / Open / Save" {
                                            format!("{cmd_key}+N / {cmd_key}+O / {cmd_key}+S")
                                        } else if *key == "数字键 1 ~ 7 搭配修饰键" {
                                            format!("{cmd_key}+1 ~ {cmd_key}+7")
                                        } else {
                                            (*key).to_string()
                                        };
                                        ui.label(
                                            egui::RichText::new(formatted)
                                                .size(11.5)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            egui::RichText::new(*desc)
                                                .size(11.5)
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                        ui.end_row();
                                    }
                                });
                        }
                    });
            },
            |ui| {
                let mut clicked = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("关闭").color(egui::Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        clicked = true;
                    }
                });
                clicked
            },
        );

        let esc_close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !keep_dialog || close_btn == Some(true) || esc_close {
            ctx.data_mut(|d| d.remove::<bool>(open_id));
        }
    }
}

/// 票4 T4-A：独立「新增装配点」弹窗临时表单状态（存于 egui TempData，免改 app_state.rs）
#[derive(Debug, Clone)]
struct NewAssemblyPointModal {
    open: bool,
    base_label: String,
    base_origin_mm: [f64; 3],
    orientation_mode: crate::dialogs::ApOrientationMode,
    yaw_deg: f64,
    pitch_deg: f64,
    delta_mm: [f64; 3],
}

impl NewAssemblyPointModal {
    fn resolved_origin_mm(&self) -> [f64; 3] {
        [
            self.base_origin_mm[0] + self.delta_mm[0],
            self.base_origin_mm[1] + self.delta_mm[1],
            self.base_origin_mm[2] + self.delta_mm[2],
        ]
    }
}

/// 打开「新增装配点」配置窗口（按当前活跃装配点初始化基准坐标与默认 Y+2600mm 偏移）
pub(crate) fn open_new_assembly_point_modal(app: &PvStudioApp, ctx: &egui::Context) {
    let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
    let (base_label, base_origin_mm, orientation_mode, yaw_deg, pitch_deg) = app
        .engine
        .current()
        .and_then(|t| t.doc.assemblies.get(ap_idx))
        .map(|ap| {
            let (mode, yaw, pitch) =
                crate::dialogs::ApOrientationMode::from_orientation(ap.orientation);
            (ap.name.clone(), ap.origin_mm, mode, yaw, pitch)
        })
        .unwrap_or_else(|| {
            (
                "坐标系原点".to_string(),
                [0.0, 0.0, 0.0],
                crate::dialogs::ApOrientationMode::Vertical,
                0.0,
                90.0,
            )
        });
    let state = NewAssemblyPointModal {
        open: true,
        base_label,
        base_origin_mm,
        orientation_mode,
        yaw_deg,
        pitch_deg,
        delta_mm: if app
            .engine
            .current()
            .is_some_and(|t| t.doc.assemblies.is_empty())
        {
            [0.0, 0.0, 0.0]
        } else {
            [0.0, 2600.0, 0.0]
        },
    };
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::NULL.with("pv_new_ap_modal_state"), state);
    });
}

/// 打开独立可读的「快捷键与手势速查」窗口
pub(crate) fn open_shortcuts_cheatsheet_modal(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::NULL.with("pv_shortcuts_cheatsheet_open"), true);
    });
}

/// 票4 T4-A：「在此之前插入主构件 ▸」子菜单返回动作
pub(crate) enum InsertBeforeAction {
    CylinderDialog((usize, usize, f64)),
    Command(Box<EngineCommand>),
}

/// 票4 T4-A：3D 右键与左树共用的「在此之前插入主构件 ▸」子菜单（覆盖 8 大类主构件）
pub(crate) fn render_insert_main_component_submenu(
    ui: &mut egui::Ui,
    ap_idx: usize,
    insert_index: usize,
    ref_di_mm: f64,
    inherit_material: &str,
) -> Option<InsertBeforeAction> {
    let di = ref_di_mm.max(300.0);
    let mat = if inherit_material.trim().is_empty() {
        "Q345R".to_string()
    } else {
        inherit_material.to_string()
    };

    if ui.button("筒体...（自定义参数）").clicked() {
        return Some(InsertBeforeAction::CylinderDialog((
            ap_idx,
            insert_index,
            di,
        )));
    }
    ui.separator();

    let insert_cmd =
        |name: &str, material: String, kind: pv_model::MainComponentKind, rgb: (u8, u8, u8)| {
            InsertBeforeAction::Command(Box::new(EngineCommand::InsertMainComponent {
                assembly_index: ap_idx,
                insert_index,
                name: name.to_string(),
                material,
                kind,
                visual: pv_model::PartVisual::rgba(rgb.0, rgb.1, rgb.2, 220),
            }))
        };

    if ui.button("椭圆封头（左/下封头）").clicked() {
        return Some(insert_cmd(
            "椭圆封头",
            mat,
            pv_model::MainComponentKind::EllipticalHead {
                inner_diameter_mm: di,
                thickness_mm: 12.0,
                blank_thickness_mm: 12.0,
                min_formed_thickness_mm: 10.2,
                straight_flange_mm: 25.0,
                flipped: true,
                standard: "GB/T 25198-2023".to_string(),
            },
            (92, 168, 220),
        ));
    }
    if ui.button("椭圆封头（右/上封头）").clicked() {
        return Some(insert_cmd(
            "椭圆封头",
            mat,
            pv_model::MainComponentKind::EllipticalHead {
                inner_diameter_mm: di,
                thickness_mm: 12.0,
                blank_thickness_mm: 12.0,
                min_formed_thickness_mm: 10.2,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            (92, 168, 220),
        ));
    }
    if ui.button("锥壳（变径段）").clicked() {
        return Some(insert_cmd(
            "锥壳",
            mat,
            pv_model::MainComponentKind::Cone {
                d1_mm: di,
                d2_mm: (di * 0.7).max(250.0),
                thickness_mm: 12.0,
                length_mm: 600.0,
            },
            (108, 178, 206),
        ));
    }
    if ui.button("设备法兰").clicked() {
        return Some(insert_cmd(
            "设备法兰",
            mat,
            pv_model::MainComponentKind::EquipmentFlange {
                inner_diameter_mm: di,
                outer_diameter_mm: di + 160.0,
                height_mm: 95.0,
                bolt_count: ((di / 45.0).round().max(12.0) as u32 + 3) & !3,
                facing: "MFM".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            },
            (188, 152, 76),
        ));
    }
    if ui.button("垫片").clicked() {
        return Some(insert_cmd(
            "垫片",
            "金属缠绕垫".to_string(),
            pv_model::MainComponentKind::Gasket {
                inner_diameter_mm: di,
                outer_diameter_mm: di + 80.0,
                thickness_mm: 4.5,
                radial_expand_mm: 0.0,
            },
            (72, 186, 128),
        ));
    }
    if ui.button("固定管板").clicked() {
        return Some(insert_cmd(
            "固定管板",
            "16MnIII".to_string(),
            pv_model::MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: 65.0,
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            (218, 168, 86),
        ));
    }
    if ui.button("波纹膨胀节").clicked() {
        return Some(insert_cmd(
            "波纹膨胀节",
            "S30408".to_string(),
            pv_model::MainComponentKind::ExpansionJoint {
                inner_diameter_mm: di,
                thickness_mm: 10.0,
                length_mm: 650.0,
                wave_count: 4,
                wave_height_mm: 55.0,
                wave_pitch_mm: 70.0,
                ply_count: 2,
                standard: "GB/T 16749-2018".to_string(),
            },
            (168, 152, 206),
        ));
    }
    if ui.button("平盖封头").clicked() {
        return Some(insert_cmd(
            "平盖封头",
            mat,
            pv_model::MainComponentKind::FlatCover {
                outer_diameter_mm: di + 120.0,
                thickness_mm: (di * 0.025).clamp(16.0, 120.0).round(),
            },
            (142, 164, 186),
        ));
    }
    None
}

/// 票4 T4-A：3D 右键与左树共用的主构件方向翻转命令（覆盖椭圆/球碟封头、设备法兰与锥壳两端对调）
pub(crate) fn flip_main_component_action(
    mc: &pv_model::MainComponent,
) -> Option<(&'static str, EngineCommand)> {
    match &mc.kind {
        pv_model::MainComponentKind::EllipticalHead { .. } => Some((
            "翻转封头朝向",
            EngineCommand::FlipEllipticalHead { node_id: mc.id },
        )),
        pv_model::MainComponentKind::SphericalDishedHead { .. } => {
            mc.kind.with_flipped_head().map(|kind| {
                (
                    "翻转封头朝向",
                    EngineCommand::UpdateMainComponent {
                        node_id: mc.id,
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        kind,
                    },
                )
            })
        }
        pv_model::MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
        } => Some((
            "翻转法兰方向",
            EngineCommand::UpdateMainComponent {
                node_id: mc.id,
                name: mc.name.clone(),
                material: mc.material.clone(),
                kind: pv_model::MainComponentKind::EquipmentFlange {
                    inner_diameter_mm: *inner_diameter_mm,
                    outer_diameter_mm: *outer_diameter_mm,
                    height_mm: *height_mm,
                    bolt_count: *bolt_count,
                    facing: facing.clone(),
                    pn_mpa: *pn_mpa,
                    flipped: !*flipped,
                },
            },
        )),
        pv_model::MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } if (*d1_mm - *d2_mm).abs() > 1e-6 => Some((
            "翻转锥壳方向 (D1↔D2)",
            EngineCommand::UpdateMainComponent {
                node_id: mc.id,
                name: mc.name.clone(),
                material: mc.material.clone(),
                kind: pv_model::MainComponentKind::Cone {
                    d1_mm: *d2_mm,
                    d2_mm: *d1_mm,
                    thickness_mm: *thickness_mm,
                    length_mm: *length_mm,
                },
            },
        )),
        _ => None,
    }
}

/// 附属件对称 / 镜像复制模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttachmentMirrorMode {
    /// 周向 +180° 镜像
    CircumferentialOpposite,
    /// 轴向 `L - offset` 镜像
    AxialOpposite,
}

/// 票4 T4-A：派生附属件对称镜像副本（返回 `(新名称, 镜像后参数)`）
pub(crate) fn derive_mirrored_attachment(
    att: &pv_model::Attachment,
    parent_axial_len_mm: f64,
    mode: AttachmentMirrorMode,
) -> Option<(String, pv_model::AttachmentKind)> {
    use pv_model::AttachmentKind as AK;
    let mut kind = att.kind.clone();
    let flip_deg = |d: &mut f64| *d = (*d + 180.0).rem_euclid(360.0);
    let flip_ax = |ax: &mut f64| -> bool {
        if parent_axial_len_mm <= 1e-6 {
            return false;
        }
        *ax = (parent_axial_len_mm - *ax).max(0.0);
        true
    };

    let applied = match (&mut kind, mode) {
        (
            AK::Nozzle { angle_deg, .. }
            | AK::SightGlass { angle_deg, .. }
            | AK::NameplateAndGround { angle_deg, .. }
            | AK::LevelGauge { angle_deg, .. }
            | AK::Handhole { angle_deg, .. }
            | AK::InternalBaffleOrPipe { angle_deg, .. }
            | AK::SafetyReliefDevice { angle_deg, .. }
            | AK::BreatherAndArrestor { angle_deg, .. }
            | AK::DrainAndVentSet { angle_deg, .. }
            | AK::CustomPart { angle_deg, .. }
            | AK::Ladder { angle_deg, .. },
            AttachmentMirrorMode::CircumferentialOpposite,
        ) => {
            flip_deg(angle_deg);
            true
        }
        (
            AK::SupportLug {
                start_angle_deg, ..
            }
            | AK::SupportLeg {
                start_angle_deg, ..
            }
            | AK::LiftingLug {
                start_angle_deg, ..
            }
            | AK::Platform {
                start_angle_deg, ..
            }
            | AK::HelicalStrake {
                start_angle_deg, ..
            }
            | AK::BracketSupport {
                start_angle_deg, ..
            },
            AttachmentMirrorMode::CircumferentialOpposite,
        ) => {
            flip_deg(start_angle_deg);
            true
        }
        (AK::PreWeldClip { azimuths_deg, .. }, AttachmentMirrorMode::CircumferentialOpposite)
            if !azimuths_deg.is_empty() =>
        {
            for az in azimuths_deg {
                flip_deg(az);
            }
            true
        }
        (
            AK::Nozzle {
                axial_offset_mm, ..
            }
            | AK::Saddle {
                axial_offset_mm, ..
            }
            | AK::SupportLug {
                axial_offset_mm, ..
            }
            | AK::SupportLeg {
                axial_offset_mm, ..
            }
            | AK::LiftingLug {
                axial_offset_mm, ..
            }
            | AK::SightGlass {
                axial_offset_mm, ..
            }
            | AK::NameplateAndGround {
                axial_offset_mm, ..
            }
            | AK::LevelGauge {
                axial_offset_mm, ..
            }
            | AK::Handhole {
                axial_offset_mm, ..
            }
            | AK::InternalBaffleOrPipe {
                axial_offset_mm, ..
            }
            | AK::BracketSupport {
                axial_offset_mm, ..
            }
            | AK::SafetyReliefDevice {
                axial_offset_mm, ..
            }
            | AK::BreatherAndArrestor {
                axial_offset_mm, ..
            }
            | AK::DrainAndVentSet {
                axial_offset_mm, ..
            }
            | AK::CustomPart {
                axial_offset_mm, ..
            },
            AttachmentMirrorMode::AxialOpposite,
        ) => flip_ax(axial_offset_mm),
        _ => false,
    };

    if !applied {
        return None;
    }
    let suffix = match mode {
        AttachmentMirrorMode::CircumferentialOpposite => "_周向镜像",
        AttachmentMirrorMode::AxialOpposite => "_轴向镜像",
    };
    Some((format!("{}{}", att.name, suffix), kind))
}

#[cfg(test)]
mod t4a_overlay_tests {
    use super::*;

    #[test]
    fn flip_main_component_covers_cone_and_equipment_flange() {
        let flange = pv_model::MainComponent {
            id: 11,
            name: "设备法兰1".to_string(),
            material: "16MnIII".to_string(),
            kind: pv_model::MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1000.0,
                outer_diameter_mm: 1160.0,
                height_mm: 95.0,
                bolt_count: 24,
                facing: "MFM".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
            attachments: Vec::new(),
        };
        let flange_act = flip_main_component_action(&flange);
        assert!(flange_act.is_some(), "设备法兰应支持翻转方向");
        if let Some((lbl, cmd)) = flange_act {
            assert!(lbl.contains("翻转"));
            assert!(matches!(
                cmd,
                EngineCommand::UpdateMainComponent {
                    kind: pv_model::MainComponentKind::EquipmentFlange { flipped: true, .. },
                    ..
                }
            ));
        }

        let cone = pv_model::MainComponent {
            id: 12,
            name: "异径锥壳".to_string(),
            material: "Q345R".to_string(),
            kind: pv_model::MainComponentKind::Cone {
                d1_mm: 1200.0,
                d2_mm: 800.0,
                thickness_mm: 12.0,
                length_mm: 600.0,
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
            attachments: Vec::new(),
        };
        let cone_act = flip_main_component_action(&cone);
        assert!(cone_act.is_some(), "不等径锥壳应支持两端对调翻转");
        if let Some((_, cmd)) = cone_act {
            assert!(matches!(
                cmd,
                EngineCommand::UpdateMainComponent {
                    kind: pv_model::MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        ..
                    },
                    ..
                } if (d1_mm - 800.0).abs() < 1e-6 && (d2_mm - 1200.0).abs() < 1e-6
            ));
        }
    }

    #[test]
    fn mirror_attachment_supports_circumferential_and_axial() {
        let nozzle = pv_model::Attachment {
            id: 21,
            name: "N1".to_string(),
            material: "20#".to_string(),
            kind: pv_model::AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 750.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 400.0,
                angle_deg: 270.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: pv_model::NozzleFlangeSpec::default(),
            },
            density_kg_m3: 7850.0,
            visual: pv_model::PartVisual::default(),
            mfg: pv_model::MfgStatus::default(),
        };
        let circ = derive_mirrored_attachment(
            &nozzle,
            2000.0,
            AttachmentMirrorMode::CircumferentialOpposite,
        );
        assert!(circ.is_some(), "管口应支持周向+180°镜像");
        if let Some((circ_name, circ_kind)) = circ {
            assert!(circ_name.contains("周向镜像"));
            assert!(matches!(
                circ_kind,
                pv_model::AttachmentKind::Nozzle {
                    angle_deg,
                    axial_offset_mm,
                    ..
                } if (angle_deg - 90.0).abs() < 1e-6 && (axial_offset_mm - 400.0).abs() < 1e-6
            ));
        }

        let axial =
            derive_mirrored_attachment(&nozzle, 2000.0, AttachmentMirrorMode::AxialOpposite);
        assert!(axial.is_some(), "管口应支持 L - offset 轴向镜像");
        if let Some((ax_name, ax_kind)) = axial {
            assert!(ax_name.contains("轴向镜像"));
            assert!(matches!(
                ax_kind,
                pv_model::AttachmentKind::Nozzle {
                    axial_offset_mm,
                    angle_deg,
                    ..
                } if (axial_offset_mm - 1600.0).abs() < 1e-6 && (angle_deg - 270.0).abs() < 1e-6
            ));
        }
    }
}
