//! 右侧停靠 / 独立悬浮「AI 工艺建模」面板（工艺理解 · 参数建模 · 多源工程文件摄入）
//!
//! 基于 PVStudio 统一的 `EngineCommand` 单一事务通道（天然支持撤销/重做）：
//! - 离线确定性工程指令解析：支持自然语言批量平移管口、旋转方位角、修改壁厚/口径/长度、
//!   增加鞍座/接管/人孔、删除构件、批量换材、设置液位可视化、全机门禁自检
//! - 多源工程文件摄入：支持 CSV/TSV（管口表与两区设计表）、DesignSpec/SW6 JSON、
//!   2D DXF 文本表、.pvdoc/.ghpv 参考底模改型与 TXT/MD 工艺条件文本

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{
    AttachmentKind, MainComponentKind, NozzleFlangeSpec, PartVisual, SaddleDetailSpec,
};
use pv_ui_kit::theme;
use std::fmt::Write as _;

/// 单条 AI 工艺建模对话消息
#[derive(Debug, Clone)]
pub struct AiChatMessage {
    /// true = 用户输入，false = AI 助手回复
    pub is_user: bool,
    /// 主文本内容
    pub summary: String,
    /// 已派发的模型操作执行明细
    pub executed_steps: Vec<String>,
    /// 待工程师复核的规范或缺失参数提示
    pub review_items: Vec<String>,
}

/// AI 工艺建模面板状态
#[derive(Debug, Clone)]
pub struct AiModelingState {
    pub messages: Vec<AiChatMessage>,
    pub input_draft: String,
    pub attach_path_draft: String,
    pub show_attach_bar: bool,
    pub show_settings: bool,
    pub detached_window: bool,
    pub api_endpoint: String,
    pub api_model: String,
    pub picker: crate::project_dialogs::AsyncNativePicker,
}

impl Default for AiModelingState {
    fn default() -> Self {
        Self {
            messages: vec![AiChatMessage {
                is_user: false,
                summary: "已就绪（本地工程指令引擎离线可用，全部操作支持 Ctrl+Z 撤销）。可直接输入自然语言或通过「+ 添加文件」导入 Excel(.xlsx)/Word(.docx)/CSV/JSON/DXF/TXT/.pvdoc/.ghpv 协同建模。".to_string(),
                executed_steps: Vec::new(),
                review_items: vec![
                    "示例 1：增加一个右边的鞍座，距离第一个鞍座1000".to_string(),
                    "示例 2：N1,N2 往右移动 300；N1 方位角改为 90".to_string(),
                    "示例 3：把筒体壁厚改为 18；把当前构件材料改为 S30408".to_string(),
                    "示例 4：液位设为 65%；全机门禁自检".to_string(),
                ],
            }],
            input_draft: String::new(),
            attach_path_draft: "output/nozzles.csv".to_string(),
            show_attach_bar: false,
            show_settings: false,
            detached_window: false,
            api_endpoint: "https://api.deepseek.com/v1".to_string(),
            api_model: "deepseek-chat".to_string(),
            picker: crate::project_dialogs::AsyncNativePicker::default(),
        }
    }
}

/// 渲染独立悬浮「AI 工艺建模」窗口（对标 GHPV 2.1「独立窗口」按钮）
pub fn show_detached_ai_window(app: &mut PvStudioApp, ctx: &egui::Context) {
    if !app.ai_modeling.detached_window {
        return;
    }
    let mut open = app.ai_modeling.detached_window;
    egui::Window::new("AI 工艺建模 — 独立窗口 (工艺理解 · 参数建模)")
        .open(&mut open)
        .collapsible(true)
        .resizable(true)
        .default_size([360.0, 560.0])
        .show(ctx, |ui| {
            render_ai_modeling_body(app, ui, true);
        });
    app.ai_modeling.detached_window = open;
}

/// 渲染右侧停靠「AI 工艺建模」页签
pub fn render_ai_modeling_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    if app.ai_modeling.detached_window {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(
                RichText::new("AI 工艺建模当前处于「独立窗口」模式")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            if ui.button("收回至右侧停靠栏").clicked() {
                app.ai_modeling.detached_window = false;
            }
        });
        return;
    }
    render_ai_modeling_body(app, ui, false);
}

