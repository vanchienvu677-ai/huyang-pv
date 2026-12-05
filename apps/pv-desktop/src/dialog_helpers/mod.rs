//! 高惠风格元件弹窗共享助手与补全的 8 大高频主构件/附属件三段式弹窗
//!
//! 对齐 GHPV-2025 说明书 4.1~4.7 节：
//! - 通用材料库快选 (`…`) + 一键引用主壳体材料
//! - 统一底部操作栏（编辑模式「应用」实时刷新 3D 不关闭 / 新建模式「确定并继续」连续布件）
//! - 依附主构件上下文与绝对标高 EL 换算 + 轴向越界提醒
//! - 补齐裙座、垫片(含径向扩大)、固定管板(毛重/净重)、平盖、立式耳座、外加强圈、塔器/卧式平台、直梯/盘梯 8 个专属弹窗

mod floating;
mod form_from_spec;
mod seal_tubesheet;
mod sheet_preview;
mod skirt_and_parts;
mod support_lug;
mod supports_and_access;
mod type_picker;

pub use floating::{LivePreviewDebounce, gh_modal_body_max_height, gh_window_clamp_size};
pub use form_from_spec::{
    SpecFormState, override_banner_ui, spec_field_row_ui, spec_field_row_ui_with_disabled_hover,
    spec_form_align_standard, spec_form_notes_save, spec_form_session, spec_param_form_ui,
};
pub use seal_tubesheet::{show_gasket_dialog, show_tubesheet_dialog};
pub use sheet_preview::{
    DialogSheetPreviewSpec, build_cone_dialog_sheet, build_cylinder_dialog_sheet,
    build_flat_cover_dialog_sheet, build_skirt_dialog_sheet, build_stiffening_ring_dialog_sheet,
    build_support_leg_lug_dialog_sheet, build_tubesheet_dialog_sheet, clear_dialog_sheet_preview,
    dialog_sheet_toggle_ui, extra_view_kind, render_dialog_sheet_preview, sheet_params_hash,
};
pub use skirt_and_parts::{show_flat_cover_dialog, show_skirt_dialog};
pub use support_lug::show_support_lug_dialog;
pub use supports_and_access::{
    show_ladder_dialog, show_platform_dialog, show_stiffening_ring_dialog,
};
pub use type_picker::{
    TypeDiagramParams, manhole_type_options, saddle_type_options, sight_glass_type_options,
    type_picker_button_ui, vessel_flange_type_options,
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

/// 常用材料快选条目类别（板 / 锻 / 管筛选口径，票 4 T4-B）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialCategory {
    /// 容器钢板 / 不锈钢板
    Plate,
    /// 法兰 / 管板锻件
    Forging,
    /// 承压无缝钢管
    Pipe,
    /// 复合板 / 堆焊
    Clad,
    /// 非受压结构钢（支座 / 梯台）
    Structural,
}

impl MaterialCategory {
    /// 中文筛选标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Plate => "板材",
            Self::Forging => "锻件",
            Self::Pipe => "管材",
            Self::Clad => "复合",
            Self::Structural => "结构",
        }
    }
}

/// 常用 GB/T 150 / NB/T 47008 / GB/T 24511 压力容器材料快选条目
pub struct MaterialQuickItem {
    /// 材料牌号
    pub grade: &'static str,
    /// 用途说明
    pub desc: &'static str,
    /// 类别（板 / 锻 / 管筛选）
    pub category: MaterialCategory,
}

const QUICK_MATERIALS: &[MaterialQuickItem] = &[
    MaterialQuickItem {
        grade: "Q345R",
        desc: "低合金容器板 (GB/T 713)",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "Q245R",
        desc: "碳钢容器板 (GB/T 713)",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "16MnDR",
        desc: "低温容器板 -40℃",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "Q370R",
        desc: "高强球罐板",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "S30408",
        desc: "304 不锈钢 (GB/T 24511)",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "S31603",
        desc: "316L 耐蚀不锈钢",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "S32168",
        desc: "321 稳定化不锈钢",
        category: MaterialCategory::Plate,
    },
    MaterialQuickItem {
        grade: "16MnII",
        desc: "II 级锻件 (法兰/接管)",
        category: MaterialCategory::Forging,
    },
    MaterialQuickItem {
        grade: "16MnIII",
        desc: "III 级锻件 (管板/高压)",
        category: MaterialCategory::Forging,
    },
    MaterialQuickItem {
        grade: "20#",
        desc: "承压无缝钢管 (GB/T 9948)",
        category: MaterialCategory::Pipe,
    },
    MaterialQuickItem {
        grade: "Q235B",
        desc: "非受压结构钢 (支座/梯台)",
        category: MaterialCategory::Structural,
    },
    MaterialQuickItem {
        grade: "Q345R+S31603",
        desc: "不锈钢爆炸复合板",
        category: MaterialCategory::Clad,
    },
];

/// 读取会话级材料收藏列表（收藏置顶排序依据）
#[must_use]
pub fn material_favorites_get(ctx: &egui::Context) -> Vec<String> {
    ctx.data_mut(|d| d.get_temp::<Vec<String>>(egui::Id::NULL.with("pv_material_favorites")))
        .unwrap_or_default()
}

/// 切换某牌号的会话级收藏状态（收藏后在各弹窗材料快选菜单置顶显示）
pub fn material_favorites_toggle(ctx: &egui::Context, grade: &str) {
    ctx.data_mut(|d| {
        let key = egui::Id::NULL.with("pv_material_favorites");
        let mut favs = d.get_temp::<Vec<String>>(key).unwrap_or_default();
        if let Some(pos) = favs.iter().position(|g| g == grade) {
            favs.remove(pos);
        } else {
            favs.insert(0, grade.to_string());
        }
        d.insert_temp(key, favs);
    });
}

/// 材料快选条目排序与筛选：类别筛选 + 收藏置顶（单一公共 [`material_picker_ui`] 的纯逻辑内核）
#[must_use]
pub fn material_quick_items_filtered(
    filter: Option<MaterialCategory>,
    favorites: &[String],
) -> Vec<&'static MaterialQuickItem> {
    let mut items: Vec<&'static MaterialQuickItem> = QUICK_MATERIALS
        .iter()
        .filter(|item| filter.is_none_or(|f| item.category == f))
        .collect();
    // 收藏置顶：按收藏列表顺序稳定前置，未收藏条目保持原表顺序
    items.sort_by_key(|item| {
        favorites
            .iter()
            .position(|g| g.eq_ignore_ascii_case(item.grade))
            .unwrap_or(usize::MAX)
    });
    items
}

