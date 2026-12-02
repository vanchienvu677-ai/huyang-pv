//! 右侧停靠 / 独立悬浮「AI 工艺建模」面板（工艺理解 · 参数建模 · 多源工程文件摄入）
//!
//! 基于 PVStudio 统一的 `EngineCommand` 单一事务通道（天然支持撤销/重做）：
//! - 离线确定性工程指令解析：支持自然语言批量平移管口、旋转方位角、修改壁厚/口径/长度、
//!   增加鞍座/接管/人孔、删除构件、批量换材、设置液位可视化、全机门禁自检
//! - 多源工程文件摄入：支持 CSV/TSV（管口表与两区设计表）、DesignSpec/SW6 JSON、
//!   2D DXF 文本表、.pvdoc/.ghpv 参考底模改型与 TXT/MD 工艺条件文本

use crate::PvStudioApp;
use crate::acp_client::{
    AcpAgentPreset, AcpConfig, AcpEvent, AcpModelInfo, AcpPendingPermission, AcpSession,
    discover_installed_presets,
};
use crate::ai_agent::{
    AgentEvent, AiAgentConfig, AiAgentRunner, AiProviderPreset, build_agent_system_prompt,
    resolve_env_api_key, run_tool_on_engine,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_ai::runtime::ai_tools::{AiToolContext, dispatch_ai_tool};
use pv_engine::EngineCommand;
use pv_model::{AttachmentKind, MainComponentKind, NozzleFlangeSpec, PartVisual, SaddleDetailSpec};
use pv_ui_kit::theme;
use serde_json::json;
use std::collections::HashMap;
use std::fmt::Write as _;

/// AI 工艺建模运行引擎模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiRunMode {
    /// 纯本地离线确定性指令引擎
    Offline,
    /// 通过 ACP 协议连接本机已安装代理（Codex / Claude Code / OpenCode / Gemini）
    Acp,
    /// 通过 OpenAI 兼容 HTTP API 多轮 Tool-Calling 驱动
    OpenAiApi,
}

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
#[derive(Debug)]
pub struct AiModelingState {
    pub messages: Vec<AiChatMessage>,
    pub input_draft: String,
    pub attach_path_draft: String,
    pub show_attach_bar: bool,
    pub show_settings: bool,
    pub detached_window: bool,
    pub run_mode: AiRunMode,
    pub agent_config: AiAgentConfig,
    pub agent_runner: Option<AiAgentRunner>,
    pub acp_config: AcpConfig,
    pub acp_session: Option<AcpSession>,
    pub acp_connected: bool,
    pub acp_agent_label: String,
    pub acp_auth_label: String,
    pub acp_status: String,
    pub acp_models: Vec<AcpModelInfo>,
    pub acp_current_model: String,
    pub acp_streaming_reply: String,
    pub acp_pending_permission: Option<AcpPendingPermission>,
    pub acp_queued_prompt: Option<String>,
    pub acp_first_turn: bool,
    pub acp_busy: bool,
    pub acp_detected: Vec<(AcpAgentPreset, bool)>,
    pub pending_progress: Option<String>,
    pub pending_steps: Vec<String>,
    pub pending_mutated: bool,
    pub test_conn_status: Option<(bool, String)>,
    /// 可撤销 AI 对话卡片索引 -> 生效时绑定的 `(tab_uid, scene_revision)`（防标签重排或模型推进后误撤最新修改）
    pub undoable_msg_revisions: HashMap<usize, (u64, u64)>,
    pub picker: crate::project_dialogs::AsyncNativePicker,
    /// AI 非敏感偏好是否已完成首帧加载（`ai_prefs` 会话内持久化，见 `crate::ai_prefs`）
    pub prefs_loaded: bool,
    /// 上一帧偏好快照文本（`ai_prefs` 变更检测用，变更即原子写盘）
    pub saved_prefs_snapshot: String,
}

impl Default for AiModelingState {
    fn default() -> Self {
        let detected_pairs = discover_installed_presets();
        let detected_flags: Vec<(AcpAgentPreset, bool)> = detected_pairs
            .iter()
            .map(|(p, path)| (*p, path.is_some()))
            .collect();
        let has_acp = detected_flags.iter().any(|(_, ok)| *ok);
        let agent_config = AiAgentConfig::default();
        let run_mode = if has_acp {
            AiRunMode::Acp
        } else if agent_config.enabled_llm {
            AiRunMode::OpenAiApi
        } else {
            AiRunMode::Offline
        };
        Self {
            messages: vec![AiChatMessage {
                is_user: false,
                summary: "已就绪（支持 ACP 本机代理直连、OpenAI 兼容 API 智能体及离线确定性工程指令，全部改动支持 Ctrl+Z 撤销）。可直接输入需求，或通过「+ 添加文件」导入 Excel(.xlsx)/Word(.docx)/CSV/JSON/DXF/.pvdoc/.ghpv 协同建模。".to_string(),
                executed_steps: Vec::new(),
                review_items: vec![
                    "示例 1：增加一个右边的鞍座，距离第一个鞍座1000".to_string(),
                    "示例 2：N1,N2 往右移动 300；N1 方位角改为 90".to_string(),
                    "示例 3：测量 N1 到 N2 的净距；试算压力 2.0 MPa".to_string(),
                    "示例 4：把筒体壁厚改为 18；液位设为 65%；全机门禁自检".to_string(),
                ],
            }],
            input_draft: String::new(),
            attach_path_draft: crate::default_output_file_path("nozzles.csv"),
            show_attach_bar: false,
            show_settings: false,
            detached_window: false,
            run_mode,
            agent_config,
            agent_runner: None,
            acp_config: AcpConfig::default(),
            acp_session: None,
            acp_connected: false,
            acp_agent_label: String::new(),
            acp_auth_label: String::new(),
            acp_status: if has_acp {
                "就绪（首次发送消息或点击「连接」自动启动本机 ACP 代理并挂载实时 MCP）".to_string()
            } else {
                "未在本机探测到 codex-acp/claude-agent-acp/opencode/gemini，可配置自定义命令或切换其他模式".to_string()
            },
            acp_models: Vec::new(),
            acp_current_model: String::new(),
            acp_streaming_reply: String::new(),
            acp_pending_permission: None,
            acp_queued_prompt: None,
            acp_first_turn: true,
            acp_busy: false,
            acp_detected: detected_flags,
            pending_progress: None,
            pending_steps: Vec::new(),
            pending_mutated: false,
            test_conn_status: None,
            undoable_msg_revisions: HashMap::new(),
            picker: crate::project_dialogs::AsyncNativePicker::default(),
            prefs_loaded: false,
            saved_prefs_snapshot: String::new(),
        }
    }
}

/// 渲染独立悬浮「AI 工艺建模」窗口
pub fn show_detached_ai_window(app: &mut PvStudioApp, ctx: &egui::Context) {
    if !app.agent.ai_modeling.detached_window {
        return;
    }
    let mut open = app.agent.ai_modeling.detached_window;
    crate::dialog_helpers::cad_floating_window_canvas(
        ctx,
        "pv_dlg_ai_detached",
        "AI 工艺建模 — 独立窗口 (工艺理解 · 参数建模)",
        [420.0, 560.0],
        &mut open,
        |ui| {
            render_ai_modeling_body(app, ui, true);
        },
    );
    app.agent.ai_modeling.detached_window = open;
}

/// 渲染右侧停靠「AI 工艺建模」页签
pub fn render_ai_modeling_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    if app.agent.ai_modeling.detached_window {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(
                RichText::new("AI 工艺建模当前处于「独立窗口」模式")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            if ui.button("收回至右侧停靠栏").clicked() {
                app.agent.ai_modeling.detached_window = false;
            }
        });
        return;
    }
    render_ai_modeling_body(app, ui, false);
}

/// AI 面板消息区下方「输入栈」的让位布局（`feat/audit-v2-full` 的 `87f091f` 按主干现状移植）。
///
/// 输入栈 = 选中感知条 / 附件条 / ACP 权限卡 / 运行状态条 / 输入框 / 按钮行，其中多段按
/// 条件显隐。旧实现把消息区写死为 `(可用高 − 144).clamp(120, 440)`：条件条出现时叠加高度
/// 把发送按钮顶出面板，大屏又因 440 上限留白。这里沿用属性栏底部停靠区的做法——输入栈
/// 高度逐帧**实测**并以 `egui` temp data 缓存，消息区按「可用高 − 上帧实测输入栈高」取高，
/// 条件元素出现 / 消失时下一帧自动让位；不再设上限，大屏吃满剩余高度。
///
/// 与原提交的差异：原提交把实测起点记在消息区**之前**，会把消息区自身高度一并计入缓存，
/// 对话超长时形成二帧振荡并持续请求重绘；移植版把起点移到消息区之后，只实测输入栈，
/// 一次收敛。
#[derive(Debug, Clone, Copy)]
struct AiBottomStackFit {
    height_id: egui::Id,
}

/// 输入栈高度尚未实测时的缺省值（与旧实现写死的 144px 一致）
const AI_BOTTOM_STACK_DEFAULT_H: f32 = 144.0;
/// 消息区最小高度：可用高度不足以同时容纳消息区与输入栈时消息区保底（输入栈随之被裁切）
const AI_MESSAGES_MIN_H: f32 = 120.0;
/// 实测高度与缓存相差超过该值才写回并请求重绘，避免逐帧抖动
const AI_BOTTOM_STACK_H_EPSILON: f32 = 0.5;

/// 消息区高度 = 可用高 − 上帧实测输入栈高（不低于下限；不设上限，大屏吃满剩余高度）
fn ai_messages_height(available_h: f32, cached_stack_h: f32) -> f32 {
    let usable = if available_h.is_finite() {
        available_h
    } else {
        0.0
    };
    let stack = if cached_stack_h.is_finite() {
        cached_stack_h
    } else {
        AI_BOTTOM_STACK_DEFAULT_H
    };
    (usable - stack).max(AI_MESSAGES_MIN_H)
}

/// 输入栈实测高度与缓存是否已发生实质变化（需要写回并重绘）
fn ai_stack_height_changed(measured_h: f32, cached_h: f32) -> bool {
    measured_h.is_finite() && (measured_h - cached_h).abs() > AI_BOTTOM_STACK_H_EPSILON
}

impl AiBottomStackFit {
    /// 停靠栏与独立窗口各自缓存（二者宽度不同、文字换行高度不同，输入栈高度也不同）
    fn new(is_detached: bool) -> Self {
        Self {
            height_id: egui::Id::NULL.with(("pv_ai_input_dock_h", is_detached)),
        }
    }

