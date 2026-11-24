//! 高惠风格元件弹窗共享助手与补全的 8 大高频主构件/附属件三段式弹窗
//!
//! 对齐 GHPV-2025 说明书 4.1~4.7 节：
//! - 通用材料库快选 (`…`) + 一键引用主壳体材料
//! - 统一底部操作栏（编辑模式「应用」实时刷新 3D 不关闭 / 新建模式「确定并继续」连续布件）
//! - 依附主构件上下文与绝对标高 EL 换算 + 轴向越界提醒
//! - 补齐裙座、垫片(含径向扩大)、固定管板(毛重/净重)、平盖、立式耳座、外加强圈、塔器/卧式平台、直梯/盘梯 8 个专属弹窗

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui, Vec2};
use pv_engine::EngineCommand;
use pv_model::{
    AttachmentKind, MainComponentKind, NodeId, PartVisual, is_skirt_nested_bottom_head,
};
use pv_standards::{
    CLASS_SPIRAL_GASKET_STANDARDS, EAR_LUG_SUPPORT_STANDARDS, GASKET_STANDARDS,
    KAMMPROFILE_GASKET_STANDARDS, RING_JOINT_GASKET_STANDARDS, StandardsCatalog,
    VESSEL_GASKET_STANDARDS, VesselGasketKind, find_gasket_standard,
};
use pv_ui_kit::{diagrams, theme};

/// 弹窗底部操作结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    None,
    Cancel,
    /// 编辑模式：立即派发更新命令刷新 3D，但不关闭弹窗
    ApplyKeepOpen,
    /// 新建模式：立即派发新增命令并自动递增位号/位置，保持弹窗连续添加
    ConfirmAndContinue,
    /// 提交并关闭弹窗
    ConfirmClose,
}

/// 常用 GB/T 150 / NB/T 47008 / GB/T 24511 压力容器材料快选条目
const QUICK_MATERIALS: &[(&str, &str)] = &[
    ("Q345R", "低合金容器板 (GB/T 713)"),
    ("Q245R", "碳钢容器板 (GB/T 713)"),
    ("16MnDR", "低温容器板 -40℃"),
    ("Q370R", "高强球罐板"),
    ("S30408", "304 不锈钢 (GB/T 24511)"),
    ("S31603", "316L 耐蚀不锈钢"),
    ("S32168", "321 稳定化不锈钢"),
    ("16MnII", "II 级锻件 (法兰/接管)"),
    ("16MnIII", "III 级锻件 (管板/高压)"),
    ("20#", "承压无缝钢管 (GB/T 9948)"),
    ("Q235B", "非受压结构钢 (支座/梯台)"),
    ("Q345R+S31603", "不锈钢爆炸复合板"),
];

/// 高惠风格材料输入框 + `…` 材料库快选菜单 + 一键同主壳体（对齐 GHPV 4.1 & 4.2 注 1）
pub fn material_picker_ui(
    ui: &mut Ui,
    id_salt: &str,
    material: &mut String,
    shell_mat: Option<&str>,
    width: f32,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add(egui::TextEdit::singleline(material).desired_width(width));
        ui.menu_button("…", |ui| {
            ui.set_min_width(210.0);
            ui.label(
                RichText::new("GB/T 150 常用材料快选")
                    .size(11.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            if let Some(sm) = shell_mat
                && !sm.is_empty()
                && ui.button(format!("★ 一键同主壳体 ({sm})")).clicked()
            {
                *material = sm.to_string();
                ui.close();
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt(id_salt)
                .max_height(210.0)
                .show(ui, |ui| {
                    for (grade, desc) in QUICK_MATERIALS {
                        if ui
                            .selectable_label(
                                material.eq_ignore_ascii_case(grade),
                                format!("{grade}  —  {desc}"),
                            )
                            .clicked()
                        {
                            *material = (*grade).to_string();
                            ui.close();
                        }
                    }
                });
        })
        .response
        .on_hover_text("从 GB/T 150 材料库快速选材或同步主壳体材料");
    });
}

/// 弹窗统一底部按钮栏：支持「应用（实时预览）」与「确定并继续」
pub fn dialog_footer_ui(
    ui: &mut Ui,
    is_edit: bool,
    allow_continue: bool,
    confirm_label: &str,
) -> DialogAction {
    let mut action = DialogAction::None;
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("取消").on_hover_text("关闭弹窗 (Esc)").clicked() {
            action = DialogAction::Cancel;
        }
        if ui
            .add(
                egui::Button::new(RichText::new(confirm_label).color(Color32::WHITE))
                    .fill(theme::ACCENT_BLUE),
            )
            .clicked()
        {
            action = DialogAction::ConfirmClose;
        }
        if is_edit {
            if ui
                .button("应用")
                .on_hover_text("立即更新 3D 模型并保持弹窗打开，便于继续微调")
                .clicked()
            {
                action = DialogAction::ApplyKeepOpen;
            }
        } else if allow_continue
            && ui
                .button("确定并继续")
                .on_hover_text("挂载当前元件并保持弹窗打开，自动递增位号/位置")
                .clicked()
        {
            action = DialogAction::ConfirmAndContinue;
        }
    });
    action
}

/// 高惠风格顶部页签栏（用于 2~5 页签复杂组合元件弹窗）
pub fn gh_tab_bar(ui: &mut Ui, active: &mut usize, tabs: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (idx, label) in tabs.iter().enumerate() {
            let selected = *active == idx;
            let text = if selected {
                RichText::new(*label).size(12.0).strong().color(Color32::WHITE)
            } else {
                RichText::new(*label).size(12.0).color(theme::TEXT_PRIMARY)
            };
            let fill = if selected {
                theme::ACCENT_BLUE
            } else {
                theme::SURFACE_TOP
            };
            let stroke = if selected {
                Stroke::new(1.0, theme::ACCENT_DARK)
            } else {
                Stroke::new(0.8, theme::BORDER_LIGHT)
            };
            let btn = egui::Button::new(text)
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(4));
            if ui.add(btn).clicked() {
                *active = idx;
            }
        }
    });
    ui.add_space(2.0);
    ui.separator();
    ui.add_space(2.0);
}

/// 高惠风格带标题分组卡片（GroupBox）
pub fn gh_group_box<R>(
    ui: &mut Ui,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.label(
                RichText::new(title)
                    .size(11.2)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            ui.add_space(3.0);
            add_contents(ui)
        })
        .inner
}

/// 高惠风格紧凑只读键值芯片（用于标准件查表参数与母壳只读信息卡）
pub fn gh_kv_chip(ui: &mut Ui, key: &str, value: &str, highlight: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(RichText::new(format!("{key}:")).size(10.6).color(theme::TEXT_SECONDARY));
        let val_rt = RichText::new(value).size(10.8);
        if highlight {
            ui.label(val_rt.strong().color(theme::ACCENT_DARK));
        } else {
            ui.label(val_rt.color(theme::TEXT_PRIMARY));
        }
    });
}

/// 高惠 V2.1 三段式弹窗第三段：底部实时工程计算与标准查表摘要条
pub fn gh_bottom_summary_bar(
    ui: &mut Ui,
    title: &str,
    chips: &[(&str, String, bool)],
) {
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    RichText::new(title)
                        .size(10.8)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                for (k, v, hi) in chips {
                    gh_kv_chip(ui, k, v, *hi);
                }
            });
        });
}

/// 高惠风格工程参数校验横幅（红框阻断非法参数，黄框提示规范建议）；返回 true 表示无阻断性错误
pub fn gh_validation_banner(ui: &mut Ui, errors: &[String], warnings: &[String]) -> bool {
    if !errors.is_empty() {
        Frame::new()
            .fill(Color32::from_rgb(255, 236, 236))
            .stroke(Stroke::new(1.0, Color32::from_rgb(208, 64, 64)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                for err in errors {
                    ui.label(
                        RichText::new(format!("✖ {err}"))
                            .size(10.8)
                            .strong()
                            .color(Color32::from_rgb(180, 32, 32)),
                    );
                }
            });
        ui.add_space(3.0);
    }
    if !warnings.is_empty() {
        Frame::new()
            .fill(Color32::from_rgb(255, 248, 228))
            .stroke(Stroke::new(0.9, Color32::from_rgb(212, 152, 42)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                for warn in warnings {
                    ui.label(
                        RichText::new(format!("⚠ {warn}"))
                            .size(10.6)
                            .color(Color32::from_rgb(148, 92, 12)),
                    );
                }
            });
        ui.add_space(3.0);
    }
    errors.is_empty()
}

/// 带参数校验门禁的弹窗底部按钮栏
pub fn dialog_footer_checked_ui(
    ui: &mut Ui,
    is_edit: bool,
    allow_continue: bool,
    confirm_label: &str,
    can_confirm: bool,
) -> DialogAction {
    let mut action = DialogAction::None;
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("取消").on_hover_text("关闭弹窗 (Esc)").clicked() {
            action = DialogAction::Cancel;
        }
        let confirm_btn = egui::Button::new(RichText::new(confirm_label).color(Color32::WHITE))
            .fill(if can_confirm {
                theme::ACCENT_BLUE
            } else {
                theme::BORDER_LIGHT
            });
        if ui
            .add_enabled(can_confirm, confirm_btn)
            .on_disabled_hover_text("请先修正上方红色错误提示后再提交")
            .clicked()
        {
            action = DialogAction::ConfirmClose;
        }
        if is_edit {
            if ui
                .add_enabled(can_confirm, egui::Button::new("应用"))
                .on_hover_text("立即更新 3D 模型并保持弹窗打开，便于继续微调")
                .clicked()
            {
                action = DialogAction::ApplyKeepOpen;
            }
        } else if allow_continue
            && ui
                .add_enabled(can_confirm, egui::Button::new("确定并继续"))
                .on_hover_text("挂载当前元件并保持弹窗打开，自动递增位号/位置")
                .clicked()
        {
            action = DialogAction::ConfirmAndContinue;
        }
    });
    action
}

/// 根据当前屏幕尺寸对弹窗宽高做安全钳位，避免小屏笔记本或分屏时弹窗溢出
#[must_use]
pub fn gh_window_clamp_size(ctx: &egui::Context, desired_w: f32, desired_h: f32) -> [f32; 2] {
    let screen = ctx.content_rect().size();
    [
        desired_w.min((screen.x - 24.0).max(460.0)),
        desired_h.min((screen.y - 48.0).max(320.0)),
    ]
}

/// 获取当前文档的设备主材预设（借鉴 VCAD `mainmt`）
#[must_use]
pub fn active_material_preset(app: &PvStudioApp) -> pv_model::MaterialPreset {
    app.engine
        .current()
        .map(|t| t.doc.meta.material_preset.clone())
        .unwrap_or_default()
}

/// 获取当前设备主壳体材料牌号（优先取设备主材预设，否则取第一个筒体材料）
#[must_use]
pub fn primary_shell_material(app: &PvStudioApp) -> Option<String> {
    let tab = app.engine.current()?;
    if !tab.doc.meta.material_preset.shell_plate.trim().is_empty() {
        return Some(tab.doc.meta.material_preset.shell_plate.clone());
    }
    tab.doc
        .assemblies
        .first()
        .and_then(|ap| {
            ap.main_chain
                .iter()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                .or_else(|| ap.main_chain.first())
        })
        .map(|m| m.material.clone())
}

/// 按 GB/T 150.2-2024 厚度分组与温度线性插值查询受压钢材许用应力、弹模与负偏差（与强度计算书共用单一真源）
#[must_use]
pub fn exact_gb150_material(
    material: &str,
    thickness_mm: f64,
    temp_c: f64,
) -> pv_engine::MaterialPropertyQueryResult {
    pv_engine::lookup_gb150_material(material, thickness_mm, temp_c)
}

