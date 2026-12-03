//! 独立模态「AI 建模与 Agent 设置」细化配置弹窗
//!
//! 将原本内嵌在窄侧栏中的全部低频配置拆分为独立四标签页弹窗：
//! 1. 引擎与模型（ACP 本地代理 / OpenAI 兼容 API 直连 / 离线工程指令）
//! 2. 安全与权限（建模工具自动放行 / 非高危免审批边界 / 推理轮次限制）
//! 3. 实时桥接 (MCP)（会话自动注入 / 本机回环端口状态与一键复制接入配置 / 视口徽标）
//! 4. 界面与偏好（停靠或独立窗切换 / 历史明细自动折叠 / 快捷指令展现策略 / 配置重置）

use crate::PvStudioApp;
use crate::acp_client::{AcpAgentPreset, AcpConfig, discover_installed_presets};
use crate::ai_agent::{AiAgentConfig, AiAgentRunner, AiProviderPreset, resolve_env_api_key};
use crate::ai_modeling_panel::{AiModelingState, AiRunMode, connect_acp_session};
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui};
use pv_ui_kit::theme;

/// AI 设置弹窗 4 大分组标签页
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiSettingsTab {
    #[default]
    Engine,
    Security,
    Bridge,
    UiPrefs,
}

impl AiSettingsTab {
    /// 全部标签页顺序
    pub const ALL: [Self; 4] = [Self::Engine, Self::Security, Self::Bridge, Self::UiPrefs];

    /// 中文标签标题
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Engine => "引擎与模型",
            Self::Security => "安全与权限",
            Self::Bridge => "实时桥接 (MCP)",
            Self::UiPrefs => "界面与偏好",
        }
    }
}

/// AI 面板快捷指令芯片展现策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiQuickChipsMode {
    /// 仅空对话时展示引导芯片，开始对话后自动收纳到输入框旁「模板」菜单
    #[default]
    AutoEmptyOnly,
    /// 始终在消息区上方常驻展示快捷指令芯片
    AlwaysShow,
    /// 不常驻显示，仅通过输入框旁「模板」菜单按需呼出
    MenuOnly,
}

impl AiQuickChipsMode {
    /// 全部展现策略
    pub const ALL: [Self; 3] = [Self::AutoEmptyOnly, Self::AlwaysShow, Self::MenuOnly];

    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::AutoEmptyOnly => "空对话时显示引导芯片（开始对话后自动收起，推荐）",
            Self::AlwaysShow => "始终在对话区上方常驻显示",
            Self::MenuOnly => "隐藏引导芯片（仅通过输入框旁「模板」菜单呼出）",
        }
    }
}

/// 独立渲染「AI 建模与 Agent 设置」模态弹窗（主渲染循环与 Esc 单层链路共用）
pub fn show_ai_settings_modal(app: &mut PvStudioApp, ctx: &egui::Context, allow_esc_close: bool) {
    if !app.agent.ai_modeling.show_settings {
        return;
    }
    crate::ai_prefs::sync_ai_prefs(&mut app.agent.ai_modeling);

    if allow_esc_close && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        app.agent.ai_modeling.show_settings = false;
        return;
    }

    let mut keep_open = true;
    let footer_close = crate::dialog_helpers::cad_modal_dialog(
        ctx,
        "pv_dlg_ai_settings",
        "AI 建模与 Agent 设置 · 引擎、权限与桥接偏好",
        [560.0, 560.0],
        &mut keep_open,
        |ui| {
            render_tab_bar(app, ui);
            ui.add_space(5.0);
            render_quick_preset_strip(app, ui);
            ui.add_space(6.0);
            match app.agent.ai_modeling.settings_tab {
                AiSettingsTab::Engine => render_engine_tab(app, ui),
                AiSettingsTab::Security => render_security_tab(app, ui),
                AiSettingsTab::Bridge => render_bridge_tab(app, ui),
                AiSettingsTab::UiPrefs => render_ui_prefs_tab(app, ui),
            }
        },
        |ui| {
            let mut close_now = false;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("引擎/预设实时生效；API Key 与自动放行开关仅驻留当前会话内存")
                        .size(10.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("完成").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        close_now = true;
                    }
                });
            });
            close_now
        },
    )
    .unwrap_or(false);

    if !keep_open || footer_close {
        app.agent.ai_modeling.show_settings = false;
    }
}