    /// 上帧实测的输入栈高度（尚未实测时取缺省值）
    fn cached_stack_height(&self, ctx: &egui::Context) -> f32 {
        ctx.data_mut(|d| d.get_temp::<f32>(self.height_id))
            .unwrap_or(AI_BOTTOM_STACK_DEFAULT_H)
    }

    /// 消息区应取的高度
    fn messages_height(&self, ui: &Ui) -> f32 {
        ai_messages_height(ui.available_height(), self.cached_stack_height(ui.ctx()))
    }

    /// 消息区结束后、输入栈第一段之前调用：记录输入栈栈顶
    fn begin_stack(&self, ui: &Ui) -> AiBottomStackProbe {
        AiBottomStackProbe {
            fit: *self,
            top_y: ui.cursor().top(),
        }
    }
}

/// 输入栈实测探针（[`AiBottomStackFit::begin_stack`] 发起，`end_stack` 结算）
struct AiBottomStackProbe {
    fit: AiBottomStackFit,
    top_y: f32,
}

impl AiBottomStackProbe {
    /// 输入栈绘制结束后调用：实测高度写回缓存；高度发生变化时请求下一帧重绘并返回 `true`
    fn end_stack(self, ui: &Ui) -> bool {
        let measured = (ui.cursor().top() - self.top_y).max(0.0);
        if !ai_stack_height_changed(measured, self.fit.cached_stack_height(ui.ctx())) {
            return false;
        }
        ui.ctx()
            .data_mut(|d| d.insert_temp(self.fit.height_id, measured));
        ui.ctx().request_repaint();
        true
    }
}