fn render_ai_modeling_body(app: &mut PvStudioApp, ui: &mut Ui, is_detached: bool) {
    // 顶部会话栏（对标 GHPV 2.1：AI 建模 / 报告 / 独立窗口 / 新建对话 / 设置）
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("AI 建模")
                .size(12.2)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if ui.small_button("设置").clicked() {
                app.ai_modeling.show_settings = !app.ai_modeling.show_settings;
            }
            if ui
                .small_button("报告")
                .on_hover_text("导出本次 AI 建模执行明细与待复核报告 (.md)")
                .clicked()
            {
                export_ai_report_markdown(app);
            }
            if !is_detached
                && ui
                    .small_button("独立窗口")
                    .on_hover_text("弹出独立悬浮窗口，方便边看右侧属性边对话建模")
                    .clicked()
            {
                app.ai_modeling.detached_window = true;
            }
            if ui.small_button("新建").on_hover_text("清空当前对话并开启新会话").clicked() {
                let keep_detached = app.ai_modeling.detached_window;
                app.ai_modeling.messages = AiModelingState::default().messages;
                app.ai_modeling.input_draft.clear();
                app.ai_modeling.detached_window = keep_detached;
            }
        });
    });

    if app.ai_modeling.show_settings {
        ui.add_space(3.0);
        Frame::new()
            .fill(theme::SURFACE_TOP)
            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("外部模型扩展配置（本地确定性指令引擎无需 API Key 即可离线运行）")
                        .size(10.2)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("模型:").size(10.5));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.ai_modeling.api_model)
                            .desired_width(150.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("接口:").size(10.5));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.ai_modeling.api_endpoint)
                            .desired_width(150.0),
                    );
                });
            });
    }

    ui.add_space(4.0);

    // 快捷指令芯片（1-click 填入常用建模/改图指令）
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
        for (lbl, tpl) in [
            ("+右鞍座", "增加一个右边的鞍座，距离第一个鞍座1000"),
            ("管口移位", "N1,N2 往右移动 300"),
            ("改壁厚", "把筒体壁厚改为 18"),
            ("液位60%", "液位设为 60%"),
            ("门禁核查", "全机门禁自检"),
        ] {
            if ui
                .small_button(RichText::new(lbl).size(10.3))
                .on_hover_text(tpl)
                .clicked()
            {
                app.ai_modeling.input_draft = tpl.to_string();
            }
        }
    });

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    // 对话记录区
    let mut logged_feedback: Option<String> = None;
    let msg_height = (ui.available_height() - 134.0).clamp(130.0, 440.0);
    ScrollArea::vertical()
        .id_salt(("pv_ai_modeling_chat_scroll", is_detached))
        .max_height(msg_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for (idx, msg) in app.ai_modeling.messages.iter().enumerate() {
                let (bg, border) = if msg.is_user {
                    (theme::HOVER_FILL, theme::HOVER_BORDER)
                } else {
                    (theme::SURFACE_TOP, theme::BORDER_LIGHT)
                };
                Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(0.8, border))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(7, 5))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if msg.is_user { "工程师指令" } else { "AI 工艺建模" })
                                    .size(10.2)
                                    .strong()
                                    .color(if msg.is_user {
                                        theme::ACCENT_DARK
                                    } else {
                                        theme::TEXT_SECONDARY
                                    }),
                            );
                            if !msg.is_user {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("记录偏差")
                                                    .size(9.8)
                                                    .color(Color32::from_rgb(168, 92, 16)),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("将本条建模偏差沉淀至本地 output/ai_failures.jsonl，供后续软件优化与回归测试")
                                        .clicked()
                                    {
                                        logged_feedback = Some(format!("{} | {:?}", msg.summary, msg.review_items));
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("复制").size(9.8).color(theme::TEXT_MUTED),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("复制本条执行摘要与待复核清单")
                                        .clicked()
                                    {
                                        let mut clip = msg.summary.clone();
                                        for s in &msg.executed_steps {
                                            let _ = write!(clip, "\n- {s}");
                                        }
                                        for r in &msg.review_items {
                                            let _ = write!(clip, "\n* {r}");
                                        }
                                        ui.ctx().copy_text(clip);
                                    }
                                });
                            }
                        });
                        ui.label(
                            RichText::new(&msg.summary)
                                .size(11.0)
                                .color(theme::TEXT_PRIMARY),
                        );
                        if !msg.executed_steps.is_empty() {
                            egui::CollapsingHeader::new(
                                RichText::new(format!("执行明细 ({} 项)", msg.executed_steps.len()))
                                    .size(10.4)
                                    .color(theme::WORKSHOP_GREEN),
                            )
                            .id_salt(("ai_exec_detail", is_detached, idx))
                            .default_open(true)
                            .show(ui, |ui| {
                                for step in &msg.executed_steps {
                                    ui.label(
                                        RichText::new(format!("• {step}"))
                                            .size(10.3)
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                }
                            });
                        }
                        if !msg.review_items.is_empty() {
                            ui.add_space(2.0);
                            for rev in &msg.review_items {
                                ui.label(
                                    RichText::new(format!("· {rev}"))
                                        .size(10.2)
                                        .color(Color32::from_rgb(156, 92, 16)),
                                );
                            }
                        }
                    });
                ui.add_space(5.0);
            }
        });

    if let Some(detail) = logged_feedback {
        match crate::ai_file_ingest::append_ai_failure_log("user_flagged_issue", "ai_chat_card", &detail) {
            Ok(path) => {
                app.engine.status_message = format!("已沉淀本条建模偏差至 {path}");
            }
            Err(e) => {
                app.engine.status_message = e;
            }
        }
    }

    ui.add_space(4.0);

    // 当前选中构件感知条（对齐图 2：当前选中: N1）
    let sel_label = app
        .engine
        .current()
        .and_then(|t| {
            let sid = t.selected_node?;
            t.doc
                .find_main(sid)
                .map(|m| m.name.clone())
                .or_else(|| t.doc.find_attachment(sid).map(|a| a.name.clone()))
        })
        .unwrap_or_else(|| "整机文档".to_string());
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!("当前选中: {sel_label}"))
                    .size(10.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
        });

    if let Some((_, picked)) = app.ai_modeling.picker.poll()
        && let Some(chosen) = picked
    {
        app.ai_modeling.attach_path_draft = chosen.clone();
        crate::ai_file_ingest::ingest_file_into_ai_chat(app, &chosen);
        app.ai_modeling.show_attach_bar = false;
    }
    let ai_picker_busy = app.ai_modeling.picker.is_busy();
    if ai_picker_busy {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
    if app.ai_modeling.show_attach_bar {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.ai_modeling.attach_path_draft)
                    .hint_text("路径（.xlsx/.docx/.csv/.json/.dxf/.pvdoc/.ghpv/.txt）...")
                    .desired_width((ui.available_width() - 108.0).max(80.0)),
            );
            let pick_lbl = if ai_picker_busy { "…" } else { "浏览" };
            if ui
                .add_enabled(!ai_picker_busy, egui::Button::new(pick_lbl).small())
                .on_hover_text("打开系统文件选择框选取 Excel/Word/CSV/DXF/JSON/模型文件")
                .clicked()
            {
                app.ai_modeling.picker.start(
                    crate::project_dialogs::NativePickTarget::AiConditionFile,
                    ui.ctx().clone(),
                );
            }
            if ui.small_button("导入").clicked() {
                let path = app.ai_modeling.attach_path_draft.trim().to_string();
                crate::ai_file_ingest::ingest_file_into_ai_chat(app, &path);
                app.ai_modeling.show_attach_bar = false;
            }
        });
    }

    ui.add_space(3.0);
    let te_resp = ui.add(
        egui::TextEdit::multiline(&mut app.ai_modeling.input_draft)
            .desired_rows(3)
            .desired_width(ui.available_width())
            .hint_text("输入建模或修改要求（Cmd/Ctrl+Enter 发送）...\n如：N1 往左移动 400；把筒体壁厚改为 18"),
    );

    let mut should_send = te_resp.has_focus()
        && !app.ai_modeling.input_draft.trim().is_empty()
        && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));

    ui.add_space(3.0);
    ui.horizontal(|ui| {
        if ui
            .small_button("+ 添加文件")
            .on_hover_text("导入 Excel(.xlsx) 条件/管口表、Word(.docx) 条件书、CSV/TSV 表、DesignSpec/SW6 JSON、2D DXF 图纸、TXT/MD 或 .pvdoc/.ghpv 参考底模")
            .clicked()
        {
            app.ai_modeling.show_attach_bar = !app.ai_modeling.show_attach_bar;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_send = !app.ai_modeling.input_draft.trim().is_empty();
            if ui
                .add_enabled(
                    can_send,
                    egui::Button::new(RichText::new("发送执行").color(Color32::WHITE))
                        .fill(if can_send {
                            theme::ACCENT_BLUE
                        } else {
                            theme::BORDER_LIGHT
                        }),
                )
                .clicked()
            {
                should_send = true;
            }
        });
    });

    if should_send {
        let prompt = std::mem::take(&mut app.ai_modeling.input_draft);
        execute_natural_language_prompt(app, &prompt);
    }
}