/// 顶部 4 分组标签栏
fn render_tab_bar(app: &mut PvStudioApp, ui: &mut Ui) {
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                for tab in AiSettingsTab::ALL {
                    let active = app.agent.ai_modeling.settings_tab == tab;
                    let text = if active {
                        RichText::new(tab.label())
                            .size(11.0)
                            .strong()
                            .color(Color32::WHITE)
                    } else {
                        RichText::new(tab.label())
                            .size(11.0)
                            .color(theme::TEXT_PRIMARY)
                    };
                    let btn = egui::Button::new(text)
                        .fill(if active {
                            theme::ACCENT_BLUE
                        } else {
                            theme::SURFACE_WHITE
                        })
                        .stroke(Stroke::new(
                            0.8,
                            if active {
                                theme::ACCENT_BLUE
                            } else {
                                theme::BORDER_LIGHT
                            },
                        ));
                    if ui.add(btn).clicked() {
                        app.agent.ai_modeling.settings_tab = tab;
                    }
                }
            });
        });
}

/// 场景预设模式（对标 SolidCraft 一键协同档位）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiScenePreset {
    ReviewSafe,
    FastCollab,
    OfflineDeterministic,
}

impl AiScenePreset {
    const ALL: [(Self, &'static str, &'static str); 3] = [
        (
            Self::ReviewSafe,
            "审图安全档",
            "仅只读/测距免审批，修改模型与写盘均需人工确认",
        ),
        (
            Self::FastCollab,
            "高效协同档",
            "只读与画布可逆建模自动放行，并开启视口高亮跟随",
        ),
        (
            Self::OfflineDeterministic,
            "离线确定性",
            "切至离线指令引擎，不走外网 API 与自动审批",
        ),
    ];
}

/// 应用一套 AI 协同场景预设
pub(crate) fn apply_ai_scene_preset(app: &mut PvStudioApp, preset: AiScenePreset) {
    match preset {
        AiScenePreset::ReviewSafe => {
            app.agent.ai_modeling.acp_config.auto_approve_readonly_tools = true;
            app.agent.ai_modeling.acp_config.auto_approve_mcp_tools = false;
            app.agent.ai_modeling.acp_config.auto_approve_all = false;
            app.agent.allow_ai_disk_write = false;
            app.agent.agent_activity.auto_focus_touched = true;
            app.agent.ai_modeling.agent_config.temperature = 0.05;
            app.engine.status_message =
                "已应用「审图安全档」：仅只读查图免审批，写盘已锁".to_string();
        }
        AiScenePreset::FastCollab => {
            app.agent.ai_modeling.acp_config.attach_mcp_server = true;
            app.agent.ai_modeling.acp_config.auto_approve_readonly_tools = true;
            app.agent.ai_modeling.acp_config.auto_approve_mcp_tools = true;
            app.agent.ai_modeling.acp_config.auto_approve_all = false;
            app.agent.allow_ai_disk_write = true;
            app.agent.agent_activity.auto_focus_touched = true;
            app.agent.ai_modeling.agent_config.temperature = 0.1;
            app.engine.status_message =
                "已应用「高效协同档」：画布可逆建模自动放行并高亮聚焦".to_string();
        }
        AiScenePreset::OfflineDeterministic => {
            app.agent.ai_modeling.run_mode = AiRunMode::Offline;
            app.agent.ai_modeling.agent_config.enabled_llm = false;
            app.agent.ai_modeling.acp_config.auto_approve_readonly_tools = true;
            app.agent.ai_modeling.acp_config.auto_approve_mcp_tools = false;
            app.agent.ai_modeling.acp_config.auto_approve_all = false;
            app.agent.allow_ai_disk_write = false;
            app.engine.status_message = "已应用「离线确定性」：纯本地工程指令解析".to_string();
        }
    }
}

/// 顶部场景预设条
fn render_quick_preset_strip(app: &mut PvStudioApp, ui: &mut Ui) {
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                ui.label(
                    RichText::new("快捷场景:")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_SECONDARY),
                );
                for (preset, title, hint) in AiScenePreset::ALL {
                    if ui
                        .small_button(RichText::new(title).size(10.3))
                        .on_hover_text(hint)
                        .clicked()
                    {
                        apply_ai_scene_preset(app, preset);
                    }
                }
            });
        });
}