/// 公共材料选择弹窗条目：输入框 + `…` 快选菜单（常用收藏置顶 + 板/锻/管筛选 + 一键同主壳体）
pub fn material_picker_ui(
    ui: &mut Ui,
    id_salt: &str,
    material: &mut String,
    shell_mat: Option<&str>,
    width: f32,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add(egui::TextEdit::singleline(material).desired_width(width));
        ui.menu_button(
            RichText::new("…").size(11.0).color(theme::TEXT_PRIMARY),
            |ui| {
                ui.set_min_width(250.0);
                ui.label(
                    RichText::new("GB/T 150 常用材料快选")
                        .size(11.0)
                        .family(theme::semibold_family())
                        .color(theme::ACCENT_DARK),
                );
                if let Some(sm) = shell_mat
                    && !sm.is_empty()
                    && ui.button(format!("★ 一键同主壳体 ({sm})")).clicked()
                {
                    *material = sm.to_string();
                    ui.close();
                }
                // 板 / 锻 / 管等类别筛选（会话级记忆）
                let filter_key = egui::Id::NULL.with(("pv_material_filter", id_salt));
                let mut filter = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<Option<MaterialCategory>>(filter_key))
                    .unwrap_or(None);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let filter_options: [(Option<MaterialCategory>, &str); 6] = [
                        (None, "全部"),
                        (
                            Some(MaterialCategory::Plate),
                            MaterialCategory::Plate.label(),
                        ),
                        (
                            Some(MaterialCategory::Forging),
                            MaterialCategory::Forging.label(),
                        ),
                        (Some(MaterialCategory::Pipe), MaterialCategory::Pipe.label()),
                        (Some(MaterialCategory::Clad), MaterialCategory::Clad.label()),
                        (
                            Some(MaterialCategory::Structural),
                            MaterialCategory::Structural.label(),
                        ),
                    ];
                    for (value, label) in filter_options {
                        if ui
                            .selectable_label(filter == value, label)
                            .on_hover_text(format!("筛选{label}材料"))
                            .clicked()
                        {
                            filter = value;
                        }
                    }
                });
                ui.ctx().data_mut(|d| d.insert_temp(filter_key, filter));

                let favorites = material_favorites_get(ui.ctx());
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(id_salt)
                    .max_height(230.0)
                    .show(ui, |ui| {
                        for item in material_quick_items_filtered(filter, &favorites) {
                            let is_fav =
                                favorites.iter().any(|g| g.eq_ignore_ascii_case(item.grade));
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        material.eq_ignore_ascii_case(item.grade),
                                        format!(
                                            "{} {}  —  {}",
                                            if is_fav { "★" } else { "☆" },
                                            item.grade,
                                            item.desc
                                        ),
                                    )
                                    .clicked()
                                {
                                    *material = item.grade.to_string();
                                    ui.close();
                                }
                                if ui
                                    .small_button(if is_fav { "★" } else { "☆" })
                                    .on_hover_text(if is_fav {
                                        "取消收藏"
                                    } else {
                                        "收藏置顶（会话内全部弹窗生效）"
                                    })
                                    .clicked()
                                {
                                    material_favorites_toggle(ui.ctx(), item.grade);
                                }
                            });
                        }
                    });
            },
        )
        .response
        .on_hover_text("从 GB/T 150 材料库快速选材或同步主壳体材料（☆ 收藏置顶、板/锻/管筛选）");
    });
}

/// 弹窗底部操作按钮组（纯按钮排布，供固定 Footer 栏复用）
pub fn dialog_footer_buttons_ui(
    ui: &mut Ui,
    is_edit: bool,
    allow_continue: bool,
    confirm_label: &str,
) -> DialogAction {
    let mut action = DialogAction::None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if ui
            .add(
                egui::Button::new(RichText::new("取消").size(11.5).color(theme::TEXT_PRIMARY))
                    .fill(theme::SURFACE_WHITE)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                    .min_size(egui::vec2(62.0, 24.0)),
            )
            .on_hover_text("关闭弹窗 (Esc)")
            .clicked()
        {
            action = DialogAction::Cancel;
        }
        if ui
            .add(
                egui::Button::new(
                    RichText::new(confirm_label)
                        .size(11.5)
                        .family(theme::semibold_family())
                        .color(Color32::WHITE),
                )
                .fill(theme::ACCENT_BLUE)
                .min_size(egui::vec2(72.0, 24.0)),
            )
            .on_hover_text("确定并关闭（⌘/Ctrl + Enter）")
            .clicked()
        {
            action = DialogAction::ConfirmClose;
        }
        if is_edit {
            if ui
                .add(
                    egui::Button::new(RichText::new("应用").size(11.5).color(theme::TEXT_PRIMARY))
                        .fill(theme::SURFACE_WHITE)
                        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                        .min_size(egui::vec2(60.0, 24.0)),
                )
                .on_hover_text("立即更新 3D 模型并保持弹窗打开，便于继续微调")
                .clicked()
            {
                action = DialogAction::ApplyKeepOpen;
            }
        } else if allow_continue
            && ui
                .add(
                    egui::Button::new(
                        RichText::new("确定并继续")
                            .size(11.5)
                            .color(theme::TEXT_PRIMARY),
                    )
                    .fill(theme::SURFACE_WHITE)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                    .min_size(egui::vec2(82.0, 24.0)),
                )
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

/// 紧凑 CAD 顶部平底页签栏（用于 2~5 页签复杂组合元件弹窗）
pub fn gh_tab_bar(ui: &mut Ui, active: &mut usize, tabs: &[&str]) {
    let strip = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin {
            left: 4,
            right: 4,
            top: 3,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (idx, label) in tabs.iter().enumerate() {
                    let selected = *active == idx;
                    let text = if selected {
                        RichText::new(*label)
                            .size(11.5)
                            .family(theme::semibold_family())
                            .color(theme::ACCENT_DARK)
                    } else {
                        RichText::new(*label)
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY)
                    };
                    let fill = if selected {
                        theme::SURFACE_WHITE
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if selected {
                        Stroke::new(1.0, theme::BORDER_LIGHT)
                    } else {
                        Stroke::NONE
                    };
                    let btn = egui::Button::new(text)
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius {
                            nw: 2,
                            ne: 2,
                            sw: 0,
                            se: 0,
                        })
                        .min_size(egui::vec2(0.0, 22.0));
                    let resp = ui.add(btn);
                    if selected {
                        ui.painter().line_segment(
                            [resp.rect.left_top(), resp.rect.right_top()],
                            Stroke::new(2.0, theme::ACCENT_BLUE),
                        );
                    }
                    if resp.clicked() {
                        *active = idx;
                    }
                }
            });
        });
    ui.painter().line_segment(
        [
            strip.response.rect.left_bottom(),
            strip.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    ui.add_space(5.0);
}

/// 紧凑白底分组卡片（GroupBox）
pub fn gh_group_box<R>(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(11.2)
                    .family(theme::semibold_family())
                    .color(theme::ACCENT_DARK),
            );
            ui.add_space(2.0);
            let sep_y = ui.cursor().top();
            ui.painter().line_segment(
                [
                    egui::pos2(ui.cursor().left(), sep_y),
                    egui::pos2(ui.cursor().left() + ui.available_width(), sep_y),
                ],
                Stroke::new(1.0, theme::BORDER_SUBTLE),
            );
            ui.add_space(5.0);
            add_contents(ui)
        })
        .inner
}

/// 紧凑只读键值芯片（用于标准件查表参数与母壳只读信息卡）
pub fn gh_kv_chip(ui: &mut Ui, key: &str, value: &str, highlight: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.label(
            RichText::new(format!("{key}:"))
                .size(10.5)
                .color(theme::TEXT_SECONDARY),
        );
        let val_rt = RichText::new(value).size(10.8);
        if highlight {
            ui.label(
                val_rt
                    .family(theme::semibold_family())
                    .color(theme::ACCENT_DARK),
            );
        } else {
            ui.label(val_rt.color(theme::TEXT_PRIMARY));
        }
    });
}