/// 推断材料常见交货/热处理状态（对标高惠材料库 cndtn 联动展示）
#[must_use]
pub fn infer_material_delivery_condition(material: &str) -> &'static str {
    let up = material.trim().to_ascii_uppercase();
    if up.contains("S304") || up.contains("S316") || up.contains("S321") || up.contains("S2205") || up.contains("304") || up.contains("316") {
        "固溶热处理"
    } else if up.contains("16MN") || up.contains("20R") || up.contains("Q345") || up.contains("15CRMO") || up.contains("12CR1MOV") {
        "正火 / 正火加回火"
    } else if up.contains("09MNNIDR") || up.contains("16MND") {
        "正火 / 调质"
    } else {
        "热轧 / 控轧"
    }
}

/// 渲染材料标准号、交货状态及设计温度力学性能联动卡片（对标高惠 PV 材料联动）
pub fn render_material_mech_card(
    ui: &mut Ui,
    material: &str,
    thickness_mm: f64,
    design_t: f64,
) {
    let q = exact_gb150_material(material, thickness_mm, design_t);
    let cond = infer_material_delivery_condition(material);
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("{}  |  {}  |  交货状态: {cond}", q.standard_full, q.thickness_range_label))
                    .size(10.5)
                    .color(theme::ACCENT_DARK),
            );
            ui.label(
                RichText::new(format!(
                    "[σ]20={:.0}→[σ]t={:.1} MPa  |  Et={:.0} GPa  |  负偏差 C1={:.2} mm  |  Tmax≤{:.0}℃",
                    q.sigma_20_mpa,
                    q.sigma_t_mpa,
                    q.elastic_modulus_mpa / 1000.0,
                    q.mill_tolerance_mm,
                    q.max_temp_c
                ))
                .size(10.5)
                .color(theme::TEXT_MUTED),
            );
            if !q.exact_match {
                ui.label(
                    RichText::new("⚠ 材料牌号未命中 GB/T 150.2 标准表（数值为默认回退参考）")
                        .size(10.2)
                        .color(Color32::from_rgb(206, 42, 42)),
                );
            } else if let Some(reason) = &q.range_violation {
                ui.label(
                    RichText::new(format!("⚠ {reason}"))
                        .size(10.2)
                        .color(Color32::from_rgb(206, 42, 42)),
                );
            }
        });
}

/// 目标依附主构件的上下文信息（用于附属件弹窗实时换算绝对标高 EL 与越界预警）
#[derive(Debug, Clone)]
pub struct ParentMountContext {
    pub parent_id: NodeId,
    pub parent_name: String,
    pub parent_di_mm: f64,
    pub parent_length_mm: f64,
    pub start_el_mm: f64,
}

/// 解析当前目标主构件的定位上下文（编辑附属件时优先解析其真实父主构件）
#[must_use]
pub fn resolve_parent_context(
    app: &PvStudioApp,
    editing_attachment_id: Option<NodeId>,
) -> Option<ParentMountContext> {
    let tab = app.engine.current()?;

    // 1. 确定目标主构件 ID
    let target_main_id = if let Some(att_id) = editing_attachment_id {
        tab.doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| m.attachments.iter().any(|a| a.id == att_id))
            .map(|m| m.id)
    } else {
        None
    }
    .or_else(|| tab.selected_node.filter(|id| tab.doc.find_main(*id).is_some()))
    .or_else(|| {
        tab.doc
            .assemblies
            .first()
            .and_then(|a| {
                a.main_chain
                    .iter()
                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                    .or_else(|| a.main_chain.first())
            })
            .map(|m| m.id)
    })?;

    // 2. 累加该装配点沿主轴的起始标高（严格处理裙座搭接下封头零增量规则）
    for ap in &tab.doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|p| ap.main_chain.get(p));
            let is_nested = is_skirt_nested_bottom_head(prev, mc);
            let adv = if is_nested {
                0.0
            } else {
                mc.kind.axial_advance_mm()
            };
            if mc.id == target_main_id {
                return Some(ParentMountContext {
                    parent_id: mc.id,
                    parent_name: mc.name.clone(),
                    parent_di_mm: mc.kind.end_diameter_mm(),
                    parent_length_mm: mc.kind.axial_advance_mm(),
                    start_el_mm: cursor_mm,
                });
            }
            cursor_mm += adv;
        }
    }
    None
}

/// 在弹窗中渲染父主构件与绝对标高 EL 换算条（含越界橙色预警）
pub fn render_parent_el_banner(
    ui: &mut Ui,
    ctx_opt: Option<&ParentMountContext>,
    axial_offset_mm: f64,
) {
    let Some(pctx) = ctx_opt else {
        return;
    };
    let abs_el = pctx.start_el_mm + axial_offset_mm;
    let out_of_range = pctx.parent_length_mm > 1.0 && axial_offset_mm > pctx.parent_length_mm;
    let (bg, border, text_col, warn) = if out_of_range {
        (
            Color32::from_rgb(255, 244, 232),
            Color32::from_rgb(218, 128, 36),
            Color32::from_rgb(176, 86, 12),
            format!(
                " ⚠ 超出父件长度 ({:.0}mm)",
                pctx.parent_length_mm
            ),
        )
    } else {
        (
            theme::SURFACE_TOP,
            theme::BORDER_LIGHT,
            theme::TEXT_SECONDARY,
            String::new(),
        )
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(0.8, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "依附：{} (Di={:.0}, L={:.0})  |  绝对标高 EL = {:.0} + {:.0} = {:.0} mm{warn}",
                    pctx.parent_name,
                    pctx.parent_di_mm,
                    pctx.parent_length_mm,
                    pctx.start_el_mm,
                    axial_offset_mm,
                    abs_el,
                ))
                .size(10.8)
                .color(text_col),
            );
        });
}

/// 自动递增管口/元件位号（如 `N1` -> `N2`，`M1` -> `M2`，`N3(进料)` -> `N4`）
#[must_use]
pub fn next_incremented_tag(current: &str) -> String {
    let trimmed = current.trim();
    let core = trimmed.split('(').next().unwrap_or(trimmed).trim();
    let prefix_len = core
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(core.len());
    let prefix = if prefix_len == 0 {
        "N"
    } else {
        &core[..prefix_len]
    };
    let num: u32 = core[prefix_len..].parse().unwrap_or(0);
    format!("{prefix}{}", num + 1)
}

/// 扫描当前文档已有接管/人孔位号，自动推荐下一个不重复的位号（`N1..` 或 `M1..`）
#[must_use]
pub fn suggest_next_nozzle_tag(app: &PvStudioApp, is_manhole: bool) -> String {
    let prefix = if is_manhole { "M" } else { "N" };
    let mut max_n = 0_u32;
    if let Some(tab) = app.engine.current() {
        for ap in &tab.doc.assemblies {
            for mc in &ap.main_chain {
                for att in &mc.attachments {
                    let core = att.name.split('(').next().unwrap_or(&att.name).trim();
                    if let Some(rest) = core.strip_prefix(prefix)
                        && let Ok(n) = rest.parse::<u32>()
                    {
                        max_n = max_n.max(n);
                    }
                }
            }
        }
    }
    format!("{prefix}{}", max_n + 1)
}

/// 高惠裙座 5 页签弹窗的瞬态 UI 状态（仅保留页签索引与一次性成组开孔挂载选项，螺栓座细部已持久化至 pv-model::SkirtChairSpec）
#[derive(Debug, Clone)]
struct SkirtDialogUiState {
    /// 0=裙座, 1=螺栓座, 2=检查孔, 3=引出管, 4=排气孔
    tab: usize,
    // 检查孔批量配置
    add_inspect_hole: bool,
    inspect_dn_mm: f64,
    inspect_el_mm: f64,
    inspect_angle_deg: f64,
    inspect_count: u32,
    // 引出管套管配置
    add_drain_sleeve: bool,
    drain_dn_mm: f64,
    drain_el_mm: f64,
    drain_angle_deg: f64,
    // 顶部防爆排气孔配置
    add_vent_holes: bool,
    vent_dn_mm: f64,
    vent_top_offset_mm: f64,
    vent_count: u32,
}

impl Default for SkirtDialogUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            add_inspect_hole: false,
            inspect_dn_mm: 500.0,
            inspect_el_mm: 1200.0,
            inspect_angle_deg: 0.0,
            inspect_count: 1,
            add_drain_sleeve: false,
            drain_dn_mm: 100.0,
            drain_el_mm: 800.0,
            drain_angle_deg: 90.0,
            add_vent_holes: false,
            vent_dn_mm: 100.0,
            vent_top_offset_mm: 180.0,
            vent_count: 4,
        }
    }
}