fn render_ai_modeling_body(app: &mut PvStudioApp, ui: &mut Ui, is_detached: bool) {
    // 非敏感偏好会话内持久化：首帧加载、此后每帧比对快照变更即原子写盘
    crate::ai_prefs::sync_ai_prefs(&mut app.agent.ai_modeling);
    // 顶部会话栏（AI 建模 + 运行模式徽标 / 报告 / 独立窗口 / 新建对话 / 设置）
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("AI 建模")
                .size(12.2)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        let (mode_lbl, mode_color) = match app.agent.ai_modeling.run_mode {
            AiRunMode::Offline => ("离线指令".to_string(), theme::TEXT_MUTED),
            AiRunMode::Acp => {
                if app.agent.ai_modeling.acp_connected {
                    let who = if app.agent.ai_modeling.acp_agent_label.is_empty() {
                        app.agent.ai_modeling.acp_config.preset.label().to_string()
                    } else {
                        app.agent.ai_modeling.acp_agent_label.clone()
                    };
                    (format!("ACP · {who}"), theme::WORKSHOP_GREEN)
                } else {
                    (
                        format!(
                            "ACP · {} (未连)",
                            app.agent.ai_modeling.acp_config.preset.label()
                        ),
                        Color32::from_rgb(168, 92, 16),
                    )
                }
            }
            AiRunMode::OpenAiApi => {
                if app.agent.ai_modeling.agent_config.has_usable_credentials() {
                    ("API 智能体".to_string(), theme::WORKSHOP_GREEN)
                } else {
                    ("API 待配 Key".to_string(), Color32::from_rgb(168, 92, 16))
                }
            }
        };
        ui.label(
            RichText::new(format!("[{mode_lbl}]"))
                .size(9.8)
                .color(mode_color),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if ui.small_button("设置").clicked() {
                app.agent.ai_modeling.show_settings = !app.agent.ai_modeling.show_settings;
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
                app.agent.ai_modeling.detached_window = true;
            }
            if ui
                .small_button("新建")
                .on_hover_text("清空当前对话并开启新会话")
                .clicked()
            {
                if let Some(runner) = app.agent.ai_modeling.agent_runner.take() {
                    runner
                        .cancel_flag
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                if let Some(sess) = &app.agent.ai_modeling.acp_session {
                    if app.agent.ai_modeling.acp_busy {
                        sess.cancel();
                    }
                    sess.reset_session();
                }
                let keep_detached = app.agent.ai_modeling.detached_window;
                app.agent.ai_modeling.messages = AiModelingState::default().messages;
                app.agent.ai_modeling.input_draft.clear();
                app.agent.ai_modeling.acp_streaming_reply.clear();
                app.agent.ai_modeling.acp_pending_permission = None;
                app.agent.ai_modeling.acp_queued_prompt = None;
                app.agent.ai_modeling.acp_first_turn = true;
                app.agent.ai_modeling.acp_busy = false;
                app.agent.ai_modeling.pending_progress = None;
                app.agent.ai_modeling.pending_steps.clear();
                app.agent.ai_modeling.pending_mutated = false;
                app.agent.ai_modeling.undoable_msg_revisions.clear();
                app.agent.ai_modeling.detached_window = keep_detached;
                app.agent.agent_activity.is_busy = false;
            }
        });
    });

    if app.agent.ai_modeling.show_settings {
        ui.add_space(3.0);
        Frame::new()
            .fill(theme::SURFACE_TOP)
            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 5))
            .show(ui, |ui| {
                // 三段式运行引擎切换
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                    ui.label(RichText::new("模式:").size(10.3).strong().color(theme::ACCENT_DARK));
                    for (mode, lbl) in [
                        (AiRunMode::Acp, "ACP 本地代理"),
                        (AiRunMode::OpenAiApi, "API 直连"),
                        (AiRunMode::Offline, "离线指令"),
                    ] {
                        let active = app.agent.ai_modeling.run_mode == mode;
                        if ui.selectable_label(active, RichText::new(lbl).size(10.2)).clicked() {
                            app.agent.ai_modeling.run_mode = mode;
                            app.agent.ai_modeling.agent_config.enabled_llm = mode == AiRunMode::OpenAiApi;
                        }
                    }
                });
                ui.separator();

                match app.agent.ai_modeling.run_mode {
                    AiRunMode::Acp => {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(3.0, 2.0);
                            ui.label(RichText::new("代理:").size(10.3).color(theme::TEXT_SECONDARY));
                            for preset in [
                                AcpAgentPreset::Codex,
                                AcpAgentPreset::ClaudeCode,
                                AcpAgentPreset::OpenCode,
                                AcpAgentPreset::Gemini,
                                AcpAgentPreset::Custom,
                            ] {
                                let installed = app
                                    .agent.ai_modeling
                                    .acp_detected
                                    .iter()
                                    .find(|(p, _)| *p == preset)
                                    .is_some_and(|(_, ok)| *ok);
                                let lbl = if preset == AcpAgentPreset::Custom || !installed {
                                    preset.label().to_string()
                                } else {
                                    format!("● {}", preset.label())
                                };
                                let selected = app.agent.ai_modeling.acp_config.preset == preset;
                                if ui
                                    .selectable_label(selected, RichText::new(lbl).size(10.0))
                                    .on_hover_text(if installed {
                                        "已在本机探测到该 ACP 代理"
                                    } else if preset == AcpAgentPreset::Custom {
                                        "手动填入任意兼容 ACP v1 的命令行代理"
                                    } else {
                                        "未在 PATH / Homebrew / ~/.local/bin 中检测到，可先安装后重扫"
                                    })
                                    .clicked()
                                    && app.agent.ai_modeling.acp_config.preset != preset
                                {
                                    app.agent.ai_modeling.acp_config.preset = preset;
                                    // 切换代理时断开旧会话，避免混淆
                                    app.agent.ai_modeling.acp_session = None;
                                    app.agent.ai_modeling.acp_connected = false;
                                    app.agent.ai_modeling.acp_models.clear();
                                    app.agent.ai_modeling.acp_current_model.clear();
                                    app.agent.ai_modeling.acp_agent_label.clear();
                                    app.agent.ai_modeling.acp_auth_label.clear();
                                }
                            }
                        });

                        if app.agent.ai_modeling.acp_config.preset == AcpAgentPreset::Custom {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("命令:").size(10.3));
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.agent.ai_modeling.acp_config.custom_command)
                                        .hint_text("如 codex-acp 或 /path/to/agent")
                                        .desired_width(155.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("参数:").size(10.3));
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.agent.ai_modeling.acp_config.custom_args)
                                        .hint_text("可选，空格分隔（如 --acp）")
                                        .desired_width(155.0),
                                );
                            });
                        }

                        ui.checkbox(
                            &mut app.agent.ai_modeling.acp_config.attach_mcp_server,
                            RichText::new("会话启动时自动挂载 PVStudio 实时 MCP 控制工具").size(10.1),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(
                                &mut app.agent.ai_modeling.acp_config.auto_approve_mcp_tools,
                                RichText::new("自动放行建模/测距/自检工具").size(10.1),
                            );
                            ui.checkbox(
                                &mut app.agent.ai_modeling.acp_config.auto_approve_all,
                                RichText::new("全部免审批").size(10.1),
                            );
                        });
                        // 审核 P1-S3：全部免审批开启时显示高危提示（文件写删/终端/网络仍需人工确认）
                        if app.agent.ai_modeling.acp_config.auto_approve_all {
                            ui.label(
                                RichText::new(
                                    "⚠ 高危模式：全部免审批已开启（仅画布内可逆建模操作自动放行，文件写入删除 / 终端 / 网络请求仍需人工确认；该开关不跨会话保留）",
                                )
                                .size(10.0)
                                .color(Color32::from_rgb(217, 119, 6)),
                            );
                        }

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                            let btn_lbl = if app.agent.ai_modeling.acp_connected {
                                "重连 ACP"
                            } else {
                                "连接 ACP"
                            };
                            if ui.small_button(btn_lbl).clicked() {
                                connect_acp_session(app, ui.ctx());
                            }
                            if app.agent.ai_modeling.acp_session.is_some()
                                && ui.small_button("断开").clicked()
                            {
                                app.agent.ai_modeling.acp_session = None;
                                app.agent.ai_modeling.acp_connected = false;
                                app.agent.ai_modeling.acp_busy = false;
                                app.agent.ai_modeling.pending_progress = None;
                                app.agent.ai_modeling.acp_status = "已手动断开 ACP 会话".to_string();
                                app.agent.agent_activity.is_busy = false;
                            }
                            if ui.small_button("扫描本机代理").clicked() {
                                app.agent.ai_modeling.acp_detected = discover_installed_presets()
                                    .into_iter()
                                    .map(|(p, path)| (p, path.is_some()))
                                    .collect();
                            }
                        });

                        if !app.agent.ai_modeling.acp_models.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("模型:").size(10.3));
                                let current_id = app.agent.ai_modeling.acp_current_model.clone();
                                let selected_label = app
                                    .agent.ai_modeling
                                    .acp_models
                                    .iter()
                                    .find(|m| m.model_id == current_id)
                                    .map(|m| m.name.as_str())
                                    .unwrap_or(if current_id.is_empty() {
                                        "默认模型"
                                    } else {
                                        current_id.as_str()
                                    });
                                let mut picked_model: Option<String> = None;
                                egui::ComboBox::from_id_salt(("pv_acp_model_combo", is_detached))
                                    .selected_text(selected_label)
                                    .width(175.0)
                                    .show_ui(ui, |ui| {
                                        for m in &app.agent.ai_modeling.acp_models {
                                            if ui
                                                .selectable_label(
                                                    m.model_id == current_id,
                                                    format!("{} ({})", m.name, m.model_id),
                                                )
                                                .clicked()
                                            {
                                                picked_model = Some(m.model_id.clone());
                                            }
                                        }
                                    });
                                if let Some(mid) = picked_model {
                                    app.agent.ai_modeling.acp_current_model = mid.clone();
                                    if let Some(sess) = &app.agent.ai_modeling.acp_session {
                                        sess.set_model(mid);
                                    }
                                }
                            });
                        }

                        if !app.agent.ai_modeling.acp_status.is_empty() {
                            let st_color = if app.agent.ai_modeling.acp_connected {
                                theme::WORKSHOP_GREEN
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            ui.label(
                                RichText::new(&app.agent.ai_modeling.acp_status)
                                    .size(9.8)
                                    .color(st_color),
                            );
                        }
                        if !app.agent.ai_modeling.acp_auth_label.is_empty() {
                            ui.label(
                                RichText::new(format!("鉴权状态：{}", app.agent.ai_modeling.acp_auth_label))
                                    .size(9.6)
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    }
                    AiRunMode::OpenAiApi => {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(3.0, 2.0);
                            ui.label(RichText::new("预设:").size(10.3).color(theme::TEXT_SECONDARY));
                            for preset in [
                                AiProviderPreset::DeepSeek,
                                AiProviderPreset::OpenAi,
                                AiProviderPreset::Qwen,
                                AiProviderPreset::Ollama,
                                AiProviderPreset::Custom,
                            ] {
                                let selected = app.agent.ai_modeling.agent_config.provider == preset;
                                if ui.selectable_label(selected, RichText::new(preset.label()).size(10.0)).clicked() {
                                    app.agent.ai_modeling.agent_config.provider = preset;
                                    app.agent.ai_modeling.agent_config.api_endpoint = preset.default_endpoint().to_string();
                                    app.agent.ai_modeling.agent_config.api_model = preset.default_model().to_string();
                                    app.agent.ai_modeling.test_conn_status = None;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("模型:").size(10.3));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_model)
                                    .desired_width(155.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("接口:").size(10.3));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_endpoint)
                                    .desired_width(155.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Key:").size(10.3));
                            ui.add(
                                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_key)
                                    .password(true)
                                    .hint_text(if resolve_env_api_key().is_some() {
                                        "已检测到环境变量密钥（留空自动复用）"
                                    } else {
                                        "输入 sk-... 或留空使用 Ollama 本地"
                                    })
                                    .desired_width(155.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("轮次:").size(10.3));
                            ui.add(
                                egui::DragValue::new(&mut app.agent.ai_modeling.agent_config.max_tool_rounds)
                                    .range(1..=16),
                            );
                            if ui.small_button("测试连接").clicked() {
                                match AiAgentRunner::start_connection_test(
                                    &app.agent.ai_modeling.agent_config,
                                    ui.ctx().clone(),
                                ) {
                                    Ok(runner) => {
                                        app.agent.ai_modeling.agent_runner = Some(runner);
                                        app.agent.ai_modeling.test_conn_status =
                                            Some((true, "正在探测接口连通性...".to_string()));
                                    }
                                    Err(e) => {
                                        app.agent.ai_modeling.test_conn_status = Some((false, e));
                                    }
                                }
                            }
                        });
                        if let Some((ok, msg)) = &app.agent.ai_modeling.test_conn_status {
                            ui.label(
                                RichText::new(msg)
                                    .size(9.8)
                                    .color(if *ok {
                                        theme::WORKSHOP_GREEN
                                    } else {
                                        Color32::from_rgb(186, 54, 48)
                                    }),
                            );
                        }
                    }
                    AiRunMode::Offline => {
                        ui.label(
                            RichText::new("当前为离线确定性工程指令模式（无需网络与密钥），支持平移/旋转/壁厚/增删构件/换材/测距/试算与门禁自检。")
                                .size(10.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut app.agent.agent_activity.cursor_visible,
                        RichText::new("视口显示 AI 协同活动徽标").size(10.2),
                    );
                });
                let bridge_note = if let Some(port) = app.agent.agent_activity.bridge_port {
                    format!("MCP 实时桥接：127.0.0.1:{port}（外部 Agent 可直接操控当前视口）")
                } else {
                    format!("MCP 实时桥接：{}", app.agent.agent_activity.bridge_status)
                };
                ui.label(RichText::new(bridge_note).size(9.8).color(theme::TEXT_MUTED));
            });
    }

    ui.add_space(4.0);

    // 快捷指令芯片（1-click 填入常用建模/改图/测距/试算指令）
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
        for (lbl, tpl) in [
            ("+右鞍座", "增加一个右边的鞍座，距离第一个鞍座1000"),
            ("管口移位", "N1,N2 往右移动 300"),
            ("改壁厚", "把筒体壁厚改为 18"),
            ("测距", "测量 N1 到 N2 的净距"),
            ("试算", "试算压力 2.0 MPa"),
            ("液位60%", "液位设为 60%"),
            ("门禁核查", "全机门禁自检"),
        ] {
            if ui
                .small_button(RichText::new(lbl).size(10.3))
                .on_hover_text(tpl)
                .clicked()
            {
                app.agent.ai_modeling.input_draft = tpl.to_string();
            }
        }
    });

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    // 审核 P1-S3：全部免审批开启期间，对话区顶部常驻高危横幅
    if app.agent.ai_modeling.acp_config.auto_approve_all {
        ui.label(
            RichText::new("⚠ 免审批模式运行中：文件写入删除 / 终端 / 网络请求仍需人工确认")
                .size(10.0)
                .color(Color32::from_rgb(217, 119, 6)),
        );
        ui.add_space(2.0);
    }

    // 对话记录区
    let mut logged_feedback: Option<String> = None;
    let mut undo_msg_idx: Option<usize> = None;
    // 输入栈实测高度缓存：条件状态条 / 权限卡出现或消失时消息区下一帧自动让位，
    // 发送按钮不再被顶出面板；同时取消 440 上限，大屏时消息区吃满剩余高度
    let bottom_fit = AiBottomStackFit::new(is_detached);
    let msg_height = bottom_fit.messages_height(ui);
    ScrollArea::vertical()
        .id_salt(("pv_ai_modeling_chat_scroll", is_detached))
        .max_height(msg_height)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for (idx, msg) in app.agent.ai_modeling.messages.iter().enumerate() {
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
                                    if let Some(&(bound_uid, bound_rev)) =
                                        app.agent.ai_modeling.undoable_msg_revisions.get(&idx)
                                    {
                                        let rev_matches = app.engine.current().is_some_and(|t| {
                                            t.tab_uid == bound_uid && t.scene.revision == bound_rev
                                        });
                                        let btn_color = if rev_matches {
                                            theme::ACCENT_BLUE
                                        } else {
                                            theme::TEXT_MUTED
                                        };
                                        let resp = ui
                                            .add_enabled(
                                                rev_matches,
                                                egui::Button::new(
                                                    RichText::new("撤销本轮")
                                                        .size(9.8)
                                                        .color(btn_color),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text(if rev_matches {
                                                "撤销本条 AI 执行的模型修改（等同 Ctrl+Z）"
                                            } else {
                                                "模型版本已推进或已切换标签页，为防止误撤最新改动，请使用 Ctrl+Z 按历史顺序撤销"
                                            });
                                        if rev_matches && resp.clicked() {
                                            undo_msg_idx = Some(idx);
                                        }
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("记录偏差")
                                                    .size(9.8)
                                                    .color(Color32::from_rgb(168, 92, 16)),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("将本条建模偏差沉淀至本地日志目录 ai_failures.jsonl，供后续软件优化与回归测试")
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

            if app.agent.ai_modeling.acp_busy || !app.agent.ai_modeling.acp_streaming_reply.is_empty() {
                Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(Stroke::new(0.9, theme::ACCENT_BLUE))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(7, 5))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("AI 工艺建模 · 实时生成中")
                                    .size(10.2)
                                    .strong()
                                    .color(theme::ACCENT_BLUE),
                            );
                        });
                        if !app.agent.ai_modeling.pending_steps.is_empty() {
                            for step in &app.agent.ai_modeling.pending_steps {
                                ui.label(
                                    RichText::new(format!("• {step}"))
                                        .size(10.0)
                                        .color(theme::WORKSHOP_GREEN),
                                );
                            }
                        }
                        if !app.agent.ai_modeling.acp_streaming_reply.is_empty() {
                            ui.label(
                                RichText::new(&app.agent.ai_modeling.acp_streaming_reply)
                                    .size(10.8)
                                    .color(theme::TEXT_PRIMARY),
                            );
                        }
                    });
                ui.add_space(5.0);
            }
        });

    if let Some(detail) = logged_feedback {
        match crate::ai_file_ingest::append_ai_failure_log(
            "user_flagged_issue",
            "ai_chat_card",
            &detail,
        ) {
            Ok(path) => {
                app.engine.status_message = format!("已沉淀本条建模偏差至 {path}");
            }
            Err(e) => {
                app.engine.status_message = e;
            }
        }
    }
    if let Some(idx) = undo_msg_idx {
        let still_matches = app
            .agent
            .ai_modeling
            .undoable_msg_revisions
            .get(&idx)
            .is_some_and(|&(bound_uid, bound_rev)| {
                app.engine
                    .current()
                    .is_some_and(|t| t.tab_uid == bound_uid && t.scene.revision == bound_rev)
            });
        if still_matches {
            if app.dispatch_core_command(EngineCommand::Undo) {
                app.agent.ai_modeling.undoable_msg_revisions.remove(&idx);
                app.agent.agent_activity.record_activity(
                    "undo",
                    "已通过对话卡片撤销 AI 修改",
                    None,
                );
            }
        } else {
            app.agent.ai_modeling.undoable_msg_revisions.remove(&idx);
            app.engine.status_message =
                "该 AI 卡片对应模型版本已过时，请使用 Ctrl+Z 按顺序撤销".to_string();
        }
    }

    // 输入栈起点（消息区之后、选中感知条之前）：自此至函数尾逐帧实测高度
    let bottom_probe = bottom_fit.begin_stack(ui);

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

    if let Some((_, picked)) = app.agent.ai_modeling.picker.poll()
        && let Some(chosen) = picked
    {
        app.agent.ai_modeling.attach_path_draft = chosen.clone();
        crate::ai_file_ingest::ingest_file_into_ai_chat(app, &chosen);
        app.agent.ai_modeling.show_attach_bar = false;
    }
    let ai_picker_busy = app.agent.ai_modeling.picker.is_busy();
    if ai_picker_busy {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(120));
    }
    if app.agent.ai_modeling.show_attach_bar {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.agent.ai_modeling.attach_path_draft)
                    .hint_text("路径（.xlsx/.docx/.csv/.json/.dxf/.pvdoc/.ghpv/.txt）...")
                    .desired_width((ui.available_width() - 108.0).max(80.0)),
            );
            let pick_lbl = if ai_picker_busy { "…" } else { "浏览" };
            if ui
                .add_enabled(!ai_picker_busy, egui::Button::new(pick_lbl).small())
                .on_hover_text("打开系统文件选择框选取 Excel/Word/CSV/DXF/JSON/模型文件")
                .clicked()
            {
                app.agent.ai_modeling.picker.start(
                    crate::project_dialogs::NativePickTarget::AiConditionFile,
                    ui.ctx().clone(),
                );
            }
            if ui.small_button("导入").clicked() {
                let path = app.agent.ai_modeling.attach_path_draft.trim().to_string();
                crate::ai_file_ingest::ingest_file_into_ai_chat(app, &path);
                app.agent.ai_modeling.show_attach_bar = false;
            }
        });
    }

    if let Some(perm) = app.agent.ai_modeling.acp_pending_permission.clone() {
        ui.add_space(3.0);
        Frame::new()
            .fill(Color32::from_rgb(255, 250, 232))
            .stroke(Stroke::new(0.9, Color32::from_rgb(208, 152, 42)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("ACP 代理请求权限 [{}]: {}", perm.kind, perm.title))
                        .size(10.3)
                        .strong()
                        .color(Color32::from_rgb(138, 86, 12)),
                );
                ui.add_space(3.0);
                let mut decided: Option<Option<String>> = None;
                ui.horizontal_wrapped(|ui| {
                    for opt in &perm.options {
                        if ui.small_button(&opt.name).clicked() {
                            decided = Some(Some(opt.option_id.clone()));
                        }
                    }
                    if ui
                        .small_button(RichText::new("拒绝").color(Color32::from_rgb(186, 54, 48)))
                        .clicked()
                    {
                        decided = Some(None);
                    }
                });
                if let Some(opt_choice) = decided {
                    if let Some(sess) = &app.agent.ai_modeling.acp_session {
                        sess.respond_permission(perm.request_id, opt_choice);
                    }
                    app.agent.ai_modeling.acp_pending_permission = None;
                }
            });
    }

    ui.add_space(3.0);
    let is_agent_running =
        app.agent.ai_modeling.pending_progress.is_some() || app.agent.ai_modeling.acp_busy;
    if is_agent_running {
        let progress = app
            .agent
            .ai_modeling
            .pending_progress
            .clone()
            .unwrap_or_else(|| "ACP 本地代理执行中...".to_string());
        Frame::new()
            .fill(theme::SURFACE_TOP)
            .stroke(Stroke::new(0.8, theme::ACCENT_BLUE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(&progress)
                            .size(10.3)
                            .color(theme::ACCENT_DARK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("停止").size(10.0).color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(196, 62, 56)),
                            )
                            .on_hover_text("中止当前后台 AI 推理会话")
                            .clicked()
                        {
                            if let Some(runner) = &app.agent.ai_modeling.agent_runner {
                                runner
                                    .cancel_flag
                                    .store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            if let Some(sess) = &app.agent.ai_modeling.acp_session {
                                sess.cancel();
                            }
                            app.agent.ai_modeling.acp_queued_prompt = None;
                            app.agent.ai_modeling.pending_progress =
                                Some("正在中止任务...".to_string());
                        }
                    });
                });
                if let Some(last_step) = app.agent.ai_modeling.pending_steps.last() {
                    ui.label(
                        RichText::new(format!("最近动作：{last_step}"))
                            .size(9.6)
                            .color(theme::TEXT_SECONDARY),
                    );
                }
            });
        ui.add_space(3.0);
    }

    let te_resp = ui.add(
        egui::TextEdit::multiline(&mut app.agent.ai_modeling.input_draft)
            .desired_rows(3)
            .desired_width(ui.available_width())
            .hint_text("输入建模或修改要求（Cmd/Ctrl+Enter 发送）...\n如：N1 往左移动 400；测量 N1 到 N2 净距；试算压力 2.0 MPa"),
    );

    let mut should_send = !is_agent_running
        && te_resp.has_focus()
        && !app.agent.ai_modeling.input_draft.trim().is_empty()
        && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));

    ui.add_space(3.0);
    ui.horizontal(|ui| {
        if ui
            .small_button("+ 添加文件")
            .on_hover_text("导入 Excel(.xlsx) 条件/管口表、Word(.docx) 条件书、CSV/TSV 表、DesignSpec/SW6 JSON、2D DXF 图纸、TXT/MD 或 .pvdoc/.ghpv 参考底模")
            .clicked()
        {
            app.agent.ai_modeling.show_attach_bar = !app.agent.ai_modeling.show_attach_bar;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_send = !is_agent_running && !app.agent.ai_modeling.input_draft.trim().is_empty();
            let send_lbl = match app.agent.ai_modeling.run_mode {
                AiRunMode::Acp => "ACP 协同执行",
                AiRunMode::OpenAiApi => "API 协同执行",
                AiRunMode::Offline => "发送执行",
            };
            if ui
                .add_enabled(
                    can_send,
                    egui::Button::new(RichText::new(send_lbl).color(Color32::WHITE))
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
        let prompt = std::mem::take(&mut app.agent.ai_modeling.input_draft);
        match app.agent.ai_modeling.run_mode {
            AiRunMode::Acp => send_acp_prompt(app, &prompt, ui.ctx()),
            AiRunMode::OpenAiApi => start_llm_agent_prompt(app, &prompt, ui.ctx()),
            AiRunMode::Offline => execute_natural_language_prompt(app, &prompt),
        }
    }

    // 输入栈实测高度写回缓存，供下一帧消息区让位（有变化即时重绘）
    bottom_probe.end_stack(ui);
}

fn export_ai_report_markdown(app: &mut PvStudioApp) {
    let raw_tag = app
        .engine
        .current()
        .map(|t| t.doc.meta.equipment_tag.as_str())
        .unwrap_or("vessel");
    let safe_tag: String = raw_tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let tag = if safe_tag.trim_matches('_').is_empty() {
        "vessel".to_string()
    } else {
        safe_tag
    };
    let mut md = format!("# AI 工艺建模执行与核查报告 ({tag})\n\n");
    for (idx, m) in app.agent.ai_modeling.messages.iter().enumerate() {
        let role = if m.is_user {
            "工程师指令"
        } else {
            "AI 工艺建模"
        };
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
    app.request_export_text_file("AI 建模报告 (Markdown)", out_path, md);
}

/// 本地确定性自然语言工程指令解析与事务执行引擎（整段多行指令合并为单次 Ctrl+Z 撤销）
pub(crate) fn execute_natural_language_prompt(app: &mut PvStudioApp, prompt: &str) {
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: true,
        summary: prompt.trim().to_string(),
        executed_steps: Vec::new(),
        review_items: Vec::new(),
    });

    // 审图只读模式下若收到非纯只读/非直接撤销的 AI 修改指令，强制先切入「AI 试改预览态」并打改前基线快照
    let trimmed_prompt = prompt.trim();
    let lower_prompt = trimmed_prompt.to_ascii_lowercase();
    let is_pure_undo_redo = matches!(
        lower_prompt.as_str(),
        "撤销" | "上一步" | "undo" | "重做" | "下一步" | "redo"
    );
    let is_pure_readonly_check = is_pure_readonly_review_prompt(trimmed_prompt);
    if app.review.review_mode_active
        && app.review.ai_trial_preview.is_none()
        && !is_pure_undo_redo
        && !is_pure_readonly_check
    {
        let target_node = app.engine.current().and_then(|t| t.selected_node);
        let saved_draft = app.agent.ai_modeling.input_draft.clone();
        app.begin_ai_trial_for_note(None, target_node, trimmed_prompt.to_string());
        app.agent.ai_modeling.input_draft = saved_draft;
    }

    let mut undo_tx = app.engine.begin_undo_transaction();
    let mut mutated_model = false;
    let mut any_mutated = false;
    let mut executed = Vec::new();
    let mut review = Vec::new();
    let ws_root = app.agent.workspace_root.clone();

    for raw_line in prompt.split(['\n', ';', '；']) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        // 0a. 撤销 / 重做（先提交前置事务避免嵌套破坏撤销栈）
        let lower = line.to_ascii_lowercase();
        if matches!(lower.as_str(), "撤销" | "上一步" | "undo") {
            if let Some(tx) = undo_tx.take() {
                any_mutated |= mutated_model;
                app.engine
                    .commit_undo_transaction(tx, std::mem::take(&mut mutated_model));
            }
            if app.review.review_mode_active && app.review.ai_trial_preview.is_none() {
                let _ = app.dispatch_core_command(EngineCommand::Undo);
                review.push(
                    "审图只读模式下已拦截直接撤销，请使用「AI 试改」或切换至设计模式".to_string(),
                );
            } else {
                let tctx = AiToolContext {
                    workspace_root: Some(&ws_root),
                    allow_disk_io: false,
                };
                match dispatch_ai_tool(&mut app.engine, "undo", &json!({}), &tctx) {
                    Ok(r) => {
                        executed.push(r.summary_line);
                        any_mutated = false;
                    }
                    Err((_c, e)) => review.push(format!("撤销失败：{e}")),
                }
            }
            undo_tx = app.engine.begin_undo_transaction();
            continue;
        }
        if matches!(lower.as_str(), "重做" | "下一步" | "redo") {
            if let Some(tx) = undo_tx.take() {
                any_mutated |= mutated_model;
                app.engine
                    .commit_undo_transaction(tx, std::mem::take(&mut mutated_model));
            }
            if app.review.review_mode_active && app.review.ai_trial_preview.is_none() {
                let _ = app.dispatch_core_command(EngineCommand::Redo);
                review.push(
                    "审图只读模式下已拦截直接重做，请使用「AI 试改」或切换至设计模式".to_string(),
                );
            } else {
                let tctx = AiToolContext {
                    workspace_root: Some(&ws_root),
                    allow_disk_io: false,
                };
                match dispatch_ai_tool(&mut app.engine, "redo", &json!({}), &tctx) {
                    Ok(r) => {
                        executed.push(r.summary_line);
                        any_mutated = true;
                    }
                    Err((_c, e)) => review.push(format!("重做失败：{e}")),
                }
            }
            undo_tx = app.engine.begin_undo_transaction();
            continue;
        }

        // 0b. 保存 / 恢复方案快照（兼容旧称“检查点”）
        let save_snapshot = [
            "保存方案快照",
            "创建方案快照",
            "保存快照",
            "创建快照",
            "保存检查点",
            "创建检查点",
        ]
        .iter()
        .any(|key| line.contains(key));
        if save_snapshot {
            if let Some(tx) = undo_tx.take() {
                any_mutated |= mutated_model;
                app.engine
                    .commit_undo_transaction(tx, std::mem::take(&mut mutated_model));
            }
            if app.review.review_mode_active && app.review.ai_trial_preview.is_none() {
                review.push("审图批注只读模式下禁止直接保存快照，请先开启「AI 试改」".to_string());
                undo_tx = app.engine.begin_undo_transaction();
                continue;
            }
            let mut label = line.to_string();
            for key in [
                "保存方案快照",
                "创建方案快照",
                "保存快照",
                "创建快照",
                "保存检查点",
                "创建检查点",
            ] {
                label = label.replace(key, "");
            }
            let label = label.trim().to_string();
            let label = if label.is_empty() {
                "AI 方案快照".to_string()
            } else {
                label
            };
            let tctx = AiToolContext {
                workspace_root: Some(&ws_root),
                allow_disk_io: false,
            };
            match dispatch_ai_tool(
                &mut app.engine,
                "save_checkpoint",
                &json!({ "label": label }),
                &tctx,
            ) {
                Ok(r) => executed.push(r.summary_line),
                Err((_c, e)) => review.push(format!("保存方案快照失败：{e}")),
            }
            undo_tx = app.engine.begin_undo_transaction();
            continue;
        }
        if line.contains("恢复方案快照") || line.contains("恢复快照") || line.contains("恢复检查点")
        {
            if let Some(tx) = undo_tx.take() {
                any_mutated |= mutated_model;
                app.engine
                    .commit_undo_transaction(tx, std::mem::take(&mut mutated_model));
            }
            if app.review.review_mode_active && app.review.ai_trial_preview.is_none() {
                review.push("审图批注只读模式下禁止直接恢复快照，请先开启「AI 试改」".to_string());
                undo_tx = app.engine.begin_undo_transaction();
                continue;
            }
            let idx = extract_last_number(line)
                .map(|v| v.max(0.0) as usize)
                .unwrap_or(0);
            let tctx = AiToolContext {
                workspace_root: Some(&ws_root),
                allow_disk_io: false,
            };
            match dispatch_ai_tool(
                &mut app.engine,
                "restore_checkpoint",
                &json!({ "index": idx }),
                &tctx,
            ) {
                Ok(r) => {
                    executed.push(r.summary_line);
                    any_mutated = true;
                }
                Err((_c, e)) => review.push(format!("恢复方案快照失败：{e}")),
            }
            undo_tx = app.engine.begin_undo_transaction();
            continue;
        }

        // 0c. 参数无痕试算（check_parameters：置于壁厚/改参之前避免真修改模型）
        if line.contains("试算") {
            if let Some(tx) = undo_tx.take() {
                any_mutated |= mutated_model;
                app.engine
                    .commit_undo_transaction(tx, std::mem::take(&mut mutated_model));
            }
            let trial_args = build_offline_trial_check_params(app, line);
            let tctx = AiToolContext {
                workspace_root: Some(&ws_root),
                allow_disk_io: false,
            };
            match dispatch_ai_tool(&mut app.engine, "check_parameters", &trial_args, &tctx) {
                Ok(r) => {
                    executed.push(format!("{}（模型参数已无痕还原）", r.summary_line));
                    let errs = r.payload["after"]["drc_errors"].as_u64().unwrap_or(0);
                    let warns = r.payload["after"]["drc_warnings"].as_u64().unwrap_or(0);
                    if errs > 0 || warns > 0 {
                        review.push(format!(
                            "试算后检测到 {errs} 项错误、{warns} 项警告，建议确认参数后再正式应用"
                        ));
                    }
                }
                Err((_c, e)) => review.push(format!("试算失败：{e}")),
            }
            undo_tx = app.engine.begin_undo_transaction();
            continue;
        }

        // 0d. 三维几何测距（避开「增加一个鞍座，距离第一个鞍座...」增量语法）
        if (line.contains("测距") || line.contains("净距") || line.contains("测量"))
            && !line.contains("增加")
            && !line.contains("添加")
            && !line.contains("新加")
        {
            if let Some((a, b)) = extract_two_targets_for_measure(app, line) {
                let tctx = AiToolContext {
                    workspace_root: Some(&ws_root),
                    allow_disk_io: false,
                };
                match dispatch_ai_tool(
                    &mut app.engine,
                    "measure",
                    &json!({ "items": [a, b] }),
                    &tctx,
                ) {
                    Ok(r) => executed.push(r.summary_line),
                    Err((_c, e)) => review.push(format!("测距失败：{e}")),
                }
            } else {
                review.push(
                    "请指定两个构件或管口名称进行测距（例如：测量 N1 到 N2 的净距）".to_string(),
                );
            }
            continue;
        }

        // 1. 全机门禁自检
        if line.contains("自检")
            || line.contains("核查")
            || line.to_ascii_uppercase().contains("DRC")
        {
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
                app.dispatch_core_command(EngineCommand::DeleteNode { node_id: sel_id });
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
        if (line.contains("壁厚")
            || line.contains("长度")
            || line.contains("口径")
            || line.contains("DN"))
            && (line.contains("改为") || line.contains("设为") || line.contains("调整"))
            && let Some(val) = extract_last_number(line)
        {
            let updated = apply_dimension_change_from_ai(app, line, val, &mut executed);
            if updated == 0 {
                review.push(format!(
                    "「{line}」未找到匹配的构件，请选中目标或指明「筒体/封头/位号」"
                ));
            } else {
                mutated_model = true;
            }
            continue;
        }

        // 6. 轴向平移管口/附属件（优先提取移动动词后的距离值）
        if (line.contains("移动")
            || line.contains("左移")
            || line.contains("右移")
            || line.contains("上移")
            || line.contains("下移"))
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
                review.push(format!(
                    "「{line}」未匹配到目标位号，请先在树中选中构件或在指令中写明位号（如 N1,N2）"
                ));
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
        if (line.contains("增加") || line.contains("添加") || line.contains("新建"))
            && line.contains("鞍座")
        {
            let offset_delta = extract_last_number(line).unwrap_or(1000.0);
            if let Some((pid, base_offset, di, width, h, wrap, spec)) =
                find_first_saddle_context(app)
            {
                let new_off = (base_offset + offset_delta).max(100.0);
                let name = format!("鞍座(AI+{offset_delta:.0})");
                app.dispatch_core_command(EngineCommand::AttachToMain {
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
                let rec_proj =
                    (di * 0.5 + pv_engine::recommend_nozzle_projection_mm(dn, 1.6, 0.0)).max(400.0);
                app.dispatch_core_command(EngineCommand::AttachToMain {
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
                executed.push(format!(
                    "已挂载管口 {tag}（DN{dn:.0}, H={rec_proj:.0}mm, L={axial:.0}mm, {angle:.0}°）"
                ));
                review.push(format!(
                    "待复核：{tag} 接管壁厚与配对法兰压力等级当前按默认值 1.6 MPa 填充"
                ));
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
                    review.push(format!(
                        "未找到需要改为 {new_mat} 的目标构件，请先选中构件或写明「全部」"
                    ));
                }
            } else {
                review.push(
                    "未识别到目标材料牌号（如 Q345R / S30408 / S31603 / 16MnIII）".to_string(),
                );
            }
            continue;
        }

        review.push(format!(
            "暂未识别指令「{line}」（支持：平移/旋转管口、改壁厚/口径/长度、增删鞍座/接管、换材、设液位、门禁自检）"
        ));
    }

    if let Some(tx) = undo_tx {
        any_mutated |= mutated_model;
        app.engine.commit_undo_transaction(tx, mutated_model);
    }

    let summary = if executed.is_empty() {
        "本次未派发模型修改命令，请查看下方待复核提示。".to_string()
    } else if any_mutated {
        format!(
            "本次共执行 {} 项操作（模型改动已入栈 Undo，可随时 Ctrl+Z 或点击撤销）。",
            executed.len()
        )
    } else {
        format!(
            "本次已完成 {} 项核查/试算操作（未更改实体几何）。",
            executed.len()
        )
    };
    let msg_idx = app.agent.ai_modeling.messages.len();
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: false,
        summary: summary.clone(),
        executed_steps: executed,
        review_items: review,
    });
    if any_mutated && let Some(tab) = app.engine.current() {
        app.agent
            .ai_modeling
            .undoable_msg_revisions
            .insert(msg_idx, (tab.tab_uid, tab.scene.revision));
    }
    if any_mutated || msg_idx > 0 {
        app.agent
            .agent_activity
            .record_activity("offline_command", summary, None);
    }
}

/// 判断自然语言指令是否为纯只读检查/校核/诊断（含任何改模、写快照、删除、导入或撤销动作词均返回 false）
fn is_pure_readonly_review_prompt(prompt: &str) -> bool {
    const READONLY_VERBS: &[&str] = &[
        "检查", "校核", "校验", "查看", "诊断", "查阅", "测距", "测量",
    ];
    const MUTATE_VERBS: &[&str] = &[
        "改",
        "设",
        "增",
        "添",
        "加",
        "删",
        "移",
        "翻",
        "复",
        "插",
        "建",
        "创",
        "替",
        "换",
        "恢复",
        "保存",
        "撤销",
        "重做",
        "快照",
        "检查点",
        "批量",
        "导入",
        "新建",
        "生成",
        "undo",
        "redo",
    ];
    let lines: Vec<&str> = prompt
        .split(['\n', ';', '；'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    !lines.is_empty()
        && lines.iter().all(|line| {
            let lower = line.to_ascii_lowercase();
            READONLY_VERBS.iter().any(|v| line.contains(v))
                && !MUTATE_VERBS.iter().any(|m| lower.contains(m))
        })
}

/// 启动后台 LLM 多轮 Tool-Calling 会话
fn start_llm_agent_prompt(app: &mut PvStudioApp, prompt: &str, ctx: &egui::Context) {
    let trimmed = prompt.trim();
    if app.review.review_mode_active
        && app.review.ai_trial_preview.is_none()
        && !is_pure_readonly_review_prompt(trimmed)
    {
        let target_node = app.engine.current().and_then(|t| t.selected_node);
        let saved_draft = app.agent.ai_modeling.input_draft.clone();
        app.begin_ai_trial_for_note(None, target_node, trimmed.to_string());
        app.agent.ai_modeling.input_draft = saved_draft;
    }
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: true,
        summary: trimmed.to_string(),
        executed_steps: Vec::new(),
        review_items: Vec::new(),
    });

    let sys_prompt = build_agent_system_prompt(&app.engine);
    match AiAgentRunner::start_chat_session(
        &app.agent.ai_modeling.agent_config,
        sys_prompt,
        trimmed.to_string(),
        ctx.clone(),
    ) {
        Ok(runner) => {
            app.agent.ai_modeling.agent_runner = Some(runner);
            app.agent.ai_modeling.pending_progress =
                Some("正在联系大模型规划工艺工具调用...".to_string());
            app.agent.ai_modeling.pending_steps.clear();
            app.agent.ai_modeling.pending_mutated = false;
            app.agent.agent_activity.is_busy = true;
            app.agent.agent_activity.record_activity(
                "llm_agent",
                "正在分析工艺与几何需求...",
                None,
            );
        }
        Err(err) => {
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("无法启动 LLM 智能体：{err}"),
                executed_steps: Vec::new(),
                review_items: vec![
                    "可在右上角「设置」中填入 API Key 或切换为本地 Ollama / 关闭 LLM 使用离线指令引擎"
                        .to_string(),
                ],
            });
        }
    }
}

