//! 桌面端浮层窗口与上下文菜单（3D 视口短右键菜单、未保存关闭确认弹窗、关于软件说明）

use crate::dialogs::ActiveDialog;
use crate::{PendingCloseAction, PendingDeleteAction, PendingExportAction, PvStudioApp};
use eframe::egui;
use pv_engine::EngineCommand;
use pv_ui_kit::theme;

impl PvStudioApp {
    /// 渲染 3D 视口短右键上下文菜单（对齐高惠手册 3.7 & 4.2 节）
    #[allow(deprecated)]
    pub(crate) fn show_viewport_context_menu(&mut self, ctx: &egui::Context) {
        let Some((hit_id, pos)) = self.viewport_context_menu else {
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
                        let (title, flip_cmd, main_pos) = self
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
                                    let flip = if matches!(
                                        mc.kind,
                                        pv_model::MainComponentKind::EllipticalHead { .. }
                                    ) {
                                        Some(EngineCommand::FlipEllipticalHead { node_id: id })
                                    } else {
                                        mc.kind.with_flipped_head().map(|kind| {
                                            EngineCommand::UpdateMainComponent {
                                                node_id: id,
                                                name: mc.name.clone(),
                                                material: mc.material.clone(),
                                                kind,
                                            }
                                        })
                                    };
                                    (mc.name.clone(), flip, loc)
                                } else if let Some(att) = tab.doc.find_attachment(id) {
                                    (att.name.clone(), None, None)
                                } else {
                                    ("选中构件".to_string(), None, None)
                                }
                            })
                            .unwrap_or_else(|| ("选中构件".to_string(), None, None));

                        ui.label(
                            egui::RichText::new(title)
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        ui.separator();
                        if self.review_mode_active && ui.button("添加审图批注...").clicked() {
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
                        if let Some(loc) = main_pos
                            && ui.button("在此之前插入筒节...").clicked()
                        {
                            open_insert = Some(loc);
                            close_menu = true;
                        }
                        if ui.button("复制该构件").clicked() {
                            pending_cmd = Some(EngineCommand::DuplicateNode { node_id: id });
                            close_menu = true;
                        }
                        if let Some(cmd) = flip_cmd
                            && ui.button("翻转封头朝向").clicked()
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

        let allow_esc = self.pending_export_action.is_none()
            && self.pending_delete_action.is_none()
            && self.pending_close_action.is_none()
            && !self.show_about_dialog
            && !self.show_palette;
        if ctx.input(|i| {
            (allow_esc && i.key_pressed(egui::Key::Escape))
                || (i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area_resp.response.rect.contains(p)))
        }) {
            close_menu = true;
        }

        if close_menu {
            self.viewport_context_menu = None;
        }
        if open_review_note {
            self.show_inspector_panel = true;
            self.inspector_tab = crate::inspector_panel::InspectorTab::NotesCheckpoints;
            self.engine.status_message =
                "请在右侧「审图批注与快照」输入针对该构件的审图意见".to_string();
        }
        if let Some(cmd) = pending_cmd {
            let is_mut = matches!(
                cmd,
                EngineCommand::DuplicateNode { .. }
                    | EngineCommand::FlipEllipticalHead { .. }
                    | EngineCommand::UpdateMainComponent { .. }
            );
            if !is_mut || self.can_mutate_geometry("右键修改构件") {
                self.engine.dispatch(cmd);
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
        let Some(action) = self.pending_close_action else {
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
                            self.engine.close_tab(idx);
                            self.active_dialog = None;
                            self.project_dialog = None;
                            self.viewport_context_menu = None;
                        } else {
                            self.pending_after_save_close = Some(PendingCloseAction::CloseTab(idx));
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
                        self.engine.close_tab(idx);
                        self.active_dialog = None;
                        self.project_dialog = None;
                        self.viewport_context_menu = None;
                    }
                    PendingCloseAction::ExitApp => {
                        self.allow_force_exit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                clear_action = true;
            }
            CloseModalBtn::Cancel => clear_action = true,
            CloseModalBtn::None => {}
        }
        let esc_close = self.pending_export_action.is_none()
            && self.pending_delete_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !keep_dialog || clear_action || esc_close {
            self.pending_close_action = None;
        }
    }

    /// 渲染「关于 PVStudio / 软件说明」弹窗
    pub(crate) fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about_dialog {
            return;
        }
        let mut open = self.show_about_dialog;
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
                        "鼠标：左键旋转 | 右键上下拖/滚轮缩放 | 中键或 Shift+左键平移 | 单击拾取 | 双击编辑参数\n触摸板：双指捏合缩放 | 双指滑旋转（或 Option+双指）| Shift+双指平移 | Cmd/Ctrl+双指缩放\n快捷键：S 命令面板 | F 适配全机 | X 透视 | W 车间模式 | Ctrl+Z/Y 撤销重做 | Ctrl+S/Shift+S/O 原生保存打开",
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
        let esc_close = self.pending_export_action.is_none()
            && self.pending_delete_action.is_none()
            && self.pending_close_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if close_btn == Some(true) || esc_close {
            open = false;
        }
        self.show_about_dialog = open;
    }

    /// 渲染破坏性删除二次确认弹窗（含附属件的主构件 / 非空装配点）
    pub(crate) fn show_pending_delete_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_delete_action.clone() else {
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
                        "主构件「{name}」下挂有 {child_count} 个附属件，删除后将一并移除（可按 Ctrl+Z 撤销）。是否继续？"
                    ),
                    PendingDeleteAction::AssemblyPoint {
                        name, part_count, ..
                    } => format!(
                        "装配点「{name}」包含 {part_count} 个个主构件及其附属件，删除后将整体移除（可按 Ctrl+Z 撤销）。是否继续？"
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

        let esc_close = self.pending_export_action.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if !keep_dialog || clear_action || esc_close {
            self.pending_delete_action = None;
        }
        if let Some(cmd) = confirm_cmd {
            self.engine.dispatch(cmd);
            if !self.engine.status_message.contains("Ctrl+Z") {
                self.engine.status_message.push_str("（Ctrl+Z 可撤销）");
            }
        }
    }

    /// 渲染全局文件导出二次确认弹窗（展示导出项、可编辑目标路径与覆盖提醒）
    pub(crate) fn show_pending_export_modal(&mut self, ctx: &egui::Context) {
        let Some(mut action) = self.pending_export_action.take() else {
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
                    extra_exists = !extra.trim().is_empty()
                        && std::path::Path::new(extra.trim()).exists();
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
                    self.pending_export_action = Some(action);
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
                    EngineCommand::ExportPartDrawings { .. }
                        | EngineCommand::ExportDeliveryBundle { .. }
                );
                let p = std::path::Path::new(&clean_target);
                if is_dir_cmd {
                    let _ = std::fs::create_dir_all(p);
                    self.last_export_dir = Some(p.to_path_buf());
                } else if let Some(parent) = p.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                    self.last_export_dir = Some(parent.to_path_buf());
                }
                if let Some(ref ep) = clean_extra
                    && let Some(parent) = std::path::Path::new(ep).parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                apply_export_command_path(&mut command, clean_target, clean_extra);
                self.engine.dispatch(*command);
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
                    self.last_export_dir = Some(parent.to_path_buf());
                }
                self.engine.status_message =
                    crate::project_dialogs::write_utf8_csv(&clean_target, &content);
            }
        }
    }

    /// 渲染右下角非阻塞分级提示 Toast（错误/告警持续 5 秒，避免在窄状态栏被截断忽略）
    pub(crate) fn show_status_toast(&mut self, ctx: &egui::Context) {
        let Some((msg, is_error, created_at)) = self.status_toast.clone() else {
            return;
        };
        if created_at.elapsed().as_secs_f32() >= 5.0 {
            self.status_toast = None;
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
            self.status_toast = None;
        }
    }
}