/// 1. 塔器裙座参数弹窗（对齐高惠 5 页签：裙座 / 螺栓座 / 检查孔 / 引出管 / 排气孔）
#[allow(clippy::too_many_arguments)]
pub fn show_skirt_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    top_diameter_mm: &mut f64,
    bottom_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    height_mm: &mut f64,
    overlap_bottom_head: &mut bool,
    base_ring_od_mm: &mut f64,
    base_ring_thickness_mm: &mut f64,
    anchor_bolt_count: &mut u32,
    anchor_bolt_size: &mut String,
    anchor_bolt_circle_mm: &mut f64,
    chair_spec: &mut pv_model::SkirtChairSpec,
    extra_cmds: &mut Vec<EngineCommand>,
) -> (DialogAction, Option<EngineCommand>) {
    #[allow(deprecated)]
    let ui_id = egui::Id::new("pv_skirt_5tab_gh_ui");
    let mut ui_st: SkirtDialogUiState =
        ctx.data_mut(|d| d.get_temp::<SkirtDialogUiState>(ui_id)).unwrap_or_default();
    let mut action = DialogAction::None;

    egui::Window::new("塔器裙座 — NB/T 47041-2014 《塔式容器》（5页签完整配置）")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 690.0, 485.0))
        .show(ctx, |ui| {
            gh_tab_bar(
                ui,
                &mut ui_st.tab,
                &["裙座主体", "螺栓座(NB/T 47041)", "检查孔", "引出管", "排气孔"],
            );

            let is_conical = (*bottom_diameter_mm - *top_diameter_mm).abs() > 1.0;
            let skirt_rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let mean_d = 0.5 * (*top_diameter_mm + *bottom_diameter_mm);
            let slant = (*height_mm).hypot(0.5 * (*bottom_diameter_mm - *top_diameter_mm));
            let shell_mass = std::f64::consts::PI
                * (mean_d / 1000.0)
                * (slant / 1000.0)
                * (*thickness_mm / 1000.0)
                * skirt_rho;
            let ring_id = (*bottom_diameter_mm - 200.0).max(200.0);
            let ring_area = std::f64::consts::FRAC_PI_4
                * ((*base_ring_od_mm / 1000.0).powi(2) - (ring_id / 1000.0).powi(2)).max(0.0);
            let ring_mass = ring_area * (*base_ring_thickness_mm / 1000.0) * skirt_rho;
            let bolt_dia_num: f64 = anchor_bolt_size
                .trim()
                .trim_start_matches(['M', 'm'])
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<f64>()
                .unwrap_or(30.0);
            let bolt_hole_d = bolt_dia_num + 8.0;
            let ring_radial_w = ((*base_ring_od_mm - ring_id) * 0.5).max(0.0);
            let cantilever_a = ((*base_ring_od_mm - *bottom_diameter_mm) * 0.5).max(0.0);
            let rec_base_t = (cantilever_a * 0.16).clamp(20.0, 56.0).ceil();
            let chair_mass = if chair_spec.chair_type == "单环板" {
                0.0
            } else if chair_spec.chair_type == "加筋座" {
                let rib_n = (*anchor_bolt_count).max(8) * 2;
                f64::from(rib_n) * (cantilever_a / 1000.0) * (chair_spec.rib_height_mm / 1000.0) * (chair_spec.rib_thickness_mm / 1000.0) * skirt_rho
            } else {
                let cap_w = if chair_spec.same_cap_width { ring_radial_w } else { (ring_radial_w * 0.75).max(120.0) };
                let cap_a = std::f64::consts::PI * ((*bottom_diameter_mm + cap_w) / 1000.0) * (cap_w / 1000.0);
                let rib_n = (*anchor_bolt_count).max(8) * 2;
                let rib_m = f64::from(rib_n) * (cantilever_a / 1000.0) * (chair_spec.rib_height_mm / 1000.0) * (chair_spec.rib_thickness_mm / 1000.0) * skirt_rho;
                cap_a * (chair_spec.cap_thickness_mm / 1000.0) * skirt_rho + rib_m
            };
            let total_mass = shell_mass + ring_mass + chair_mass;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(405.0);
                    match ui_st.tab {
                        0 => {
                            gh_group_box(ui, "裙座主体几何与连接", |ui| {
                                Grid::new("skirt_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("裙座型式:");
                                        ui.horizontal(|ui| {
                                            if ui.selectable_label(!is_conical, "圆筒形裙座").clicked() {
                                                *bottom_diameter_mm = *top_diameter_mm;
                                            }
                                            if ui.selectable_label(is_conical, "圆锥形裙座").clicked()
                                                && !is_conical
                                            {
                                                *bottom_diameter_mm = *top_diameter_mm + 200.0;
                                                *base_ring_od_mm = (*bottom_diameter_mm + 260.0).max(*base_ring_od_mm);
                                                *anchor_bolt_circle_mm = (*bottom_diameter_mm + 140.0).max(*anchor_bolt_circle_mm);
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("元件名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料牌号:");
                                        material_picker_ui(ui, "skirt_mat", material, shell_mat, 145.0);
                                        ui.end_row();
                                        ui.label("顶径 / 底径(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(top_diameter_mm).range(400.0..=10000.0).speed(10.0));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(bottom_diameter_mm).range(400.0..=12000.0).speed(10.0));
                                        });
                                        ui.end_row();
                                        ui.label("壁厚 δ / 高度 H:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(thickness_mm).range(6.0..=60.0).speed(0.5));
                                            ui.label("mm  H:");
                                            ui.add(egui::DragValue::new(height_mm).range(400.0..=10000.0).speed(50.0));
                                        });
                                        ui.end_row();
                                        ui.label("与下封头连接:");
                                        ui.checkbox(overlap_bottom_head, "套入搭接焊（切线位于裙座顶）");
                                        ui.end_row();
                                        ui.label("高温隔热槽:");
                                        ui.checkbox(&mut chair_spec.has_thermal_slot, "顶部开隔热槽（T > 300℃ 塔器推荐）");
                                        ui.end_row();
                                    });
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "NB/T 47041-2014 快捷校核", |ui| {
                                let cone_half_deg = (0.5 * (*bottom_diameter_mm - *top_diameter_mm).abs())
                                    .atan2((*height_mm).max(1.0))
                                    .to_degrees();
                                let base_ok = *base_ring_thickness_mm >= rec_base_t;
                                let bcd_ok = *anchor_bolt_circle_mm >= *bottom_diameter_mm + 80.0
                                    && *base_ring_od_mm >= *anchor_bolt_circle_mm + 2.2 * bolt_dia_num;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "锥半角: {cone_half_deg:.1}° {} | 基础环悬臂 a={cantilever_a:.0}mm (建议 δb ≥ {rec_base_t:.0}mm)",
                                            if cone_half_deg <= 15.0 { "✓ ≤15°" } else { "⚠ >15°" },
                                        ))
                                        .size(10.6)
                                        .color(if base_ok && cone_half_deg <= 15.0 { theme::WORKSHOP_GREEN } else { Color32::from_rgb(196, 108, 16) }),
                                    );
                                    if !base_ok && ui.small_button(format!("套用 δb={rec_base_t:.0}")).clicked() {
                                        *base_ring_thickness_mm = rec_base_t;
                                    }
                                });
                                ui.label(
                                    RichText::new(if bcd_ok {
                                        format!("✓ 螺栓圆 BCD={anchor_bolt_circle_mm:.0} 与基础环 OD={base_ring_od_mm:.0} 满足扳手间隙")
                                    } else {
                                        "⚠ 螺栓中心圆 BCD 或基础环外径 OD 偏小，建议在「螺栓座」页签点击一键推荐".to_string()
                                    })
                                    .size(10.5)
                                    .color(if bcd_ok { theme::ACCENT_DARK } else { Color32::from_rgb(206, 42, 42) }),
                                );
                            });
                        }
                        1 => {
                            let vcad_chair = crate::dialogs::vcad_tables::find_skirt_bolt_chair(anchor_bolt_size);
                            gh_group_box(ui, "螺栓座型式与 VCAD (NB/T 47041) 查表选型", |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (code, lbl) in [("圈座", "圈座(双环)"), ("单环板", "单环板"), ("加筋座", "加筋座")] {
                                        if ui.radio(chair_spec.chair_type == code, lbl).clicked() {
                                            chair_spec.chair_type = code.to_string();
                                        }
                                    }
                                    egui::ComboBox::from_id_salt("skirt_vcad_chair_cb")
                                        .selected_text(
                                            vcad_chair
                                                .map(|c| format!("{} (A={:.0} D={:.0})", c.spec, c.a_height_mm, c.d_ring_w_mm))
                                                .unwrap_or_else(|| "VCAD 螺栓座表...".to_string()),
                                        )
                                        .width(142.0)
                                        .show_ui(ui, |ui| {
                                            for c in crate::dialogs::vcad_tables::SKIRT_BOLT_CHAIR_SPECS {
                                                let lbl = format!(
                                                    "{} — A={:.0} B={:.0} C={:.0} δg={:.0} δc={:.0} δz={:.0}",
                                                    c.spec, c.a_height_mm, c.b_outer_mm, c.c_inner_mm, c.detg_rib_thk_mm, c.detc_cap_thk_mm, c.detz_pad_thk_mm
                                                );
                                                if ui.selectable_label(vcad_chair.is_some_and(|v| v.spec == c.spec), lbl).clicked() {
                                                    *anchor_bolt_size = c.bolt_short.to_string();
                                                    *anchor_bolt_circle_mm = (*bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
                                                    *base_ring_od_mm = (*bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
                                                    *base_ring_thickness_mm = (*base_ring_thickness_mm).max(c.detb_min_base_mm);
                                                    chair_spec.rib_thickness_mm = c.detg_rib_thk_mm;
                                                    chair_spec.rib_height_mm = c.a_height_mm;
                                                    chair_spec.cap_thickness_mm = c.detc_cap_thk_mm;
                                                    chair_spec.pad_thickness_mm = c.detz_pad_thk_mm;
                                                }
                                            }
                                        });
                                    if ui.small_button("★ 推荐").on_hover_text("按裙座底径与 VCAD skirt/qzlsz.dat 自动推荐螺栓座全套尺寸").clicked() {
                                        let rec_sz = if *bottom_diameter_mm >= 2000.0 {
                                            "M36"
                                        } else if *bottom_diameter_mm >= 1200.0 {
                                            "M30"
                                        } else {
                                            "M24"
                                        };
                                        *anchor_bolt_size = rec_sz.to_string();
                                        *anchor_bolt_count = if *bottom_diameter_mm >= 2400.0 {
                                            24
                                        } else if *bottom_diameter_mm >= 1600.0 {
                                            16
                                        } else if *bottom_diameter_mm >= 1000.0 {
                                            12
                                        } else {
                                            8
                                        };
                                        if let Some(c) = crate::dialogs::vcad_tables::find_skirt_bolt_chair(rec_sz) {
                                            *anchor_bolt_circle_mm = (*bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
                                            *base_ring_od_mm = (*bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
                                            *base_ring_thickness_mm = ((*bottom_diameter_mm / 80.0).clamp(c.detb_min_base_mm, 44.0)).ceil();
                                            chair_spec.rib_thickness_mm = c.detg_rib_thk_mm;
                                            chair_spec.rib_height_mm = c.a_height_mm;
                                            chair_spec.cap_thickness_mm = c.detc_cap_thk_mm;
                                            chair_spec.pad_thickness_mm = c.detz_pad_thk_mm;
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "基础环板 / 地脚螺栓", |ui| {
                                Grid::new("skirt_chair_base")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("基础环 OD / 厚 δb:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(base_ring_od_mm).range(0.0..=13000.0).speed(10.0));
                                            ui.label("×");
                                            ui.add(egui::DragValue::new(base_ring_thickness_mm).range(0.0..=80.0).speed(1.0));
                                            ui.label(RichText::new(format!("(内径 D2≈{ring_id:.0})")).size(10.2).color(theme::TEXT_MUTED));
                                        });
                                        ui.end_row();
                                        ui.label("螺栓数 n / 规格 M:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(anchor_bolt_count).range(0..=64));
                                            ui.add(egui::TextEdit::singleline(anchor_bolt_size).desired_width(48.0));
                                            for sz in ["M24", "M30", "M36", "M42"] {
                                                if ui.small_button(sz).clicked() {
                                                    *anchor_bolt_size = sz.to_string();
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("螺栓中心圆 BCD:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(anchor_bolt_circle_mm).range(0.0..=13000.0).speed(10.0));
                                            let d4_show = vcad_chair.map(|c| c.d4_base_hole_mm).unwrap_or(bolt_hole_d);
                                            ui.label(RichText::new(format!("开槽 d4=Φ{d4_show:.0}")).size(10.4).color(theme::TEXT_SECONDARY));
                                        });
                                        ui.end_row();
                                    });
                                if let Some(ab) = StandardsCatalog::find_anchor_bolt(anchor_bolt_size) {
                                    let total_ab_kg = ab.unit_weight_kg * f64::from(*anchor_bolt_count);
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ {} {}：推荐埋深 L={:.0}mm | 应力面积 As={:.0}mm² | 底板孔 Φ{:.0} | 共 {:.1}kg",
                                            ab.standard, ab.bolt_size, ab.recommended_length_mm, ab.stress_area_mm2, ab.base_hole_dia_mm, total_ab_kg
                                        ))
                                        .size(10.2)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "筋板 / 盖板 / 垫板细部（VCAD qzlsz.dat）", |ui| {
                                Grid::new("skirt_chair_rib")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("筋板厚 δg / 高 A:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut chair_spec.rib_thickness_mm).range(8.0..=36.0).speed(1.0));
                                            ui.label("×");
                                            ui.add(egui::DragValue::new(&mut chair_spec.rib_height_mm).range(150.0..=800.0).speed(10.0));
                                            ui.label("mm");
                                        });
                                        ui.end_row();
                                        ui.label("盖板 δc / 垫板 δz:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut chair_spec.cap_thickness_mm).range(12.0..=50.0).speed(1.0));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(&mut chair_spec.pad_thickness_mm).range(8.0..=40.0).speed(1.0));
                                            ui.checkbox(&mut chair_spec.same_cap_width, "盖板同宽");
                                        });
                                        ui.end_row();
                                    });
                                if let Some(c) = vcad_chair {
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ VCAD {}：B={:.0} C={:.0} L1={:.0} L3={:.0} | 垫板 δz={:.0} ({:.0}×{:.0}) | 孔 d2={:.0}/d3={:.0}/d4={:.0}",
                                            c.spec, c.b_outer_mm, c.c_inner_mm, c.l1_cap_len_mm, c.l3_rib_span_mm,
                                            c.detz_pad_thk_mm, c.l5_pad_len_mm, c.l4_pad_w_mm,
                                            c.d2_pad_hole_mm, c.d3_cap_hole_mm, c.d4_base_hole_mm,
                                        ))
                                        .size(10.2)
                                        .color(theme::ACCENT_DARK),
                                    );
                                }
                            });
                        }
                        2 => {
                            gh_group_box(ui, "裙座检查孔（人孔/进入孔）成组配置", |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut ui_st.add_inspect_hole, "提交时在裙座上自动挂载检查孔");
                                    if ui
                                        .small_button("★ 按直径推荐 (VCAD)")
                                        .on_hover_text("按 VCAD skirt/jcka.dat 依裙座底径自动推荐检查孔数量、通径与中心高")
                                        .clicked()
                                    {
                                        let (rec_n, rec_dn, rec_h) =
                                            crate::dialogs::vcad_tables::recommend_skirt_inspection_hole(*bottom_diameter_mm);
                                        ui_st.inspect_count = rec_n;
                                        ui_st.inspect_dn_mm = rec_dn;
                                        ui_st.inspect_el_mm = rec_h;
                                    }
                                });
                                ui.add_space(4.0);
                                Grid::new("skirt_inspect_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("检查孔公称直径:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_dn_mm).range(300.0..=800.0).speed(25.0));
                                            for d in [450.0, 500.0, 600.0] {
                                                if ui.selectable_label((ui_st.inspect_dn_mm - d).abs() < 1.0, format!("DN{d:.0}")).clicked() {
                                                    ui_st.inspect_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座底标高(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.inspect_el_mm).range(300.0..=8000.0).speed(50.0));
                                        ui.end_row();
                                        ui.label("起始方位角 / 数量:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_angle_deg).range(0.0..=360.0).speed(15.0));
                                            ui.label("°  数量:");
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_count).range(1..=2));
                                        });
                                        ui.end_row();
                                    });
                                ui.add_space(4.0);
                                let tip = if edit_id.is_some() {
                                    "✓ 勾选后点击「确定/应用」将直接在本裙座上挂载检查孔（带加强短节）"
                                } else {
                                    "提示：新建裙座请先确定生成，再双击裙座节点打开即可一键批量挂载开孔"
                                };
                                ui.label(RichText::new(tip).size(10.5).color(theme::ACCENT_DARK));
                            });
                        }
                        3 => {
                            gh_group_box(ui, "下封头穿裙座引出管套管配置", |ui| {
                                ui.checkbox(&mut ui_st.add_drain_sleeve, "提交时自动挂载裙座引出管套管");
                                ui.add_space(4.0);
                                Grid::new("skirt_drain_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("引出套管 DN:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.drain_dn_mm).range(40.0..=400.0).speed(10.0));
                                            for d in [50.0, 80.0, 100.0, 150.0, 200.0] {
                                                if ui.selectable_label((ui_st.drain_dn_mm - d).abs() < 1.0, format!("{d:.0}")).clicked() {
                                                    ui_st.drain_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座底标高(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.drain_el_mm).range(200.0..=6000.0).speed(25.0));
                                        ui.end_row();
                                        ui.label("引出方位角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.drain_angle_deg).range(0.0..=360.0).speed(15.0));
                                            for a in [0.0, 90.0, 180.0, 270.0] {
                                                if ui.small_button(format!("{a:.0}°")).clicked() {
                                                    ui_st.drain_angle_deg = a;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                                ui.label(
                                    RichText::new("NB/T 47041 规范：引出管穿裙座处需设防渗加强套管并留热膨胀间隙")
                                        .size(10.4)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        }
                        _ => {
                            gh_group_box(ui, "裙座顶部排气孔（防爆/防积气）", |ui| {
                                ui.checkbox(&mut ui_st.add_vent_holes, "提交时在裙座顶部自动均布挂载排气孔");
                                ui.add_space(4.0);
                                Grid::new("skirt_vent_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("排气孔通径 DN:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.vent_dn_mm).range(50.0..=200.0).speed(10.0));
                                            for d in [80.0, 100.0, 150.0] {
                                                if ui.selectable_label((ui_st.vent_dn_mm - d).abs() < 1.0, format!("DN{d:.0}")).clicked() {
                                                    ui_st.vent_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座顶距离(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.vent_top_offset_mm).range(100.0..=600.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("均布数量(个):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.vent_count).range(2..=8));
                                            for n in [2_u32, 4] {
                                                if ui.small_button(format!("×{n}")).clicked() {
                                                    ui_st.vent_count = n;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                                ui.label(
                                    RichText::new("HG/T 20583：裙座上部应均匀设置 ≥2 个 DN80~DN100 排气孔以防可燃气体积聚")
                                        .size(10.4)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        }
                    }
                });

                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(255.0, 235.0), egui::Sense::hover());
                    let chair_lbl = match chair_spec.chair_type.as_str() {
                        "单环板" => "单环板",
                        "加筋座" => "加筋螺栓座",
                        _ => "圈座(双环盖板)",
                    };
                    let lines = vec![
                        format!("型式: {} / {chair_lbl}", if is_conical { "圆锥形" } else { "圆筒形" }),
                        format!("顶径 Φ{top_diameter_mm:.0} / 底径 Φ{bottom_diameter_mm:.0}"),
                        format!("壁厚 δ={thickness_mm:.0}mm  高 H={height_mm:.0}mm"),
                        format!("基础环 OD={base_ring_od_mm:.0}×{base_ring_thickness_mm:.0}"),
                        format!("螺栓: {anchor_bolt_count}-{anchor_bolt_size} BCD={anchor_bolt_circle_mm:.0}"),
                        format!("附带开孔: 检查孔({}) 引出({}) 排气({})",
                            if ui_st.add_inspect_hole { "✓" } else { "-" },
                            if ui_st.add_drain_sleeve { "✓" } else { "-" },
                            if ui_st.add_vent_holes { "✓" } else { "-" },
                        ),
                    ];
                    diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47041 裙座示意图", &lines);
                });
            });

            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("裙座壳体重: {shell_mass:.1} kg"));
                        ui.separator();
                        ui.label(format!("基础环: {ring_mass:.1} kg"));
                        ui.separator();
                        ui.label(format!("筋板/盖板估算: {chair_mass:.1} kg"));
                        ui.separator();
                        ui.label(
                            RichText::new(format!("合计净重: {total_mass:.1} kg"))
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                    });
                });

            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let submitted = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose);
    if submitted
        && let Some(skirt_id) = edit_id
    {
        let skirt_r_out = *bottom_diameter_mm * 0.5 + *thickness_mm;
        if ui_st.add_inspect_hole {
            for idx in 0..ui_st.inspect_count.max(1) {
                let ang = (ui_st.inspect_angle_deg + f64::from(idx) * 180.0) % 360.0;
                extra_cmds.push(EngineCommand::AttachToMain {
                    parent_main_id: skirt_id,
                    name: format!("裙座检查孔-{}", idx + 1),
                    material: material.clone(),
                    kind: AttachmentKind::Nozzle {
                        dn_mm: ui_st.inspect_dn_mm,
                        projection_mm: skirt_r_out + 120.0,
                        wall_thickness_mm: (*thickness_mm).max(10.0),
                        axial_offset_mm: ui_st.inspect_el_mm.clamp(200.0, (*height_mm - 200.0).max(200.0)),
                        angle_deg: ang,
                        has_repad: true,
                        pn_mpa: 0.0,
                        is_manhole: true,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(96, 152, 206),
                });
            }
            ui_st.add_inspect_hole = false;
        }
        if ui_st.add_drain_sleeve {
            extra_cmds.push(EngineCommand::AttachToMain {
                parent_main_id: skirt_id,
                name: "裙座引出管套管".to_string(),
                material: material.clone(),
                kind: AttachmentKind::Nozzle {
                    dn_mm: ui_st.drain_dn_mm,
                    projection_mm: skirt_r_out + 140.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: ui_st.drain_el_mm.clamp(150.0, (*height_mm - 150.0).max(150.0)),
                    angle_deg: ui_st.drain_angle_deg,
                    has_repad: false,
                    pn_mpa: 0.0,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(78, 178, 186),
            });
            ui_st.add_drain_sleeve = false;
        }
        if ui_st.add_vent_holes {
            let n = ui_st.vent_count.max(2);
            let el = (*height_mm - ui_st.vent_top_offset_mm).max(200.0);
            for idx in 0..n {
                let ang = (45.0 + f64::from(idx) * (360.0 / f64::from(n))) % 360.0;
                extra_cmds.push(EngineCommand::AttachToMain {
                    parent_main_id: skirt_id,
                    name: format!("裙座排气孔-{}", idx + 1),
                    material: material.clone(),
                    kind: AttachmentKind::Nozzle {
                        dn_mm: ui_st.vent_dn_mm,
                        projection_mm: skirt_r_out + 60.0,
                        wall_thickness_mm: 6.0,
                        axial_offset_mm: el,
                        angle_deg: ang,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(138, 172, 198),
                });
            }
            ui_st.add_vent_holes = false;
        }
    }

    ctx.data_mut(|d| d.insert_temp(ui_id, ui_st));

    let cmd = submitted.then(|| {
        let kind = MainComponentKind::Skirt {
            top_diameter_mm: *top_diameter_mm,
            bottom_diameter_mm: *bottom_diameter_mm,
            thickness_mm: *thickness_mm,
            height_mm: *height_mm,
            overlap_bottom_head: *overlap_bottom_head,
            base_ring_od_mm: *base_ring_od_mm,
            base_ring_thickness_mm: *base_ring_thickness_mm,
            anchor_bolt_count: *anchor_bolt_count,
            anchor_bolt_size: anchor_bolt_size.clone(),
            anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
            chair_spec: chair_spec.clone(),
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(112, 148, 186),
            }
        }
    });
    (action, cmd)
}

/// 2. 垫片参数弹窗（对齐高惠 4.3e：支持「径向扩大」快速适配非标法兰）
#[allow(clippy::too_many_arguments)]
pub fn show_gasket_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    inner_diameter_mm: &mut f64,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    radial_expand_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("法兰垫片 — HG/T 20610 / HG/T 20606 / NB/T 47024~47026（标准选型+径向扩大）")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 600.0, 365.0))
        .show(ctx, |ui| {
            let dn_u = inner_diameter_mm.round().max(0.0) as u32;
            let is_spiral = material.contains("缠绕");
            let vg_kind = if is_spiral {
                VesselGasketKind::SpiralWound
            } else if material.contains("金属包") {
                VesselGasketKind::MetalJacketed
            } else {
                VesselGasketKind::NonMetallicSoft
            };
            let std_vessel_gasket = (dn_u >= 300)
                .then(|| StandardsCatalog::find_vessel_gasket(vg_kind, dn_u))
                .flatten();
            let std_gasket = find_gasket_standard(dn_u, is_spiral);
            let area_m2 = std::f64::consts::FRAC_PI_4
                * ((*outer_diameter_mm / 1000.0).powi(2) - (*inner_diameter_mm / 1000.0).powi(2))
                    .max(0.0);
            let width_mm = (*outer_diameter_mm - *inner_diameter_mm) * 0.5;
            ui.horizontal(|ui| {
                Grid::new("gasket_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("标准垫片快选:");
                        let selected_lbl = if let Some(vg) = std_vessel_gasket {
                            format!("{} DN{} (≤PN{})", vg.standard, vg.dn_mm, vg.max_pn_bar)
                        } else if let Some(g) = std_gasket {
                            format!("{} DN{} (PN{})", g.standard, g.dn_mm, g.pn_bar)
                        } else {
                            "选择标准垫片规格".to_string()
                        };
                        egui::ComboBox::from_id_salt("gasket_std_picker")
                            .selected_text(selected_lbl)
                            .width(215.0)
                            .show_ui(ui, |ui| {
                                ui.label(RichText::new("— 设备法兰垫片 (NB/T 47024~47026) —").size(10.5).strong());
                                for vg in VESSEL_GASKET_STANDARDS {
                                    let kind_zh = match vg.kind {
                                        VesselGasketKind::NonMetallicSoft => "非金属软垫",
                                        VesselGasketKind::SpiralWound => "金属缠绕垫",
                                        VesselGasketKind::MetalJacketed => "金属包垫片",
                                    };
                                    let lbl = format!(
                                        "{} DN{} — {} ({:.0}/{:.0}×{:.1})",
                                        vg.standard, vg.dn_mm, kind_zh, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = vg.inner_dia_mm;
                                        *outer_diameter_mm = vg.outer_dia_mm;
                                        *thickness_mm = vg.thickness_mm;
                                        *material = kind_zh.to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 管法兰垫片 (HG/T 20610/20606) —").size(10.5).strong());
                                for g in GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} — {} ({:.0}/{:.0}×{:.1})",
                                        g.standard,
                                        g.dn_mm,
                                        g.pn_bar,
                                        if g.is_spiral_wound { "缠绕垫" } else { "非金属平垫" },
                                        g.inner_dia_mm,
                                        g.outer_ring_od_mm,
                                        g.thickness_mm,
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = g.inner_dia_mm;
                                        *outer_diameter_mm = g.outer_ring_od_mm;
                                        *thickness_mm = g.thickness_mm;
                                        *material = if g.is_spiral_wound {
                                            "金属缠绕垫".to_string()
                                        } else {
                                            "柔性石墨复合垫".to_string()
                                        };
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 美标 Class 缠绕垫 (HG/T 20631) —").size(10.5).strong());
                                for cg in CLASS_SPIRAL_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} CL{} DN{} ({:.1}/{:.1}×{:.1})",
                                        cg.standard, cg.class_rating, cg.dn_mm, cg.inner_ring_id_mm, cg.outer_ring_od_mm, cg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = cg.inner_ring_id_mm;
                                        *outer_diameter_mm = cg.outer_ring_od_mm;
                                        *thickness_mm = cg.thickness_mm;
                                        *material = "金属缠绕垫(Class)".to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 金属齿形垫 / RTJ 环垫 (HG/T 20611/20612) —").size(10.5).strong());
                                for kp in KAMMPROFILE_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} 齿形垫 ({:.0}/{:.0}×{:.1})",
                                        kp.standard, kp.dn_mm, kp.pn_bar, kp.inner_dia_mm, kp.outer_ring_od_mm, kp.core_thickness_mm + 1.0
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = kp.inner_dia_mm;
                                        *outer_diameter_mm = kp.outer_ring_od_mm;
                                        *thickness_mm = kp.core_thickness_mm + 1.0;
                                        *material = "金属齿形垫".to_string();
                                    }
                                }
                                for rtj in RING_JOINT_GASKET_STANDARDS {
                                    let r_id = (rtj.pitch_dia_mm - rtj.width_a_mm).max(20.0);
                                    let r_od = rtj.pitch_dia_mm + rtj.width_a_mm;
                                    let lbl = format!(
                                        "{} {} DN{} {} (P={:.1}×H{:.1})",
                                        rtj.standard, rtj.ring_number, rtj.dn_mm, rtj.class_scope, rtj.pitch_dia_mm, rtj.height_h_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = r_id;
                                        *outer_diameter_mm = r_od;
                                        *thickness_mm = rtj.height_h_mm;
                                        *material = format!("RTJ八角金属环垫({})", rtj.ring_number);
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("垫片材质:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(material).desired_width(120.0));
                            ui.menu_button("…", |ui| {
                                for m in ["金属缠绕垫", "金属包垫片", "PTFE包覆垫", "柔性石墨复合垫", "金属齿形垫", "RTJ八角金属环垫", "石棉橡胶垫"] {
                                    if ui.button(m).clicked() {
                                        *material = m.to_string();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.end_row();
                        ui.label("内径 Di (mm):");
                        ui.add(egui::DragValue::new(inner_diameter_mm).range(20.0..=8000.0).speed(5.0));
                        ui.end_row();
                        ui.label("外径 Do (mm):");
                        ui.add(egui::DragValue::new(outer_diameter_mm).range(40.0..=8500.0).speed(5.0));
                        ui.end_row();
                        ui.label("厚度 δ (mm):");
                        ui.add(egui::DragValue::new(thickness_mm).range(1.5..=25.0).speed(0.5));
                        ui.end_row();
                        ui.label("径向扩大 ΔD:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(radial_expand_mm).range(-200.0..=500.0).speed(2.0));
                            if ui.small_button("应用扩径").on_hover_text("内外径同时增减 ΔD（非标扩径）").clicked() {
                                *inner_diameter_mm = (*inner_diameter_mm + *radial_expand_mm).max(20.0);
                                *outer_diameter_mm = (*outer_diameter_mm + *radial_expand_mm).max(*inner_diameter_mm + 10.0);
                                *radial_expand_mm = 0.0;
                            }
                        });
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 185.0), egui::Sense::hover());
                let lines = vec![
                    format!("材质: {material}"),
                    format!("内径 Di = {inner_diameter_mm:.0} mm"),
                    format!("外径 Do = {outer_diameter_mm:.0} mm"),
                    format!("单边宽 b = {width_mm:.1} mm"),
                    format!("厚度 δ = {thickness_mm:.1} mm"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "密封垫片参数", &lines);
            });
            if let Some(vg) = std_vessel_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 推荐设备法兰垫片 {}: DN{} (≤PN{}) d1={:.0} d2={:.0} δ={:.1} ({:.2}kg)",
                            vg.standard, vg.dn_mm, vg.max_pn_bar, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm, vg.unit_weight_kg,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按标准同步").clicked() {
                        *inner_diameter_mm = vg.inner_dia_mm;
                        *outer_diameter_mm = vg.outer_dia_mm;
                        *thickness_mm = vg.thickness_mm;
                    }
                });
            } else if let Some(g) = std_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 推荐 {} {}: DN{} PN{} d1={:.0} d2={:.0} d4={:.0} δ={:.1} ({:.2}kg)",
                            g.standard,
                            g.gasket_type,
                            g.dn_mm,
                            g.pn_bar,
                            g.inner_dia_mm,
                            g.sealing_od_mm,
                            g.outer_ring_od_mm,
                            g.thickness_mm,
                            g.mass_kg,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按标准同步").clicked() {
                        *inner_diameter_mm = g.inner_dia_mm;
                        *outer_diameter_mm = g.outer_ring_od_mm;
                        *thickness_mm = g.thickness_mm;
                    }
                });
            }
            ui.label(
                RichText::new(format!(
                    "密封环面积: {area_m2:.4} m² | 单边宽度: {width_mm:.1} mm"
                ))
                .size(11.0)
                .color(theme::ACCENT_DARK),
            );
            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::Gasket {
            inner_diameter_mm: *inner_diameter_mm,
            outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
            thickness_mm: *thickness_mm,
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(228, 76, 112),
            }
        }
    });
    (action, cmd)
}

