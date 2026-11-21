//! HuyangPV 1:1 高惠PV (GHPV V2.1 + GHPV View) 纯 Rust 原生桌面主程序

#![allow(clippy::collapsible_if)]

mod dialogs;
mod inspector_panel;
mod ribbon;
mod tree_panel;

use dialogs::{ActiveDialog, show_active_dialog, show_command_palette};
use eframe::egui;
use inspector_panel::{InspectorTab, show_inspector_panel};
use pv_engine::{EngineCommand, PvEngine, RibbonTab};
use pv_model::WorkMode;
use pv_ui_kit::theme;
use pv_viewport_egui::show_cad_viewport;
use pv_viewport_gpu::GpuCadResources;
use ribbon::{show_top_chrome, show_viewport_toolbar};
use std::sync::Arc;
use tree_panel::show_tree_panel;

/// 桌面端主应用状态
pub struct HuyangPvApp {
    /// L4 统一引擎（多文档 + 命令注册表 + Undo/Redo）
    pub engine: PvEngine,
    /// 当前激活的 9 大 Ribbon 页签
    pub active_ribbon: RibbonTab,
    /// 左侧树搜索关键字
    pub tree_search: String,
    /// 右侧属性栏当前页签
    pub inspector_tab: InspectorTab,
    /// 当前打开的三段式参数弹窗
    pub active_dialog: Option<ActiveDialog>,
    /// SolidCraft 风格快捷命令面板开关（按 S 呼出）
    pub show_palette: bool,
    /// 命令面板搜索词
    pub palette_query: String,
    /// 审图批注输入框草稿
    pub note_draft: String,
    /// 检查点名称草稿
    pub checkpoint_draft: String,
}

impl HuyangPvApp {
    /// 构造主程序并初始化 `wgpu` CAD 渲染管线与 GHPV 亮色主题
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_ghpv_light_theme(&cc.egui_ctx);

        if let Some(render_state) = &cc.wgpu_render_state {
            let gpu_res = GpuCadResources::new(&render_state.device, render_state.target_format);
            render_state
                .renderer
                .write()
                .callback_resources
                .insert(gpu_res);
        }