/// 标签页 1：运行引擎与模型连接设置
fn render_engine_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("1. 运行模式选择").strong().size(11.5));
    ui.add_space(2.0);
    ui.columns(3, |cols| {
        let modes = [
            (
                AiRunMode::Acp,
                "ACP 本地代理",
                "连接本机 CLI 订阅代理，自动挂载实时视口 MCP",
            ),
            (
                AiRunMode::OpenAiApi,
                "API 直连",
                "兼容 OpenAI HTTP Tool-Calling，支持云端与 Ollama",
            ),
            (
                AiRunMode::Offline,
                "离线指令",
                "纯本地确定性工程解析，零网络与零密钥依赖",
            ),
        ];
        for (i, (mode, title, desc)) in modes.into_iter().enumerate() {
            let active = app.agent.ai_modeling.run_mode == mode;
            let resp = Frame::new()
                .fill(if active {
                    theme::HOVER_FILL
                } else {
                    theme::SURFACE_WHITE
                })
                .stroke(Stroke::new(
                    if active { 1.2 } else { 0.8 },
                    if active {
                        theme::ACCENT_BLUE
                    } else {
                        theme::BORDER_LIGHT
                    },
                ))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 6))
                .show(&mut cols[i], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.radio_value(
                        &mut app.agent.ai_modeling.run_mode,
                        mode,
                        RichText::new(title).size(11.0).strong(),
                    );
                    ui.label(RichText::new(desc).size(9.8).color(theme::TEXT_SECONDARY));
                });
            if resp.response.interact(egui::Sense::click()).clicked() {
                app.agent.ai_modeling.run_mode = mode;
            }
        }
    });
    app.agent.ai_modeling.agent_config.enabled_llm =
        app.agent.ai_modeling.run_mode == AiRunMode::OpenAiApi;

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    match app.agent.ai_modeling.run_mode {
        AiRunMode::Acp => render_acp_engine_section(app, ui),
        AiRunMode::OpenAiApi => render_api_engine_section(app, ui),
        AiRunMode::Offline => render_offline_engine_section(ui),
    }
}

/// ACP 本地代理子区域
fn render_acp_engine_section(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("2. 本机 ACP 代理配置").strong().size(11.5));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
        for preset in [
            AcpAgentPreset::Codex,
            AcpAgentPreset::ClaudeCode,
            AcpAgentPreset::OpenCode,
            AcpAgentPreset::Gemini,
            AcpAgentPreset::Custom,
        ] {
            let installed = app
                .agent
                .ai_modeling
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
            let hover = if installed {
                format!(
                    "已在本机检测到 {}（默认命令：{}）",
                    preset.label(),
                    preset.default_command()
                )
            } else if preset == AcpAgentPreset::Custom {
                "手动填入兼容 ACP v1 协议的本地命令行代理".to_string()
            } else {
                format!(
                    "未检测到 {}，请确认已安装命令 `{}` 后点击「扫描本机代理」",
                    preset.label(),
                    preset.default_command()
                )
            };
            if ui
                .selectable_label(selected, RichText::new(lbl).size(10.8))
                .on_hover_text(hover)
                .clicked()
                && app.agent.ai_modeling.acp_config.preset != preset
            {
                app.agent.ai_modeling.acp_config.preset = preset;
                clear_acp_runtime_session(&mut app.agent.ai_modeling);
            }
        }
    });

    if app.agent.ai_modeling.acp_config.preset == AcpAgentPreset::Custom {
        ui.add_space(4.0);
        Grid::new("ai_cfg_acp_custom_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("代理命令:");
                ui.add(
                    egui::TextEdit::singleline(
                        &mut app.agent.ai_modeling.acp_config.custom_command,
                    )
                    .hint_text("如 codex-acp 或 /usr/local/bin/my-agent")
                    .desired_width(340.0),
                );
                ui.end_row();
                ui.label("附加参数:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.agent.ai_modeling.acp_config.custom_args)
                        .hint_text("可选，空格分隔（如 --acp）")
                        .desired_width(340.0),
                );
                ui.end_row();
            });
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let btn_lbl = if app.agent.ai_modeling.acp_connected {
            "重连 ACP"
        } else {
            "连接 ACP"
        };
        if ui.button(btn_lbl).clicked() {
            connect_acp_session(app, ui.ctx());
        }
        if app.agent.ai_modeling.acp_session.is_some() && ui.button("断开会话").clicked() {
            clear_acp_runtime_session(&mut app.agent.ai_modeling);
            app.agent.ai_modeling.acp_status = "已手动断开 ACP 会话".to_string();
            app.agent.agent_activity.is_busy = false;
        }
        if ui.button("扫描本机代理").clicked() {
            app.agent.ai_modeling.acp_detected = discover_installed_presets()
                .into_iter()
                .map(|(p, path)| (p, path.is_some()))
                .collect();
        }
    });

    if !app.agent.ai_modeling.acp_models.is_empty() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("会话模型:");
            let current_id = app.agent.ai_modeling.acp_current_model.clone();
            let selected_label = app
                .agent
                .ai_modeling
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
            egui::ComboBox::from_id_salt("pv_dlg_ai_settings_acp_model")
                .selected_text(selected_label)
                .width(260.0)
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

    if !app.agent.ai_modeling.acp_status.is_empty()
        || !app.agent.ai_modeling.acp_auth_label.is_empty()
    {
        ui.add_space(6.0);
        Frame::new()
            .fill(theme::SURFACE_WHITE)
            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if !app.agent.ai_modeling.acp_status.is_empty() {
                    let st_color = if app.agent.ai_modeling.acp_connected {
                        theme::WORKSHOP_GREEN
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    ui.label(
                        RichText::new(format!("连接状态：{}", app.agent.ai_modeling.acp_status))
                            .size(10.3)
                            .color(st_color),
                    );
                }
                if !app.agent.ai_modeling.acp_auth_label.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "代理鉴权：{}",
                            app.agent.ai_modeling.acp_auth_label
                        ))
                        .size(10.0)
                        .color(theme::TEXT_MUTED),
                    );
                }
            });
    }
}