/// 3. 固定管板参数弹窗（对齐高惠 4.5a：同时显示未开孔实心毛重与开孔后净重）
#[allow(clippy::too_many_arguments)]
pub fn show_tubesheet_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    tube_od_mm: &mut f64,
    tube_pitch_mm: &mut f64,
    hole_count: &mut u32,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("固定管板 — GB/T 151-2014 《热交换器》")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 640.0, 385.0))
        .show(ctx, |ui| {
            let ts_rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let gross_area = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
            let hole_area = f64::from(*hole_count)
                * std::f64::consts::FRAC_PI_4
                * ((*tube_od_mm + 0.4) / 1000.0).powi(2);
            let gross_kg = gross_area * (*thickness_mm / 1000.0) * ts_rho;
            let net_kg = (gross_area - hole_area).max(0.0) * (*thickness_mm / 1000.0) * ts_rho;
            let min_bridge = (*tube_pitch_mm - *tube_od_mm).max(0.0);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(370.0);
                    gh_group_box(ui, "管板几何与钻孔参数", |ui| {
                        Grid::new("ts_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("锻件材料:");
                                material_picker_ui(ui, "ts_mat", material, shell_mat, 130.0);
                                ui.end_row();
                                ui.label("管板外径 D(mm):");
                                ui.add(egui::DragValue::new(outer_diameter_mm).range(250.0..=6000.0).speed(10.0));
                                ui.end_row();
                                ui.label("管板厚度 δ(mm):");
                                ui.add(egui::DragValue::new(thickness_mm).range(16.0..=400.0).speed(2.0));
                                ui.end_row();
                                ui.label("管外径 / 管心距:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(tube_od_mm).range(10.0..=60.0).speed(1.0));
                                    ui.label("/");
                                    ui.add(egui::DragValue::new(tube_pitch_mm).range(14.0..=90.0).speed(1.0));
                                });
                                ui.end_row();
                                ui.label("钻孔数量 (孔):");
                                ui.add(egui::DragValue::new(hole_count).range(0..=30000).speed(10.0));
                                ui.end_row();
                            });
                    });
                });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 185.0), egui::Sense::hover());
                let lines = vec![
                    format!("管板 Φ{outer_diameter_mm:.0} × δ{thickness_mm:.0}"),
                    format!("换热管 Φ{tube_od_mm:.0}  管心距 P={tube_pitch_mm:.0}"),
                    format!("最小管桥宽: {min_bridge:.1} mm"),
                    format!("钻孔数: {hole_count} 孔"),
                    format!("开孔削弱率: {:.1}%", if gross_area > 0.0 { (hole_area / gross_area) * 100.0 } else { 0.0 }),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "固定管板示意图", &lines);
            });

            ui.add_space(4.0);
            gh_bottom_summary_bar(ui, "GB/T 151 管板摘要", &[
                ("实心毛重", format!("{gross_kg:.1} kg"), false),
                ("开孔净重", format!("{net_kg:.1} kg"), true),
                ("管桥宽", format!("{min_bridge:.1} mm"), min_bridge < 4.5),
            ]);
            let mut errors = Vec::new();
            if name.trim().is_empty() {
                errors.push("元件名称不能为空".to_string());
            }
            if *tube_pitch_mm <= *tube_od_mm {
                errors.push("管心距必须大于换热管外径".to_string());
            }
            let mut warnings = Vec::new();
            if *tube_pitch_mm > *tube_od_mm && min_bridge < 4.5 {
                warnings.push(format!("管桥宽 {min_bridge:.1} mm 偏窄，注意 GB/T 151 最小管桥要求"));
            }
            let can_confirm = gh_validation_banner(ui, &errors, &warnings);
            action = dialog_footer_checked_ui(ui, edit_id.is_some(), false, "确定", can_confirm);
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::Tubesheet {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
            tube_od_mm: *tube_od_mm,
            tube_pitch_mm: *tube_pitch_mm,
            hole_count: *hole_count,
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(212, 54, 98),
            }
        }
    });
    (action, cmd)
}