/// 底部实时工程计算与标准查表摘要条
pub fn gh_bottom_summary_bar(ui: &mut Ui, title: &str, chips: &[(&str, String, bool)]) {
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    RichText::new(title)
                        .size(10.8)
                        .family(theme::semibold_family())
                        .color(theme::ACCENT_DARK),
                );
                for (k, v, hi) in chips {
                    gh_kv_chip(ui, k, v, *hi);
                }
            });
        });
}

/// 元件弹窗通用非标 / 偏离标准黄牌（复用 [`gh_validation_banner`] 黄条，试点弹窗共用）
pub fn gh_conformance_banner_ui(ui: &mut Ui, status: &pv_standards::StandardConformance) {
    let mut warnings = Vec::new();
    match status {
        pv_standards::StandardConformance::ModifiedFromStandard {
            base_standard,
            deviations,
            ..
        } => {
            let diff_text = status
                .format_deviation_summary()
                .unwrap_or_else(|| format!("共 {} 项尺寸偏离标准", deviations.len()));
            warnings.push(format!(
                "与标准不一致（改自 {base_standard}，BOM 将标红注明“非标(改自 {base_standard})”）：{diff_text}"
            ));
        }
        pv_standards::StandardConformance::CustomNonStandard { reason, .. } => {
            warnings.push(format!("按图非标件（{reason}，BOM 将标注“非标(按图)”）"));
        }
        pv_standards::StandardConformance::StandardExact { .. } => return,
    }
    let _ = gh_validation_banner(ui, &[], &warnings);
    ui.add_space(3.0);
}

/// 工程参数校验横幅（红框阻断非法参数，黄框提示规范建议）；返回 true 表示无阻断性错误
pub fn gh_validation_banner(ui: &mut Ui, errors: &[String], warnings: &[String]) -> bool {
    if !errors.is_empty() {
        Frame::new()
            .fill(Color32::from_rgb(255, 236, 236))
            .stroke(Stroke::new(1.0, Color32::from_rgb(208, 64, 64)))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                for err in errors {
                    ui.label(
                        RichText::new(format!("✖ {err}"))
                            .size(10.8)
                            .family(theme::semibold_family())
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
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                for warn in warnings {
                    ui.label(
                        RichText::new(format!("⚠ {warn}"))
                            .size(10.5)
                            .color(Color32::from_rgb(148, 92, 12)),
                    );
                }
            });
        ui.add_space(3.0);
    }
    errors.is_empty()
}

/// 带参数校验门禁的弹窗底部按钮组（纯按钮排布，供固定 Footer 栏复用）
pub fn dialog_footer_checked_buttons_ui(
    ui: &mut Ui,
    is_edit: bool,
    allow_continue: bool,
    confirm_label: &str,
    can_confirm: bool,
) -> DialogAction {
    let mut action = DialogAction::None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if ui
            .add(
                egui::Button::new(RichText::new("取消").size(11.5).color(theme::TEXT_PRIMARY))
                    .fill(theme::SURFACE_WHITE)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                    .min_size(egui::vec2(62.0, 24.0)),
            )
            .on_hover_text("关闭弹窗 (Esc)")
            .clicked()
        {
            action = DialogAction::Cancel;
        }
        let confirm_btn = egui::Button::new(
            RichText::new(confirm_label)
                .size(11.5)
                .family(theme::semibold_family())
                .color(Color32::WHITE),
        )
        .fill(if can_confirm {
            theme::ACCENT_BLUE
        } else {
            theme::BORDER_LIGHT
        })
        .min_size(egui::vec2(72.0, 24.0));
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
                .add_enabled(
                    can_confirm,
                    egui::Button::new(RichText::new("应用").size(11.5).color(theme::TEXT_PRIMARY))
                        .fill(theme::SURFACE_WHITE)
                        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                        .min_size(egui::vec2(60.0, 24.0)),
                )
                .on_hover_text("立即更新 3D 模型并保持弹窗打开，便于继续微调")
                .clicked()
            {
                action = DialogAction::ApplyKeepOpen;
            }
        } else if allow_continue
            && ui
                .add_enabled(
                    can_confirm,
                    egui::Button::new(
                        RichText::new("确定并继续")
                            .size(11.5)
                            .color(theme::TEXT_PRIMARY),
                    )
                    .fill(theme::SURFACE_WHITE)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                    .min_size(egui::vec2(82.0, 24.0)),
                )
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