/// 每帧在 UI 主线程非阻塞轮询后台智能体（API 与 ACP）事件并同步视口活动状态
pub fn poll_ai_agent_events(app: &mut PvStudioApp, ctx: &egui::Context) {
    poll_api_runner_events(app, ctx);
    poll_acp_events(app, ctx);
}

fn poll_api_runner_events(app: &mut PvStudioApp, ctx: &egui::Context) {
    let mut events = Vec::new();
    let mut disconnected = false;
    {
        let Some(runner) = &app.agent.ai_modeling.agent_runner else {
            return;
        };
        loop {
            match runner.event_rx.try_recv() {
                Ok(ev) => events.push(ev),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }

    if events.is_empty() && !disconnected {
        return;
    }

    let mut clear_runner = false;
    for ev in events {
        match ev {
            AgentEvent::Progress(msg) => {
                app.agent.ai_modeling.pending_progress = Some(msg.clone());
                app.agent.agent_activity.last_summary = msg;
                app.agent.agent_activity.last_active_at = Some(std::time::Instant::now());
            }
            AgentEvent::ExecuteTool {
                call_id,
                tool_name,
                arguments,
            } => {
                let read_only_review =
                    app.review.review_mode_active && app.review.ai_trial_preview.is_none();
                let (reply_json, touched, step_desc, mutated) = run_tool_on_engine(
                    &mut app.engine,
                    &tool_name,
                    &arguments,
                    &app.agent.workspace_root,
                    read_only_review,
                );
                app.agent.ai_modeling.pending_steps.push(step_desc.clone());
                app.agent.ai_modeling.pending_mutated |= mutated;
                if app.agent.agent_activity.auto_focus_touched
                    && let Some(nid) = touched
                    && let Some(tab) = app.engine.current_mut()
                {
                    tab.selected_node = Some(nid);
                }
                app.agent
                    .agent_activity
                    .record_activity(tool_name, step_desc, touched);
                if let Some(tx) = app
                    .agent
                    .ai_modeling
                    .agent_runner
                    .as_ref()
                    .and_then(|r| r.tool_reply_tx.as_ref())
                {
                    let _ = tx.send((call_id, reply_json));
                }
            }
            AgentEvent::Finished {
                summary,
                review_items,
            } => {
                let steps = std::mem::take(&mut app.agent.ai_modeling.pending_steps);
                let mutated = std::mem::take(&mut app.agent.ai_modeling.pending_mutated);
                let msg_idx = app.agent.ai_modeling.messages.len();
                app.agent.ai_modeling.messages.push(AiChatMessage {
                    is_user: false,
                    summary: summary.clone(),
                    executed_steps: steps,
                    review_items,
                });
                if mutated && let Some(tab) = app.engine.current() {
                    app.agent
                        .ai_modeling
                        .undoable_msg_revisions
                        .insert(msg_idx, (tab.tab_uid, tab.scene.revision));
                }
                app.agent.ai_modeling.pending_progress = None;
                app.agent.agent_activity.is_busy = false;
                app.agent
                    .agent_activity
                    .record_activity("llm_done", "AI 协同建模已完成", None);
                clear_runner = true;
            }
            AgentEvent::Failed(err) => {
                let steps = std::mem::take(&mut app.agent.ai_modeling.pending_steps);
                let mutated = std::mem::take(&mut app.agent.ai_modeling.pending_mutated);
                let msg_idx = app.agent.ai_modeling.messages.len();
                app.agent.ai_modeling.messages.push(AiChatMessage {
                    is_user: false,
                    summary: format!("智能体执行中断：{err}"),
                    executed_steps: steps,
                    review_items: Vec::new(),
                });
                if mutated && let Some(tab) = app.engine.current() {
                    app.agent
                        .ai_modeling
                        .undoable_msg_revisions
                        .insert(msg_idx, (tab.tab_uid, tab.scene.revision));
                }
                app.agent.ai_modeling.pending_progress = None;
                app.agent.agent_activity.is_busy = false;
                app.agent
                    .agent_activity
                    .record_activity("llm_stopped", err, None);
                clear_runner = true;
            }
            AgentEvent::TestConnectionResult(res) => {
                app.agent.ai_modeling.test_conn_status = Some(match res {
                    Ok(ok_msg) => (true, ok_msg),
                    Err(err_msg) => (false, err_msg),
                });
                if app.agent.ai_modeling.pending_progress.is_none() {
                    clear_runner = true;
                }
            }
        }
    }

    if clear_runner {
        app.agent.ai_modeling.agent_runner = None;
    } else if disconnected && app.agent.ai_modeling.agent_runner.is_some() {
        app.agent.ai_modeling.agent_runner = None;
        app.agent.ai_modeling.pending_progress = None;
        app.agent.agent_activity.is_busy = false;
    }
    ctx.request_repaint();
}

/// 连接或重启 ACP 本地代理会话并挂载 `huyang-pv` 实时 MCP Server
fn connect_acp_session(app: &mut PvStudioApp, ctx: &egui::Context) {
    app.agent.ai_modeling.acp_session = None;
    app.agent.ai_modeling.acp_connected = false;
    app.agent.ai_modeling.acp_pending_permission = None;
    app.agent.ai_modeling.acp_first_turn = true;
    app.agent.ai_modeling.acp_status = format!(
        "正在启动 {} ...",
        app.agent.ai_modeling.acp_config.preset.label()
    );

    match AcpSession::connect(
        &app.agent.ai_modeling.acp_config,
        &app.agent.workspace_root,
        app.agent.agent_activity.bridge_port,
        ctx.clone(),
    ) {
        Ok(session) => {
            app.agent.ai_modeling.acp_session = Some(session);
            app.agent.ai_modeling.acp_busy = true;
            app.agent.ai_modeling.pending_progress =
                Some("正在完成 ACP 协议握手与 MCP 挂载...".to_string());
            app.agent.agent_activity.is_busy = true;
            app.agent.agent_activity.record_activity(
                "acp_connect",
                "正在连接本机 ACP 代理...",
                None,
            );
        }
        Err(err) => {
            app.agent.ai_modeling.acp_busy = false;
            app.agent.ai_modeling.pending_progress = None;
            app.agent.ai_modeling.acp_queued_prompt = None;
            app.agent.agent_activity.is_busy = false;
            app.agent.ai_modeling.acp_status = err.clone();
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("ACP 连接失败：{err}"),
                executed_steps: Vec::new(),
                review_items: vec![
                    "请在「设置 → ACP 本地代理」选择本机已安装代理（带绿点●），或切换为 API/离线模式"
                        .to_string(),
                ],
            });
        }
    }
}