/// API 直连子区域
fn render_api_engine_section(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(
        RichText::new("2. OpenAI 兼容 HTTP API 服务配置")
            .strong()
            .size(11.5),
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
        for preset in [
            AiProviderPreset::DeepSeek,
            AiProviderPreset::OpenAi,
            AiProviderPreset::Qwen,
            AiProviderPreset::Ollama,
            AiProviderPreset::Custom,
        ] {
            let selected = app.agent.ai_modeling.agent_config.provider == preset;
            if ui
                .selectable_label(selected, RichText::new(preset.label()).size(10.8))
                .clicked()
            {
                app.agent.ai_modeling.agent_config.provider = preset;
                app.agent.ai_modeling.agent_config.api_endpoint =
                    preset.default_endpoint().to_string();
                app.agent.ai_modeling.agent_config.api_model = preset.default_model().to_string();
                app.agent.ai_modeling.test_conn_status = None;
            }
        }
    });

    ui.add_space(6.0);
    let env_key_detected = resolve_env_api_key().is_some();
    Grid::new("ai_cfg_api_grid")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("模型名称:");
            ui.add(
                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_model)
                    .desired_width(340.0),
            );
            ui.end_row();

            ui.label("接口地址:");
            ui.add(
                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_endpoint)
                    .desired_width(340.0),
            );
            ui.end_row();

            ui.label("API Key:");
            ui.add(
                egui::TextEdit::singleline(&mut app.agent.ai_modeling.agent_config.api_key)
                    .password(true)
                    .hint_text(if env_key_detected {
                        "已识别环境变量密钥（留空自动复用）"
                    } else {
                        "输入 sk-...；本地 Ollama 可留空"
                    })
                    .desired_width(340.0),
            );
            ui.end_row();
        });

    ui.add_space(4.0);
    let env_note = if env_key_detected {
        RichText::new("● 已检测到环境变量（PV_AI_API_KEY / DEEPSEEK_API_KEY / OPENAI_API_KEY），手填输入框优先且仅驻留内存不写盘")
            .size(10.0)
            .color(theme::WORKSHOP_GREEN)
    } else {
        RichText::new("注：API Key 仅驻留当前会话内存，绝不写入本地配置文件（可改用环境变量）")
            .size(10.0)
            .color(theme::TEXT_MUTED)
    };
    ui.label(env_note);

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("测试接口连通性").clicked() {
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
        if let Some((ok, msg)) = &app.agent.ai_modeling.test_conn_status {
            ui.label(RichText::new(msg).size(10.3).color(if *ok {
                theme::WORKSHOP_GREEN
            } else {
                Color32::from_rgb(186, 54, 48)
            }));
        }
    });

    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new("高级推理参数与视觉自检").size(10.8))
        .default_open(false)
        .show(ui, |ui| {
            Grid::new("ai_cfg_api_adv_grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("采样温度 (Temperature):");
                    ui.add(
                        egui::Slider::new(
                            &mut app.agent.ai_modeling.agent_config.temperature,
                            0.0..=1.0,
                        )
                        .step_by(0.05)
                        .fixed_decimals(2),
                    );
                    ui.end_row();

                    ui.label("单次请求超时:");
                    ui.add(
                        egui::DragValue::new(
                            &mut app.agent.ai_modeling.agent_config.request_timeout_secs,
                        )
                        .range(15..=300)
                        .suffix(" 秒"),
                    );
                    ui.end_row();
                });
            ui.add_space(3.0);
            ui.checkbox(
                &mut app
                    .agent
                    .ai_modeling
                    .agent_config
                    .attach_viewport_screenshot,
                RichText::new("建模变更后允许附带 3D 视口截图供多模态模型视觉复核").size(10.3),
            );
        });
}