/// 紧凑 CAD 模态/悬浮窗共享外壳（绘制可选遮罩 + 28px 渐变标题栏 + 白底输入框风格注入）
fn cad_modal_shell(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_w: f32,
    desired_h: f32,
    is_modal: bool,
    add_inner: impl FnOnce(&mut Ui, egui::Rect),
) -> bool {
    let screen_rect = ctx.content_rect();
    let win_id = egui::Id::NULL.with(("pv_cad_modal_win", id));
    let win_layer_id = egui::LayerId::new(egui::Order::Middle, win_id);

    if is_modal {
        // 遮罩层仅作纯视觉半透明暗化（interactable=false，绝不抢占 Middle 层级遮挡弹窗自身）；
        // 实际的背景点击/滚轮阻塞交由 egui 原生 set_modal_layer(win_layer_id) 处理，
        // 从而同时放行 Window 本体以及 Order::Foreground 下的 ComboBox/右键菜单与 Tooltip。
        egui::Area::new(egui::Id::NULL.with(("pv_cad_modal_mask", id)))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .interactable(false)
            .show(ctx, |ui| {
                let (mask_rect, _) =
                    ui.allocate_exact_size(screen_rect.size(), egui::Sense::hover());
                ui.painter().rect_filled(
                    mask_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(15, 23, 42, 72),
                );
            });
        ctx.memory_mut(|mem| mem.set_modal_layer(win_layer_id));
    }

    let mut close_clicked = false;
    let clamped = gh_window_clamp_size(ctx, desired_w, desired_h);
    let win_frame = Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::ZERO)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 48),
        });

    let default_pos = egui::pos2(
        screen_rect.left() + ((screen_rect.width() - clamped[0]) * 0.5).max(12.0),
        screen_rect.top() + ((screen_rect.height() - clamped[1]) * 0.5).max(18.0),
    );
    // 自绘标题栏的拖动位置：单独存 temp，避免 egui 无 title_bar 时窗口不可移动。
    let win_pos_key = win_id.with("manual_pos");
    let mut win_pos = ctx
        .data(|d| d.get_temp::<egui::Pos2>(win_pos_key))
        .unwrap_or(default_pos);
    egui::Window::new(title)
        .id(win_id)
        .title_bar(false)
        .resizable(true)
        .collapsible(false)
        .constrain(true)
        .order(egui::Order::Middle)
        .current_pos(win_pos)
        .default_size(clamped)
        .frame(win_frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // 自绘 28px 渐变标题栏
            let w = ui.available_width().max(240.0);
            let (hdr_rect, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
            let top_half = egui::Rect::from_min_max(
                hdr_rect.left_top(),
                egui::pos2(hdr_rect.right(), hdr_rect.center().y),
            );
            let bot_half = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left(), hdr_rect.center().y),
                hdr_rect.right_bottom(),
            );
            ui.painter().rect_filled(
                top_half,
                CornerRadius {
                    nw: 3,
                    ne: 3,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgb(245, 247, 250),
            );
            ui.painter()
                .rect_filled(bot_half, 0.0, Color32::from_rgb(228, 232, 238));
            ui.painter().line_segment(
                [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
                Stroke::new(1.0, theme::BORDER_LIGHT),
            );

            // 左侧标题（Semibold 12px，超出宽度截断）
            let title_rect = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left() + 10.0, hdr_rect.top()),
                egui::pos2(
                    (hdr_rect.right() - 32.0).max(hdr_rect.left() + 60.0),
                    hdr_rect.bottom(),
                ),
            );
            let mut title_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("pv_modal_title", id))
                    .max_rect(title_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            title_ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(12.0)
                        .family(theme::semibold_family())
                        .color(theme::TEXT_PRIMARY),
                )
                .truncate(),
            );

            // 右上角 × 关闭按钮
            let close_rect = egui::Rect::from_center_size(
                egui::pos2(hdr_rect.right() - 14.0, hdr_rect.center().y),
                egui::vec2(22.0, 20.0),
            );
            let close_resp = ui
                .interact(
                    close_rect,
                    ui.scope_id().with(("pv_modal_close", id)),
                    egui::Sense::click(),
                )
                .on_hover_text("关闭 (Esc)");

            // 标题栏拖动（排除右上角关闭按钮），保证弹窗可移出遮挡的视口区域。
            let drag_rect = egui::Rect::from_min_max(
                hdr_rect.left_top(),
                egui::pos2(close_rect.left() - 4.0, hdr_rect.bottom()),
            );
            let drag_resp = ui.interact(
                drag_rect,
                ui.scope_id().with(("pv_modal_drag", id)),
                egui::Sense::click_and_drag(),
            );
            if drag_resp.dragged_by(egui::PointerButton::Primary) {
                win_pos += drag_resp.drag_delta();
                win_pos.x = win_pos.x.clamp(
                    screen_rect.left() - clamped[0] + 80.0,
                    screen_rect.right() - 80.0,
                );
                win_pos.y = win_pos.y.clamp(
                    screen_rect.top(),
                    (screen_rect.bottom() - 44.0).max(screen_rect.top()),
                );
                ctx.data_mut(|d| d.insert_temp(win_pos_key, win_pos));
            }
            if drag_resp.hovered() {
                ctx.set_cursor_icon(if drag_resp.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
            }
            if close_resp.hovered() {
                ui.painter()
                    .rect_filled(close_rect, 2.0, Color32::from_rgb(254, 226, 226));
            }
            ui.painter().text(
                close_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(13.5),
                if close_resp.hovered() {
                    Color32::from_rgb(185, 28, 28)
                } else {
                    theme::TEXT_SECONDARY
                },
            );
            if close_resp.clicked() {
                close_clicked = true;
            }

            // 统一注入白底 CAD 表单控件视觉风格
            ui.spacing_mut().interact_size = egui::vec2(64.0, 21.0);
            let w_inact = &mut ui.visuals_mut().widgets.inactive;
            w_inact.weak_bg_fill = theme::SURFACE_WHITE;
            w_inact.bg_fill = theme::SURFACE_WHITE;
            w_inact.bg_stroke = Stroke::new(1.0, theme::BORDER_LIGHT);

            add_inner(ui, screen_rect);
        });

    close_clicked
}

/// 三段固定 Footer 结构 CAD 参数弹窗：
/// 顶部 28px 渐变标题栏固定 → 中间独立 ScrollArea 滚动 → 底部钉死全宽贴边 `#eaeef3` Footer（零白缝、不随滚动离开视口）
pub fn cad_modal_dialog<R>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_size: [f32; 2],
    keep_open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if !*keep_open {
        return None;
    }
    let mut footer_out: Option<R> = None;
    if cad_modal_shell(
        ctx,
        id,
        title,
        desired_size[0],
        desired_size[1],
        true,
        |ui, screen_rect| {
            let max_body_h = gh_modal_body_max_height(screen_rect.height());
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("pv_cad_dlg_scroll", id))
                        .max_height(max_body_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            add_body(ui);
                        });
                });

            footer_out = Some(cad_modal_footer(ui, add_footer));
        },
    ) {
        *keep_open = false;
    }
    footer_out
}