/// 通过已连接或自动按需连接的 ACP 会话发送自然语言建模请求
fn send_acp_prompt(app: &mut PvStudioApp, prompt: &str, ctx: &egui::Context) {
    let trimmed = prompt.trim();
    app.agent.ai_modeling.messages.push(AiChatMessage {
        is_user: true,
        summary: trimmed.to_string(),
        executed_steps: Vec::new(),
        review_items: Vec::new(),
    });

    let full_text = if app.agent.ai_modeling.acp_first_turn {
        app.agent.ai_modeling.acp_first_turn = false;
        let sys_ctx = build_agent_system_prompt(&app.engine);
        format!(
            "[PVStudio 桌面端实时协作上下文]\n\
             你正在通过 MCP 工具（pvstudio）直接操控 PVStudio 桌面端 3D 视口。\n\
             请优先直接调用 `pvstudio` MCP 工具（如 `skill_reference`、`inspect_design`、`list_commands`、`describe_command`、`measure`、`batch`、`check_parameters`、`screenshot`）完成查阅、建模、测距与自检，无需遍历无关代码仓库文件。\n\
             {sys_ctx}\n\n\
             [工程师当前指令]\n{trimmed}"
        )
    } else {
        trimmed.to_string()
    };

    app.agent.ai_modeling.acp_streaming_reply.clear();
    app.agent.ai_modeling.pending_steps.clear();
    app.agent.ai_modeling.pending_mutated = false;

    if app.agent.ai_modeling.acp_connected
        && let Some(sess) = &app.agent.ai_modeling.acp_session
    {
        if let Err(err) = sess.send_prompt(full_text) {
            app.agent.ai_modeling.acp_connected = false;
            app.agent.ai_modeling.acp_session = None;
            app.agent.ai_modeling.messages.push(AiChatMessage {
                is_user: false,
                summary: format!("发送失败（{err}），正在尝试重新连接..."),
                executed_steps: Vec::new(),
                review_items: Vec::new(),
            });
            app.agent.ai_modeling.acp_queued_prompt = Some(trimmed.to_string());
            connect_acp_session(app, ctx);
        } else {
            app.agent.ai_modeling.acp_busy = true;
            app.agent.ai_modeling.pending_progress =
                Some("ACP 代理思考与工具调用中...".to_string());
            app.agent.agent_activity.is_busy = true;
            app.agent
                .agent_activity
                .record_activity("acp_prompt", "ACP 代理执行中...", None);
        }
    } else {
        app.agent.ai_modeling.acp_queued_prompt = Some(full_text);
        connect_acp_session(app, ctx);
    }
}