/// 离线指令模式说明卡片
fn render_offline_engine_section(ui: &mut Ui) {
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("离线确定性工程指令模式（无需网络与 API 密钥）")
                    .strong()
                    .size(11.2),
            );
            ui.add_space(4.0);
            for line in [
                "• 几何改动：平移/旋转管口、修改壁厚/口径/长度、增加/删除鞍座与接管、批量换材",
                "• 核查与试算：测量构件净距、设置液位百分比、压力试算、全机门禁自检",
                "• 多源导入：通过「+ 文件」导入 PDF / 图片 OCR / Excel(.xlsx,.xls) / Word(.docx,.doc) / CSV / JSON / DXF",
                "• 事务撤销：全部模型更改统一走 EngineCommand 栈，随时支持 Ctrl+Z 撤销",
            ] {
                ui.label(RichText::new(line).size(10.3).color(theme::TEXT_SECONDARY));
            }
        });
}

/// 标签页 2：安全与权限分级控制
fn render_security_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    Frame::new()
        .fill(Color32::from_rgb(240, 246, 255))
        .stroke(Stroke::new(0.8, Color32::from_rgb(180, 206, 240)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("安全持久化边界：自动授权开关与读写放行仅对本次会话有效，重启自动复位，绝不写入偏好快照。")
                    .size(10.2)
                    .color(theme::ACCENT_DARK),
            );
        });

    ui.add_space(8.0);
    ui.label(
        RichText::new("1. 工作区沙盒与磁盘读写边界")
            .strong()
            .size(11.5),
    );
    ui.add_space(3.0);
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!(
                    "沙盒根目录：{}",
                    app.agent.workspace_root.display()
                ))
                .size(10.2)
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let busy = app.agent.ai_modeling.picker.is_busy();
                if ui
                    .add_enabled(!busy, egui::Button::new("浏览更改目录…").small())
                    .clicked()
                {
                    app.agent.ai_modeling.picker.start(
                        crate::project_dialogs::NativePickTarget::AiWorkspaceDir,
                        ui.ctx().clone(),
                    );
                }
                if ui.small_button("还原启动目录").clicked() {
                    app.agent.workspace_root =
                        std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
                    app.engine.status_message = format!(
                        "已还原 AI 工作区根目录：{}",
                        app.agent.workspace_root.display()
                    );
                }
            });
        });
    ui.add_space(3.0);
    ui.checkbox(
        &mut app.agent.allow_ai_disk_write,
        RichText::new("允许 AI 工具在沙盒根目录内执行本地暂存版本写盘与文件解析").size(10.6),
    );
    ui.label(
        RichText::new("   关闭后仅允许纯内存参数查询与画布建模，严格拦截本地文件读写工具。")
            .size(9.9)
            .color(theme::TEXT_MUTED),
    );

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("2. 分域授权与临时权限收回")
                .strong()
                .size(11.5),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("一键收回全部临时授权")
                            .size(10.2)
                            .color(Color32::from_rgb(168, 48, 42)),
                    )
                    .small(),
                )
                .on_hover_text("立即关闭三项自动放行开关并锁定磁盘写入，退回人工逐项审批")
                .clicked()
            {
                revoke_all_ai_permissions(app);
            }
        });
    });
    ui.add_space(3.0);
    ui.checkbox(
        &mut app.agent.ai_modeling.acp_config.auto_approve_readonly_tools,
        RichText::new("档位 1 · 自动放行只读查询 / 净距校核 / 报价测算 / 视口截图工具").size(10.6),
    );
    ui.checkbox(
        &mut app.agent.ai_modeling.acp_config.auto_approve_mcp_tools,
        RichText::new("档位 2 · 自动放行 PVStudio 画布可逆建模与撤销操作（支持 Ctrl+Z 撤销）")
            .size(10.6),
    );
    ui.checkbox(
        &mut app.agent.ai_modeling.acp_config.auto_approve_all,
        RichText::new("档位 3 · 全部非高危本地操作免审批（高危词硬拦截始终生效）").size(10.6),
    );
    if app.agent.ai_modeling.acp_config.auto_approve_all {
        ui.add_space(3.0);
        Frame::new()
            .fill(Color32::from_rgb(255, 248, 232))
            .stroke(Stroke::new(0.8, Color32::from_rgb(230, 178, 86)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "⚠ 高危硬拦截保障：即使开启免审批，涉及 write/delete/bash/shell/curl 等操作仍强制弹窗人工确认。",
                    )
                    .size(10.0)
                    .color(Color32::from_rgb(168, 92, 16)),
                );
            });
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("3. API 智能体推理护栏").strong().size(11.5));
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.label("单轮最大自动工具调用次数:");
        ui.add(
            egui::DragValue::new(&mut app.agent.ai_modeling.agent_config.max_tool_rounds)
                .range(1..=16)
                .suffix(" 轮"),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(format!(
                "温度 {:.2} · 超时 {}s",
                app.agent.ai_modeling.agent_config.temperature,
                app.agent.ai_modeling.agent_config.request_timeout_secs
            ))
            .size(10.0)
            .color(theme::TEXT_MUTED),
        );
    });
    ui.label(
        RichText::new(
            "超过设定轮次后自动暂停，并在对话区提示工程师确认是否继续追问（默认 8 轮）。",
        )
        .size(9.9)
        .color(theme::TEXT_MUTED),
    );
}