/// 三段式弹窗共用的钉死 Footer 条：全宽贴边 `#eaeef3` 底 + 顶部 1px 分割线，不随正文滚动
fn cad_modal_footer<R>(ui: &mut Ui, add_footer: impl FnOnce(&mut Ui) -> R) -> R {
    let footer = Frame::new()
        .fill(Color32::from_rgb(234, 238, 243))
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 3,
            se: 3,
        })
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_footer(ui)
        });
    ui.painter().line_segment(
        [
            footer.response.rect.left_top(),
            footer.response.rect.right_top(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    footer.inner
}

/// 无全屏暗幕的侧边轻悬浮参数弹窗（票 4 泳道 T4-B）：
/// - 不加遮罩、不设模态层——弹窗打开期间可继续旋转 / 缩放 3D 视口（边调参边看模型）；
/// - 默认停靠 3D 视口右缘（为右栏检查器让位），按 `kind`（弹窗类型）会话级记忆拖动位置与缩放尺寸；
/// - 支持边缘拖拽缩放（egui 原生 resizable），标题栏 / 关闭按钮与三段式弹窗同一观感。
///
/// 返回 Footer 内回调的输出；点击 `×` 或传入 `keep_open=false` 时返回 `None`。
pub fn cad_floating_param_dialog<R>(
    ctx: &egui::Context,
    kind: &str,
    title: &str,
    desired_size: [f32; 2],
    keep_open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if !*keep_open {
        return None;
    }
    let screen_rect = ctx.content_rect();
    let win_id = egui::Id::NULL.with(("pv_floating_param_win", kind));
    let mut close_clicked = false;
    let size_key = win_id.with("manual_size");
    let pos_key = win_id.with("manual_pos");

    let clamped_size = gh_window_clamp_size(ctx, desired_size[0], desired_size[1]);
    // 尺寸记忆：上一次边缘拖拽缩放后的尺寸（会话级，随 `kind` 区分）
    let mut size = ctx
        .data(|d| d.get_temp::<egui::Vec2>(size_key))
        .unwrap_or_else(|| egui::Vec2::from(clamped_size));
    size = floating::floating_size_clamped(size, screen_rect);
    // 位置记忆：上一次拖动位置；无记忆时按弹窗类型默认停靠 3D 视口右缘
    let default_pos = floating::floating_dock_default_pos(screen_rect, [size.x, size.y]);
    let mut pos = ctx
        .data(|d| d.get_temp::<egui::Pos2>(pos_key))
        .unwrap_or(default_pos);
    pos = floating::floating_pos_clamped(pos, [size.x, size.y], screen_rect);

    let win_frame = Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::ZERO)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 48),
        });

    let mut footer_out: Option<R> = None;
    let mut title_dragged = false;
    let response = egui::Window::new(title)
        .id(win_id)
        .title_bar(false)
        .resizable(true)
        .collapsible(false)
        .constrain(true)
        .order(egui::Order::Middle)
        .current_pos(pos)
        .default_size(size)
        .frame(win_frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // 28px 渐变标题栏（与三段式弹窗同观感）
            let w = ui.available_width().max(240.0);
            let (hdr_rect, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
            let top_half = egui::Rect::from_min_max(
                hdr_rect.left_top(),
                egui::pos2(hdr_rect.right(), hdr_rect.center().y),
            );
            let bot_half = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left(), hdr_rect.center().y),
                hdr_rect.right_bottom(),
            );
            ui.painter().rect_filled(
                top_half,
                CornerRadius {
                    nw: 3,
                    ne: 3,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgb(245, 247, 250),
            );
            ui.painter()
                .rect_filled(bot_half, 0.0, Color32::from_rgb(228, 232, 238));
            ui.painter().line_segment(
                [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
                Stroke::new(1.0, theme::BORDER_LIGHT),
            );

            let title_rect = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left() + 10.0, hdr_rect.top()),
                egui::pos2(
                    (hdr_rect.right() - 32.0).max(hdr_rect.left() + 60.0),
                    hdr_rect.bottom(),
                ),
            );
            let mut title_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("pv_floating_title", kind))
                    .max_rect(title_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            title_ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(12.0)
                        .family(theme::semibold_family())
                        .color(theme::TEXT_PRIMARY),
                )
                .truncate(),
            );

            let close_rect = egui::Rect::from_center_size(
                egui::pos2(hdr_rect.right() - 14.0, hdr_rect.center().y),
                egui::vec2(22.0, 20.0),
            );
            let close_resp = ui
                .interact(
                    close_rect,
                    ui.scope_id().with(("pv_floating_close", kind)),
                    egui::Sense::click(),
                )
                .on_hover_text("关闭并回滚预览 (Esc)");
            let drag_rect = egui::Rect::from_min_max(
                hdr_rect.left_top(),
                egui::pos2(close_rect.left() - 4.0, hdr_rect.bottom()),
            );
            let drag_resp = ui.interact(
                drag_rect,
                ui.scope_id().with(("pv_floating_drag", kind)),
                egui::Sense::click_and_drag(),
            );
            if drag_resp.dragged_by(egui::PointerButton::Primary) {
                pos += drag_resp.drag_delta();
                title_dragged = true;
            }
            if drag_resp.hovered() {
                ctx.set_cursor_icon(if drag_resp.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
            }
            if close_resp.hovered() {
                ui.painter()
                    .rect_filled(close_rect, 2.0, Color32::from_rgb(254, 226, 226));
            }
            ui.painter().text(
                close_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(13.5),
                if close_resp.hovered() {
                    Color32::from_rgb(185, 28, 28)
                } else {
                    theme::TEXT_SECONDARY
                },
            );
            if close_resp.clicked() {
                close_clicked = true;
            }

            // 统一注入白底 CAD 表单控件视觉风格
            ui.spacing_mut().interact_size = egui::vec2(64.0, 21.0);
            let w_inact = &mut ui.visuals_mut().widgets.inactive;
            w_inact.weak_bg_fill = theme::SURFACE_WHITE;
            w_inact.bg_fill = theme::SURFACE_WHITE;
            w_inact.bg_stroke = Stroke::new(1.0, theme::BORDER_LIGHT);

            Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    let max_body_h = (floating::FLOATING_DOCK_MARGIN * 2.0 + 76.0).max(96.0);
                    let body_h = (screen_rect.height() - 28.0 - 76.0)
                        .max(floating::floating_size_clamped(size, screen_rect).y - 28.0 - 76.0)
                        .max(max_body_h)
                        .min(screen_rect.height() * 0.85);
                    egui::ScrollArea::vertical()
                        .id_salt(("pv_floating_scroll", kind))
                        .max_height(body_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            add_body(ui);
                        });
                });
            footer_out = Some(cad_modal_footer(ui, add_footer));
        });

    // 回写会话级位置与尺寸记忆（随 `kind` 区分弹窗类型）
    if let Some(resp) = response {
        let final_rect = resp.response.rect;
        let final_pos = if title_dragged {
            pos
        } else {
            final_rect.left_top()
        };
        ctx.data_mut(|d| {
            d.insert_temp(
                pos_key,
                floating::floating_pos_clamped(final_pos, [size.x, size.y], screen_rect),
            );
            d.insert_temp(
                size_key,
                floating::floating_size_clamped(final_rect.size(), screen_rect),
            );
        });
    }

    if close_clicked {
        *keep_open = false;
    }
    footer_out
}

/// 轻悬浮实时 3D 预览统一派发口（80ms 防抖 + 指针释放判定）。
///
/// 弹窗调参期间调用方每帧以 `kind`（与 [`cad_floating_param_dialog`] 同键）、
/// `epoch`（预览会话代次，按次递增隔离防抖缓存）与 `params_hash`（参数签名）调用本函数：
/// 签名变化即登记，指针释放且签名稳定满 [`LIVE_PREVIEW_DEBOUNCE_MS`] 后才执行 `dispatch`
/// （拖动滑杆期间绝不逐帧派发）。
pub fn live_preview_dispatch(
    ctx: &egui::Context,
    kind: &str,
    epoch: u64,
    params_hash: u64,
    dispatch: impl FnOnce(),
) {
    let key = egui::Id::NULL.with(("pv_live_preview_debounce", kind, epoch));
    let mut state = ctx
        .data_mut(|d| d.get_temp::<LivePreviewDebounce>(key))
        .unwrap_or_default();
    let now_ms = (ctx.input(|i| i.time) * 1000.0) as u64;
    state.note_params(params_hash, now_ms);
    let pointer_down = ctx.input(|i| i.pointer.any_down());
    let due = state.take_due(ctx, now_ms, pointer_down);
    ctx.data_mut(|d| d.insert_temp(key, state));
    if due.is_some() {
        dispatch();
    }
}

/// 清理指定 `kind` 与 `epoch` 的实时 3D 预览防抖缓存（关闭/取消/提交后调用，防止同参数二次开窗被吞）
pub fn clear_live_preview_debounce(ctx: &egui::Context, kind: &str, epoch: u64) {
    let key = egui::Id::NULL.with(("pv_live_preview_debounce", kind, epoch));
    ctx.data_mut(|d| d.remove_temp::<LivePreviewDebounce>(key));
}

/// 大画布 / 大表格弹窗的固定 Footer 变体：正文由外壳提供唯一一条纵向滚动条，底部操作条钉在
/// 视口内，适合报价单这类「顶部工具行 + 可展开配置 + 大表格」内容。
///
/// 与 [`cad_modal_window_canvas`]（不包裹滚动区）不同，本函数保证正文只有一个纵向滚动入口，
/// 调用方不再需要在内部叠加纵向 ScrollArea；独立成函数是为了不改变 BOM / CAPP 既有调用。
/// 返回 Footer 内回调的输出；点击 `×` 或传入 `keep_open=false` 时返回 `None`。
pub fn cad_modal_window_canvas_with_footer<R>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_size: [f32; 2],
    keep_open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if !*keep_open {
        return None;
    }
    let mut footer_out: Option<R> = None;
    if cad_modal_shell(
        ctx,
        id,
        title,
        desired_size[0],
        desired_size[1],
        true,
        |ui, screen_rect| {
            let max_body_h = gh_modal_body_max_height(screen_rect.height());
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("pv_cad_canvas_footer_scroll", id))
                        .max_height(max_body_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            add_body(ui);
                        });
                });
            footer_out = Some(cad_modal_footer(ui, add_footer));
        },
    ) {
        *keep_open = false;
    }
    footer_out
}