fn export_ai_report_markdown(app: &mut PvStudioApp) {
    let raw_tag = app
        .engine
        .current()
        .map(|t| t.doc.meta.equipment_tag.as_str())
        .unwrap_or("vessel");
    let safe_tag: String = raw_tag
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' })
        .collect();
    let tag = if safe_tag.trim_matches('_').is_empty() {
        "vessel".to_string()
    } else {
        safe_tag
    };
    let mut md = format!("# AI 工艺建模执行与核查报告 ({tag})\n\n");
    for (idx, m) in app.ai_modeling.messages.iter().enumerate() {
        let role = if m.is_user { "工程师指令" } else { "AI 工艺建模" };
        let _ = writeln!(md, "## {}. {}\n\n{}\n", idx + 1, role, m.summary);
        if !m.executed_steps.is_empty() {
            let _ = writeln!(md, "### 执行明细");
            for s in &m.executed_steps {
                let _ = writeln!(md, "- {s}");
            }
            md.push('\n');
        }
        if !m.review_items.is_empty() {
            let _ = writeln!(md, "### 待复核清单");
            for r in &m.review_items {
                let _ = writeln!(md, "- {r}");
            }
            md.push('\n');
        }
    }
    let out_path = app.export_file_path(&format!("{tag}_AI建模报告.md"));
    match std::fs::write(&out_path, md) {
        Ok(()) => {
            app.engine.status_message = format!("已导出 AI 建模报告至 {out_path}");
        }
        Err(e) => {
            app.engine.status_message = format!("导出 AI 建模报告失败：{e}");
        }
    }
}