/// 轮询并消费 ACP 会话事件
fn poll_acp_events(app: &mut PvStudioApp, ctx: &egui::Context) {
    let mut events = Vec::new();
    let mut disconnected = false;
    {
        let Some(sess) = &app.agent.ai_modeling.acp_session else {
            return;
        };
        loop {
            match sess.event_rx.try_recv() {
                Ok(ev) => events.push(ev),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }

    if events.is_empty() && !disconnected {
        return;
    }

    let mut clear_session = false;
    for ev in events {
        match ev {
            AcpEvent::Connected {
                agent_name,
                agent_version,
                session_id,
                current_model,
                available_models,
                mcp_attached,
            } => {
                app.agent.ai_modeling.acp_connected = true;
                app.agent.ai_modeling.acp_agent_label = if agent_version.is_empty() {
                    agent_name.clone()
                } else {
                    format!("{agent_name} {agent_version}")
                };
                app.agent.ai_modeling.acp_models = available_models;
                if let Some(cm) = current_model {
                    app.agent.ai_modeling.acp_current_model = cm;
                } else if let Some(first) = app.agent.ai_modeling.acp_models.first() {
                    app.agent.ai_modeling.acp_current_model = first.model_id.clone();
                }
                let mcp_note = if mcp_attached {
                    match app.agent.agent_activity.bridge_port {
                        Some(p) => format!("已挂载 PVStudio MCP (127.0.0.1:{p})"),
                        None => "已挂载 PVStudio 无头 MCP".to_string(),
                    }
                } else {
                    "未找到 pv-cli，仅纯对话模式".to_string()
                };
                app.agent.ai_modeling.acp_status = format!(
                    "已连接 {}（会话 {session_id} · {mcp_note}）",
                    app.agent.ai_modeling.acp_agent_label
                );

                if let Some(queued) = app.agent.ai_modeling.acp_queued_prompt.take()
                    && let Some(sess) = &app.agent.ai_modeling.acp_session
                {
                    if let Err(err) = sess.send_prompt(queued) {
                        app.agent.ai_modeling.acp_busy = false;
                        app.agent.ai_modeling.pending_progress = None;
                        app.agent.agent_activity.is_busy = false;
                        app.agent.ai_modeling.messages.push(AiChatMessage {
                            is_user: false,
                            summary: format!("发送排队指令失败：{err}"),
                            executed_steps: Vec::new(),
                            review_items: Vec::new(),
                        });
                    } else {
                        app.agent.ai_modeling.acp_busy = true;
                        app.agent.ai_modeling.pending_progress =
                            Some("ACP 代理正在分析需求...".to_string());
                        app.agent.agent_activity.is_busy = true;
                    }
                } else {
                    app.agent.ai_modeling.acp_busy = false;
                    app.agent.ai_modeling.pending_progress = None;
                    app.agent.agent_activity.is_busy = false;
                    app.agent.agent_activity.record_activity(
                        "acp_ready",
                        &app.agent.ai_modeling.acp_status,
                        None,
                    );
                }
            }
            AcpEvent::AuthStatus { kind, label } => {
                app.agent.ai_modeling.acp_auth_label = if label.is_empty() {
                    kind
                } else {
                    format!("{label} ({kind})")
                };
            }
            AcpEvent::Progress(msg) => {
                app.agent.ai_modeling.pending_progress = Some(msg.clone());
                app.agent.agent_activity.last_summary = msg;
                app.agent.agent_activity.last_active_at = Some(std::time::Instant::now());
            }
            AcpEvent::TextDelta(chunk) => {
                app.agent.ai_modeling.acp_streaming_reply.push_str(&chunk);
            }
            AcpEvent::ThoughtDelta(thought) => {
                let first_line = thought.lines().next().unwrap_or("").trim();
                if !first_line.is_empty() {
                    let preview: String = first_line.chars().take(48).collect();
                    app.agent.ai_modeling.pending_progress = Some(format!("思考中：{preview}"));
                }
            }
            AcpEvent::ToolCall {
                id: _,
                title,
                status,
            } => {
                let line = format!("[{status}] {title}");
                if app.agent.ai_modeling.pending_steps.last() != Some(&line) {
                    app.agent.ai_modeling.pending_steps.push(line.clone());
                }
                let lower = title.to_ascii_lowercase();
                if lower.contains("execute")
                    || lower.contains("batch")
                    || lower.contains("build_from_spec")
                    || lower.contains("undo")
                    || lower.contains("redo")
                    || lower.contains("restore_checkpoint")
                {
                    app.agent.ai_modeling.pending_mutated = true;
                }
                app.agent
                    .agent_activity
                    .record_activity("acp_tool", line, None);
            }
            AcpEvent::PermissionRequested(perm) => {
                app.agent.ai_modeling.acp_pending_permission = Some(perm);
                app.agent.ai_modeling.pending_progress =
                    Some("等待用户确认 ACP 工具权限...".to_string());
            }
            AcpEvent::PromptFinished { stop_reason } => {
                let mut reply = std::mem::take(&mut app.agent.ai_modeling.acp_streaming_reply);
                if reply.trim().is_empty() {
                    reply = format!("ACP 会话轮次已结束（stopReason: {stop_reason}）。");
                }
                let steps = std::mem::take(&mut app.agent.ai_modeling.pending_steps);
                let mutated = std::mem::take(&mut app.agent.ai_modeling.pending_mutated);
                let msg_idx = app.agent.ai_modeling.messages.len();
                app.agent.ai_modeling.messages.push(AiChatMessage {
                    is_user: false,
                    summary: reply.trim().to_string(),
                    executed_steps: steps,
                    review_items: Vec::new(),
                });
                if mutated && let Some(tab) = app.engine.current() {
                    app.agent
                        .ai_modeling
                        .undoable_msg_revisions
                        .insert(msg_idx, (tab.tab_uid, tab.scene.revision));
                }
                app.agent.ai_modeling.acp_busy = false;
                app.agent.ai_modeling.pending_progress = None;
                app.agent.ai_modeling.acp_pending_permission = None;
                app.agent.agent_activity.is_busy = false;
                app.agent
                    .agent_activity
                    .record_activity("acp_done", "ACP 协同执行已完成", None);
            }
            AcpEvent::ModelChanged(mid) => {
                app.agent.ai_modeling.acp_current_model = mid;
            }
            AcpEvent::Error(err) => {
                let partial = std::mem::take(&mut app.agent.ai_modeling.acp_streaming_reply);
                let steps = std::mem::take(&mut app.agent.ai_modeling.pending_steps);
                let mutated = std::mem::take(&mut app.agent.ai_modeling.pending_mutated);
                let summary = if partial.trim().is_empty() {
                    format!("ACP 执行异常：{err}")
                } else {
                    format!("{}\n\n[异常中断：{err}]", partial.trim())
                };
                let msg_idx = app.agent.ai_modeling.messages.len();
                app.agent.ai_modeling.messages.push(AiChatMessage {
                    is_user: false,
                    summary,
                    executed_steps: steps,
                    review_items: Vec::new(),
                });
                if mutated && let Some(tab) = app.engine.current() {
                    app.agent
                        .ai_modeling
                        .undoable_msg_revisions
                        .insert(msg_idx, (tab.tab_uid, tab.scene.revision));
                }
                app.agent.ai_modeling.acp_busy = false;
                app.agent.ai_modeling.pending_progress = None;
                app.agent.ai_modeling.acp_pending_permission = None;
                app.agent.ai_modeling.acp_queued_prompt = None;
                app.agent.ai_modeling.acp_status = err.clone();
                app.agent.agent_activity.is_busy = false;
                app.agent
                    .agent_activity
                    .record_activity("acp_error", err, None);
            }
            AcpEvent::Disconnected(msg) => {
                app.agent.ai_modeling.acp_connected = false;
                app.agent.ai_modeling.acp_busy = false;
                app.agent.ai_modeling.pending_progress = None;
                app.agent.ai_modeling.acp_pending_permission = None;
                app.agent.ai_modeling.acp_queued_prompt = None;
                app.agent.ai_modeling.acp_status = msg;
                app.agent.agent_activity.is_busy = false;
                clear_session = true;
            }
        }
    }

    if clear_session || disconnected {
        app.agent.ai_modeling.acp_session = None;
        app.agent.ai_modeling.acp_connected = false;
        app.agent.ai_modeling.acp_busy = false;
        app.agent.ai_modeling.pending_progress = None;
        app.agent.agent_activity.is_busy = false;
    }
    ctx.request_repaint();
}

/// 从自然语言测距指令中提取两个目标构件或管口名称
fn extract_two_targets_for_measure(app: &PvStudioApp, line: &str) -> Option<(String, String)> {
    let tab = app.engine.current()?;
    let upper_line = line.to_ascii_uppercase();
    let mut hits: Vec<(usize, String)> = Vec::new();

    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            if contains_tag_token(line, &mc.name) {
                let pos = upper_line
                    .find(&mc.name.to_ascii_uppercase())
                    .unwrap_or(usize::MAX);
                hits.push((pos, mc.name.clone()));
            }
            for att in &mc.attachments {
                if contains_tag_token(line, &att.name) {
                    let pos = upper_line
                        .find(&att.name.to_ascii_uppercase())
                        .unwrap_or(usize::MAX);
                    hits.push((pos, att.name.clone()));
                }
            }
        }
    }

    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.len().cmp(&a.1.len())));
    let mut uniq: Vec<String> = Vec::new();
    for (_, name) in hits {
        if !uniq.iter().any(|existing| existing == &name) {
            uniq.push(name);
        }
    }

    if uniq.len() >= 2 {
        return Some((uniq[0].clone(), uniq[1].clone()));
    }
    if uniq.len() == 1
        && let Some(sid) = tab.selected_node
    {
        let sel_name = tab
            .doc
            .find_main(sid)
            .map(|m| m.name.clone())
            .or_else(|| tab.doc.find_attachment(sid).map(|a| a.name.clone()));
        if let Some(sn) = sel_name
            && sn != uniq[0]
        {
            return Some((uniq[0].clone(), sn));
        }
    }
    None
}