/// 快捷命令面板专用居中顶锚 CAD 悬浮窗外壳（统一 28px 渐变标题栏与圆角阴影，返回 `true` 表示点击关闭按钮）
pub fn cad_command_palette_window(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    fixed_size: [f32; 2],
    offset: [f32; 2],
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    let win_id = egui::Id::NULL.with(("pv_cad_palette_win", id));
    let mut close_clicked = false;
    let clamped = gh_window_clamp_size(ctx, fixed_size[0], fixed_size[1]);
    let screen = ctx.content_rect();
    let palette_pos = egui::pos2(
        (screen.center().x - clamped[0] * 0.5 + offset[0]).clamp(
            screen.left() + 8.0,
            (screen.right() - clamped[0] - 8.0).max(screen.left() + 8.0),
        ),
        (screen.top() + offset[1]).clamp(
            screen.top() + 8.0,
            (screen.bottom() - clamped[1] - 8.0).max(screen.top() + 8.0),
        ),
    );
    let win_frame = Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::ZERO)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 48),
        });

    egui::Window::new(title)
        .id(win_id)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(clamped)
        .current_pos(palette_pos)
        .frame(win_frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width().max(240.0);
            let (hdr_rect, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
            let top_half = egui::Rect::from_min_max(
                hdr_rect.left_top(),
                egui::pos2(hdr_rect.right(), hdr_rect.center().y),
            );
            let bot_half = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left(), hdr_rect.center().y),
                hdr_rect.right_bottom(),
            );
            ui.painter().rect_filled(
                top_half,
                CornerRadius {
                    nw: 3,
                    ne: 3,
                    sw: 0,
                    se: 0,
                },
                Color32::from_rgb(245, 247, 250),
            );
            ui.painter()
                .rect_filled(bot_half, 0.0, Color32::from_rgb(228, 232, 238));
            ui.painter().line_segment(
                [hdr_rect.left_bottom(), hdr_rect.right_bottom()],
                Stroke::new(1.0, theme::BORDER_LIGHT),
            );

            let title_rect = egui::Rect::from_min_max(
                egui::pos2(hdr_rect.left() + 10.0, hdr_rect.top()),
                egui::pos2(
                    (hdr_rect.right() - 32.0).max(hdr_rect.left() + 60.0),
                    hdr_rect.bottom(),
                ),
            );
            let mut title_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("pv_palette_title", id))
                    .max_rect(title_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            title_ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(12.0)
                        .family(theme::semibold_family())
                        .color(theme::TEXT_PRIMARY),
                )
                .truncate(),
            );

            let close_rect = egui::Rect::from_center_size(
                egui::pos2(hdr_rect.right() - 14.0, hdr_rect.center().y),
                egui::vec2(22.0, 20.0),
            );
            let close_resp = ui
                .interact(
                    close_rect,
                    ui.scope_id().with(("pv_palette_close", id)),
                    egui::Sense::click(),
                )
                .on_hover_text("关闭 (Esc)");
            if close_resp.hovered() {
                ui.painter()
                    .rect_filled(close_rect, 2.0, Color32::from_rgb(254, 226, 226));
            }
            ui.painter().text(
                close_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(13.5),
                if close_resp.hovered() {
                    Color32::from_rgb(185, 28, 28)
                } else {
                    theme::TEXT_SECONDARY
                },
            );
            if close_resp.clicked() {
                close_clicked = true;
            }

            Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    add_contents(ui);
                });
        });

    close_clicked
}

/// 大画布 / 大表格专用模态窗外壳（不包裹外层滚动区，彻底避免 BOM / 2D 预览 / 布管画布出现双滚动条）
pub fn cad_modal_window_canvas(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_size: [f32; 2],
    keep_open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    cad_window_canvas_impl(ctx, id, title, desired_size, true, keep_open, add_contents);
}

/// 非模态悬浮辅助窗外壳（统一 28px 渐变 CAD 标题栏，无强遮罩，允许边看 3D 视口边对照速查）
pub fn cad_floating_window_canvas(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_size: [f32; 2],
    keep_open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    cad_window_canvas_impl(ctx, id, title, desired_size, false, keep_open, add_contents);
}

fn cad_window_canvas_impl(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    desired_size: [f32; 2],
    is_modal: bool,
    keep_open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    if !*keep_open {
        return;
    }
    if cad_modal_shell(
        ctx,
        id,
        title,
        desired_size[0],
        desired_size[1],
        is_modal,
        |ui, _screen_rect| {
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    add_contents(ui);
                });
        },
    ) {
        *keep_open = false;
    }
}

/// 对标 aistudio-x 的 `#f8fafc` 实时工程计算与强度校核结果卡片
pub fn cad_result_card(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(Color32::from_rgb(248, 250, 252))
        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(11.0)
                    .family(theme::semibold_family())
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(2.0);
            add_contents(ui);
        });
}

/// 紧凑 CAD 弹窗表单行：左定宽标签 + 右侧编辑控件
pub fn cad_form_row<R>(
    ui: &mut Ui,
    label_w: f32,
    label: &str,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_sized(
            [label_w, 21.0],
            egui::Label::new(RichText::new(label).size(11.5).color(theme::TEXT_SECONDARY))
                .truncate(),
        );
        add_control(ui)
    })
    .inner
}

/// 「左表单 + 右示意图」弹窗左栏宽度下限（px）：窄屏 / 窄弹窗时为右侧示意图让位
const GH_FORM_LEFT_COL_MIN_W: f32 = 300.0;
/// 「左表单 + 右示意图」弹窗左栏宽度上限（px）：弹窗拉宽后余量留给自适应示意图
const GH_FORM_LEFT_COL_MAX_W: f32 = 520.0;
/// 右侧示意图的预留宽度（px）：原设计「左栏 375px + 示意图 235px + 间距」下，
/// 默认弹窗内容宽恰好得到约 375px 左栏，保持既有默认观感
const GH_FORM_DIAGRAM_RESERVE_W: f32 = 245.0;

/// 「左表单 + 右示意图」弹窗左栏宽度：随弹窗内容宽度弹性伸缩，钳位 `[300, 520]`。
///
/// 取代写死的 `set_width(375 / 380)`：默认弹窗宽度下与原设计一致；弹窗被拉宽时左栏
/// 随之增宽（上限 520px，余量交给自适应示意图）；窄屏或弹窗被收窄时收缩到 300px 下限，
/// 为右侧示意图让出空间，不再把示意图裁切出弹窗。
#[must_use]
pub fn gh_form_left_column_width(available_w: f32) -> f32 {
    let available_w = if available_w.is_finite() {
        available_w
    } else {
        0.0
    };
    (available_w - GH_FORM_DIAGRAM_RESERVE_W).clamp(GH_FORM_LEFT_COL_MIN_W, GH_FORM_LEFT_COL_MAX_W)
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
    if up.contains("S304")
        || up.contains("S316")
        || up.contains("S321")
        || up.contains("S2205")
        || up.contains("304")
        || up.contains("316")
    {
        "固溶热处理"
    } else if up.contains("16MN")
        || up.contains("20R")
        || up.contains("Q345")
        || up.contains("15CRMO")
        || up.contains("12CR1MOV")
    {
        "正火 / 正火加回火"
    } else if up.contains("09MNNIDR") || up.contains("16MND") {
        "正火 / 调质"
    } else {
        "热轧 / 控轧"
    }
}