/// 本地确定性自然语言工程指令解析与事务执行引擎（整段多行指令合并为单次 Ctrl+Z 撤销）
fn execute_natural_language_prompt(app: &mut PvStudioApp, prompt: &str) {
    app.ai_modeling.messages.push(AiChatMessage {
        is_user: true,
        summary: prompt.trim().to_string(),
        executed_steps: Vec::new(),
        review_items: Vec::new(),
    });

    let undo_tx = app.engine.begin_undo_transaction();
    let mut mutated_model = false;
    let mut executed = Vec::new();
    let mut review = Vec::new();

    for raw_line in prompt.split(['\n', ';', '；']) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        // 1. 全机门禁自检
        if line.contains("自检") || line.contains("核查") || line.to_ascii_uppercase().contains("DRC") {
            let issues = app
                .engine
                .current()
                .map_or_else(Vec::new, |tab| tab.validate_engineering_gates());
            if issues.is_empty() {
                executed.push("全机工程门禁自检通过（0 项告警）".to_string());
            } else {
                executed.push(format!("完成全机门禁自检，发现 {} 项提示", issues.len()));
                for it in issues.iter().take(6) {
                    review.push(format!("[{}] {}", it.component_tag, it.title));
                }
            }
            continue;
        }

        // 2. 液位可视化设置（如：液位设为 60% / 清空液位）
        if line.contains("液位") {
            let ratio = if line.contains("清空") || line.contains("关闭") {
                0.0_f32
            } else if let Some(val) = extract_last_number(line) {
                let r = if val > 1.0 { val / 100.0 } else { val };
                r.clamp(0.0, 1.0) as f32
            } else {
                0.5_f32
            };
            if let Some(tab) = app.engine.current_mut() {
                tab.viewport.liquid_level = ratio;
                executed.push(format!("3D 视口液位可视化已设为 {:.0}%", ratio * 100.0));
            }
            continue;
        }

        // 3. 删除构件（如：删除 N4 / 删除当前构件）
        if line.contains("删除") || line.contains("移除") {
            let mut deleted = 0_usize;
            let targets = resolve_named_or_selected_attachments(app, line);
            if !targets.is_empty() {
                let mut cmds = Vec::with_capacity(targets.len());
                for (id, nm, _, _) in targets {
                    cmds.push(EngineCommand::DeleteNode { node_id: id });
                    executed.push(format!("已删除附属件 {nm}（可 Ctrl+Z 撤销）"));
                    deleted += 1;
                }
                dispatch_atomic_batch(app, "AI 批量删除附属件", cmds);
                mutated_model = true;
            } else if let Some(sel_id) = app.engine.current().and_then(|t| t.selected_node) {
                app.engine.dispatch(EngineCommand::DeleteNode { node_id: sel_id });
                executed.push(format!("已删除当前选中构件 #{sel_id}（可 Ctrl+Z 撤销）"));
                deleted += 1;
                mutated_model = true;
            }
            if deleted == 0 {
                review.push(format!("「{line}」未匹配到待删除构件，请先选中或写明位号"));
            }
            continue;
        }

        // 4. 旋转管口方位角（如：N1 方位角改为 180 / 把 N2 旋转到 90度）
        if (line.contains("方位角") || line.contains("旋转"))
            && let Some(new_deg) = extract_last_number(line)
        {
            let deg_norm = new_deg.rem_euclid(360.0);
            let targets = resolve_named_or_selected_attachments(app, line);
            if targets.is_empty() {
                review.push(format!("「{line}」未匹配到目标管口/附属件"));
            } else {
                let mut cmds = Vec::new();
                for (att_id, att_name, att_mat, mut kind) in targets {
                    if set_attachment_angle(&mut kind, deg_norm) {
                        cmds.push(EngineCommand::UpdateAttachment {
                            node_id: att_id,
                            name: att_name.clone(),
                            material: att_mat,
                            kind,
                        });
                        executed.push(format!("{att_name} 方位角已调整至 {deg_norm:.1}°"));
                    } else {
                        review.push(format!("{att_name} 不支持方位角旋转"));
                    }
                }
                if !cmds.is_empty() {
                    dispatch_atomic_batch(app, "AI 批量调整方位角", cmds);
                    mutated_model = true;
                }
            }
            continue;
        }

        // 5. 修改壁厚 / 长度 / 口径（如：把筒体壁厚改为 18 / 把 N1 口径改为 DN200）
        if (line.contains("壁厚") || line.contains("长度") || line.contains("口径") || line.contains("DN"))
            && (line.contains("改为") || line.contains("设为") || line.contains("调整"))
            && let Some(val) = extract_last_number(line)
        {
            let updated = apply_dimension_change_from_ai(app, line, val, &mut executed);
            if updated == 0 {
                review.push(format!("「{line}」未找到匹配的构件，请选中目标或指明「筒体/封头/位号」"));
            } else {
                mutated_model = true;
            }
            continue;
        }

        // 6. 轴向平移管口/附属件（优先提取移动动词后的距离值）
        if (line.contains("移动") || line.contains("左移") || line.contains("右移") || line.contains("上移") || line.contains("下移"))
            && let Some(dist) = extract_move_distance(line)
        {
            let sign = if line.contains("左") || line.contains("下") {
                -1.0
            } else {
                1.0
            };
            let delta = sign * dist;
            let targets = resolve_named_or_selected_attachments(app, line);
            if targets.is_empty() {
                review.push(format!("「{line}」未匹配到目标位号，请先在树中选中构件或在指令中写明位号（如 N1,N2）"));
            } else {
                let mut cmds = Vec::new();
                for (att_id, att_name, att_mat, mut kind) in targets {
                    if let Some(new_pos) = shift_attachment_axial(&mut kind, delta) {
                        cmds.push(EngineCommand::UpdateAttachment {
                            node_id: att_id,
                            name: att_name.clone(),
                            material: att_mat,
                            kind,
                        });
                        executed.push(format!(
                            "{att_name} 轴向移动 {delta:+.0}mm → L={new_pos:.0}mm"
                        ));
                    } else {
                        review.push(format!("{att_name} 当前类型不支持轴向平移"));
                    }
                }
                if !cmds.is_empty() {
                    dispatch_atomic_batch(app, "AI 批量平移附属件", cmds);
                    mutated_model = true;
                }
            }
            continue;
        }

        // 7. 增加鞍座
        if (line.contains("增加") || line.contains("添加") || line.contains("新建")) && line.contains("鞍座") {
            let offset_delta = extract_last_number(line).unwrap_or(1000.0);
            if let Some((pid, base_offset, di, width, h, wrap, spec)) = find_first_saddle_context(app) {
                let new_off = (base_offset + offset_delta).max(100.0);
                let name = format!("鞍座(AI+{offset_delta:.0})");
                app.engine.dispatch(EngineCommand::AttachToMain {
                    parent_main_id: pid,
                    name: name.clone(),
                    material: "Q235B".to_string(),
                    kind: AttachmentKind::Saddle {
                        axial_offset_mm: new_off,
                        center_height_mm: h,
                        wrap_angle_deg: wrap,
                        width_mm: width,
                        spec,
                    },
                    visual: PartVisual::rgb(138, 184, 62),
                });
                mutated_model = true;
                executed.push(format!(
                    "已新增 {name}（距前鞍座 +{offset_delta:.0}mm，L={new_off:.0}mm，Di≈{di:.0}）"
                ));
                review.push("待复核：请确认双鞍座相对筒体对称度与 F/S 固定/滑动端配对".to_string());
            } else {
                review.push("当前文档未找到筒体主构件，无法挂载鞍座".to_string());
            }
            continue;
        }

        // 8. 增加接管 / 人孔（外伸高度采用 SEC-15 动态螺柱/扳手净空推荐值）
        if (line.contains("增加") || line.contains("添加") || line.contains("新建"))
            && (line.contains("接管") || line.contains("管口") || line.contains("人孔"))
        {
            let is_manhole = line.contains("人孔");
            let dn = extract_after_prefix_number(line, "DN")
                .or_else(|| extract_after_prefix_number(line, "dn"))
                .unwrap_or(if is_manhole { 450.0 } else { 150.0 });
            let axial = extract_after_prefix_number(line, "位置")
                .or_else(|| extract_after_prefix_number(line, "L="))
                .unwrap_or(600.0);
            let angle = extract_after_prefix_number(line, "方位").unwrap_or(0.0);
            let tag = extract_nozzle_tag(line)
                .unwrap_or_else(|| crate::dialog_helpers::suggest_next_nozzle_tag(app, is_manhole));
            if let Some(pid) = crate::dialogs::resolve_target_main_id(app) {
                let di = app.suggested_diameter_mm();
                let rec_proj = (di * 0.5
                    + pv_engine::recommend_nozzle_projection_mm(dn, 1.6, 0.0))
                .max(400.0);
                app.engine.dispatch(EngineCommand::AttachToMain {
                    parent_main_id: pid,
                    name: tag.clone(),
                    material: crate::dialog_helpers::primary_shell_material(app)
                        .unwrap_or_else(|| "Q345R".to_string()),
                    kind: AttachmentKind::Nozzle {
                        dn_mm: dn,
                        projection_mm: rec_proj,
                        wall_thickness_mm: if is_manhole { 12.0 } else { 8.0 },
                        axial_offset_mm: axial,
                        angle_deg: angle,
                        has_repad: is_manhole || dn >= 200.0,
                        pn_mpa: 1.6,
                        is_manhole,
                        flange_spec: NozzleFlangeSpec::default(),
                    },
                    visual: PartVisual::rgb(78, 178, 186),
                });
                mutated_model = true;
                executed.push(format!("已挂载管口 {tag}（DN{dn:.0}, H={rec_proj:.0}mm, L={axial:.0}mm, {angle:.0}°）"));
                review.push(format!("待复核：{tag} 接管壁厚与配对法兰压力等级当前按默认值 1.6 MPa 填充"));
            } else {
                review.push("未找到可挂载管口的主壳体".to_string());
            }
            continue;
        }

        // 9. 批量修改材料
        if line.contains("材料改为") || line.contains("换材") || line.contains("改材") {
            if let Some(new_mat) = extract_material_token(line) {
                let updated = apply_material_change_from_ai(app, line, &new_mat);
                if updated > 0 {
                    mutated_model = true;
                    executed.push(format!("已将 {updated} 个构件材料更新为 {new_mat}"));
                } else {
                    review.push(format!("未找到需要改为 {new_mat} 的目标构件，请先选中构件或写明「全部」"));
                }
            } else {
                review.push("未识别到目标材料牌号（如 Q345R / S30408 / S31603 / 16MnIII）".to_string());
            }
            continue;
        }

        review.push(format!(
            "暂未识别指令「{line}」（支持：平移/旋转管口、改壁厚/口径/长度、增删鞍座/接管、换材、设液位、门禁自检）"
        ));
    }

    if let Some(tx) = undo_tx {
        app.engine.commit_undo_transaction(tx, mutated_model);
    }

    let summary = if executed.is_empty() {
        "本次未派发模型修改命令，请查看下方待复核提示。".to_string()
    } else {
        format!("本次共执行 {} 项模型更新（全部已入栈 Undo，可随时 Ctrl+Z 撤销）。", executed.len())
    };
    app.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary,
        executed_steps: executed,
        review_items: review,
    });
}