/// 立即收回所有临时 AI 自动授权与磁盘写入能力
pub(crate) fn revoke_all_ai_permissions(app: &mut PvStudioApp) {
    app.agent.ai_modeling.acp_config.auto_approve_readonly_tools = false;
    app.agent.ai_modeling.acp_config.auto_approve_mcp_tools = false;
    app.agent.ai_modeling.acp_config.auto_approve_all = false;
    app.agent.allow_ai_disk_write = false;
    app.engine.status_message = "已收回全部 AI 自动放行与磁盘写入授权".to_string();
}

/// 标签页 3：MCP 实时桥接与视口联动
fn render_bridge_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(
        RichText::new("1. 会话自动挂载 PVStudio 实时 MCP")
            .strong()
            .size(11.5),
    );
    ui.add_space(3.0);
    ui.checkbox(
        &mut app.agent.ai_modeling.acp_config.attach_mcp_server,
        RichText::new("启动 ACP 会话时自动注入 `pvstudio` 实时控制工具").size(10.8),
    );
    ui.label(
        RichText::new(
            "   开启后外部代理可直接查询当前选区、构件参数表、执行净距校核并驱动三维建模。",
        )
        .size(10.0)
        .color(theme::TEXT_MUTED),
    );

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(
        RichText::new("2. 本机控制桥监听状态、鉴权与调用统计")
            .strong()
            .size(11.5),
    );
    ui.add_space(4.0);

    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(port) = app.agent.agent_activity.bridge_port {
                let cli_cmd = format!("pv-cli mcp --connect 127.0.0.1:{port}");
                let json_cfg = serde_json::json!({
                    "mcpServers": {
                        "pvstudio": {
                            "command": "pv-cli",
                            "args": ["mcp", "--connect", format!("127.0.0.1:{port}")]
                        }
                    }
                })
                .to_string();
                ui.label(
                    RichText::new(format!("● 实时桥接监听中：127.0.0.1:{port}"))
                        .size(10.8)
                        .strong()
                        .color(theme::WORKSHOP_GREEN),
                );
                let token_status = app
                    .agent
                    .control_bridge
                    .as_ref()
                    .and_then(|b| b.token_path())
                    .map(|p| {
                        format!(
                            "Bearer Token 安全保护：已签发 256-bit 随机令牌（0600 仅本机用户可读：{:?}）",
                            p.file_name().unwrap_or_default()
                        )
                    })
                    .unwrap_or_else(|| "Bearer Token 安全保护：当前未生成令牌文件".to_string());
                ui.label(
                    RichText::new(token_status)
                        .size(10.0)
                        .color(theme::TEXT_SECONDARY),
                );
                let last_tool_lbl = if app.agent.agent_activity.last_tool.trim().is_empty() {
                    "暂无调用".to_string()
                } else {
                    app.agent.agent_activity.last_tool.clone()
                };
                ui.label(
                    RichText::new(format!(
                        "累计调用次数：{} 次 · 最近工具：{last_tool_lbl}",
                        app.agent.agent_activity.call_count
                    ))
                    .size(10.0)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!("接入命令：{cli_cmd}"))
                        .size(10.1)
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.small_button("复制接入命令").clicked() {
                        ui.ctx().copy_text(cli_cmd);
                        app.engine.status_message = "已复制 PVStudio MCP 接入命令".to_string();
                    }
                    if ui.small_button("复制 JSON 配置片段").clicked() {
                        ui.ctx().copy_text(json_cfg);
                        app.engine.status_message =
                            "已复制 mcpServers JSON 配置到剪贴板".to_string();
                    }
                    if app.agent.agent_activity.call_count > 0 && ui.small_button("清零计数").clicked()
                    {
                        app.agent.agent_activity.call_count = 0;
                        app.agent.agent_activity.last_tool.clear();
                    }
                });
            } else {
                ui.label(
                    RichText::new(format!(
                        "当前未启用：{}",
                        app.agent.agent_activity.bridge_status
                    ))
                    .size(10.5)
                    .color(theme::TEXT_SECONDARY),
                );
            }
        });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("3. 视口实时协同反馈").strong().size(11.5));
    ui.add_space(3.0);
    ui.checkbox(
        &mut app.agent.agent_activity.cursor_visible,
        RichText::new("在 3D 视口右上角显示 AI 协同活动徽标").size(10.8),
    );
    ui.checkbox(
        &mut app.agent.agent_activity.auto_focus_touched,
        RichText::new("AI 创建、修改或检查构件后在 3D 视口自动高亮并选中对应节点").size(10.8),
    );
}