/// 渲染材料标准号、交货状态及设计温度力学性能联动卡片（对标高惠 PV 材料联动）
pub fn render_material_mech_card(ui: &mut Ui, material: &str, thickness_mm: f64, design_t: f64) {
    let q = exact_gb150_material(material, thickness_mm, design_t);
    let cond = infer_material_delivery_condition(material);
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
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
    .or_else(|| {
        tab.selected_node
            .filter(|id| tab.doc.find_main(*id).is_some())
    })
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
            format!(" ⚠ 超出父件长度 ({:.0}mm)", pctx.parent_length_mm),
        )
    } else {
        (
            Color32::from_rgb(239, 246, 255),
            Color32::from_rgb(191, 219, 254),
            theme::ACCENT_DARK,
            String::new(),
        )
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(0.8, border))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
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
                .size(10.5)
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
    // 调用方按当前标准回填时是否命中了原表记录（锁定模式下显示未命中提示）
    lookup_found: bool,
) -> StandardDrivenHeaderOutcome {
    let mut outcome = StandardDrivenHeaderOutcome::default();
    let options = pv_standards::standard_options_for_component(component_keyword);
    if state.standard_code.trim().is_empty()
        && let Some(&first) = options.first()
    {
        state.standard_code = first.to_string();
    }

    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("执行标准:")
                        .size(10.8)
                        .family(theme::semibold_family())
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
                    .on_hover_text(
                        "勾选时关键尺寸按所选标准自动回填；取消勾选进入「非标覆写」可自由修改",
                    )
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
                    if !lookup_found {
                        ui.label(
                            RichText::new("⚠ 当前规格未命中该标准原表（无推荐尺寸可回填，请人工录入或改选已收录规格）")
                                .size(10.0)
                                .color(Color32::from_rgb(176, 82, 20)),
                        );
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

#[cfg(test)]
mod modal_layout_tests {
    use super::*;
    use pv_engine::EngineCommand;

    #[test]
    fn cad_modal_dialog_footer_stays_within_small_viewport() -> Result<(), String> {
        let ctx = egui::Context::default();
        let screen_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 520.0));
        let mut keep_open = true;
        let mut footer_btn_rect: Option<egui::Rect> = None;

        for _frame in 0..4 {
            let raw = egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                cad_modal_dialog(
                    ui.ctx(),
                    "pv_test_small_vp_dlg",
                    "小视口固定底栏验证",
                    [820.0, 720.0],
                    &mut keep_open,
                    |ui| {
                        for idx in 0..48 {
                            ui.label(format!("超长滚动表单项目 #{idx}"));
                        }
                    },
                    |ui| {
                        let resp = ui.button("确定");
                        footer_btn_rect = Some(resp.rect);
                    },
                );
            });
            out.textures_delta.clear();
        }

        let rect = footer_btn_rect
            .ok_or_else(|| "小视口下的固定 Footer 按钮应当被成功渲染".to_string())?;
        assert!(
            rect.top() >= screen_rect.top() - 1.0,
            "Footer 顶部超出屏幕顶边: top={:.1}",
            rect.top()
        );
        assert!(
            rect.bottom() <= screen_rect.bottom() + 1.0,
            "小视口 900x520 下 Footer 按钮被推出底边之外: bottom={:.1} > {:.1}",
            rect.bottom(),
            screen_rect.bottom()
        );
        assert!(
            rect.height() >= 14.0,
            "Footer 按钮高度异常被压缩: height={:.1}",
            rect.height()
        );
        Ok(())
    }

    #[test]
    fn cad_modal_mask_never_blocks_dialog_clicks_after_outside_click() -> Result<(), String> {
        let ctx = egui::Context::default();
        let screen_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 520.0));
        let mut keep_open = true;
        let mut btn_rect: Option<egui::Rect> = None;
        let mut clicked_confirm = false;

        let run_frame = |pointer_events: Vec<egui::Event>,
                         keep_open: &mut bool,
                         btn_rect: &mut Option<egui::Rect>,
                         clicked_confirm: &mut bool| {
            let raw = egui::RawInput {
                screen_rect: Some(screen_rect),
                events: pointer_events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                cad_modal_dialog(
                    ui.ctx(),
                    "pv_test_mask_click_dlg",
                    "遮罩不互锁验证",
                    [420.0, 260.0],
                    keep_open,
                    |ui| {
                        ui.label("测试正文");
                    },
                    |ui| {
                        let resp = ui.button("确定");
                        *btn_rect = Some(resp.rect);
                        if resp.clicked() {
                            *clicked_confirm = true;
                        }
                    },
                );
            });
            out.textures_delta.clear();
        };

        // 先稳态绘制 3 帧
        for _ in 0..3 {
            run_frame(
                Vec::new(),
                &mut keep_open,
                &mut btn_rect,
                &mut clicked_confirm,
            );
        }

        // 在弹窗外遮罩区点击一次（此前相同 Order::Middle 会把全屏遮罩提至最前吃死窗口）
        let outside = egui::pos2(12.0, 12.0);
        run_frame(
            vec![
                egui::Event::PointerMoved(outside),
                egui::Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut keep_open,
            &mut btn_rect,
            &mut clicked_confirm,
        );
        run_frame(
            vec![egui::Event::PointerButton {
                pos: outside,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut keep_open,
            &mut btn_rect,
            &mut clicked_confirm,
        );

        // 再点击弹窗内的「确定」按钮，必须仍可正常命中并触发点击
        let center = btn_rect
            .ok_or_else(|| "应渲染「确定」按钮".to_string())?
            .center();
        run_frame(
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut keep_open,
            &mut btn_rect,
            &mut clicked_confirm,
        );
        run_frame(
            vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut keep_open,
            &mut btn_rect,
            &mut clicked_confirm,
        );

        assert!(
            clicked_confirm,
            "点击弹窗外遮罩区域后，弹窗内的「确定」按钮仍必须可以正常点击响应"
        );
        Ok(())
    }

    /// 三段式弹窗正文高度口径：高屏按 85% 屏高钳位，矮屏回落固定扣减，保证 Footer 始终在屏内
    #[test]
    fn modal_body_height_is_ratio_clamped_on_tall_screens_and_reserve_clamped_on_short_screens() {
        // 高屏：正文 = 屏高 × 0.85（旧口径「屏高 − 108」在 2000px 高屏会放任正文到 1892px）
        assert!(
            (gh_modal_body_max_height(2000.0) - 1700.0).abs() < 1e-3,
            "2000px 高屏正文应为 1700px: {}",
            gh_modal_body_max_height(2000.0)
        );
        assert!((gh_modal_body_max_height(1080.0) - 918.0).abs() < 1e-3);
        // 720px 以下取更小的固定扣减保底（300→220），Footer 才不出屏
        assert!((gh_modal_body_max_height(520.0) - 412.0).abs() < 1e-3);
        assert!((gh_modal_body_max_height(300.0) - 220.0).abs() < 1e-3);
        // 退化输入保底
        assert!((gh_modal_body_max_height(f32::NAN) - 220.0).abs() < 1e-3);
        assert!((gh_modal_body_max_height(-10.0) - 220.0).abs() < 1e-3);
    }

    /// 「左表单 + 右示意图」弹窗左栏宽度：默认宽度保持原设计观感，拉宽增宽、收窄让位
    #[test]
    fn form_left_column_width_keeps_default_look_and_flexes_with_dialog_width() {
        // 默认弹窗内容宽（约 610~630px，取决于滚动条是否出现）：左栏应接近原设计的 375px
        // （±15px 以内），而不是被压到 300px 下限
        for available_w in [610.0_f32, 620.0, 630.0] {
            let left = gh_form_left_column_width(available_w);
            assert!(
                (360.0..=385.0).contains(&left),
                "默认弹窗宽度 {available_w} 下左栏应接近原设计 375px: {left}"
            );
        }
        // 弹窗被拉宽：左栏增宽，上限 520px，余量留给自适应示意图
        assert!((gh_form_left_column_width(900.0) - 520.0).abs() < 1e-3);
        assert!((gh_form_left_column_width(1200.0) - 520.0).abs() < 1e-3);
        // 窄屏 / 窄弹窗：收缩到 300px 下限，为右侧示意图让位
        for available_w in [200.0_f32, 480.0, 540.0] {
            assert!(
                (gh_form_left_column_width(available_w) - 300.0).abs() < 1e-3,
                "窄弹窗 {available_w} 下左栏应收缩到 300px 下限"
            );
        }
        // 退化输入
        assert!((gh_form_left_column_width(f32::NAN) - 300.0).abs() < 1e-3);
        assert!(
            gh_form_left_column_width(700.0) < gh_form_left_column_width(800.0),
            "弹窗越宽左栏应越宽（上限内单调）"
        );
    }

    /// 票 4 T4-B 公共材料选择弹窗：类别筛选正确收窄，收藏条目稳定置顶
    #[test]
    fn material_quick_items_filter_by_category_and_put_favorites_first() {
        // 不筛选：返回全部快选条目
        let all = material_quick_items_filtered(None, &[]);
        assert_eq!(all.len(), 12, "不筛选时应返回全部 12 条快选材料");
        // 板材筛选：只剩容器板 / 不锈钢板
        let plates = material_quick_items_filtered(Some(MaterialCategory::Plate), &[]);
        assert!(
            plates.iter().all(|i| i.category == MaterialCategory::Plate),
            "板材筛选后不得混入其它类别"
        );
        assert!(plates.iter().any(|i| i.grade == "Q345R"));
        assert!(
            !plates.iter().any(|i| i.grade == "20#"),
            "管材不应出现在板材筛选结果"
        );
        // 锻件筛选只含锻件
        let forges = material_quick_items_filtered(Some(MaterialCategory::Forging), &[]);
        assert_eq!(forges.len(), 2);
        // 收藏置顶：收藏 S30408 与 20# 后两牌号排在最前，其余保持原表顺序
        let favs = vec!["20#".to_string(), "S30408".to_string()];
        let mixed = material_quick_items_filtered(None, &favs);
        assert_eq!(mixed[0].grade, "20#", "收藏列表第一项应置顶");
        assert_eq!(mixed[1].grade, "S30408", "收藏列表第二项应次位");
        // 收藏 + 筛选组合：管材筛选下收藏的 20# 置顶
        let fav_pipe = material_quick_items_filtered(Some(MaterialCategory::Pipe), &favs);
        assert_eq!(fav_pipe.first().map(|i| i.grade), Some("20#"));
    }

    /// 票 4 T4-B 公共材料选择弹窗：收藏切换与会话级记忆（同一 Context 内可见）
    #[test]
    fn material_favorites_toggle_is_session_scoped_and_idempotent() {
        let ctx = egui::Context::default();
        assert!(material_favorites_get(&ctx).is_empty(), "新会话无收藏");
        material_favorites_toggle(&ctx, "S30408");
        material_favorites_toggle(&ctx, "20#");
        let favs = material_favorites_get(&ctx);
        assert_eq!(favs, vec!["20#".to_string(), "S30408".to_string()]);
        // 再次切换 20# 取消收藏，剩余 S30408
        material_favorites_toggle(&ctx, "20#");
        assert_eq!(material_favorites_get(&ctx), vec!["S30408".to_string()]);
    }

    /// 轻悬浮实时 3D 预览：取消回滚零 Undo 污染，确定提交只记 1 步 Undo
    #[test]
    fn floating_live_preview_cancel_rollback_and_confirm_single_undo_step() {
        /// 读取当前文档第一个受压壳体主构件的材料（预览调参的可观测面）
        fn first_shell_material(engine: &pv_engine::PvEngine) -> String {
            engine
                .current()
                .and_then(|t| {
                    t.doc
                        .assemblies
                        .iter()
                        .flat_map(|ap| ap.main_chain.iter())
                        .find(|m| {
                            matches!(
                                m.kind,
                                MainComponentKind::Cylinder { .. }
                                    | MainComponentKind::EllipticalHead { .. }
                            )
                        })
                })
                .map(|m| m.material.clone())
                .unwrap_or_default()
        }

        let mut engine = pv_engine::PvEngine::new();
        let baseline_mat = first_shell_material(&engine);
        assert!(!baseline_mat.is_empty(), "预载演示文档应含受压壳体主构件");
        let undo_before = engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth);

        // —— 取消路径：事务内修改材料 → 回滚 → 文档恢复、撤销栈零新增 ——
        let token = engine.begin_undo_transaction();
        engine.dispatch(EngineCommand::ApplyMaterialToAllShells {
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
        });
        assert_eq!(
            first_shell_material(&engine),
            "S30408",
            "预览期间模型应实时反映调参"
        );
        let rolled = if let Some(tok) = token {
            engine.rollback_undo_transaction(tok)
        } else {
            false
        };
        assert!(rolled, "取消路径必须成功回滚预览事务");
        assert_eq!(
            first_shell_material(&engine),
            baseline_mat,
            "取消回滚后材料必须恢复至弹窗打开前"
        );
        let undo_after_cancel = engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth);
        assert_eq!(
            undo_after_cancel, undo_before,
            "取消回滚后撤销栈不得新增任何步骤（零 Undo 污染）"
        );

        // —— 确定路径：事务内修改材料 → 提交 → 撤销栈恰好 +1 步 ——
        let undo_before_confirm = engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth);
        let token = engine.begin_undo_transaction();
        engine.dispatch(EngineCommand::ApplyMaterialToAllShells {
            material: "S31603".to_string(),
            density_kg_m3: 7980.0,
        });
        engine.dispatch(EngineCommand::ApplyMaterialToAllShells {
            material: "S31603".to_string(),
            density_kg_m3: 7980.0,
        });
        if let Some(tok) = token {
            engine.commit_undo_transaction(tok, true);
        }
        assert_eq!(
            first_shell_material(&engine),
            "S31603",
            "确定后调参必须生效"
        );
        let undo_after_confirm = engine
            .current()
            .map_or(0, pv_engine::DocumentTab::undo_depth);
        assert_eq!(
            undo_after_confirm,
            undo_before_confirm + 1,
            "多次连续调参的确定提交只应记 1 步撤销"
        );
        // 撤销 1 步即可回到弹窗打开前（单步可还原整段调参）
        engine.dispatch(EngineCommand::Undo);
        assert_ne!(
            first_shell_material(&engine),
            "S31603",
            "单步撤销应整段还原弹窗调参"
        );
    }
}