fn apply_export_command_path(
    cmd: &mut EngineCommand,
    target_path: String,
    extra_path: Option<String>,
) {
    match cmd {
        EngineCommand::ExportStep { path, .. }
        | EngineCommand::ExportDxf { path, .. }
        | EngineCommand::ExportDwg { path, .. }
        | EngineCommand::ExportFabricationDxf { path, .. }
        | EngineCommand::ExportVisibleProjectionDxf { path, .. }
        | EngineCommand::ExportMesh { path, .. }
        | EngineCommand::ExportHlrIsometricDxf { path, .. }
        | EngineCommand::ExportGhpv { path }
        | EngineCommand::ExportFeaInp { path, .. }
        | EngineCommand::ExportPdmsMacro { path, .. }
        | EngineCommand::ExportNozzleDataCsv { path }
        | EngineCommand::ExportHtmlDelivery { path, .. }
        | EngineCommand::ExportSw6Transfer { path } => {
            *path = target_path;
        }
        EngineCommand::ExportPartDrawings { output_dir, .. }
        | EngineCommand::ExportDeliveryBundle { output_dir, .. } => {
            *output_dir = target_path;
        }
        EngineCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => {
            *dxf_path = target_path;
            if let Some(ep) = extra_path {
                *csv_path = ep;
            }
        }
        EngineCommand::GenerateCappCard { output_md_path } => {
            *output_md_path = Some(target_path);
        }
        _ => {}
    }
}