        Self {
            engine: PvEngine::new(),
            active_ribbon: RibbonTab::MainParts,
            tree_search: String::new(),
            inspector_tab: InspectorTab::Properties,
            active_dialog: None,
            show_palette: false,
            palette_query: String::new(),
            note_draft: String::new(),
            checkpoint_draft: "报价方案V1".to_string(),
        }
    }

    /// 打开或编辑选中主构件的三段式弹窗
    pub fn open_edit_dialog_for_selected(&mut self) {
        let Some(tab) = self.engine.current() else {
            return;
        };
        let Some(sel) = tab.selected_node else {
            self.engine.status_message = "请先选中需要编辑参数的构件".to_string();
            return;
        };
        if let Some(mc) = tab.doc.find_main(sel) {
            self.active_dialog = Some(ActiveDialog::from_main_component(mc));
        } else {
            self.engine.status_message = "当前附属件可在右侧属性栏直接修改颜色、显隐与制造报工".to_string();
        }
    }

    /// 获取当前标签页推荐衔接内径（新增主构件自动继承前件直径）
    #[must_use]
    pub fn suggested_diameter_mm(&self) -> f64 {
        self.engine
            .current()
            .and_then(|t| t.doc.assemblies.first())
            .and_then(|a| a.main_chain.last())
            .map(|m| m.kind.end_diameter_mm())
            .unwrap_or(1200.0)
    }

    /// 供命令面板和 Ribbon 共用的命令 ID 触发分发
    pub fn trigger_registered_command(&mut self, id: &str) {
        let di = self.suggested_diameter_mm();
        match id {
            "file.new" => self.engine.dispatch(EngineCommand::NewEmptyDocument),
            "model.add_cylinder" => {
                self.active_dialog = Some(ActiveDialog::new_cylinder(di));
            }
            "model.add_elliptical_head" => {
                self.active_dialog = Some(ActiveDialog::new_elliptical_head(di));
            }
            "model.add_cone" => {
                self.active_dialog = Some(ActiveDialog::new_cone(di));
            }
            "model.add_flange" => {
                self.active_dialog = Some(ActiveDialog::new_flange(di));
            }
            "attach.add_nozzle" => {
                self.active_dialog = Some(ActiveDialog::new_nozzle(false));
            }
            "attach.add_saddle" => {
                self.active_dialog = Some(ActiveDialog::new_saddle(di));
            }
            "hx.stress_20k_tubes" => self.engine.dispatch(EngineCommand::ToggleStressTubeBundle),
            "lining.configure" => {
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message = "已切换至右侧「内衬与报价」面板配置湖阳特种内衬".to_string();
            }
            "view.fit" => self.engine.fit_current_view(),
            "view.xray" => self.engine.toggle_xray(),
            "view.config_bg" => {
                if let Some(tab) = self.engine.current() {
                    self.active_dialog = Some(ActiveDialog::ViewportConfig(tab.viewport.background));
                }
            }
            "mode.toggle_workshop" => {
                let next = self
                    .engine
                    .current()
                    .map(|t| match t.doc.work_mode {
                        WorkMode::Design => WorkMode::Workshop,
                        WorkMode::Workshop => WorkMode::Design,
                    })
                    .unwrap_or(WorkMode::Workshop);
                self.engine.dispatch(EngineCommand::SetWorkMode { mode: next });
            }
            "edit.checkpoint" => {
                let count = self
                    .engine
                    .current()
                    .map(|t| t.doc.checkpoints.len() + 1)
                    .unwrap_or(1);
                self.engine.dispatch(EngineCommand::SaveCheckpoint {
                    label: format!("方案快照 #{count}"),
                });
            }
            "edit.undo" => self.engine.dispatch(EngineCommand::Undo),
            "edit.redo" => self.engine.dispatch(EngineCommand::Redo),
            "inspect.clash" => {
                if let Some(tab) = self.engine.current_mut() {
                    tab.viewport.highlight_clashes = !tab.viewport.highlight_clashes;
                }
                self.active_dialog = Some(ActiveDialog::ClashReport);
            }
            "quote.compute" => {
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.dispatch(EngineCommand::ComputeQuote {
                    profile_override: None,
                });
            }
            "quote.update_profile" => {
                self.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message =
                    "请在报价配置中注入厂内单价与焊材定额后执行「快速报价」".to_string();
            }
            "quote.inspect_welds" => {
                self.engine.dispatch(EngineCommand::InspectWeldSummary);
            }
            "export.step" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportStep {
                    path: format!("output/{tag}.stp"),
                    options: pv_engine::StepExportOptions::default(),
                });
            }
            "export.dxf" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportDxf {
                    path: format!("output/{tag}.dxf"),
                    options: pv_engine::DxfExportOptions::default(),
                });
            }
            "fea.export_inp" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportFeaInp {
                    path: format!("output/{tag}_midsurface.inp"),
                    options: pv_engine::FeaExportOptions::default(),
                });
            }
            "sphere.calc" => {
                let p = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.design_pressure_a_mpa.max(1.0))
                    .unwrap_or(2.16);
                self.engine.dispatch(EngineCommand::RunSphereTankCalc {
                    inner_diameter_mm: di.max(4000.0),
                    design_pressure_mpa: p,
                    band_count: 3,
                });
            }
            "silo.calc" => {
                self.engine.dispatch(EngineCommand::RunSiloCalc {
                    diameter_mm: di.max(3000.0),
                    cylinder_height_mm: 9000.0,
                    hopper_height_mm: 3600.0,
                });
            }
            "pdms.export_mac" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::ExportPdmsMacro {
                    path: format!("output/{tag}.mac"),
                    options: pv_engine::PdmsExportOptions::default(),
                });
            }
            "capp.generate" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                self.engine.dispatch(EngineCommand::GenerateCappCard {
                    output_md_path: Some(format!("output/{tag}_CAPP.md")),
                });
            }
            "hx.wound_calc" => {
                self.engine.dispatch(EngineCommand::RunWoundTubeCalc {
                    shell_inner_diameter_mm: di.max(1200.0),
                    bundle_height_mm: 6500.0,
                });
            }
            _ => {}
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        if typing {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::S) && !i.modifiers.command {
                self.show_palette = !self.show_palette;
                self.palette_query.clear();
            }
            if i.key_pressed(egui::Key::F) && !i.modifiers.command {
                self.engine.fit_current_view();
            }
            if i.key_pressed(egui::Key::X) && !i.modifiers.command {
                self.engine.toggle_xray();
            }
            if i.key_pressed(egui::Key::W) && !i.modifiers.command {
                let next = self
                    .engine
                    .current()
                    .map(|t| match t.doc.work_mode {
                        WorkMode::Design => WorkMode::Workshop,
                        WorkMode::Workshop => WorkMode::Design,
                    })
                    .unwrap_or(WorkMode::Workshop);
                self.engine.dispatch(EngineCommand::SetWorkMode { mode: next });
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Z) {
                self.engine.dispatch(EngineCommand::Undo);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Y) {
                self.engine.dispatch(EngineCommand::Redo);
            }
            if i.modifiers.command && i.key_pressed(egui::Key::N) {
                self.engine.dispatch(EngineCommand::NewEmptyDocument);
            }
        });
    }
}