/// 标签页 4：对话界面行为、窗口形态与偏好重置
fn render_ui_prefs_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("1. AI 建模窗口呈现方式").strong().size(11.5));
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut app.agent.ai_modeling.detached_window,
            false,
            "停靠右侧检查栏（紧凑跟随）",
        );
        ui.radio_value(
            &mut app.agent.ai_modeling.detached_window,
            true,
            "独立悬浮窗口（480 × 640 宽视域）",
        );
    });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("2. 对话区密度与快捷指令").strong().size(11.5));
    ui.add_space(3.0);
    ui.checkbox(
        &mut app.agent.ai_modeling.collapse_history_steps,
        RichText::new("自动折叠历史轮次的「执行明细」（仅保持最新一轮与含待复核项展开）")
            .size(10.6),
    );
    ui.add_space(4.0);
    ui.label(
        RichText::new("快捷指令引导芯片展现方式:")
            .size(10.6)
            .color(theme::TEXT_PRIMARY),
    );
    for mode in AiQuickChipsMode::ALL {
        ui.radio_value(
            &mut app.agent.ai_modeling.quick_chips_mode,
            mode,
            RichText::new(mode.label()).size(10.3),
        );
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("3. 本地配置存储与重置").strong().size(11.5));
    ui.add_space(3.0);
    let prefs_file = crate::ai_prefs::prefs_path();
    ui.label(
        RichText::new(format!(
            "非敏感偏好路径：{}（仅含运行模式、ACP 预设、自定义命令与参数、MCP 挂载开关）",
            prefs_file.display()
        ))
        .size(9.8)
        .color(theme::TEXT_MUTED),
    );
    ui.add_space(4.0);
    if ui.button("恢复 AI 默认设置（保留当前对话）").clicked() {
        reset_ai_non_sensitive_defaults(&mut app.agent.ai_modeling, &mut app.agent.agent_activity);
        app.engine.status_message = "已将 AI 连接与界面设置恢复为默认值".to_string();
    }
}

