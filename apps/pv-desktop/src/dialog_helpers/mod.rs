//! 高惠风格元件弹窗共享助手与补全的 8 大高频主构件/附属件三段式弹窗
//!
//! 对齐 GHPV-2025 说明书 4.1~4.7 节：
//! - 通用材料库快选 (`…`) + 一键引用主壳体材料
//! - 统一底部操作栏（编辑模式「应用」实时刷新 3D 不关闭 / 新建模式「确定并继续」连续布件）
//! - 依附主构件上下文与绝对标高 EL 换算 + 轴向越界提醒
//! - 补齐裙座、垫片(含径向扩大)、固定管板(毛重/净重)、平盖、立式耳座、外加强圈、塔器/卧式平台、直梯/盘梯 8 个专属弹窗

mod skirt_and_parts;
mod supports_and_access;

pub use skirt_and_parts::{
    show_flat_cover_dialog, show_gasket_dialog, show_skirt_dialog, show_tubesheet_dialog,
};
pub use supports_and_access::{
    show_ladder_dialog, show_platform_dialog, show_stiffening_ring_dialog, show_support_lug_dialog,
};

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_model::{MainComponentKind, NodeId, is_skirt_nested_bottom_head};
use pv_ui_kit::theme;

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
            .on_hover_text("确定并关闭（⌘/Ctrl + Enter）")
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
    // ⌘/Ctrl + Enter = 确定并关闭（单独 Enter 用于输入框提交数值，避免误关弹窗）
    if action == DialogAction::None
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
    {
        action = DialogAction::ConfirmClose;
    }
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
            .on_hover_text("确定并关闭（⌘/Ctrl + Enter）")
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
    // ⌘/Ctrl + Enter = 确定并关闭（单独 Enter 用于输入框提交数值，避免误关弹窗）
    if action == DialogAction::None
        && can_confirm
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
    {
        action = DialogAction::ConfirmClose;
    }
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

/// 标准驱动编辑头部瞬态状态（执行标准 + 按标准锁定尺寸 / 非标覆写）
#[derive(Debug, Clone)]
pub struct StandardDrivenHeaderState {
    pub standard_code: String,
    pub lock_to_standard: bool,
}

impl Default for StandardDrivenHeaderState {
    fn default() -> Self {
        Self {
            standard_code: String::new(),
            lock_to_standard: true,
        }
    }
}

impl StandardDrivenHeaderState {
    #[must_use]
    pub fn new(default_standard: &str) -> Self {
        Self {
            standard_code: default_standard.to_string(),
            lock_to_standard: true,
        }
    }
}

/// 标准驱动编辑头部交互结果
#[derive(Debug, Clone, Copy, Default)]
pub struct StandardDrivenHeaderOutcome {
    /// 用户切换了执行标准或点击了「按标准刷新」
    pub standard_applied: bool,
}

/// 渲染通用「执行标准 + 按标准锁定尺寸 / 非标覆写」头部条（供元件弹窗复用）
pub fn render_standard_driven_header(
    ui: &mut Ui,
    id_salt: &str,
    component_keyword: &str,
    state: &mut StandardDrivenHeaderState,
) -> StandardDrivenHeaderOutcome {
    let mut outcome = StandardDrivenHeaderOutcome::default();
    let options = pv_standards::standard_options_for_component(component_keyword);
    if state.standard_code.trim().is_empty()
        && let Some(&first) = options.first()
    {
        state.standard_code = first.to_string();
    }

    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("执行标准:")
                        .size(10.8)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                egui::ComboBox::from_id_salt(id_salt)
                    .selected_text(if state.standard_code.is_empty() {
                        "选择执行标准"
                    } else {
                        state.standard_code.as_str()
                    })
                    .width(168.0)
                    .show_ui(ui, |ui| {
                        for &code in options {
                            let label = pv_standards::ALL_STANDARD_CITATIONS
                                .iter()
                                .find(|c| c.code_with_year == code)
                                .map_or_else(
                                    || code.to_string(),
                                    |c| format!("{code} — {}", c.full_title),
                                );
                            if ui
                                .selectable_label(state.standard_code == code, label)
                                .clicked()
                            {
                                state.standard_code = code.to_string();
                                outcome.standard_applied = true;
                            }
                        }
                    });

                let lock_changed = ui
                    .checkbox(&mut state.lock_to_standard, "按标准锁定尺寸")
                    .on_hover_text("勾选时关键尺寸按所选标准自动回填；取消勾选进入「非标覆写」可自由修改")
                    .changed();
                if lock_changed && state.lock_to_standard {
                    outcome.standard_applied = true;
                }

                if state.lock_to_standard {
                    if ui
                        .small_button("按标准刷新")
                        .on_hover_text("按当前执行标准重新回填推荐尺寸")
                        .clicked()
                    {
                        outcome.standard_applied = true;
                    }
                } else {
                    ui.label(
                        RichText::new("非标覆写")
                            .size(10.5)
                            .strong()
                            .color(Color32::from_rgb(196, 108, 16)),
                    );
                }
            });
        });

    outcome
}