fn extract_last_number(s: &str) -> Option<f64> {
    let mut last: Option<f64> = None;
    let mut buf = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            buf.push(ch);
        } else if !buf.is_empty() {
            if let Ok(v) = buf.parse::<f64>() {
                last = Some(v);
            }
            buf.clear();
        }
    }
    if !buf.is_empty()
        && let Ok(v) = buf.parse::<f64>()
    {
        last = Some(v);
    }
    last
}

fn extract_after_prefix_number(s: &str, prefix: &str) -> Option<f64> {
    let pos = s.find(prefix)?;
    let rest = &s[pos + prefix.len()..];
    let mut buf = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            buf.push(ch);
        } else if !buf.is_empty() {
            break;
        }
    }
    buf.parse::<f64>().ok()
}

fn extract_nozzle_tag(s: &str) -> Option<String> {
    for tok in s.split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '：' | ':')) {
        let t = tok.trim();
        let up = t.to_ascii_uppercase();
        let mut chars = t.chars();
        if let Some(first) = chars.next()
            && first.is_ascii_alphabetic()
            && !up.starts_with("DN")
            && !up.starts_with("PN")
            && !up.starts_with("CL")
            && extract_material_token(t).is_none()
            && chars.clone().any(|c| c.is_ascii_digit())
            && t.len() <= 6
        {
            return Some(t.to_string());
        }
    }
    None
}