impl eframe::App for HuyangPvApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        // 1. 顶部区：菜单栏 + 快速访问栏 + 模式胶囊 + 9 大 GHPV Ribbon + 视口快捷工具条
        egui::Panel::top("ghpv_top_chrome")
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_WHITE)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
            )
            .show(ui, |ui| {
                show_top_chrome(self, ui);
                show_viewport_toolbar(self, ui);
            });

        // 2. 底部状态栏（整机三态重量、重心、TSG 21 划类、湖阳估价、万管统计与操作提示）
        egui::Panel::bottom("ghpv_status_bar")
            .exact_size(25.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.engine.status_message)
                            .size(11.5)
                            .color(theme::TEXT_PRIMARY),
                    );
                    let mut trigger_quote = false;
                    if let Some(tab) = self.engine.current() {
                        let s = &tab.scene.summary;
                        let quote_label = if let Some(q) = &tab.quote_cache {
                            let total_cny = q.columns.col14_display_cents();
                            if q.missing_tbd_fields.is_empty() {
                                format!("14列含税总价: ¥{total_cny:.2}")
                            } else {
                                format!(
                                    "14列含税总价: ¥{total_cny:.2} ({}项TBD)",
                                    q.missing_tbd_fields.len()
                                )
                            }
                        } else {
                            format!("湖阳含税估价: ¥{:.1}万", s.estimated_quote_cny / 10_000.0)
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("核算报价")
                                .on_hover_text("运行 pv-fab-quote 14列报价与焊材定额核算")
                                .clicked()
                            {
                                trigger_quote = true;
                            }
                            ui.label(
                                egui::RichText::new(quote_label)
                                    .size(11.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "净重: {:.0}kg | 操作重: {:.0}kg | 试压重: {:.0}kg",
                                    s.dry_weight_kg, s.operating_weight_kg, s.hydro_test_weight_kg
                                ))
                                .size(11.5)
                                .color(theme::TEXT_SECONDARY),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "面数: {} | 实例管: {} | {}",
                                    s.triangle_count, s.instance_count, s.tsg21_category
                                ))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                    if trigger_quote {
                        self.engine.dispatch(EngineCommand::ComputeQuote {
                            profile_override: None,
                        });
                    }
                });
            });

        // 3. 左侧：元件树面板（+ 加装配点、搜索计数、多级树与右键菜单）
        egui::Panel::left("ghpv_tree_panel")
            .resizable(true)
            .default_size(255.0)
            .size_range(190.0..=380.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_WHITE)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
            )
            .show(ui, |ui| {
                show_tree_panel(self, ui);
            });

        // 4. 右侧：模型数据与属性栏（头区颜色/透明度 + Property/Value + 内衬报价 + 报工 + 批注）
        egui::Panel::right("ghpv_inspector_panel")
            .resizable(true)
            .default_size(305.0)
            .size_range(240.0..=440.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_WHITE)
                    .stroke(egui::Stroke::new(1.0, theme::BORDER_LIGHT)),
            )
            .show(ui, |ui| {
                show_inspector_panel(self, ui);
            });

        // 5. 中央主区：多文档标签栏 + 原生 wgpu 3D 视口
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::SURFACE_TOP))
            .show(ui, |ui| {
                // 5.1 多文档标签页条（1:1 复刻 GHPV V2.1 `未命名 1* | 球形储罐.ghpv | 3E-128.ghpv`）
                egui::Frame::new()
                    .fill(theme::SURFACE_SUBHEADER)
                    .inner_margin(egui::Margin::symmetric(6, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mut switch_to = None;
                            let mut close_idx = None;
                            let total_tabs = self.engine.tabs.len();
                            for (i, tab) in self.engine.tabs.iter().enumerate() {
                                let active = i == self.engine.active_tab;
                                let frame_fill = if active {
                                    theme::SURFACE_WHITE
                                } else {
                                    egui::Color32::from_rgb(228, 235, 244)
                                };
                                let frame_stroke = if active {
                                    egui::Stroke::new(1.0, theme::ACCENT_BLUE)
                                } else {
                                    egui::Stroke::new(1.0, theme::BORDER_LIGHT)
                                };
                                egui::Frame::new()
                                    .fill(frame_fill)
                                    .stroke(frame_stroke)
                                    .corner_radius(egui::CornerRadius {
                                        nw: 4,
                                        ne: 4,
                                        sw: 0,
                                        se: 0,
                                    })
                                    .inner_margin(egui::Margin::symmetric(8, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let title = if tab.doc.dirty && !tab.doc.title.ends_with('*') {
                                                format!("{}*", tab.doc.title)
                                            } else {
                                                tab.doc.title.clone()
                                            };
                                            let lbl = ui.selectable_label(
                                                false,
                                                egui::RichText::new(title).size(12.0).color(if active {
                                                    theme::ACCENT_DARK
                                                } else {
                                                    theme::TEXT_SECONDARY
                                                }),
                                            );
                                            if lbl.clicked() {
                                                switch_to = Some(i);
                                            }
                                            if total_tabs > 1
                                                && ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(12.0)
                                                                .color(theme::TEXT_MUTED),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                            {
                                                close_idx = Some(i);
                                            }
                                        });
                                    });
                            }
                            if ui
                                .button(egui::RichText::new("＋").size(12.5))
                                .on_hover_text("新建空白设备文档 (Ctrl+N)")
                                .clicked()
                            {
                                self.engine.dispatch(EngineCommand::NewEmptyDocument);
                            }
                            if let Some(i) = switch_to {
                                self.engine.active_tab = i;
                            }
                            if let Some(i) = close_idx {
                                self.engine.close_tab(i);
                            }
                        });
                    });

                // 5.2 原生 wgpu 3D 视口（含 ViewCube + 管口标注 + 拾取 + 测距）
                let events = if let Some(tab) = self.engine.current_mut() {
                    let scene_arc = Arc::clone(&tab.scene);
                    let progress = tab.doc.workshop_progress();
                    let work_mode = tab.doc.work_mode;
                    let selected = tab.selected_node;
                    show_cad_viewport(
                        ui,
                        scene_arc,
                        &mut tab.viewport,
                        work_mode,
                        selected,
                        progress,
                    )
                } else {
                    Default::default()
                };

                if let Some(picked) = events.picked_node {
                    if let Some(tab) = self.engine.current_mut() {
                        tab.selected_node = Some(picked);
                        if let Some(m) = tab.doc.find_main(picked) {
                            self.engine.status_message =
                                format!("3D 拾取主构件「{}」— {}", m.name, m.kind.spec_description());
                        } else if let Some(a) = tab.doc.find_attachment(picked) {
                            self.engine.status_message =
                                format!("3D 拾取附属件「{}」— {}", a.name, a.kind.spec_description());
                        }
                    }
                }
                if let Some(toast) = events.measure_toast {
                    self.engine.status_message = toast;
                }
                if let Some(sv) = events.view_cube_clicked {
                    self.engine.apply_standard_view(sv);
                }
            });

        // 6. 浮层：三段式参数对话框 & SolidCraft 快捷命令面板 (S)
        show_active_dialog(self, &ctx);
        show_command_palette(self, &ctx);
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("HuyangPV V2.1 — 高惠式压力容器三维参数化与数字化交付原生桌面端")
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([1080.0, 680.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "HuyangPV V2.1",
        options,
        Box::new(|cc| Ok(Box::new(HuyangPvApp::new(cc)))),
    )
}