/// 将离线试算句式转换为 `check_parameters` 工具入参
fn build_offline_trial_check_params(app: &PvStudioApp, line: &str) -> serde_json::Value {
    let mut changes = serde_json::Map::new();
    let mut commands: Vec<serde_json::Value> = Vec::new();

    if let Some(num) = extract_last_number(line) {
        if line.contains("压力") || line.to_ascii_uppercase().contains("MPA") {
            changes.insert("design_pressure_a_mpa".to_string(), json!(num.max(0.0)));
        } else if line.contains("温度") || line.contains('℃') {
            changes.insert("design_temp_a_c".to_string(), json!(num));
        } else if line.contains("腐蚀") {
            changes.insert("corr_allow_a_mm".to_string(), json!(num.max(0.0)));
        } else if line.contains("壁厚")
            && let Some(tab) = app.engine.current()
        {
            let target_mc = tab
                .selected_node
                .and_then(|sid| tab.doc.find_main(sid))
                .or_else(|| {
                    tab.doc
                        .assemblies
                        .iter()
                        .flat_map(|a| a.main_chain.iter())
                        .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                });
            if let Some(mc) = target_mc {
                let mut kind = mc.kind.clone();
                if let MainComponentKind::Cylinder { thickness_mm, .. }
                | MainComponentKind::EllipticalHead { thickness_mm, .. }
                | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                | MainComponentKind::Cone { thickness_mm, .. }
                | MainComponentKind::SphereShell { thickness_mm, .. }
                | MainComponentKind::Skirt { thickness_mm, .. } = &mut kind
                {
                    *thickness_mm = num.clamp(3.0, 250.0);
                    if let Ok(cmd_val) = serde_json::to_value(EngineCommand::UpdateMainComponent {
                        node_id: mc.id,
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        kind,
                    }) {
                        commands.push(cmd_val);
                    }
                }
            }
        }
    }

    json!({
        "changes": serde_json::Value::Object(changes),
        "commands": commands,
    })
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
    for tok in s.split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '：' | ':'))
    {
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
                app.dispatch_core_command(cmd);
            }
        }
        _ => {
            app.dispatch_core_command(EngineCommand::BatchTransaction {
                label: label.to_string(),
                commands,
            });
        }
    }
}