fn extract_material_token(s: &str) -> Option<String> {
    let known = [
        "Q345R", "Q245R", "Q370R", "16MnDR", "S30408", "S31603", "S32168", "16MnII", "16MnIII",
        "Q235B", "20#",
    ];
    for m in known {
        if s.to_ascii_uppercase().contains(&m.to_ascii_uppercase()) {
            return Some(m.to_string());
        }
    }
    None
}

fn dispatch_atomic_batch(app: &mut PvStudioApp, label: &str, commands: Vec<EngineCommand>) {
    match commands.len() {
        0 => {}
        1 => {
            if let Some(cmd) = commands.into_iter().next() {
                app.engine.dispatch(cmd);
            }
        }
        _ => {
            app.engine.dispatch(EngineCommand::BatchTransaction {
                label: label.to_string(),
                commands,
            });
        }
    }
}

fn extract_move_distance(line: &str) -> Option<f64> {
    for verb in [
        "往左移动", "往右移动", "往上移动", "往下移动", "左移", "右移", "上移", "下移", "移动",
    ] {
        if let Some(val) = extract_after_prefix_number(line, verb) {
            return Some(val);
        }
    }
    extract_last_number(line)
}

fn contains_tag_token(haystack_upper: &str, token_upper: &str) -> bool {
    if token_upper.is_empty() {
        return false;
    }
    let bytes = haystack_upper.as_bytes();
    let tlen = token_upper.len();
    let mut start = 0;
    while let Some(rel) = haystack_upper[start..].find(token_upper) {
        let idx = start + rel;
        let end = idx + tlen;
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        let step = haystack_upper[idx..].chars().next().map_or(1, char::len_utf8);
        start = idx + step;
    }
    false
}

fn resolve_named_or_selected_attachments(
    app: &PvStudioApp,
    line: &str,
) -> Vec<(pv_model::NodeId, String, String, AttachmentKind)> {
    let Some(tab) = app.engine.current() else {
        return Vec::new();
    };
    let upper = line.to_ascii_uppercase();
    let mut matched = Vec::new();
    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                let core = att
                    .name
                    .split('(')
                    .next()
                    .unwrap_or(&att.name)
                    .trim()
                    .to_ascii_uppercase();
                if !core.is_empty() && contains_tag_token(&upper, &core) {
                    matched.push((att.id, att.name.clone(), att.material.clone(), att.kind.clone()));
                }
            }
        }
    }
    if matched.is_empty()
        && let Some(sel_id) = tab.selected_node
        && let Some(att) = tab.doc.find_attachment(sel_id)
    {
        matched.push((att.id, att.name.clone(), att.material.clone(), att.kind.clone()));
    }
    matched
}