/// 4. 平盖封头参数弹窗
#[allow(clippy::too_many_arguments)]
pub fn show_flat_cover_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    design_p: f64,
    design_t: f64,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("平盖封头 — GB/T 150.3-2024")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 645.0, 360.0))
        .show(ctx, |ui| {
            let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
            let area_m2 = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
            let mass_kg = area_m2 * (*thickness_mm / 1000.0) * mat_q.density_kg_m3;
            // GB/T 150.3-2024 第 7 章非受弯平盖参考厚度（按当前文档设计压力 p 与材料 [σ]^t 速算，K=0.25 焊接平盖，K=0.30 螺栓平盖）
            let eff_p = design_p.max(0.1);
            let eff_st = mat_q.sigma_t_mpa.max(50.0);
            let ref_dc = (*outer_diameter_mm * 0.90).max(100.0);
            let ref_t_weld = ref_dc * (0.25 * eff_p / eff_st).sqrt();
            let ref_t_bolt = ref_dc * (0.30 * eff_p / eff_st).sqrt();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(385.0);
                    gh_group_box(ui, "平盖几何与强度校核", |ui| {
                        Grid::new("fc_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料:");
                                material_picker_ui(ui, "fc_mat", material, shell_mat, 140.0);
                                ui.end_row();
                                ui.label("外径 Do (mm):");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(outer_diameter_mm).range(150.0..=6000.0).speed(10.0));
                                    for d in [400.0, 600.0, 800.0, 1000.0, 1200.0] {
                                        if ui.selectable_label((*outer_diameter_mm - d).abs() < 1.0, format!("{d:.0}")).clicked() {
                                            *outer_diameter_mm = d;
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("厚度 δn (mm):");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(thickness_mm).range(8.0..=300.0).speed(1.0));
                                    if ui.small_button(format!("焊接K=0.25({:.0})", ref_t_weld.ceil())).clicked() {
                                        *thickness_mm = (ref_t_weld + 2.0).ceil();
                                    }
                                    if ui.small_button(format!("螺栓K=0.30({:.0})", ref_t_bolt.ceil())).clicked() {
                                        *thickness_mm = (ref_t_bolt + 2.0).ceil();
                                    }
                                });
                                ui.end_row();
                            });
                    });
                });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 160.0), egui::Sense::hover());
                let lines = vec![
                    format!("外径 Do = {outer_diameter_mm:.0} mm"),
                    format!("名义厚 δn = {thickness_mm:.0} mm"),
                    format!("焊接计厚 ≥ {ref_t_weld:.1} mm"),
                    format!("螺栓计厚 ≥ {ref_t_bolt:.1} mm"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 150.3 平盖封头", &lines);
            });
            ui.add_space(4.0);
            gh_bottom_summary_bar(ui, "GB/T 150.3 平盖摘要", &[
                ("理论单重", format!("{mass_kg:.1} kg"), true),
                ("展开面积", format!("{area_m2:.2} m²"), false),
                ("焊接计厚", format!("≥ {ref_t_weld:.1} mm"), *thickness_mm < ref_t_weld),
                ("许用应力", format!("[σ]^t={eff_st:.0} MPa"), false),
            ]);
            let mut errors = Vec::new();
            if name.trim().is_empty() {
                errors.push("元件名称不能为空".to_string());
            }
            let mut warnings = Vec::new();
            if *thickness_mm < ref_t_weld {
                warnings.push(format!("当前厚度 {thickness_mm:.1}mm 低于焊接平盖参考计算厚度 {ref_t_weld:.1}mm"));
            }
            let can_confirm = gh_validation_banner(ui, &errors, &warnings);
            action = dialog_footer_checked_ui(ui, edit_id.is_some(), false, "确定", can_confirm);
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::FlatCover {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(138, 158, 186),
            }
        }
    });
    (action, cmd)
}