fn extract_move_distance(line: &str) -> Option<f64> {
    for verb in [
        "往左移动",
        "往右移动",
        "往上移动",
        "往下移动",
        "左移",
        "右移",
        "上移",
        "下移",
        "移动",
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
        let step = haystack_upper[idx..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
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
                    matched.push((
                        att.id,
                        att.name.clone(),
                        att.material.clone(),
                        att.kind.clone(),
                    ));
                }
            }
        }
    }
    if matched.is_empty()
        && let Some(sel_id) = tab.selected_node
        && let Some(att) = tab.doc.find_attachment(sel_id)
    {
        matched.push((
            att.id,
            att.name.clone(),
            att.material.clone(),
            att.kind.clone(),
        ));
    }
    matched
}

fn shift_attachment_axial(kind: &mut AttachmentKind, delta_mm: f64) -> Option<f64> {
    match kind {
        AttachmentKind::Nozzle {
            axial_offset_mm, ..
        }
        | AttachmentKind::Saddle {
            axial_offset_mm, ..
        }
        | AttachmentKind::SupportLug {
            axial_offset_mm, ..
        }
        | AttachmentKind::SupportLeg {
            axial_offset_mm, ..
        }
        | AttachmentKind::LiftingLug {
            axial_offset_mm, ..
        }
        | AttachmentKind::SightGlass {
            axial_offset_mm, ..
        }
        | AttachmentKind::LevelGauge {
            axial_offset_mm, ..
        }
        | AttachmentKind::Handhole {
            axial_offset_mm, ..
        }
        | AttachmentKind::StiffeningRing {
            axial_offset_mm, ..
        }
        | AttachmentKind::BracketSupport {
            axial_offset_mm, ..
        }
        | AttachmentKind::CustomPart {
            axial_offset_mm, ..
        } => {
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
        AttachmentKind::SupportLug {
            start_angle_deg, ..
        }
        | AttachmentKind::SupportLeg {
            start_angle_deg, ..
        }
        | AttachmentKind::LiftingLug {
            start_angle_deg, ..
        }
        | AttachmentKind::BracketSupport {
            start_angle_deg, ..
        }
        | AttachmentKind::Platform {
            start_angle_deg, ..
        } => {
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
                    let named_att =
                        !apply_all && !core.is_empty() && contains_tag_token(&upper, &core);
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
        assert_eq!(
            extract_nozzle_tag("增加接管 S30408 N5 DN200"),
            Some("N5".to_string())
        );
    }

    #[test]
    fn undoable_ai_card_stays_bound_by_tab_uid_when_earlier_tab_closes() {
        let mut app = PvStudioApp::new_for_test();
        let before_len = app.engine.tabs.len();
        app.dispatch_core_command(EngineCommand::OpenPreset {
            key: "v1101".to_string(),
        });
        assert_eq!(app.engine.tabs.len(), before_len + 1);
        app.engine.active_tab = before_len;
        let rev_before = app.engine.current().map_or(0, |t| t.scene.revision);
        execute_natural_language_prompt(&mut app, "把筒体壁厚改为 20");
        let Some(target_tab) = app.engine.current() else {
            return;
        };
        let target_uid = target_tab.tab_uid;
        let rev_after = target_tab.scene.revision;
        assert_ne!(rev_before, rev_after);

        // 关闭索引 0 的页签后，目标页签索引前移 1 位，但 tab_uid 保持不变，卡片仍可安全撤销本轮
        app.engine.tabs.remove(0);
        app.engine.active_tab = before_len - 1;
        let bound = app
            .agent
            .ai_modeling
            .undoable_msg_revisions
            .values()
            .copied()
            .next();
        assert_eq!(bound, Some((target_uid, rev_after)));
        assert!(app.engine.current().is_some_and(|t| {
            bound.is_some_and(|(uid, rev)| t.tab_uid == uid && t.scene.revision == rev)
        }));
        app.dispatch_core_command(EngineCommand::Undo);
        let rev_undone = app.engine.current().map_or(0, |t| t.scene.revision);
        assert_ne!(rev_undone, rev_after);
    }

    /// 用固定高度的「面板」无头模拟 AI 面板布局：上方消息滚动区（对话超长）+ 下方输入栈
    /// （选中感知条 / 条件显隐的附件条、权限卡、状态条 / 输入框 / 按钮行）。
    /// 返回 `(发送按钮行底边, 输入栈实测缓存高度)`
    fn run_ai_panel_layout_frame(
        ctx: &egui::Context,
        fit: &AiBottomStackFit,
        panel_h: f32,
        bars_on: bool,
    ) -> (f32, f32) {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(360.0, panel_h));
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut send_row_bottom = f32::NAN;
        let mut out = ctx.run_ui(raw, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(40.0); // 顶部会话栏 + 快捷指令芯片
            ScrollArea::vertical()
                .id_salt("pv_test_ai_msgs")
                .max_height(fit.messages_height(ui))
                .stick_to_bottom(true)
                .show(ui, |ui| ui.add_space(2000.0)); // 超长对话
            let probe = fit.begin_stack(ui);
            let bar = |ui: &mut Ui, h: f32| {
                ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
            };
            ui.add_space(4.0);
            bar(ui, 22.0); // 选中感知条
            if bars_on {
                bar(ui, 26.0); // 附件条
                bar(ui, 60.0); // ACP 权限卡
                bar(ui, 40.0); // 运行状态条
            }
            bar(ui, 64.0); // 输入框
            let (send_rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
            send_row_bottom = send_rect.bottom();
            probe.end_stack(ui);
        });
        out.textures_delta.clear();
        (send_row_bottom, fit.cached_stack_height(ctx))
    }

    /// 输入栈让位布局：条件条出现 / 消失、面板高度变化时，发送按钮行都必须恰好贴在面板底边
    /// （既不被顶出面板，也不因 440 上限留下空白）
    #[test]
    fn ai_bottom_stack_fit_keeps_send_row_at_panel_bottom_across_conditional_bars() {
        // 纯函数口径：消息区吃满「可用高 − 实测输入栈高」，不设 440 上限；可用高不足时保底
        assert!(
            (ai_messages_height(1200.0, 150.0) - 1050.0).abs() < 1e-3,
            "大屏消息区应吃满剩余高度"
        );
        assert!(
            (ai_messages_height(264.0, 2000.0) - 120.0).abs() < 1e-3,
            "可用高不足时消息区保底 120px"
        );
        assert!((ai_messages_height(f32::NAN, f32::NAN) - 120.0).abs() < 1e-3);
        assert!(ai_stack_height_changed(150.0, 144.0));
        assert!(
            !ai_stack_height_changed(144.2, 144.0),
            "亚像素抖动不应触发写回与重绘"
        );
        assert!(!ai_stack_height_changed(f32::NAN, 144.0));

        let ctx = egui::Context::default();
        let fit = AiBottomStackFit::new(false);
        let panel_h = 600.0;
        let settle = |bars_on: bool| -> (f32, f32) {
            let mut last = (f32::NAN, f32::NAN);
            for _ in 0..8 {
                last = run_ai_panel_layout_frame(&ctx, &fit, panel_h, bars_on);
            }
            last
        };

        let (bottom_plain, stack_plain) = settle(false);
        let (bottom_bars, stack_bars) = settle(true);
        let (bottom_gone, stack_gone) = settle(false);

        for (label, bottom) in [
            ("无条件条", bottom_plain),
            ("附件条 + 权限卡 + 状态条出现", bottom_bars),
            ("条件条消失", bottom_gone),
        ] {
            assert!(
                (bottom - panel_h).abs() < 0.5,
                "{label}：发送按钮行应恰好贴在面板底边 {panel_h}，实测 {bottom}"
            );
        }
        assert!(
            stack_bars > stack_plain + 100.0,
            "条件条出现后输入栈缓存高度应增大: {stack_bars} vs {stack_plain}"
        );
        assert!(
            (stack_gone - stack_plain).abs() < 0.5,
            "条件条消失后输入栈缓存高度应回落: {stack_gone} vs {stack_plain}"
        );
        assert!(
            stack_plain > 120.0 && stack_plain < panel_h - AI_MESSAGES_MIN_H,
            "输入栈缓存高度应为真实输入栈高度: {stack_plain}"
        );

        // 大屏：消息区吃满剩余高度（旧实现 440 上限会让按钮行下方留出大片空白）
        let tall_h = 1400.0;
        let (bottom_tall, _) = (0..8).fold((f32::NAN, f32::NAN), |_, _| {
            run_ai_panel_layout_frame(&ctx, &fit, tall_h, false)
        });
        assert!(
            (bottom_tall - tall_h).abs() < 0.5,
            "大屏下发送按钮行应贴在面板底边 {tall_h}（消息区吃满剩余高度），实测 {bottom_tall}"
        );

        // 停靠栏与独立窗口互不串用缓存
        let detached_fit = AiBottomStackFit::new(true);
        assert_ne!(detached_fit.height_id, fit.height_id);
    }
}