fn shift_attachment_axial(kind: &mut AttachmentKind, delta_mm: f64) -> Option<f64> {
    match kind {
        AttachmentKind::Nozzle { axial_offset_mm, .. }
        | AttachmentKind::Saddle { axial_offset_mm, .. }
        | AttachmentKind::SupportLug { axial_offset_mm, .. }
        | AttachmentKind::SupportLeg { axial_offset_mm, .. }
        | AttachmentKind::LiftingLug { axial_offset_mm, .. }
        | AttachmentKind::SightGlass { axial_offset_mm, .. }
        | AttachmentKind::LevelGauge { axial_offset_mm, .. }
        | AttachmentKind::Handhole { axial_offset_mm, .. }
        | AttachmentKind::StiffeningRing { axial_offset_mm, .. }
        | AttachmentKind::BracketSupport { axial_offset_mm, .. }
        | AttachmentKind::CustomPart { axial_offset_mm, .. } => {
            *axial_offset_mm = (*axial_offset_mm + delta_mm).max(0.0);
            Some(*axial_offset_mm)
        }
        _ => None,
    }
}

fn set_attachment_angle(kind: &mut AttachmentKind, deg: f64) -> bool {
    match kind {
        AttachmentKind::Nozzle { angle_deg, .. }
        | AttachmentKind::SightGlass { angle_deg, .. }
        | AttachmentKind::LevelGauge { angle_deg, .. }
        | AttachmentKind::Handhole { angle_deg, .. }
        | AttachmentKind::SafetyReliefDevice { angle_deg, .. }
        | AttachmentKind::BreatherAndArrestor { angle_deg, .. }
        | AttachmentKind::DrainAndVentSet { angle_deg, .. }
        | AttachmentKind::CustomPart { angle_deg, .. }
        | AttachmentKind::Ladder { angle_deg, .. } => {
            *angle_deg = deg;
            true
        }
        AttachmentKind::SupportLug { start_angle_deg, .. }
        | AttachmentKind::SupportLeg { start_angle_deg, .. }
        | AttachmentKind::LiftingLug { start_angle_deg, .. }
        | AttachmentKind::BracketSupport { start_angle_deg, .. }
        | AttachmentKind::Platform { start_angle_deg, .. } => {
            *start_angle_deg = deg;
            true
        }
        _ => false,
    }
}

fn apply_dimension_change_from_ai(
    app: &mut PvStudioApp,
    line: &str,
    val: f64,
    executed: &mut Vec<String>,
) -> usize {
    let mut main_cmds = Vec::new();
    let mut att_cmds = Vec::new();

    if line.contains("口径") || line.to_ascii_uppercase().contains("DN") {
        let targets = resolve_named_or_selected_attachments(app, line);
        for (id, nm, mat, mut kind) in targets {
            if let AttachmentKind::Nozzle { dn_mm, .. } = &mut kind {
                *dn_mm = val.clamp(15.0, 2000.0);
                att_cmds.push((id, nm, mat, kind, format!("口径 → DN{val:.0}")));
            }
        }
    } else if let Some(tab) = app.engine.current() {
        let sel = tab.selected_node;
        let hit_cyl = line.contains("筒体") || line.contains("筒节");
        let hit_head = line.contains("封头");
        let has_explicit_kind = hit_cyl || hit_head;
        let is_len = line.contains("长度");
        for ap in &tab.doc.assemblies {
            for mc in &ap.main_chain {
                let matched_mc = if has_explicit_kind {
                    (hit_cyl && matches!(mc.kind, MainComponentKind::Cylinder { .. }))
                        || (hit_head
                            && matches!(
                                mc.kind,
                                MainComponentKind::EllipticalHead { .. }
                                    | MainComponentKind::SphericalDishedHead { .. }
                            ))
                } else {
                    sel == Some(mc.id)
                };
                if !matched_mc {
                    continue;
                }
                let mut kind = mc.kind.clone();
                let desc = if is_len {
                    match &mut kind {
                        MainComponentKind::Cylinder { length_mm, .. }
                        | MainComponentKind::Cone { length_mm, .. } => {
                            *length_mm = val.clamp(100.0, 30000.0);
                            Some(format!("长度 → {val:.0}mm"))
                        }
                        _ => None,
                    }
                } else {
                    match &mut kind {
                        MainComponentKind::Cylinder { thickness_mm, .. }
                        | MainComponentKind::EllipticalHead { thickness_mm, .. }
                        | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                        | MainComponentKind::Cone { thickness_mm, .. }
                        | MainComponentKind::SphereShell { thickness_mm, .. }
                        | MainComponentKind::Skirt { thickness_mm, .. } => {
                            *thickness_mm = val.clamp(3.0, 250.0);
                            Some(format!("壁厚 → {val:.1}mm"))
                        }
                        _ => None,
                    }
                };
                if let Some(d) = desc {
                    main_cmds.push((mc.id, mc.name.clone(), mc.material.clone(), kind, d));
                }
            }
        }
    }

    let count = main_cmds.len() + att_cmds.len();
    let mut cmds = Vec::with_capacity(count);
    for (id, nm, mat, kind, d) in main_cmds {
        cmds.push(EngineCommand::UpdateMainComponent {
            node_id: id,
            name: nm.clone(),
            material: mat,
            kind,
        });
        executed.push(format!("{nm} {d}"));
    }
    for (id, nm, mat, kind, d) in att_cmds {
        cmds.push(EngineCommand::UpdateAttachment {
            node_id: id,
            name: nm.clone(),
            material: mat,
            kind,
        });
        executed.push(format!("{nm} {d}"));
    }
    dispatch_atomic_batch(app, "AI 批量修改尺寸", cmds);
    count
}