/// 5. 立式耳座参数弹窗（NB/T 47065.3-2018 查表 + 标高换算 + 长圆孔防热胀）
#[allow(clippy::too_many_arguments)]
pub fn show_support_lug_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    count: &mut u32,
    start_angle_deg: &mut f64,
    slotted_hole: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("立式耳式支座 — NB/T 47065.3-2018 《容器支座 第3部分：耳式支座》")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 605.0, 365.0))
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);
            let selected_ear = EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| name.contains(r.model_code))
                .or_else(|| StandardsCatalog::find_ear_lug_support(40.0));
            ui.horizontal(|ui| {
                Grid::new("lug_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("标准型号选型:");
                        egui::ComboBox::from_id_salt("ear_lug_std_cb")
                            .selected_text(
                                selected_ear
                                    .map(|e| format!("{} ({:.0}kN / {})", e.model_code, e.max_load_kn, e.anchor_bolt))
                                    .unwrap_or_else(|| "选择 NB/T 47065.3 型号".to_string()),
                            )
                            .width(205.0)
                            .show_ui(ui, |ui| {
                                for e in EAR_LUG_SUPPORT_STANDARDS {
                                    let is_cur = selected_ear.is_some_and(|s| s.model_code == e.model_code);
                                    let lbl = format!(
                                        "{} — 许用 {:.0}kN | {:.0}×{:.0} H={:.0} {} ({:.1}kg)",
                                        e.model_code,
                                        e.max_load_kn,
                                        e.base_width_mm,
                                        e.base_length_mm,
                                        e.height_mm,
                                        e.anchor_bolt,
                                        e.unit_weight_kg,
                                    );
                                    if ui.selectable_label(is_cur, lbl).clicked() {
                                        *name = format!("耳式支座 {}", e.model_code);
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lug_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("耳座数量:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(count).range(2..=8));
                            for n in [2_u32, 4] {
                                if ui.small_button(format!("×{n}")).clicked() {
                                    *count = n;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("轴向高度(mm):");
                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                        ui.end_row();
                        ui.label("起始方位角(°):");
                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                        ui.end_row();
                        ui.label("地脚螺栓孔:");
                        ui.checkbox(slotted_hole, "采用长圆孔（防热膨胀卡死）");
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 185.0), egui::Sense::hover());
                let mut lines = vec![
                    format!("数量: ×{count} 均布"),
                    format!("起始角: {start_angle_deg:.0}°"),
                    format!("轴向安装: {axial_offset_mm:.0} mm"),
                    format!("孔型: {}", if *slotted_hole { "长圆孔" } else { "标准圆孔" }),
                ];
                if let Some(ear) = selected_ear {
                    lines.push(format!("型号: {} ({:.0}kN)", ear.model_code, ear.max_load_kn));
                }
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47065.3 耳座", &lines);
            });
            if let Some(ear) = selected_ear {
                let total_kg = ear.unit_weight_kg * f64::from(*count);
                let total_kn = ear.max_load_kn * f64::from(*count);
                ui.label(
                    RichText::new(format!(
                        "✓ {} {}：单耳 {:.0}kN（总许用 {:.0}kN）| 底板 {:.0}×{:.0} | 高 {:.0} | 螺栓 {} | 单重 {:.1}kg（总重 {:.1}kg）",
                        ear.full_standard(),
                        ear.model_code,
                        ear.max_load_kn,
                        total_kn,
                        ear.base_width_mm,
                        ear.base_length_mm,
                        ear.height_mm,
                        ear.anchor_bolt,
                        ear.unit_weight_kg,
                        total_kg,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }
            if let Some(rr) = pv_standards::find_rigid_ring_support(
                parent_ctx.map(|p| p.parent_di_mm.round() as u32).unwrap_or(1400),
            ) {
                ui.label(
                    RichText::new(format!(
                        "薄壁/大载荷替代参考 ({} 刚性环支座 DN{})：许用 {:.0}kN | 环宽 {:.0}×厚 {:.0}×高 {:.0} | 螺栓 {} | 重 {:.0}kg",
                        rr.standard,
                        rr.dn_mm,
                        rr.max_load_kn,
                        rr.ring_width_b_mm,
                        rr.ring_thk_mm,
                        rr.ring_height_h_mm,
                        rr.anchor_bolt,
                        rr.mass_kg,
                    ))
                    .size(10.2)
                    .color(theme::TEXT_SECONDARY),
                );
            }
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose)
        .then(|| {
            let kind = AttachmentKind::SupportLug {
                axial_offset_mm: *axial_offset_mm,
                count: *count,
                start_angle_deg: *start_angle_deg,
                slotted_hole: *slotted_hole,
            };
            if let Some(id) = edit_id {
                Some(EngineCommand::UpdateAttachment {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                })
            } else {
                parent_ctx.map(|p| EngineCommand::AttachToMain {
                    parent_main_id: p.parent_id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                    visual: PartVisual::rgb(166, 186, 56),
                })
            }
        })
        .flatten();
    (action, cmd)
}

/// 外压加强圈弹窗的瞬态批量状态（截面型钢与内外侧已持久化至 pv-model::StiffeningRingSection）
#[derive(Debug, Clone)]
struct StiffeningRingUiState {
    /// 新建模式批量圈数（1~20）
    batch_count: u32,
    /// 批量加强圈间距 E (mm)
    batch_spacing_mm: f64,
}

impl Default for StiffeningRingUiState {
    fn default() -> Self {
        Self {
            batch_count: 1,
            batch_spacing_mm: 1500.0,
        }
    }
}

/// 6. 外压加强圈参数弹窗（对齐高惠 StiffeningRing：多型钢截面 + 实时惯性矩 I + 批量数量/间距 E）
#[allow(clippy::too_many_arguments)]
pub fn show_stiffening_ring_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    height_mm: &mut f64,
    thickness_mm: &mut f64,
    section: &mut pv_model::StiffeningRingSection,
    extra_cmds: &mut Vec<EngineCommand>,
) -> (DialogAction, Option<EngineCommand>) {
    #[allow(deprecated)]
    let ui_id = egui::Id::new("pv_stiffening_ring_gh_ui");
    let mut ui_st: StiffeningRingUiState =
        ctx.data_mut(|d| d.get_temp::<StiffeningRingUiState>(ui_id)).unwrap_or_default();
    let mut action = DialogAction::None;

    egui::Window::new("外压加强圈 — GB/T 150.3-2024（型钢截面 / 惯性矩 / 批量布设）")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 660.0, 425.0))
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);

            let parent_di = parent_ctx.map(|p| p.parent_di_mm).unwrap_or(1400.0);
            let h = (*height_mm).max(20.0);
            let t = (*thickness_mm).max(4.0);
            // 直接调用 pv-model::StiffeningRingSection 单一真源截面计算（与 3D/强度/BOM 完全同源）
            let area_mm2 = section.area_mm2(h, t);
            let centroid_c_mm = section.centroid_mm(h, t);
            let inertia_mm4 = section.moment_of_inertia_mm4(h, t);
            let profile_tag = if !section.section_model.trim().is_empty() {
                section.section_model.trim().to_string()
            } else {
                format!("-{h:.0}×{t:.0}")
            };
            let area_cm2 = area_mm2 / 100.0;
            let inertia_cm4 = inertia_mm4 / 10_000.0;
            let outer_d_mm = if section.on_inside {
                parent_di
            } else {
                parent_di + 2.0 * h
            };
            let ring_rho = exact_gb150_material(material, t, 20.0).density_kg_m3;
            let unit_mass_kg = section.ring_weight_kg(parent_di, h, t, ring_rho);
            let eff_count = if edit_id.is_some() { 1 } else { ui_st.batch_count.max(1) };
            let total_mass_kg = unit_mass_kg * f64::from(eff_count);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(395.0);
                    gh_group_box(ui, "型钢规格与安装位置", |ui| {
                        Grid::new("sring_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("型钢类型:");
                                ui.horizontal(|ui| {
                                    for lbl in ["扁钢", "等边角钢", "槽钢", "工字钢"] {
                                        if ui.radio(section.profile_kind == lbl, lbl).clicked() {
                                            section.profile_kind = lbl.to_string();
                                            if lbl == "扁钢" {
                                                section.section_model = format!("-{:.0}×{:.0}", *height_mm, *thickness_mm);
                                                section.flange_width_mm = 0.0;
                                                section.flange_thickness_mm = 0.0;
                                                section.kg_per_m = 0.0;
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("安装位置:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut section.on_inside, false, "筒体外侧");
                                    ui.radio_value(&mut section.on_inside, true, "筒体内侧");
                                });
                                ui.end_row();
                                ui.label("VCAD 型钢快选:");
                                if section.profile_kind == "扁钢" || section.profile_kind.trim().is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        for &(lbl, ph, pt) in &[
                                            ("-80×10", 80.0, 10.0),
                                            ("-100×12", 100.0, 12.0),
                                            ("-120×14", 120.0, 14.0),
                                            ("-150×16", 150.0, 16.0),
                                            ("-180×18", 180.0, 18.0),
                                        ] {
                                            let active = (*height_mm - ph).abs() < 0.5 && (*thickness_mm - pt).abs() < 0.5;
                                            if ui.selectable_label(active, lbl).clicked() {
                                                *height_mm = ph;
                                                *thickness_mm = pt;
                                                section.section_model = lbl.to_string();
                                                section.flange_width_mm = 0.0;
                                                section.flange_thickness_mm = 0.0;
                                                section.kg_per_m = 0.0;
                                            }
                                        }
                                    });
                                } else {
                                    let list = match section.profile_kind.as_str() {
                                        "等边角钢" => crate::dialogs::vcad_tables::ANGLE_STEEL_SPECS,
                                        "槽钢" => crate::dialogs::vcad_tables::CHANNEL_STEEL_SPECS,
                                        _ => crate::dialogs::vcad_tables::I_BEAM_STEEL_SPECS,
                                    };
                                    let cur_spec = list
                                        .iter()
                                        .find(|s| s.model == section.section_model)
                                        .or_else(|| list.iter().find(|s| (*height_mm - s.h_mm).abs() < 0.5 && (*thickness_mm - s.d_web_mm).abs() < 0.5));
                                    egui::ComboBox::from_id_salt("sring_vcad_sec_cb")
                                        .selected_text(
                                            cur_spec
                                                .map(|s| format!("{} ({:.0}×{:.0}×{:.1}, {:.2}kg/m)", s.model, s.h_mm, s.b_mm, s.d_web_mm, s.kg_per_m))
                                                .unwrap_or_else(|| "选择 VCAD 国标型钢规格".to_string()),
                                        )
                                        .width(245.0)
                                        .show_ui(ui, |ui| {
                                            for s in list {
                                                let lbl = format!(
                                                    "{} — h={:.0} b={:.0} d={:.1} t={:.1} ({:.2} kg/m)",
                                                    s.model, s.h_mm, s.b_mm, s.d_web_mm, s.t_flange_mm, s.kg_per_m
                                                );
                                                if ui.selectable_label(cur_spec.is_some_and(|c| c.model == s.model), lbl).clicked() {
                                                    *height_mm = s.h_mm;
                                                    *thickness_mm = s.d_web_mm;
                                                    section.section_model = s.model.to_string();
                                                    section.flange_width_mm = s.b_mm;
                                                    section.flange_thickness_mm = s.t_flange_mm;
                                                    section.kg_per_m = s.kg_per_m;
                                                }
                                            }
                                        });
                                }
                                ui.end_row();
                                if section.profile_kind != "扁钢" && !section.profile_kind.trim().is_empty() {
                                    let skind = match section.profile_kind.as_str() {
                                        "等边角钢" => pv_standards::StructuralSectionKind::EqualAngle,
                                        "槽钢" => pv_standards::StructuralSectionKind::Channel,
                                        _ => pv_standards::StructuralSectionKind::IBeam,
                                    };
                                    if let Some(rec) = StandardsCatalog::select_stiffening_section_by_ix(skind, inertia_cm4.max(10.0)) {
                                        ui.label("国标 Ix 选型:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {} (Ix={:.0}cm⁴, {:.2}kg/m)",
                                                    rec.standard, rec.designation, rec.ix_cm4, rec.weight_kg_m
                                                ))
                                                .size(10.2)
                                                .color(theme::WORKSHOP_GREEN),
                                            );
                                            if ui.small_button("同步").clicked() {
                                                *height_mm = rec.height_h_mm;
                                                *thickness_mm = rec.web_thk_mm;
                                                section.section_model = rec.designation.to_string();
                                                section.flange_width_mm = rec.width_b_mm;
                                                section.flange_thickness_mm = rec.flange_thk_mm;
                                                section.kg_per_m = rec.weight_kg_m;
                                            }
                                        });
                                        ui.end_row();
                                    }
                                }
                                ui.label("名称 / 材料:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(name).desired_width(110.0));
                                    material_picker_ui(ui, "sring_mat", material, shell_mat, 95.0);
                                });
                                ui.end_row();
                                ui.label("截面高 h / 厚 δ:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(height_mm).range(30.0..=350.0).speed(5.0));
                                    ui.label("×");
                                    ui.add(egui::DragValue::new(thickness_mm).range(4.0..=40.0).speed(0.5));
                                    ui.label("mm");
                                });
                                ui.end_row();
                            });
                    });

                    ui.add_space(4.0);
                    gh_group_box(ui, "轴向定位与成组批量布设", |ui| {
                        Grid::new("sring_batch")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("首圈距起点 L(mm):");
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                                ui.end_row();
                                if edit_id.is_none() {
                                    ui.label("数量 / 间距 E(mm):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut ui_st.batch_count).range(1..=20));
                                        ui.label("圈  E:");
                                        ui.add(egui::DragValue::new(&mut ui_st.batch_spacing_mm).range(400.0..=6000.0).speed(50.0));
                                        for (n, sp) in [(2_u32, 1500.0), (3, 1200.0), (4, 1000.0)] {
                                            if ui.small_button(format!("{n}圈")).clicked() {
                                                ui_st.batch_count = n;
                                                ui_st.batch_spacing_mm = sp;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                });

                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 178.0), egui::Sense::hover());
                    let pos_str = if section.on_inside { "筒体内侧" } else { "筒体外侧" };
                    let lines = vec![
                        format!("规格: {profile_tag} ({pos_str})"),
                        format!("截面积 A = {area_cm2:.2} cm²"),
                        format!("惯性矩 I = {inertia_cm4:.1} cm⁴"),
                        format!("I = {:.2e} mm⁴", inertia_mm4),
                        format!("形心 C = {centroid_c_mm:.1} mm | D外={outer_d_mm:.0}"),
                        format!("单圈 {unit_mass_kg:.1} kg (共{eff_count}圈 {total_mass_kg:.1} kg)"),
                    ];
                    diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 150.3 外压加强圈", &lines);
                    ui.add_space(4.0);
                    gh_group_box(ui, "截面力学实时输出", |ui| {
                        gh_kv_chip(ui, "截面积 A", &format!("{area_cm2:.2} cm²"), false);
                        gh_kv_chip(ui, "惯性矩 I", &format!("{inertia_mm4:.0} mm⁴ ({inertia_cm4:.1} cm⁴)"), true);
                        gh_kv_chip(ui, "形心距 C", &format!("{centroid_c_mm:.1} mm"), false);
                        gh_kv_chip(ui, "总估算重", &format!("{total_mass_kg:.1} kg ({eff_count} 圈)"), false);
                    });
                });
            });

            let btn = if edit_id.is_some() {
                "保存修改"
            } else if ui_st.batch_count > 1 {
                "批量挂载加强圈"
            } else {
                "确定挂载"
            };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    ctx.data_mut(|d| d.insert_temp(ui_id, ui_st.clone()));

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::StiffeningRing {
            axial_offset_mm: *axial_offset_mm,
            height_mm: *height_mm,
            thickness_mm: *thickness_mm,
            section: section.clone(),
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            let pid = parent_ctx.map(|p| p.parent_id)?;
            if ui_st.batch_count > 1 {
                for idx in 1..ui_st.batch_count {
                    let next_offset = *axial_offset_mm + f64::from(idx) * ui_st.batch_spacing_mm;
                    extra_cmds.push(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: format!("{}-{}", name, idx + 1),
                        material: material.clone(),
                        kind: AttachmentKind::StiffeningRing {
                            axial_offset_mm: next_offset,
                            height_mm: *height_mm,
                            thickness_mm: *thickness_mm,
                            section: section.clone(),
                        },
                        visual: PartVisual::rgb(232, 168, 48),
                    });
                }
            }
            Some(EngineCommand::AttachToMain {
                parent_main_id: pid,
                name: if ui_st.batch_count > 1 {
                    format!("{name}-1")
                } else {
                    name.clone()
                },
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 168, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *axial_offset_mm += ui_st.batch_spacing_mm * f64::from(ui_st.batch_count.max(1));
    }
    (action, cmd)
}