/// 断开并清空当前 ACP 运行态连接信息
fn clear_acp_runtime_session(state: &mut AiModelingState) {
    state.acp_session = None;
    state.acp_connected = false;
    state.acp_busy = false;
    state.pending_progress = None;
    state.acp_models.clear();
    state.acp_current_model.clear();
    state.acp_agent_label.clear();
    state.acp_auth_label.clear();
}

/// 保留对话消息，将 AI 设置、安全临时开关与界面偏好重置为出厂默认态
pub(crate) fn reset_ai_non_sensitive_defaults(
    state: &mut AiModelingState,
    activity: &mut crate::control_bridge::AgentActivityState,
) {
    clear_acp_runtime_session(state);
    state.acp_config = AcpConfig::default();
    state.agent_config = AiAgentConfig::default();
    state.run_mode = if state.acp_detected.iter().any(|(_, ok)| *ok) {
        AiRunMode::Acp
    } else if state.agent_config.enabled_llm {
        AiRunMode::OpenAiApi
    } else {
        AiRunMode::Offline
    };
    state.test_conn_status = None;
    state.quick_chips_mode = AiQuickChipsMode::AutoEmptyOnly;
    state.collapse_history_steps = true;
    activity.cursor_visible = true;
    activity.auto_focus_touched = true;
    activity.is_busy = false;
    activity.call_count = 0;
    activity.last_tool.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_tabs_and_quick_chips_cover_all_variants() {
        assert_eq!(AiSettingsTab::ALL.len(), 4);
        assert_eq!(AiQuickChipsMode::ALL.len(), 3);
        assert_eq!(AiScenePreset::ALL.len(), 3);
    }

    #[test]
    fn reset_defaults_clears_sensitive_flags_and_restores_ui_prefs() {
        let mut st = AiModelingState::default();
        let mut act = crate::control_bridge::AgentActivityState::default();
        st.agent_config.api_key = "secret-key".to_string();
        st.agent_config.temperature = 0.85;
        st.agent_config.request_timeout_secs = 240;
        st.acp_config.auto_approve_all = true;
        st.quick_chips_mode = AiQuickChipsMode::AlwaysShow;
        st.collapse_history_steps = false;
        act.cursor_visible = false;
        act.auto_focus_touched = false;
        act.call_count = 7;

        reset_ai_non_sensitive_defaults(&mut st, &mut act);
        assert!(st.agent_config.api_key.is_empty());
        assert!(!st.acp_config.auto_approve_all);
        assert!(st.acp_config.auto_approve_readonly_tools);
        assert_eq!(st.quick_chips_mode, AiQuickChipsMode::AutoEmptyOnly);
        assert!(st.collapse_history_steps);
        assert!(act.cursor_visible);
        assert!(act.auto_focus_touched);
        assert_eq!(act.call_count, 0);
        assert_eq!(st.agent_config.request_timeout_secs, 90);
    }

    #[test]
    fn scene_presets_and_revoke_all_update_permissions_accurately() {
        let mut app = PvStudioApp::new_for_test();
        apply_ai_scene_preset(&mut app, AiScenePreset::FastCollab);
        assert!(app.agent.ai_modeling.acp_config.auto_approve_readonly_tools);
        assert!(app.agent.ai_modeling.acp_config.auto_approve_mcp_tools);
        assert!(app.agent.allow_ai_disk_write);

        apply_ai_scene_preset(&mut app, AiScenePreset::ReviewSafe);
        assert!(app.agent.ai_modeling.acp_config.auto_approve_readonly_tools);
        assert!(!app.agent.ai_modeling.acp_config.auto_approve_mcp_tools);
        assert!(!app.agent.allow_ai_disk_write);

        revoke_all_ai_permissions(&mut app);
        assert!(!app.agent.ai_modeling.acp_config.auto_approve_readonly_tools);
        assert!(!app.agent.ai_modeling.acp_config.auto_approve_mcp_tools);
        assert!(!app.agent.ai_modeling.acp_config.auto_approve_all);
        assert!(!app.agent.allow_ai_disk_write);
    }
}