fn find_first_saddle_context(
    app: &PvStudioApp,
) -> Option<(pv_model::NodeId, f64, f64, f64, f64, f64, SaddleDetailSpec)> {
    let tab = app.engine.current()?;
    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::Saddle {
                    axial_offset_mm,
                    center_height_mm,
                    wrap_angle_deg,
                    width_mm,
                    spec,
                } = &att.kind
                {
                    return Some((
                        mc.id,
                        *axial_offset_mm,
                        mc.kind.end_diameter_mm(),
                        *width_mm,
                        *center_height_mm,
                        *wrap_angle_deg,
                        spec.clone(),
                    ));
                }
            }
        }
    }
    let pid = crate::dialogs::resolve_target_main_id(app)?;
    let di = app.suggested_diameter_mm();
    Some((
        pid,
        500.0,
        di,
        240.0,
        di * 0.68 + 200.0,
        120.0,
        SaddleDetailSpec::default(),
    ))
}

fn apply_material_change_from_ai(app: &mut PvStudioApp, line: &str, new_mat: &str) -> usize {
    let apply_all = line.contains("全部") || line.contains("整机");
    let hit_cyl = line.contains("筒体") || line.contains("筒节");
    let hit_head = line.contains("封头");
    let upper = line.to_ascii_uppercase();
    let mut main_cmds = Vec::new();
    let mut att_cmds = Vec::new();
    if let Some(tab) = app.engine.current() {
        let sel = tab.selected_node;
        for ap in &tab.doc.assemblies {
            for mc in &ap.main_chain {
                let named_mc = !apply_all
                    && ((hit_cyl && matches!(mc.kind, MainComponentKind::Cylinder { .. }))
                        || (hit_head
                            && matches!(
                                mc.kind,
                                MainComponentKind::EllipticalHead { .. }
                                    | MainComponentKind::SphericalDishedHead { .. }
                            )));
                if apply_all || named_mc {
                    main_cmds.push(EngineCommand::UpdateMainComponent {
                        node_id: mc.id,
                        name: mc.name.clone(),
                        material: new_mat.to_string(),
                        kind: mc.kind.clone(),
                    });
                }
                for att in &mc.attachments {
                    let core = att
                        .name
                        .split('(')
                        .next()
                        .unwrap_or(&att.name)
                        .trim()
                        .to_ascii_uppercase();
                    let named_att = !apply_all && !core.is_empty() && contains_tag_token(&upper, &core);
                    if apply_all || named_att {
                        att_cmds.push(EngineCommand::UpdateAttachment {
                            node_id: att.id,
                            name: att.name.clone(),
                            material: new_mat.to_string(),
                            kind: att.kind.clone(),
                        });
                    }
                }
            }
        }
        // 若未在指令中指定全局/类别/具体位号，则回退作用于当前选中构件
        if main_cmds.is_empty()
            && att_cmds.is_empty()
            && let Some(sid) = sel
        {
            if let Some(mc) = tab.doc.find_main(sid) {
                main_cmds.push(EngineCommand::UpdateMainComponent {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    material: new_mat.to_string(),
                    kind: mc.kind.clone(),
                });
            } else if let Some(att) = tab.doc.find_attachment(sid) {
                att_cmds.push(EngineCommand::UpdateAttachment {
                    node_id: att.id,
                    name: att.name.clone(),
                    material: new_mat.to_string(),
                    kind: att.kind.clone(),
                });
            }
        }
    }
    let count = main_cmds.len() + att_cmds.len();
    let mut cmds = Vec::with_capacity(count);
    cmds.extend(main_cmds);
    cmds.extend(att_cmds);
    dispatch_atomic_batch(app, &format!("AI 批量换材为 {new_mat}"), cmds);
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_tag_token_respects_ascii_word_boundaries_and_utf8() {
        assert!(!contains_tag_token("N10 往右移动 300", "N1"));
        assert!(contains_tag_token("N1,N2 往右移动 300", "N1"));
        assert!(contains_tag_token("N1,N2 往右移动 300", "N2"));
        assert!(contains_tag_token("把N1往左移300", "N1"));
        assert!(contains_tag_token("鞍座1 往右移 200", "鞍座1"));
        assert!(!contains_tag_token("鞍座10 往右移 200", "鞍座1"));
    }

    #[test]
    fn extract_move_distance_prefers_number_after_move_verb() {
        assert_eq!(extract_move_distance("N1,N2 往右移动 300"), Some(300.0));
        assert_eq!(extract_move_distance("N1 左移 400 给 N2 腾空"), Some(400.0));
        assert_eq!(extract_move_distance("N1 往左移动 250mm"), Some(250.0));
    }

    #[test]
    fn extract_nozzle_tag_ignores_material_grades() {
        assert_eq!(extract_nozzle_tag("增加接管 Q345R DN150"), None);
        assert_eq!(extract_nozzle_tag("增加接管 S30408 N5 DN200"), Some("N5".to_string()));
    }
}