/// 7. 塔器/卧式操作平台参数弹窗（对齐高惠 HG/T 21543 圆形塔平台：托架角度/槽钢开口方向推荐 + 黑底实时 CAD 平面图）
#[allow(clippy::too_many_arguments)]
pub fn show_platform_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    elevation_mm: &mut f64,
    start_angle_deg: &mut f64,
    sweep_angle_deg: &mut f64,
    width_mm: &mut f64,
    guardrail_height_mm: &mut f64,
    is_horizontal_vessel: &mut bool,
    init_spec: pv_model::PlatformDetailSpec,
    extra_cmds: &mut Vec<EngineCommand>,
) -> (DialogAction, Option<EngineCommand>) {
    let spec_id = egui::Id::NULL.with(("pv_plat_detail_spec", edit_id.unwrap_or(0)));
    let mut pspec: pv_model::PlatformDetailSpec = ctx
        .data_mut(|d| d.get_temp::<pv_model::PlatformDetailSpec>(spec_id))
        .unwrap_or(init_spec);

    let shell_r = parent_ctx.map(|p| p.parent_di_mm * 0.5).unwrap_or(1000.0);
    let plat_inner_r = shell_r + pspec.insulation_thickness_mm + 150.0;
    if pspec.bracket_angles.trim().is_empty() {
        let (angs, dirs, _) =
            pspec.recommend_brackets(shell_r, *width_mm, *start_angle_deg, *sweep_angle_deg);
        pspec.bracket_angles = angs;
        pspec.channel_open_dirs = dirs;
    }

    let mut action = DialogAction::None;
    egui::Window::new("平台图 — 根据《HG/T 21543-2009/2018 圆形塔平台通用图》编制")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 840.0, 520.0))
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *elevation_mm);
            ui.add_space(4.0);
            let (_, _, max_chord_mm) =
                pspec.recommend_brackets(shell_r, *width_mm, *start_angle_deg, *sweep_angle_deg);

            ui.horizontal(|ui| {
                // 左区：高惠 HG/T 21543 全字段双列表单 + 托架角度/槽钢方向推荐
                ui.vertical(|ui| {
                    ui.set_width(515.0);
                    gh_group_box(ui, "平台标高、半径与类型（HG/T 21543）", |ui| {
                        Grid::new("plat_hgt_grid")
                            .num_columns(4)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("平台标高(mm):");
                                ui.add(egui::DragValue::new(elevation_mm).range(0.0..=60000.0).speed(50.0));
                                ui.label("平台种类:");
                                egui::ComboBox::from_id_salt("plat_kind_cb")
                                    .selected_text(&pspec.platform_kind)
                                    .width(128.0)
                                    .show_ui(ui, |ui| {
                                        for k in ["部分平台-左侧进", "部分平台-右侧进", "整圈平台", "双侧进"] {
                                            if ui.selectable_label(pspec.platform_kind == k, k).clicked() {
                                                pspec.platform_kind = k.to_string();
                                                if k == "整圈平台" {
                                                    *sweep_angle_deg = 360.0;
                                                }
                                            }
                                        }
                                    });
                                ui.end_row();

                                ui.label("设备外半径 R:");
                                ui.label(RichText::new(format!("{shell_r:.0} mm")).strong().color(theme::ACCENT_DARK));
                                ui.label("进平台角 ain(°):");
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.end_row();

                                ui.label("绝热层厚(mm):");
                                ui.add(egui::DragValue::new(&mut pspec.insulation_thickness_mm).range(0.0..=300.0).speed(10.0));
                                ui.label("平台边缘包角(°):");
                                ui.add(egui::DragValue::new(sweep_angle_deg).range(30.0..=360.0).speed(10.0));
                                ui.end_row();

                                ui.label("平台内半径 R1:");
                                ui.label(format!("{plat_inner_r:.0} mm"));
                                ui.label("铺板类型:");
                                egui::ComboBox::from_id_salt("plat_deck_cb")
                                    .selected_text(&pspec.deck_type)
                                    .width(128.0)
                                    .show_ui(ui, |ui| {
                                        for dk in ["6mm花纹钢板", "钢格栅板(G325/30/100)"] {
                                            if ui.selectable_label(pspec.deck_type == dk, dk).clicked() {
                                                pspec.deck_type = dk.to_string();
                                            }
                                        }
                                    });
                                ui.end_row();

                                ui.label("平台宽度(必选):");
                                egui::ComboBox::from_id_salt("plat_w_cb")
                                    .selected_text(format!("{:.0} mm", *width_mm))
                                    .width(96.0)
                                    .show_ui(ui, |ui| {
                                        for w in [600.0, 800.0, 900.0, 1000.0, 1200.0, 1400.0, 1500.0] {
                                            if ui.selectable_label((*width_mm - w).abs() < 1.0, format!("{w:.0}")).clicked() {
                                                *width_mm = w;
                                            }
                                        }
                                    });
                                ui.label("布置/预焊比例:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut pspec.layout_scale).range(10..=100));
                                    ui.label("/");
                                    ui.add(egui::DragValue::new(&mut pspec.preweld_scale).range(10..=100));
                                });
                                ui.end_row();

                                ui.label("平台载荷 kN/m²:");
                                egui::ComboBox::from_id_salt("plat_load_cb")
                                    .selected_text(format!("{:.1}", pspec.load_kn_m2))
                                    .width(96.0)
                                    .show_ui(ui, |ui| {
                                        for ld in [2.0, 4.0] {
                                            if ui.selectable_label((pspec.load_kn_m2 - ld).abs() < 0.1, format!("{ld:.1}")).clicked() {
                                                pspec.load_kn_m2 = ld;
                                            }
                                        }
                                    });
                                ui.label("护栏高(mm):");
                                ui.add(egui::DragValue::new(guardrail_height_mm).range(1050.0..=1200.0).speed(10.0));
                                ui.end_row();

                                ui.label("垫板材料:");
                                material_picker_ui(ui, "plat_pad_mat", &mut pspec.pad_material, shell_mat, 72.0);
                                ui.label("相邻托架夹角°:");
                                ui.add(egui::DragValue::new(&mut pspec.bracket_step_deg).range(15.0..=60.0).speed(1.0));
                                ui.end_row();

                                ui.label("梁材料:");
                                material_picker_ui(ui, "plat_beam_mat", &mut pspec.beam_material, Some("Q235B"), 72.0);
                                ui.label("直梯与托架夹角°:");
                                ui.add(egui::DragValue::new(&mut pspec.ladder_bracket_deg).range(10.0..=45.0).speed(1.0));
                                ui.end_row();

                                ui.label("名称 / 姿态:");
                                ui.add(egui::TextEdit::singleline(name).desired_width(100.0));
                                ui.label("设备类型:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(is_horizontal_vessel, false, "塔器");
                                    ui.radio_value(is_horizontal_vessel, true, "卧式");
                                });
                                ui.end_row();
                            });
                    });

                    ui.add_space(4.0);
                    gh_group_box(ui, "托架方位角与槽钢开口方向（* 分隔）", |ui| {
                        Grid::new("plat_bracket_grid")
                            .num_columns(2)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("托架角度1:");
                                ui.add(egui::TextEdit::singleline(&mut pspec.bracket_angles).desired_width(370.0));
                                ui.end_row();
                                ui.label("槽钢开口方向1:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut pspec.channel_open_dirs).desired_width(295.0));
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("推荐").color(Color32::WHITE))
                                                .fill(theme::ACCENT_BLUE),
                                        )
                                        .on_hover_text("按 HG/T 21543 自动计算托架角度与槽钢开口方向")
                                        .clicked()
                                    {
                                        let (angs, dirs, _) = pspec.recommend_brackets(
                                            shell_r,
                                            *width_mm,
                                            *start_angle_deg,
                                            *sweep_angle_deg,
                                        );
                                        pspec.bracket_angles = angs;
                                        pspec.channel_open_dirs = dirs;
                                    }
                                });
                                ui.end_row();
                            });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "推荐相邻托架夹角: {:.0}° | 直梯与相邻托架夹角: {:.0}° | 相邻托架最大间距: {max_chord_mm:.2} mm",
                                    pspec.bracket_step_deg, pspec.ladder_bracket_deg
                                ))
                                .size(10.5)
                                .color(theme::ACCENT_DARK),
                            );
                        });
                    });
                });

                // 右区：高惠标志性黑底 CAD 实时平面布置图
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(295.0, 395.0), egui::Sense::hover());
                    diagrams::draw_platform_plan_preview(
                        ui.painter(),
                        rect,
                        *elevation_mm,
                        shell_r,
                        plat_inner_r,
                        *width_mm,
                        *start_angle_deg,
                        *sweep_angle_deg,
                        &pspec.bracket_angles,
                    );
                });
            });

            let btn = if edit_id.is_some() { "保存修改" } else { "确定" };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<pv_model::PlatformDetailSpec>(spec_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(spec_id, pspec.clone()));
    }

    let submitted = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    );
    if submitted {
        *material = pspec.beam_material.clone();
        extra_cmds.push(EngineCommand::SetPlatformDetailSpec {
            node_id: edit_id.unwrap_or(0),
            spec: pspec,
        });
    }

    let cmd = submitted
        .then(|| {
            let kind = AttachmentKind::Platform {
                elevation_mm: *elevation_mm,
                start_angle_deg: *start_angle_deg,
                sweep_angle_deg: *sweep_angle_deg,
                width_mm: *width_mm,
                guardrail_height_mm: *guardrail_height_mm,
                is_horizontal_vessel: *is_horizontal_vessel,
            };
            if let Some(id) = edit_id {
                Some(EngineCommand::UpdateAttachment {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                })
            } else {
                parent_ctx.map(|p| EngineCommand::AttachToMain {
                    parent_main_id: p.parent_id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                    visual: PartVisual::rgb(172, 198, 56),
                })
            }
        })
        .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *elevation_mm += 3500.0;
    }
    (action, cmd)
}

/// 8. 直梯 / 盘梯参数弹窗（对齐高惠 4.7.1 & GB 4053.1：梯高 > 3000mm 强制安全护笼提醒）
#[allow(clippy::too_many_arguments)]
pub fn show_ladder_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    start_elevation_mm: &mut f64,
    end_elevation_mm: &mut f64,
    angle_deg: &mut f64,
    width_mm: &mut f64,
    is_spiral: &mut bool,
    has_safety_cage: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("钢直梯 / 螺旋盘梯 — GB 4053.1-2009 / HG/T 21543-2018")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(gh_window_clamp_size(ctx, 580.0, 340.0))
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *start_elevation_mm);
            ui.add_space(4.0);
            let span_mm = (*end_elevation_mm - *start_elevation_mm).max(0.0);
            let needs_cage_by_code = !*is_spiral && span_mm > 3000.0;
            let bracket_count = ((span_mm / 1500.0).ceil() as u32 + 1).max(2);
            // SEI D-CV510901C-2024 平台直爬梯 LD5n：梯梁 / 踏步 / 栏杆 / 护笼标准参数
            let sei = StandardsCatalog::get_sei_platform_standards();
            let rung_count = (span_mm / sei.ladder.rung_spacing.max(1.0)).round() as u32;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} 直爬梯：梯梁 −{:.0}×{:.0} | 梯宽{:.0} | 踏步Φ{:.0}@{:.0}（约{rung_count}级）| 栏杆Φ{:.0}×{:.1} 高{:.0}",
                        sei.standard,
                        sei.ladder.rail_depth,
                        sei.ladder.rail_thick,
                        sei.ladder.width,
                        sei.ladder.rung_diameter,
                        sei.ladder.rung_spacing,
                        sei.ladder.handrail_diameter,
                        sei.ladder.handrail_wall,
                        sei.ladder.handrail_height,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
                if !*is_spiral && ui.small_button("按国标填充梯宽").clicked() {
                    *width_mm = sei.ladder.width;
                }
            });
            if *has_safety_cage {
                ui.label(
                    RichText::new(format!(
                        "护笼 {}：环板{:.0}×{:.0}@{:.0} | 扁钢{:.0}×{:.0}@{:.0} | 笼体{:.0}宽×{:.0}深",
                        sei.standard,
                        sei.cage.hoop_height,
                        sei.cage.hoop_thick,
                        sei.cage.hoop_spacing,
                        sei.cage.rod_length,
                        sei.cage.rod_thick,
                        sei.cage.rod_spacing,
                        sei.cage.width,
                        sei.cage.depth,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }

            ui.horizontal(|ui| {
                Grid::new("lad_form")
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("梯子型式:");
                        ui.horizontal(|ui| {
                            if ui.radio_value(is_spiral, false, "钢直梯").clicked() {
                                *width_mm = 450.0;
                            }
                            if ui.radio_value(is_spiral, true, "外沿螺旋盘梯").clicked() {
                                *width_mm = 750.0;
                                *has_safety_cage = false;
                            }
                        });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lad_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("起止标高(mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(start_elevation_mm).range(0.0..=50000.0).speed(50.0));
                            ui.label("~");
                            ui.add(egui::DragValue::new(end_elevation_mm).range(300.0..=55000.0).speed(50.0));
                        });
                        ui.end_row();
                        ui.label("方位角 / 梯宽:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.label("W:");
                            ui.add(egui::DragValue::new(width_mm).range(400.0..=1000.0).speed(10.0));
                        });
                        ui.end_row();
                        ui.label("安全护笼:");
                        ui.checkbox(has_safety_cage, "配置安全护笼（直梯高 > 3m 强制）");
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                let lines = vec![
                    format!("梯段净高: {span_mm:.0} mm"),
                    format!("安装方位: {angle_deg:.0}°"),
                    format!("推荐支耳: {bracket_count} 副 (≤1.5m)"),
                    format!("安全护笼: {}", if *has_safety_cage { "已配置" } else { "未配置" }),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB 4053.1 梯子", &lines);
            });
            if needs_cage_by_code && !*has_safety_cage {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("⚠ GB 4053.1 强条：直梯高度 > 3000mm 必须设置安全护笼！")
                            .size(11.0)
                            .color(Color32::from_rgb(206, 42, 42)),
                    );
                    if ui.small_button("一键启用护笼").clicked() {
                        *has_safety_cage = true;
                    }
                });
            } else {
                ui.label(
                    RichText::new(format!(
                        "梯段净高 {span_mm:.0} mm | 推荐支撑支耳 {bracket_count} 副（间距 ≤ 1500 mm）"
                    ))
                    .size(11.0)
                    .color(theme::ACCENT_DARK),
                );
            }
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::Ladder {
            start_elevation_mm: *start_elevation_mm,
            end_elevation_mm: (*end_elevation_mm).max(*start_elevation_mm + 300.0),
            angle_deg: *angle_deg,
            width_mm: *width_mm,
            is_spiral: *is_spiral,
            has_safety_cage: *has_safety_cage,
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 178, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        let span = (*end_elevation_mm - *start_elevation_mm).max(3000.0);
        *start_elevation_mm = *end_elevation_mm;
        *end_elevation_mm += span;
    }
    (action, cmd)
}
