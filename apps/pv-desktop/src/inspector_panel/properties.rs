//! 右侧属性面板「属性」页签（三联子页签：构件属性 / 整机参数 / DRC 门禁 + 工程释义联动 + 子零件/装配点详情）

use super::field_glossary::{describe_selected_sub_part, lookup_field_meaning};
use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::{EngineCommand, IssueSeverity, ValidationIssue};
use pv_model::{
    AssemblyPoint, AttachmentKind, MainComponentKind, MainPartExtraMeta, NodeId, Orientation,
    PvDocument,
};
use pv_ui_kit::theme;

/// 经典 CAD 双列属性表左列（Property）宽度：按面板宽比例可拖拽分栏。
///
/// 持久化口径：使用 egui persisted API 但**未开启** egui `persistence` feature——
/// 左列比例仅在当前会话内记忆，应用重启后回落默认比例；不修改任何 Cargo.toml features。
pub(super) const KEY_COL_DEFAULT_RATIO: f32 = 0.24;
/// 左列宽度比例上限（相对基准宽）
pub(super) const KEY_COL_MAX_RATIO: f32 = 0.45;
/// 左列宽度下限（px）
const KEY_COL_MIN_W: f32 = 80.0;
/// 非有限基准宽兜底宽度（px），与原固定列宽口径一致
const KEY_COL_W_FALLBACK: f32 = 102.0;
/// 拖拽命中带宽度（px）
const KEY_COL_STRIP_W: f32 = 6.0;
/// 左列宽度比例持久化键（egui persisted，仅会话内记忆：未开启 persistence feature，不落盘）
fn key_col_ratio_id() -> egui::Id {
    egui::Id::NULL.with("pv_prop_key_col_ratio")
}

/// 按持久化比例与基准宽计算属性表左列宽度（比例钳位，非有限值回落默认口径：
/// 比例非有限按默认比例代入；基准宽非有限直接回落 102px 兜底宽）
fn clamped_key_col(ratio: f32, base_w: f32) -> f32 {
    let ratio = if ratio.is_finite() {
        ratio
    } else {
        KEY_COL_DEFAULT_RATIO
    };
    if !base_w.is_finite() || base_w <= 0.0 {
        return KEY_COL_W_FALLBACK;
    }
    let upper = (base_w * KEY_COL_MAX_RATIO).max(KEY_COL_MIN_W);
    (ratio * base_w).clamp(KEY_COL_MIN_W, upper)
}

/// 读取当前会话内拖拽记忆的属性表左列宽度
pub(super) fn key_col_width(base_w: f32, ctx: &egui::Context) -> f32 {
    let ratio = ctx
        .data_mut(|d| d.get_persisted::<f32>(key_col_ratio_id()))
        .unwrap_or(KEY_COL_DEFAULT_RATIO);
    clamped_key_col(ratio, base_w)
}

/// 属性表左缘 6px 纵向拖拽命中带：横向拖动实时调整左列宽度比例（会话内记忆）。
///
/// 以 `ui.interact` 覆盖式命中（不占用流式布局，参照主窗口面板分隔手柄写法），
/// 默认融入网格线色、悬停加粗、拖拽高亮主题蓝。
pub(super) fn key_col_drag_strip(ui: &mut Ui, ctx: &egui::Context) {
    let rect = egui::Rect::from_min_size(
        ui.max_rect().left_top(),
        egui::vec2(KEY_COL_STRIP_W, ui.max_rect().height()),
    );
    let resp = ui.interact(
        rect,
        egui::Id::NULL.with("pv_prop_key_col_drag"),
        egui::Sense::click_and_drag(),
    );
    if resp.dragged() {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let base = ui.max_rect().width().max(200.0);
        let delta = resp.drag_delta().x / base;
        ctx.data_mut(|d| {
            let cur = d
                .get_persisted::<f32>(key_col_ratio_id())
                .unwrap_or(KEY_COL_DEFAULT_RATIO);
            let next = (cur + delta).clamp(0.05, 0.9);
            d.insert_persisted(key_col_ratio_id(), next);
        });
        ui.painter().rect_filled(rect, 0.0, theme::ACCENT_BLUE);
    } else if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        ui.painter().rect_filled(rect, 0.0, theme::TEXT_MUTED);
    } else {
        ui.painter().line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
    }
}
const PROP_ROW_H: f32 = 21.0;
pub(super) const PROP_CUSTOM_ROW_H: f32 = 23.0;

/// DRC 问题行固定行高：与 `ScrollArea::show_rows` 虚拟化配合，只布局可视行
const DRC_ROW_H: f32 = 82.0;
/// DRC 列表默认只展开前 20 条，避免一次布局数百张问题卡片
const DRC_INITIAL_VISIBLE: usize = 20;
/// DRC 虚拟化列表最大可视高度（px）
const DRC_LIST_MAX_H: f32 = 360.0;

/// 单个属性表的行级上下文：左列宽度比例每表只读一次，行号用局部计数器维护，
/// 避免原来每行两次 `ctx.data_mut` 的全局状态查找（属性表是 UI 热路径）。
struct PropGridRows {
    row_idx: std::cell::Cell<usize>,
    key_col_ratio: f32,
}

impl PropGridRows {
    fn new(ctx: &egui::Context) -> Self {
        let key_col_ratio = ctx
            .data_mut(|d| d.get_persisted::<f32>(key_col_ratio_id()))
            .unwrap_or(KEY_COL_DEFAULT_RATIO);
        Self {
            row_idx: std::cell::Cell::new(0),
            key_col_ratio,
        }
    }

    fn next_row_index(&self) -> usize {
        let idx = self.row_idx.get();
        self.row_idx.set(idx + 1);
        idx
    }

    fn key_col_width(&self, base_w: f32) -> f32 {
        clamped_key_col(self.key_col_ratio, base_w)
    }
}

/// 属性表行级 UI 包装：`Deref` 到 egui `Ui`，同时携带本表的行号与列宽上下文，
/// 使既有行渲染代码无需逐行访问 `Context`。
pub(super) struct PropGridUi<'a> {
    ui: &'a mut Ui,
    rows: &'a PropGridRows,
}

impl std::ops::Deref for PropGridUi<'_> {
    type Target = Ui;

    fn deref(&self) -> &Ui {
        self.ui
    }
}

impl std::ops::DerefMut for PropGridUi<'_> {
    fn deref_mut(&mut self) -> &mut Ui {
        self.ui
    }
}

impl PropGridUi<'_> {
    fn next_row_index(&self) -> usize {
        self.rows.next_row_index()
    }

    fn key_col_width(&self, base_w: f32) -> f32 {
        self.rows.key_col_width(base_w)
    }
}

/// 渲染紧凑边到边 1px 网格线 CAD 属性表容器
pub(super) fn cad_prop_grid(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    add_rows: impl FnOnce(&mut PropGridUi<'_>),
) {
    ui.push_id(id_salt, |ui| {
        let rows = PropGridRows::new(ui.ctx());
        let mut ui = PropGridUi { ui, rows: &rows };
        let prev_y = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width().max(160.0);
        let top_y = ui.cursor().top();
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().left(), top_y),
                egui::pos2(ui.cursor().left() + w, top_y),
            ],
            Stroke::new(1.0, theme::BORDER_SUBTLE),
        );
        add_rows(&mut ui);
        ui.spacing_mut().item_spacing.y = prev_y;
    });
}

fn paint_pg_row_chrome(
    ui: &mut PropGridUi<'_>,
    row_rect: egui::Rect,
    row_idx: usize,
    key: &str,
    active_key: Option<&str>,
    hovered: bool,
) -> (egui::Rect, egui::Rect) {
    let is_active = active_key == Some(key);
    let bg = if hovered || is_active {
        Color32::from_rgb(239, 246, 255)
    } else if (row_idx & 1) == 0 {
        theme::SURFACE_WHITE
    } else {
        Color32::from_rgb(249, 250, 251)
    };
    ui.painter().rect_filled(row_rect, 0.0, bg);

    let key_w = ui.key_col_width(row_rect.width());
    let split_x = row_rect.left() + key_w;
    ui.painter().line_segment(
        [row_rect.left_bottom(), row_rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );
    ui.painter().line_segment(
        [
            egui::pos2(split_x, row_rect.top()),
            egui::pos2(split_x, row_rect.bottom()),
        ],
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );

    let key_rect = egui::Rect::from_min_max(
        egui::pos2(row_rect.left() + 7.0, row_rect.top()),
        egui::pos2(
            (split_x - 5.0).max(row_rect.left() + 20.0),
            row_rect.bottom(),
        ),
    );
    let val_rect = egui::Rect::from_min_max(
        egui::pos2(split_x + 7.0, row_rect.top()),
        egui::pos2(
            (row_rect.right() - 6.0).max(split_x + 24.0),
            row_rect.bottom(),
        ),
    );
    (key_rect, val_rect)
}

/// 渲染一行带国标/行标释义联动的双列 `属性 | 数值` 表格单元格
pub(super) fn glossary_prop_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    value: &str,
    active_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let row_idx = ui.next_row_index();
    let meaning = lookup_field_meaning(key);
    let is_active = active_key == Some(key);
    let display_val = if value.is_empty() { "—" } else { value };

    let w = ui.available_width().max(160.0);
    let (row_rect, row_resp) =
        ui.allocate_exact_size(egui::vec2(w, PROP_ROW_H), egui::Sense::click());
    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    let (key_rect, val_rect) = paint_pg_row_chrome(ui, row_rect, row_idx, key, active_key, hovered);

    let mut key_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("pg_k", row_idx, key))
            .max_rect(key_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let key_rt = RichText::new(key).size(11.0).color(if is_active {
        theme::ACCENT_DARK
    } else {
        theme::TEXT_SECONDARY
    });
    key_ui.add(
        egui::Label::new(if is_active {
            key_rt.family(theme::semibold_family())
        } else {
            key_rt
        })
        .truncate(),
    );

    let mut val_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("pg_v", row_idx, key))
            .max_rect(val_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    val_ui.add(
        egui::Label::new(
            RichText::new(display_val)
                .size(11.0)
                .color(theme::TEXT_PRIMARY),
        )
        .truncate(),
    );

    // 票4 T4-C：仅在真实悬停时惰性排版 Tooltip，非悬停帧零 String 分配
    let row_resp = row_resp.on_hover_ui(|ui| {
        if !value.is_empty() {
            ui.label(
                RichText::new(format!("{key}: {display_val}"))
                    .size(11.5)
                    .family(theme::semibold_family()),
            );
            ui.add_space(4.0);
        }
        ui.label(RichText::new(meaning.as_ref()).size(11.0));
    });
    if hovered || row_resp.clicked() {
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}

/// 渲染带释义联动与右侧嵌入式交互控件的紧凑属性行
pub(super) fn glossary_custom_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    row_h: f32,
    active_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
    add_value: impl FnOnce(&mut Ui, &mut Option<(String, String)>),
) {
    let row_idx = ui.next_row_index();
    let meaning = lookup_field_meaning(key);
    let is_active = active_key == Some(key);

    let w = ui.available_width().max(160.0);
    let (row_rect, row_resp) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    let (key_rect, val_rect) = paint_pg_row_chrome(ui, row_rect, row_idx, key, active_key, hovered);

    let mut key_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("pg_ck", row_idx, key))
            .max_rect(key_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let key_rt = RichText::new(key).size(11.0).color(if is_active {
        theme::ACCENT_DARK
    } else {
        theme::TEXT_SECONDARY
    });
    key_ui.add(
        egui::Label::new(if is_active {
            key_rt.family(theme::semibold_family())
        } else {
            key_rt
        })
        .truncate(),
    );

    let mut val_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("pg_cv", row_idx, key))
            .max_rect(val_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    val_ui.spacing_mut().item_spacing.x = 3.0;
    val_ui.spacing_mut().interact_size.y = (row_h - 4.0).max(18.0);
    add_value(&mut val_ui, hovered_hint);

    let row_resp = row_resp.on_hover_ui(|ui| {
        ui.label(RichText::new(meaning.as_ref()).size(11.0));
    });
    if hovered || row_resp.clicked() {
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}

/// 当右侧输入/操作控件悬停或获焦时同步更新底部国标释义条
pub(super) fn track_field_hover(
    resp: &egui::Response,
    key: &str,
    hovered_hint: &mut Option<(String, String)>,
) {
    if resp.hovered() || resp.has_focus() {
        let meaning = lookup_field_meaning(key);
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}

/// 计算单个装配点的工程汇总 `(主构件数, 附属件数, 轴向总长mm, 最大包络内径mm)`
fn summarize_assembly_point(ap: &AssemblyPoint) -> (usize, usize, f64, f64) {
    let main_cnt = ap.main_chain.len();
    let att_cnt: usize = ap.main_chain.iter().map(|m| m.attachments.len()).sum();
    let total_len_mm: f64 = ap
        .main_chain
        .iter()
        .map(|m| m.kind.axial_advance_mm())
        .sum();
    let max_di_mm: f64 = ap
        .main_chain
        .iter()
        .map(|m| m.kind.end_diameter_mm())
        .fold(0.0_f64, f64::max);
    (main_cnt, att_cnt, total_len_mm, max_di_mm)
}

/// 渲染三联子页签「构件属性 | 整机参数 | DRC 门禁」
pub(super) fn render_properties_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let strip_ctx = ui.ctx().clone();
    key_col_drag_strip(ui, &strip_ctx);
    let mut open_edit = false;
    let mut open_tech_spec = false;
    let mut clear_sub_part = false;
    let mut quick_att_update: Option<(NodeId, String, String, AttachmentKind)> = None;
    let mut tube_wt_draft_next: Option<(u64, NodeId, f64)> = None;
    let mut hovered_hint: Option<(String, String)> = None;
    let active_tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
    let active_hint_key = app.ui.active_field_hint.as_ref().map(|(k, _)| k.clone());

    let (drc_err_cnt, drc_total_cnt) = app.cached_drc_counts();

    // 顶部紧凑四联子页签条：构件属性 / 整机参数 / 附加与用户 / DRC 门禁
    let mut subtab = app.ui.prop_subtab;
    let sub_bar = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.selectable_value(&mut subtab, 0, RichText::new("构件属性").size(10.6));
                ui.selectable_value(&mut subtab, 1, RichText::new("整机参数").size(10.6));
                ui.selectable_value(&mut subtab, 2, RichText::new("附加/用户").size(10.6));
                let (drc_lbl, drc_col) = if drc_total_cnt == 0 {
                    ("DRC ✓".to_string(), Color32::from_rgb(16, 122, 54))
                } else if drc_err_cnt > 0 {
                    (
                        format!("DRC ✖{drc_total_cnt}"),
                        Color32::from_rgb(192, 36, 36),
                    )
                } else {
                    (
                        format!("DRC ⚠{drc_total_cnt}"),
                        Color32::from_rgb(176, 96, 12),
                    )
                };
                ui.selectable_value(
                    &mut subtab,
                    3,
                    RichText::new(drc_lbl).size(10.6).color(drc_col),
                );
            });
        });
    ui.painter().line_segment(
        [
            sub_bar.response.rect.left_bottom(),
            sub_bar.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    if subtab != app.ui.prop_subtab {
        app.ui.prop_subtab = subtab;
        app.ui.active_field_hint = None;
    }

    // 1. 「构件属性」子页签（支持：4级子零件详情卡 / 单体属性表 / 装配点快速属性编辑）
    let mut ap_update_cmd: Option<EngineCommand> = None;
    let mut ap_draft_next: Option<(u64, usize, String, [f64; 3], Orientation)> = None;
    let mut ap_draft_touched = false;

    if subtab == 0
        && let Some(tab) = app.engine.current()
    {
        if let Some(sel_id) = tab.selected_node {
            let props = tab
                .scene
                .props_by_id
                .get(&sel_id)
                .copied()
                .unwrap_or_default();
            let ak = active_hint_key.as_deref();
            let has_active_sub = app
                .ui
                .selected_sub_part
                .as_ref()
                .filter(|(sub_parent_id, _, _)| *sub_parent_id == sel_id)
                .and_then(|(_, sub_name, sub_spec)| {
                    describe_selected_sub_part(&tab.doc, sel_id, sub_name, sub_spec)
                });

            if let Some(detail) = &has_active_sub {
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        Frame::new()
                            .fill(Color32::from_rgb(239, 246, 255))
                            .stroke(Stroke::new(0.9, Color32::from_rgb(166, 202, 244)))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("子零件 · {}", detail.sub_name))
                                            .size(11.2)
                                            .family(theme::semibold_family())
                                            .color(theme::ACCENT_DARK),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("返回父件")
                                                            .size(10.0)
                                                            .color(theme::ACCENT_BLUE),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                clear_sub_part = true;
                                            }
                                        },
                                    );
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "{}  |  {}",
                                        detail.category, detail.standard
                                    ))
                                    .size(10.2)
                                    .color(theme::ACCENT_BLUE),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(detail.description)
                                        .size(10.1)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                    });

                cad_prop_grid(ui, ("pv_sub_part_grid", sel_id, &detail.sub_name), |ui| {
                    for (k, v) in &detail.rows {
                        glossary_prop_row(ui, k, v, ak, &mut hovered_hint);
                    }
                });
                ui.add_space(4.0);
            }

            let render_parent_grid =
                |ui: &mut Ui,
                 hovered_hint: &mut Option<(String, String)>,
                 open_edit: &mut bool,
                 quick_att_update: &mut Option<(NodeId, String, String, AttachmentKind)>,
                 tube_wt_draft_next: &mut Option<(u64, NodeId, f64)>| {
                    cad_prop_grid(ui, "ghpv_prop_grid", |ui| {
                        if let Some(mc) = tab.doc.find_main(sel_id) {
                            let clad = tab.doc.get_clad(mc.id);
                            let extra = tab.doc.get_main_extra_meta(mc.id);
                            glossary_prop_row(ui, "元件名", &mc.name, ak, hovered_hint);
                            glossary_prop_row(
                                ui,
                                "模型颜色",
                                &format!(
                                    "[{}, {}, {}] ({})",
                                    mc.visual.r, mc.visual.g, mc.visual.b, mc.visual.alpha
                                ),
                                ak,
                                hovered_hint,
                            );
                            glossary_custom_row(
                                ui,
                                "详细参数",
                                PROP_CUSTOM_ROW_H,
                                ak,
                                hovered_hint,
                                |ui, _| {
                                    if ui.small_button("设置").clicked() {
                                        *open_edit = true;
                                    }
                                },
                            );
                            glossary_prop_row(
                                ui,
                                "元件类型",
                                mc.kind.type_label(),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "材料",
                                &clad.combined_material(&mc.material),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "材料密度",
                                &format!("{} g/cm³", clad.combined_density_label(mc.density_kg_m3)),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "单重(kg)",
                                &format!("{:.2}", props.weight_kg),
                                ak,
                                hovered_hint,
                            );
                            if clad.is_active() {
                                let clad_wt = clad.clad_weight_kg(props.inner_area_m2);
                                glossary_prop_row(
                                    ui,
                                    "处理方式",
                                    &clad.process_kind,
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "复(覆)层厚度",
                                    &format!("{:.1} mm", clad.clad_thickness_mm),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "复(覆)层质量",
                                    &format!("{clad_wt:.2} kg"),
                                    ak,
                                    hovered_hint,
                                );
                            }
                            if let MainComponentKind::EllipticalHead {
                                blank_thickness_mm,
                                min_formed_thickness_mm,
                                straight_flange_mm,
                                inner_diameter_mm,
                                thickness_mm,
                                standard,
                                flipped,
                            } = &mc.kind
                            {
                                glossary_prop_row(
                                    ui,
                                    "封头内径 Di",
                                    &format!("{inner_diameter_mm:.0} mm"),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "名义壁厚 δn",
                                    &format!("{thickness_mm:.1} mm"),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "投料厚度",
                                    &format!("{blank_thickness_mm:.1} mm"),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "最小成形厚度",
                                    &format!("{min_formed_thickness_mm:.2} mm"),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "直边高度",
                                    &format!("{straight_flange_mm:.0} mm"),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "封头朝向",
                                    if *flipped {
                                        "左/下端 (反向)"
                                    } else {
                                        "右/上端 (正向)"
                                    },
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(ui, "封头标准", standard, ak, hovered_hint);
                                render_main_extra_meta_rows(ui, &extra, ak, hovered_hint);
                                glossary_prop_row(
                                    ui,
                                    "体积(m³)",
                                    &format!("{:.4}", props.solid_volume_m3),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "内容积(m³)",
                                    &format!("{:.4}", props.internal_volume_m3),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "外表面积(m²)",
                                    &format!("{:.4}", props.outer_area_m2),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "内表面积(m²)",
                                    &format!("{:.4}", props.inner_area_m2),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "质心(距焊缝线)",
                                    &format!("{:.2} mm", props.cg_offset_mm),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "展开尺寸(mm)",
                                    &format!("{:.1}", props.unfold_length_mm),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "规格描述",
                                    &clad.head_spec_description(
                                        *inner_diameter_mm,
                                        *thickness_mm,
                                        *min_formed_thickness_mm,
                                        *straight_flange_mm,
                                    ),
                                    ak,
                                    hovered_hint,
                                );
                            } else {
                                match &mc.kind {
                                    MainComponentKind::EllipticalHead { .. } => {}
                                    MainComponentKind::Cylinder {
                                        inner_diameter_mm,
                                        thickness_mm,
                                        length_mm,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "筒体内径 Di / 外径 Do",
                                            &format!(
                                                "{inner_diameter_mm:.0} / {:.1} mm",
                                                inner_diameter_mm + 2.0 * thickness_mm
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "名义壁厚 δn / 筒长 L",
                                            &format!("{thickness_mm:.1} / {length_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::Cone {
                                        d1_mm,
                                        d2_mm,
                                        thickness_mm,
                                        length_mm,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "起止内径 D1 / D2",
                                            &format!("{d1_mm:.0} / {d2_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "名义壁厚 δn / 轴向长 L",
                                            &format!("{thickness_mm:.1} / {length_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::EquipmentFlange {
                                        inner_diameter_mm,
                                        outer_diameter_mm,
                                        height_mm,
                                        bolt_count,
                                        facing,
                                        pn_mpa,
                                        flipped,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "法兰内径 Di / 外径 Do",
                                            &format!(
                                                "{inner_diameter_mm:.0} / {outer_diameter_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "法兰总高 H",
                                            &format!("{height_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "密封面 / 公称压力",
                                            &format!("{facing}  PN{pn_mpa:.1}"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "螺栓孔数 / 朝向",
                                            &format!(
                                                "{bolt_count} 个 ({})",
                                                if *flipped { "反向" } else { "正向" }
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::Gasket {
                                        inner_diameter_mm,
                                        outer_diameter_mm,
                                        thickness_mm,
                                        radial_expand_mm,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "垫片内径 / 外径（径扩后）",
                                            &format!(
                                                "{:.0} / {:.0} mm",
                                                inner_diameter_mm + radial_expand_mm,
                                                outer_diameter_mm + radial_expand_mm
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        if radial_expand_mm.abs() >= 0.05 {
                                            glossary_prop_row(
                                                ui,
                                                "径向扩大 ΔD",
                                                &format!("{radial_expand_mm:+.1} mm"),
                                                ak,
                                                hovered_hint,
                                            );
                                        }
                                        glossary_prop_row(
                                            ui,
                                            "垫片厚度 δ",
                                            &format!("{thickness_mm:.1} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::Tubesheet {
                                        outer_diameter_mm,
                                        thickness_mm,
                                        tube_od_mm,
                                        tube_pitch_mm,
                                        hole_count,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "管板外径 / 厚度",
                                            &format!(
                                                "{outer_diameter_mm:.0} / {thickness_mm:.1} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "换热管 / 管心距",
                                            &format!("Φ{tube_od_mm:.1} / P={tube_pitch_mm:.1} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "管孔数量",
                                            &format!("{hole_count} 孔 (GB/T 151)"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::SphereShell {
                                        inner_diameter_mm,
                                        thickness_mm,
                                        petal_bands,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "球壳内径 Di",
                                            &format!("{inner_diameter_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "名义壁厚 δn",
                                            &format!("{thickness_mm:.1} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "瓜瓣分带",
                                            &format!("{petal_bands} 带 (GB/T 12337)"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::FlatCover {
                                        outer_diameter_mm,
                                        thickness_mm,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "外径 Do / 厚度 δ",
                                            &format!(
                                                "{outer_diameter_mm:.0} / {thickness_mm:.1} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::Skirt {
                                        top_diameter_mm,
                                        bottom_diameter_mm,
                                        thickness_mm,
                                        height_mm,
                                        overlap_bottom_head,
                                        base_ring_od_mm,
                                        base_ring_thickness_mm,
                                        anchor_bolt_count,
                                        anchor_bolt_size,
                                        anchor_bolt_circle_mm,
                                        chair_spec,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "裙座顶/底直径",
                                            &format!(
                                                "Φ{top_diameter_mm:.0} / Φ{bottom_diameter_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "裙座壁厚 / 高度",
                                            &format!("{thickness_mm:.1} / {height_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "基础环外径 / 厚度",
                                            &format!(
                                                "Do={base_ring_od_mm:.0} / δ={base_ring_thickness_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "地脚螺栓配置",
                                            &format!(
                                                "{anchor_bolt_count}-{anchor_bolt_size}  BCD={anchor_bolt_circle_mm:.0}"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "螺栓座型式 / 高度",
                                            &format!(
                                                "{}  A={:.0} mm",
                                                chair_spec.chair_type, chair_spec.rib_height_mm
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "螺栓座板厚",
                                            &format!(
                                                "筋{:.0} / 盖{:.0} / 垫{:.0} mm",
                                                chair_spec.rib_thickness_mm,
                                                chair_spec.cap_thickness_mm,
                                                chair_spec.pad_thickness_mm
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "下封头搭接 / 隔热槽",
                                            &format!(
                                                "{} / {}",
                                                if *overlap_bottom_head {
                                                    "套入"
                                                } else {
                                                    "对接"
                                                },
                                                if chair_spec.has_thermal_slot {
                                                    "有隔热槽"
                                                } else {
                                                    "无"
                                                }
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::TankBottom {
                                        diameter_mm,
                                        plate_thickness_mm,
                                        annular_ring_thickness_mm,
                                        slope_ratio,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "罐底外径 D",
                                            &format!("{diameter_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "中幅/边缘板厚",
                                            &format!(
                                                "{plate_thickness_mm:.1} / {annular_ring_thickness_mm:.1} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "底板坡度 i",
                                            &format!("{slope_ratio:.3} (GB 50341)"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::TankRoof {
                                        diameter_mm,
                                        thickness_mm,
                                        roof_kind,
                                        rise_height_mm,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "罐顶型式",
                                            roof_kind.label(),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "内径 / 顶板厚",
                                            &format!("Φ{diameter_mm:.0} × {thickness_mm:.1} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "拱(锥)高 H",
                                            &format!("{rise_height_mm:.0} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::SphericalDishedHead {
                                        head_kind,
                                        inner_diameter_mm,
                                        thickness_mm,
                                        crown_radius_mm,
                                        knuckle_radius_mm,
                                        straight_flange_mm,
                                        flipped,
                                        standard,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "封头型式",
                                            head_kind.label(),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "内径 Di / 壁厚 δn",
                                            &format!(
                                                "{inner_diameter_mm:.0} / {thickness_mm:.1} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "球面Ri / 转角r / 直边h",
                                            &format!(
                                                "{crown_radius_mm:.0} / {knuckle_radius_mm:.0} / {straight_flange_mm:.0}"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "封头标准 / 朝向",
                                            &format!(
                                                "{standard} ({})",
                                                if *flipped { "反向" } else { "正向" }
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    MainComponentKind::ExpansionJoint {
                                        inner_diameter_mm,
                                        thickness_mm,
                                        length_mm,
                                        wave_count,
                                        wave_height_mm,
                                        wave_pitch_mm,
                                        ply_count,
                                        standard,
                                    } => {
                                        glossary_prop_row(
                                            ui,
                                            "内径 Di / 壁厚 / 长 L",
                                            &format!(
                                                "{inner_diameter_mm:.0} / {thickness_mm:.1} / {length_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "波数 / 波高 / 波距",
                                            &format!(
                                                "{wave_count}波  {wave_height_mm:.0}×{wave_pitch_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "膨胀节层数 / 标准",
                                            &format!("{ply_count}层  {standard}"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                render_main_extra_meta_rows(ui, &extra, ak, hovered_hint);
                                glossary_prop_row(
                                    ui,
                                    "体积(m³)",
                                    &format!("{:.4}", props.solid_volume_m3),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "内容积(m³)",
                                    &format!("{:.4}", props.internal_volume_m3),
                                    ak,
                                    hovered_hint,
                                );
                                let area_lbl = if matches!(mc.kind, MainComponentKind::Skirt { .. })
                                {
                                    "涂装总面积(m²)"
                                } else {
                                    "外表面积(m²)"
                                };
                                glossary_prop_row(
                                    ui,
                                    area_lbl,
                                    &format!("{:.3}", props.outer_area_m2),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "内表面积(m²)",
                                    &format!("{:.3}", props.inner_area_m2),
                                    ak,
                                    hovered_hint,
                                );
                                if let Some(snap) = tab.doc.get_computed_snapshot(mc.id)
                                    && snap.weight_kg > 0.1
                                {
                                    let diff_pct = ((props.weight_kg - snap.weight_kg)
                                        / snap.weight_kg
                                        * 100.0)
                                        .abs();
                                    if diff_pct > 3.0 {
                                        glossary_prop_row(
                                            ui,
                                            "快照核对偏差",
                                            &format!(
                                                "快照 {:.1}kg (偏差 {:.1}%)",
                                                snap.weight_kg, diff_pct
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                glossary_prop_row(
                                    ui,
                                    "质心(距起始点)",
                                    &format!("{:.1} mm", props.cg_offset_mm),
                                    ak,
                                    hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "展开尺寸(mm)",
                                    &format!("{:.1}", props.unfold_length_mm),
                                    ak,
                                    hovered_hint,
                                );
                                let spec_desc = if clad.is_active() {
                                    format!(
                                        "{} [{}+{} δc={:.0}]",
                                        tab.doc.main_component_spec_description(mc),
                                        clad.clad_material,
                                        mc.material,
                                        clad.clad_thickness_mm
                                    )
                                } else {
                                    tab.doc.main_component_spec_description(mc)
                                };
                                glossary_prop_row(ui, "规格描述", &spec_desc, ak, hovered_hint);
                            }
                        } else if let Some(att) = tab.doc.find_attachment(sel_id) {
                            let can_edit_att =
                                crate::dialogs::ActiveDialog::from_attachment(att).is_some();
                            glossary_prop_row(ui, "元件名", &att.name, ak, hovered_hint);
                            glossary_prop_row(
                                ui,
                                "模型颜色",
                                &format!(
                                    "[{}, {}, {}] ({})",
                                    att.visual.r, att.visual.g, att.visual.b, att.visual.alpha
                                ),
                                ak,
                                hovered_hint,
                            );
                            if can_edit_att {
                                glossary_custom_row(
                                    ui,
                                    "详细参数",
                                    PROP_CUSTOM_ROW_H,
                                    ak,
                                    hovered_hint,
                                    |ui, _| {
                                        if ui.small_button("设置").clicked() {
                                            *open_edit = true;
                                        }
                                    },
                                );
                            }
                            glossary_prop_row(
                                ui,
                                "元件类型",
                                att.kind.type_label(),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(ui, "材料", &att.material, ak, hovered_hint);
                            glossary_prop_row(
                                ui,
                                "材料密度",
                                &format!("{:.2} g/cm³", att.density_kg_m3 / 1000.0),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "单重(kg)",
                                &format!("{:.2}", props.weight_kg),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "体积(m³)",
                                &format!("{:.4}", props.solid_volume_m3),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "外表面积(m²)",
                                &format!("{:.4}", props.outer_area_m2),
                                ak,
                                hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "质心(世界XYZ)",
                                &format!(
                                    "({:.0}, {:.0}, {:.0}) mm",
                                    props.cg_world_mm[0],
                                    props.cg_world_mm[1],
                                    props.cg_world_mm[2]
                                ),
                                ak,
                                hovered_hint,
                            );
                            match &att.kind {
                                AttachmentKind::Nozzle {
                                    dn_mm,
                                    projection_mm,
                                    wall_thickness_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    has_repad,
                                    pn_mpa,
                                    is_manhole,
                                    flange_spec,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "类别 / 公称通径",
                                        &format!(
                                            "{}  DN{dn_mm:.0}",
                                            if *is_manhole { "人孔" } else { "接管" }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "壁厚 δn / 外伸 L1",
                                        &format!("{wall_thickness_mm:.1} / {projection_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴向偏移 / 方位角",
                                        &format!("{axial_offset_mm:.0} mm / {angle_deg:.1}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "法兰标准与型式",
                                        &format!(
                                            "{}  {} {}",
                                            flange_spec.short_standard_label(),
                                            flange_spec.pressure_display(*pn_mpa),
                                            flange_spec.facing
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "法兰材质 / 补强圈",
                                        &format!(
                                            "{} / {}",
                                            flange_spec.effective_flange_material(&att.material),
                                            if *has_repad {
                                                flange_spec.effective_repad_material(&att.material)
                                            } else {
                                                "无补强圈"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::Saddle {
                                    axial_offset_mm,
                                    center_height_mm,
                                    wrap_angle_deg,
                                    width_mm,
                                    spec,
                                } => {
                                    let dn = tab
                                        .doc
                                        .assemblies
                                        .iter()
                                        .flat_map(|a| a.main_chain.iter())
                                        .find(|m| m.attachments.iter().any(|x| x.id == att.id))
                                        .map(|m| m.kind.end_diameter_mm().round() as u32)
                                        .filter(|&d| d > 0)
                                        .unwrap_or(1200);
                                    let stype = if spec.saddle_type.trim().is_empty() {
                                        "BI"
                                    } else {
                                        spec.saddle_type.trim()
                                    };
                                    let wrap_u = if *wrap_angle_deg >= 135.0 { 150 } else { 120 };
                                    let rec = pv_standards::StandardsCatalog::find_saddle(
                                        stype, wrap_u, dn,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "鞍座系列 / 端别",
                                        &format!(
                                            "{stype}型  {}  ({})",
                                            if spec.is_sliding {
                                                "滑动端 S"
                                            } else {
                                                "固定端 F"
                                            },
                                            if spec.web_on_left {
                                                "腹板居左"
                                            } else {
                                                "腹板居右"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "包角 / 中心高 H / 宽",
                                        &format!(
                                            "{wrap_angle_deg:.0}° / {center_height_mm:.0} / {width_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴向定位 / 方位角",
                                        &format!(
                                            "{axial_offset_mm:.0} mm / {:.0}°",
                                            spec.angle_deg
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "垫板材料",
                                        if spec.repad_material.trim().is_empty() {
                                            &att.material
                                        } else {
                                            spec.repad_material.trim()
                                        },
                                        ak,
                                        hovered_hint,
                                    );
                                    if let Some(r) = rec {
                                        glossary_prop_row(
                                            ui,
                                            "垫板宽 b4 × 厚 δ4",
                                            &format!(
                                                "{:.0} × {:.1} mm (包角{:.0}°)",
                                                r.repad_width,
                                                r.repad_thickness,
                                                wrap_angle_deg + 12.0
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "腹/筋/底板厚 δ",
                                            &format!(
                                                "δ2={:.0} / δ3={:.0} / δ1={:.0} mm",
                                                r.web_thickness_s1,
                                                r.rib_thickness_s3,
                                                r.base_thickness_s2
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "底板 b1×l1 / 螺栓",
                                            &format!(
                                                "{:.0}×{:.0} mm  {}",
                                                r.base_plate_len_b1,
                                                r.base_plate_width_b2,
                                                r.bolt_spec
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                        glossary_prop_row(
                                            ui,
                                            "允许载荷 Q",
                                            &format!(
                                                "{:.0} kN ({})",
                                                r.allowable_load_kn, r.standard
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                AttachmentKind::SupportLug {
                                    axial_offset_mm,
                                    count,
                                    start_angle_deg,
                                    slotted_hole,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "耳座数 / 螺栓孔",
                                        &format!(
                                            "×{count}  {}",
                                            if *slotted_hole {
                                                "长圆孔"
                                            } else {
                                                "标准圆孔"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴向定位 / 起始角",
                                        &format!("{axial_offset_mm:.0} mm / {start_angle_deg:.0}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::TubeBundle {
                                    bundle_kind,
                                    layout_pattern,
                                    tube_od_mm,
                                    tube_wall_thickness_mm,
                                    pitch_mm,
                                    length_mm,
                                    outer_limit_dia_mm,
                                    baffle_count,
                                    baffle_cut_ratio,
                                    tie_rod_count,
                                    tie_rod_dia_mm,
                                    ..
                                } => {
                                    let max_wt = (tube_od_mm * 0.4).clamp(0.8, 8.0);
                                    let current_wt = pv_model::effective_tube_wall_thickness_mm(
                                        *tube_od_mm,
                                        *tube_wall_thickness_mm,
                                    );
                                    let mut wt = match app.ui.inspector_tube_wt_draft {
                                        Some((tuid, nid, v))
                                            if tuid == active_tab_uid && nid == att.id =>
                                        {
                                            v
                                        }
                                        _ => current_wt,
                                    };
                                    let tube_id = (tube_od_mm - 2.0 * wt).max(0.0);
                                    glossary_prop_row(
                                        ui,
                                        "管束型式 / 排列",
                                        &format!(
                                            "{} / {}",
                                            bundle_kind.label(),
                                            layout_pattern.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "管外径 / 内径",
                                        &format!("Φ{tube_od_mm:.1} / Φ{tube_id:.1} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_custom_row(
                                        ui,
                                        "管壁厚 δ(mm)",
                                        PROP_CUSTOM_ROW_H,
                                        ak,
                                        hovered_hint,
                                        |ui, hovered_hint| {
                                            let wt_resp = ui
                                            .add(
                                                egui::DragValue::new(&mut wt)
                                                    .range(0.5..=max_wt)
                                                    .speed(0.1)
                                                    .max_decimals(1),
                                            )
                                            .on_hover_text(
                                                "拖拽或输入换热管壁厚，松手/确认后一次性提交（防刷爆撤销栈）",
                                            );
                                            track_field_hover(
                                                &wt_resp,
                                                "管壁厚 δ(mm)",
                                                hovered_hint,
                                            );
                                            if wt_resp.dragged() || wt_resp.has_focus() {
                                                *tube_wt_draft_next =
                                                    Some((active_tab_uid, att.id, wt));
                                            }
                                            let commit_wt = wt_resp.drag_stopped()
                                                || wt_resp.lost_focus()
                                                || (wt_resp.changed()
                                                    && !wt_resp.dragged()
                                                    && !wt_resp.has_focus());
                                            if commit_wt && (wt - current_wt).abs() > 1e-4 {
                                                let mut updated_kind = att.kind.clone();
                                                if let AttachmentKind::TubeBundle {
                                                    tube_wall_thickness_mm: wt_slot,
                                                    ..
                                                } = &mut updated_kind
                                                {
                                                    *wt_slot = wt;
                                                }
                                                *quick_att_update = Some((
                                                    att.id,
                                                    att.name.clone(),
                                                    att.material.clone(),
                                                    updated_kind,
                                                ));
                                                *tube_wt_draft_next = None;
                                            }
                                        },
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "管心距 / 管长",
                                        &format!("P={pitch_mm:.1}  L={length_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "限定圆 / 折流板",
                                        &format!(
                                            "DL={outer_limit_dia_mm:.0}  ×{baffle_count}块 ({:.0}%)",
                                            baffle_cut_ratio * 100.0
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "拉杆配置",
                                        &format!("×{tie_rod_count}根  Φ{tie_rod_dia_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::SphereColumns {
                                    count,
                                    column_od_mm,
                                    drop_height_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "支柱数 / 外径",
                                        &format!("×{count}  Φ{column_od_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "球心至底高",
                                        &format!("{drop_height_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::StiffeningRing {
                                    axial_offset_mm,
                                    height_mm,
                                    thickness_mm,
                                    section,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "截面规格 / 位置",
                                        &format!(
                                            "{} ({height_mm:.0}×{thickness_mm:.0}) @ {axial_offset_mm:.0} mm",
                                            if section.section_model.is_empty() {
                                                section.profile_kind.as_str()
                                            } else {
                                                section.section_model.as_str()
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::Platform {
                                    elevation_mm,
                                    start_angle_deg,
                                    sweep_angle_deg,
                                    width_mm,
                                    guardrail_height_mm,
                                    is_horizontal_vessel,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "标高 / 布置",
                                        &format!(
                                            "EL{elevation_mm:.0} mm ({})",
                                            if *is_horizontal_vessel {
                                                "卧式顶部"
                                            } else {
                                                "立式环形"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "方位 / 跨角",
                                        &format!(
                                            "{start_angle_deg:.0}° ~ 跨 {sweep_angle_deg:.0}°"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "走道宽 / 护栏高",
                                        &format!("{width_mm:.0} / {guardrail_height_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::Ladder {
                                    start_elevation_mm,
                                    end_elevation_mm,
                                    angle_deg,
                                    width_mm,
                                    is_spiral,
                                    has_safety_cage,
                                    has_fall_arrester,
                                    intermediate_platform_elevations_mm,
                                    standard_code,
                                    ..
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "梯型 / 护笼",
                                        &format!(
                                            "{} / {}",
                                            if *is_spiral {
                                                "螺旋盘梯"
                                            } else {
                                                "钢直梯"
                                            },
                                            if *has_safety_cage {
                                                "带护笼"
                                            } else {
                                                "无护笼"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "起止标高",
                                        &format!(
                                            "EL{start_elevation_mm:.0} ~ {end_elevation_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "防坠器 / 梯间平台",
                                        &format!(
                                            "{} / {} 处",
                                            if *has_fall_arrester {
                                                "已配置"
                                            } else {
                                                "未配置"
                                            },
                                            intermediate_platform_elevations_mm.len()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "执行标准",
                                        if standard_code.is_empty() {
                                            "默认标准"
                                        } else {
                                            standard_code
                                        },
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "梯宽 / 方位角",
                                        &format!("{width_mm:.0} mm / {angle_deg:.0}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::PreWeldClip {
                                    count,
                                    latitude_deg,
                                    clip_width_mm,
                                    clip_height_mm,
                                    azimuths_deg,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "数量 / 纬度角",
                                        &format!("×{count}  {latitude_deg:.1}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "单件尺寸",
                                        &format!("{clip_width_mm:.0}×{clip_height_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    if !azimuths_deg.is_empty() {
                                        glossary_prop_row(
                                            ui,
                                            "方位角表达式",
                                            &pv_model::format_azimuth_expression(azimuths_deg),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                AttachmentKind::SupportLeg {
                                    leg_type,
                                    count,
                                    leg_height_mm,
                                    section_size_mm,
                                    axial_offset_mm,
                                    start_angle_deg,
                                    has_repad,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "型式 / 数量 / 高度",
                                        &format!(
                                            "{} ×{count}  H={leg_height_mm:.0} mm",
                                            leg_type.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "型材规格 / 定位",
                                        &format!(
                                            "Φ/{section_size_mm:.0} @ {axial_offset_mm:.0}mm / {start_angle_deg:.0}°"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "壳体垫板",
                                        if *has_repad {
                                            "带弧形补强垫板"
                                        } else {
                                            "无"
                                        },
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::LiftingLug {
                                    lug_kind,
                                    count,
                                    rated_load_ton,
                                    axial_offset_mm,
                                    start_angle_deg,
                                    projection_mm,
                                    sling_angle_deg,
                                    device_dn_mm,
                                    head_thk_mm,
                                    pin_shaft_dia_mm,
                                    ..
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "吊耳型式 / 数量",
                                        &format!("{} ×{count}", lug_kind.label()),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "额定载荷 / 外伸",
                                        &format!("{rated_load_ton:.1} t / {projection_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴向定位 / 起始角",
                                        &format!("{axial_offset_mm:.0} mm / {start_angle_deg:.0}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                    if *sling_angle_deg > 0.0 {
                                        glossary_prop_row(
                                            ui,
                                            "吊索夹角 / 设备DN",
                                            &format!("{sling_angle_deg:.0}° / DN{device_dn_mm:.0}"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    if *pin_shaft_dia_mm > 0.0 {
                                        glossary_prop_row(
                                            ui,
                                            "销轴Φ / 封头δ",
                                            &format!(
                                                "Φ{pin_shaft_dia_mm:.0} / {head_thk_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                AttachmentKind::SightGlass {
                                    glass_kind,
                                    dn_mm,
                                    slot_length_mm,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    pn_mpa,
                                    glass_material,
                                    flange_material,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "型式 / DN / PN",
                                        &format!(
                                            "{}  DN{dn_mm:.0}  PN{pn_mpa:.1}",
                                            glass_kind.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "视窗长 / 外伸",
                                        &format!("{slot_length_mm:.0} / {projection_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    if !glass_material.trim().is_empty()
                                        || !flange_material.trim().is_empty()
                                    {
                                        glossary_prop_row(
                                            ui,
                                            "玻璃 / 法兰材质",
                                            &format!(
                                                "{} / {}",
                                                if glass_material.trim().is_empty() {
                                                    "—"
                                                } else {
                                                    glass_material.trim()
                                                },
                                                if flange_material.trim().is_empty() {
                                                    "沿用元件"
                                                } else {
                                                    flange_material.trim()
                                                }
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    glossary_prop_row(
                                        ui,
                                        "轴向定位 / 方位角",
                                        &format!("{axial_offset_mm:.0} mm / {angle_deg:.0}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::TowerInternal {
                                    internal_kind,
                                    axial_start_mm,
                                    layer_count,
                                    tray_spacing_mm,
                                    layer_thickness_mm,
                                    diameter_mm,
                                    tray_start_no,
                                    tray_no_step,
                                    support_ring_width_mm,
                                    support_ring_thickness_mm,
                                    downcomer_thickness_mm,
                                    packing_material,
                                    packing_bulk_density_kg_m3,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "内件型式 / 直径",
                                        &format!("{}  Φ{diameter_mm:.0} mm", internal_kind.label()),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "层数 / 间距 / 厚",
                                        &format!(
                                            "{layer_count}层  @{tray_spacing_mm:.0}  δ={layer_thickness_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "起始标高 / 编号步长",
                                        &format!(
                                            "{axial_start_mm:.0} mm / #{tray_start_no} (步长{tray_no_step})"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    if *support_ring_width_mm > 0.0
                                        || *support_ring_thickness_mm > 0.0
                                    {
                                        glossary_prop_row(
                                            ui,
                                            "支撑圈宽 / 厚",
                                            &format!(
                                                "{support_ring_width_mm:.0} / {support_ring_thickness_mm:.0} mm"
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    if *downcomer_thickness_mm > 0.0 {
                                        glossary_prop_row(
                                            ui,
                                            "降液板厚",
                                            &format!("{downcomer_thickness_mm:.1} mm"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    if !packing_material.trim().is_empty()
                                        || *packing_bulk_density_kg_m3 > 0.0
                                    {
                                        glossary_prop_row(
                                            ui,
                                            "填料材质 / 堆密度",
                                            &format!(
                                                "{} / {:.0} kg/m³",
                                                if packing_material.trim().is_empty() {
                                                    "—"
                                                } else {
                                                    packing_material.trim()
                                                },
                                                packing_bulk_density_kg_m3
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                AttachmentKind::NameplateAndGround {
                                    axial_offset_mm,
                                    angle_deg,
                                    insulation_thickness_mm,
                                    has_ground_lug,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "位置 / 保温厚",
                                        &format!(
                                            "{axial_offset_mm:.0}mm / {angle_deg:.0}°  δ保={insulation_thickness_mm:.0}"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "静电接地极",
                                        if *has_ground_lug {
                                            "成套配 M10 接地极"
                                        } else {
                                            "仅铭牌座"
                                        },
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::LevelGauge {
                                    dn_mm,
                                    center_distance_mm,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    pn_mpa,
                                    is_magnetic,
                                    has_drain_valve,
                                    has_heat_tracing,
                                    has_remote_transmitter,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "液位计型式",
                                        if *is_magnetic {
                                            "磁翻板液位计"
                                        } else {
                                            "玻璃板液位计"
                                        },
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "接管 DN / 中心距",
                                        &format!(
                                            "DN{dn_mm:.0}  PN{pn_mpa:.1}  C={center_distance_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "外伸 / 定位 / 方位",
                                        &format!(
                                            "{projection_mm:.0} / {axial_offset_mm:.0}mm / {angle_deg:.0}°"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    if *has_drain_valve
                                        || *has_heat_tracing
                                        || *has_remote_transmitter
                                    {
                                        let mut opts = Vec::new();
                                        if *has_drain_valve {
                                            opts.push("排污阀");
                                        }
                                        if *has_heat_tracing {
                                            opts.push("伴热");
                                        }
                                        if *has_remote_transmitter {
                                            opts.push("远传");
                                        }
                                        glossary_prop_row(
                                            ui,
                                            "配套选项",
                                            &opts.join(" / "),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                }
                                AttachmentKind::Handhole {
                                    dn_mm,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    pn_mpa,
                                    is_quick_open,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "手孔型式 / DN / PN",
                                        &format!(
                                            "{}  DN{dn_mm:.0}  PN{pn_mpa:.1}",
                                            if *is_quick_open {
                                                "回转盖快开"
                                            } else {
                                                "标准法兰"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "外伸 / 定位 / 方位",
                                        &format!(
                                            "{projection_mm:.0} / {axial_offset_mm:.0}mm / {angle_deg:.0}°"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::InsulationSupportRing {
                                    axial_start_mm,
                                    ring_count,
                                    ring_spacing_mm,
                                    ring_width_mm,
                                    ring_thickness_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "圈数 / 间距",
                                        &format!(
                                            "×{ring_count} 圈  @{ring_spacing_mm:.0} mm (起{axial_start_mm:.0})"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "截面宽 × 厚",
                                        &format!("{ring_width_mm:.0} × {ring_thickness_mm:.1} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::HelicalStrake {
                                    axial_start_mm,
                                    height_mm,
                                    pitch_mm,
                                    starts,
                                    width_mm,
                                    thickness_mm,
                                    start_angle_deg,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "头数 / 覆罩高",
                                        &format!(
                                            "{starts}头  H={height_mm:.0} mm (起{axial_start_mm:.0})"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "螺距 / 截面 / 起始角",
                                        &format!(
                                            "P={pitch_mm:.0}  {width_mm:.0}×{thickness_mm:.0}mm  {start_angle_deg:.0}°"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::InternalBaffleOrPipe {
                                    baffle_kind,
                                    axial_offset_mm,
                                    angle_deg,
                                    size_mm,
                                    thickness_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "内件型式",
                                        baffle_kind.label(),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "特征尺寸 / 板厚",
                                        &format!("{size_mm:.0} / {thickness_mm:.1} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴向定位 / 方位角",
                                        &format!("{axial_offset_mm:.0} mm / {angle_deg:.0}°"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::BracketSupport {
                                    count,
                                    support_height_mm,
                                    base_width_mm,
                                    axial_offset_mm,
                                    start_angle_deg,
                                    has_repad,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "数量 / 支座高 / 底板宽",
                                        &format!(
                                            "×{count}  H={support_height_mm:.0}  B={base_width_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "定位 / 起始角 / 垫板",
                                        &format!(
                                            "{axial_offset_mm:.0}mm / {start_angle_deg:.0}° ({})",
                                            if *has_repad { "带垫板" } else { "无" }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::SafetyReliefDevice {
                                    device_kind,
                                    dn_mm,
                                    outlet_dn_mm,
                                    set_pressure_mpa,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    axial_datum,
                                    ..
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "装置型式 / 进出口 DN",
                                        &format!(
                                            "{}  DN{dn_mm:.0}{}",
                                            device_kind.label(),
                                            if *outlet_dn_mm > 0.0 {
                                                format!("/DN{outlet_dn_mm:.0}")
                                            } else {
                                                String::new()
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "整定压力 Pset",
                                        &format!("{set_pressure_mpa:.2} MPa"),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "外伸 / 定位基准 / 方位",
                                        &format!(
                                            "{projection_mm:.0} / {axial_offset_mm:.0}mm / {} / {angle_deg:.0}°",
                                            axial_datum.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::ExternalJacketOrCoil {
                                    jacket_kind,
                                    axial_start_mm,
                                    jacket_length_mm,
                                    gap_or_pipe_dn_mm,
                                    wall_thickness_mm,
                                    coil_pitch_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "夹套/盘管型式",
                                        jacket_kind.label(),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "覆盖长 / 起始标高",
                                        &format!(
                                            "L={jacket_length_mm:.0} mm (起{axial_start_mm:.0})"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "管径(间隙) / 壁厚 / 螺距",
                                        &format!(
                                            "{gap_or_pipe_dn_mm:.0} / {wall_thickness_mm:.1} / P={coil_pitch_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::AgitatorAssembly {
                                    shaft_diameter_mm,
                                    shaft_length_mm,
                                    impeller_diameter_mm,
                                    impeller_stages,
                                    motor_power_kw,
                                    axial_mount_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "搅拌轴 Φ × 深",
                                        &format!(
                                            "Φ{shaft_diameter_mm:.0} × L={shaft_length_mm:.0} mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "桨叶径 / 层数 / 电机",
                                        &format!(
                                            "Φ{impeller_diameter_mm:.0} ×{impeller_stages}层  {motor_power_kw:.1} kW"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "安装法兰位置",
                                        &format!("{axial_mount_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::BreatherAndArrestor {
                                    dn_mm,
                                    outlet_dn_mm,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    has_flame_arrestor,
                                    axial_datum,
                                    ..
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "呼吸阀进出口 DN / 阻火器",
                                        &format!(
                                            "DN{dn_mm:.0}{} ({})",
                                            if *outlet_dn_mm > 0.0 {
                                                format!("/DN{outlet_dn_mm:.0}")
                                            } else {
                                                String::new()
                                            },
                                            if *has_flame_arrestor {
                                                "配波纹板阻火器"
                                            } else {
                                                "单呼吸阀"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "外伸 / 定位基准 / 方位",
                                        &format!(
                                            "{projection_mm:.0} / {axial_offset_mm:.0}mm / {} / {angle_deg:.0}°",
                                            axial_datum.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::CathodicAnode {
                                    count,
                                    anode_length_mm,
                                    unit_weight_kg,
                                    axial_start_mm,
                                    axial_spacing_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "阳极块数 / 单重",
                                        &format!(
                                            "×{count} 块  L={anode_length_mm:.0}mm ({unit_weight_kg:.1} kg/块)"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "起始位置 / 间距",
                                        &format!("{axial_start_mm:.0} / @{axial_spacing_mm:.0} mm"),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::DrainAndVentSet {
                                    dn_mm,
                                    outlet_dn_mm,
                                    projection_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    pn_mpa,
                                    has_siphon_or_elbow,
                                    elbow_drop_height_mm,
                                    has_skirt_sleeve,
                                    axial_datum,
                                    ..
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "通径 / 压力 / 引出形式",
                                        &format!(
                                            "DN{dn_mm:.0}{}  PN{pn_mpa:.1} ({})",
                                            if *outlet_dn_mm > 0.0 {
                                                format!("/DN{outlet_dn_mm:.0}")
                                            } else {
                                                String::new()
                                            },
                                            if *has_siphon_or_elbow {
                                                "带90°弯头/虹吸管"
                                            } else {
                                                "直管"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    if *has_siphon_or_elbow && *elbow_drop_height_mm > 0.0 {
                                        glossary_prop_row(
                                            ui,
                                            "弯管下垂 / 穿裙套管",
                                            &format!(
                                                "H_drop={elbow_drop_height_mm:.0} mm {}",
                                                if *has_skirt_sleeve {
                                                    "（配套管）"
                                                } else {
                                                    ""
                                                }
                                            ),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    glossary_prop_row(
                                        ui,
                                        "外伸 / 定位基准 / 方位",
                                        &format!(
                                            "{projection_mm:.0} / {axial_offset_mm:.0}mm / {} / {angle_deg:.0}°",
                                            axial_datum.label()
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                }
                                AttachmentKind::CustomPart {
                                    part_no,
                                    shape,
                                    axial_offset_mm,
                                    angle_deg,
                                    radial_offset_mm,
                                    override_weight_kg,
                                    is_purchased,
                                    remark,
                                    ..
                                } => {
                                    use pv_model::CustomPartShape;
                                    let shape_desc = match shape {
                                        CustomPartShape::Box {
                                            length_mm,
                                            width_mm,
                                            height_mm,
                                        } => format!(
                                            "长方体 {length_mm:.0}×{width_mm:.0}×{height_mm:.0} mm"
                                        ),
                                        CustomPartShape::Cylinder {
                                            od_mm,
                                            id_mm,
                                            length_mm,
                                        } => format!(
                                            "圆柱/管 Φ{od_mm:.0}/Φ{id_mm:.0} L={length_mm:.0} mm"
                                        ),
                                        CustomPartShape::RevolvedProfile { profile_rz_mm } => {
                                            format!("回转截面 ({} 点)", profile_rz_mm.len())
                                        }
                                        CustomPartShape::ExternalMesh { mesh_path, scale } => {
                                            format!("网格 {mesh_path} (×{scale:.2})")
                                        }
                                        CustomPartShape::ImportedBrep {
                                            source_file,
                                            scale,
                                            features,
                                            ..
                                        } => {
                                            format!(
                                                "可编辑 STEP 实体 {source_file} (×{scale:.2}，{} 个特征)",
                                                features.len()
                                            )
                                        }
                                    };
                                    glossary_prop_row(
                                        ui,
                                        "图号 / 采购属性",
                                        &format!(
                                            "{} ({})",
                                            if part_no.is_empty() {
                                                "-"
                                            } else {
                                                part_no.as_str()
                                            },
                                            if *is_purchased {
                                                "外购件"
                                            } else {
                                                "自制件"
                                            }
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "几何形态",
                                        &shape_desc,
                                        ak,
                                        hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "轴/角/径定位",
                                        &format!(
                                            "{axial_offset_mm:.0}mm / {angle_deg:.0}° / R={radial_offset_mm:.0}mm"
                                        ),
                                        ak,
                                        hovered_hint,
                                    );
                                    if let Some(w) = override_weight_kg {
                                        glossary_prop_row(
                                            ui,
                                            "指定覆盖净重",
                                            &format!("{w:.2} kg"),
                                            ak,
                                            hovered_hint,
                                        );
                                    }
                                    if !remark.trim().is_empty() {
                                        glossary_prop_row(ui, "工程备注", remark, ak, hovered_hint);
                                    }
                                }
                            }
                            glossary_prop_row(
                                ui,
                                "规格描述",
                                &att.kind.spec_description(),
                                ak,
                                hovered_hint,
                            );
                        }
                    });
                };

            if has_active_sub.is_some() {
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        egui::CollapsingHeader::new(
                            RichText::new("父构件完整工程属性")
                                .size(10.5)
                                .color(theme::TEXT_MUTED),
                        )
                        .id_salt(("pv_parent_props_hdr", sel_id))
                        .default_open(false)
                        .show(ui, |ui| {
                            render_parent_grid(
                                ui,
                                &mut hovered_hint,
                                &mut open_edit,
                                &mut quick_att_update,
                                &mut tube_wt_draft_next,
                            );
                        });
                    });
            } else {
                render_parent_grid(
                    ui,
                    &mut hovered_hint,
                    &mut open_edit,
                    &mut quick_att_update,
                    &mut tube_wt_draft_next,
                );
            }

            // 先抽取 GHPV 原始扩展注释并释放对 tab 的不可变借用，避免与原地编辑的可变借用冲突
            let imported_remark_ghpv = tab
                .doc
                .find_main(sel_id)
                .map(|mc| mc.mfg.remark.as_str())
                .or_else(|| {
                    tab.doc
                        .find_attachment(sel_id)
                        .map(|att| att.mfg.remark.as_str())
                })
                .filter(|s| s.starts_with("[GHPV:"))
                .map(str::to_owned);
            if has_active_sub.is_none() {
                super::inline_edit::render_inline_node_editors(
                    app,
                    ui,
                    sel_id,
                    ak,
                    &mut hovered_hint,
                );
            }
            if let Some(rest) = imported_remark_ghpv
                .as_deref()
                .and_then(|s| s.strip_prefix("[GHPV:"))
            {
                let (part_type_str, body) = match rest.split_once(']') {
                    Some((pt, b)) => (pt.trim(), b.trim()),
                    None => (rest.trim(), ""),
                };
                ui.add_space(6.0);
                egui::CollapsingHeader::new(
                    RichText::new(format!("导入工程原始全量属性 (partType={part_type_str})"))
                        .size(11.0)
                        .family(theme::semibold_family())
                        .color(theme::ACCENT_DARK),
                )
                .id_salt(("ghpv_raw_meta_hdr", sel_id))
                .default_open(true)
                .show(ui, |ui| {
                    cad_prop_grid(ui, ("ghpv_raw_meta_grid", sel_id), |ui| {
                        glossary_prop_row(ui, "原始类型码", part_type_str, ak, &mut hovered_hint);
                        for entry in body.split(" | ").map(str::trim).filter(|s| !s.is_empty()) {
                            if let Some((k, v)) = entry.split_once(':') {
                                glossary_prop_row(ui, k.trim(), v.trim(), ak, &mut hovered_hint);
                            } else {
                                glossary_prop_row(ui, "原始记录", entry, ak, &mut hovered_hint);
                            }
                        }
                    });
                });
            }
        } else if let Some(ap_idx) = app.ui.selected_assembly_idx
            && let Some(ap) = tab.doc.assemblies.get(ap_idx)
        {
            // 装配点快速属性面板
            ap_draft_touched = true;
            let ak = active_hint_key.as_deref();
            let (mut ap_name, mut ap_origin, mut ap_orient) = match &app.ui.inspector_assembly_draft
            {
                Some((tuid, aidx, n, o, ori)) if *tuid == active_tab_uid && *aidx == ap_idx => {
                    (n.clone(), *o, *ori)
                }
                _ => (ap.name.clone(), ap.origin_mm, ap.orientation),
            };
            let mut ap_editing = false;
            let mut ap_commit = false;
            let input_w =
                (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 18.0)
                    .clamp(90.0, 180.0);
            let (main_cnt, att_cnt, total_len_mm, max_di_mm) = summarize_assembly_point(ap);

            cad_prop_grid(ui, ("pv_ap_prop_grid", ap_idx), |ui| {
                glossary_custom_row(
                    ui,
                    "装配点名",
                    PROP_CUSTOM_ROW_H,
                    ak,
                    &mut hovered_hint,
                    |ui, hovered_hint| {
                        let r_name =
                            ui.add(egui::TextEdit::singleline(&mut ap_name).desired_width(input_w));
                        track_field_hover(&r_name, "装配点名", hovered_hint);
                        if r_name.has_focus() {
                            ap_editing = true;
                        }
                        if r_name.lost_focus() {
                            ap_commit = true;
                        }
                    },
                );

                glossary_custom_row(
                    ui,
                    "方位型式",
                    PROP_CUSTOM_ROW_H,
                    ak,
                    &mut hovered_hint,
                    |ui, hovered_hint| {
                        let r_h = ui.selectable_label(ap_orient == Orientation::Horizontal, "卧式");
                        track_field_hover(&r_h, "方位型式", hovered_hint);
                        if r_h.clicked() && ap_orient != Orientation::Horizontal {
                            ap_orient = Orientation::Horizontal;
                            ap_commit = true;
                        }
                        let r_v = ui.selectable_label(ap_orient == Orientation::Vertical, "立式");
                        track_field_hover(&r_v, "方位型式", hovered_hint);
                        if r_v.clicked() && ap_orient != Orientation::Vertical {
                            ap_orient = Orientation::Vertical;
                            ap_commit = true;
                        }
                    },
                );

                for (axis_idx, axis_lbl) in [
                    (0usize, "起始 X (mm)"),
                    (1usize, "起始 Y (mm)"),
                    (2usize, "起始 Z (mm)"),
                ] {
                    glossary_custom_row(
                        ui,
                        axis_lbl,
                        PROP_CUSTOM_ROW_H,
                        ak,
                        &mut hovered_hint,
                        |ui, hovered_hint| {
                            let resp = ui.add(
                                egui::DragValue::new(&mut ap_origin[axis_idx])
                                    .range(-500_000.0..=500_000.0)
                                    .speed(25.0)
                                    .max_decimals(1),
                            );
                            track_field_hover(&resp, axis_lbl, hovered_hint);
                            if resp.dragged() || resp.has_focus() {
                                ap_editing = true;
                            }
                            if resp.drag_stopped()
                                || resp.lost_focus()
                                || (resp.changed() && !resp.dragged() && !resp.has_focus())
                            {
                                ap_commit = true;
                            }
                        },
                    );
                }

                glossary_prop_row(
                    ui,
                    "所含主构件",
                    &format!("{main_cnt} 项"),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "所含附属件",
                    &format!("{att_cnt} 项"),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "装配点轴向总长",
                    &format!("{total_len_mm:.0} mm"),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "最大包络内径",
                    &format!("Φ{max_di_mm:.0} mm"),
                    ak,
                    &mut hovered_hint,
                );
            });

            let normalized_name = if ap_name.trim().is_empty() {
                ap.name.clone()
            } else {
                ap_name.trim().to_string()
            };
            let ap_differs = ap.name != normalized_name
                || ap.orientation != ap_orient
                || (ap.origin_mm[0] - ap_origin[0]).abs() > 1e-4
                || (ap.origin_mm[1] - ap_origin[1]).abs() > 1e-4
                || (ap.origin_mm[2] - ap_origin[2]).abs() > 1e-4;
            if ap_commit && ap_differs {
                ap_update_cmd = Some(EngineCommand::UpdateAssemblyPoint {
                    assembly_index: ap_idx,
                    name: normalized_name,
                    origin_mm: ap_origin,
                    orientation: ap_orient,
                });
            } else if ap_editing {
                ap_draft_next = Some((active_tab_uid, ap_idx, ap_name, ap_origin, ap_orient));
            }
        } else {
            Frame::new()
                .inner_margin(Margin::symmetric(9, 8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("点击左侧元件树（装配点 / 构件 / 子零件）或 3D 模型拾取单体即可查看属性。")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    if ui.small_button("切换到整机参数 →").clicked() {
                        app.ui.prop_subtab = 1;
                    }
                });
        }
    }

    if clear_sub_part {
        app.ui.selected_sub_part = None;
        app.ui.active_field_hint = None;
    }
    if let Some(cmd) = ap_update_cmd {
        if app.can_mutate_geometry("修改装配点属性") {
            app.dispatch_core_command(cmd);
        }
        app.ui.inspector_assembly_draft = None;
    } else if ap_draft_touched {
        app.ui.inspector_assembly_draft = ap_draft_next;
    }

    app.ui.inspector_tube_wt_draft = tube_wt_draft_next;
    if let Some((node_id, name, material, kind)) = quick_att_update
        && app.can_mutate_geometry("修改换热管壁厚")
    {
        app.dispatch_core_command(EngineCommand::UpdateAttachment {
            node_id,
            name,
            material,
            kind,
        });
    }

    // 2. 「整机参数」子页签
    let mut meta_to_dispatch = None;
    let mut meta_draft_next = None;
    let mut meta_draft_touched = false;
    if subtab == 1
        && let Some(tab) = app.engine.current()
    {
        meta_draft_touched = true;
        let ak = active_hint_key.as_deref();
        Frame::new()
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("整机工程参数（可直接修改）")
                            .size(11.0)
                            .family(theme::semibold_family())
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("完整特性表...").clicked() {
                            open_tech_spec = true;
                        }
                    });
                });
            });

        let mut meta = match &app.ui.inspector_meta_draft {
            Some((tuid, draft)) if *tuid == active_tab_uid => draft.clone(),
            _ => tab.doc.meta.clone(),
        };
        let mut meta_editing = false;
        let mut meta_commit = false;
        let s = tab.scene.summary.clone();
        let input_w = (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 18.0)
            .clamp(90.0, 180.0);
        cad_prop_grid(ui, "ghpv_doc_meta_grid", |ui| {
            glossary_custom_row(
                ui,
                "设备位号",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r_tag = ui.add(
                        egui::TextEdit::singleline(&mut meta.equipment_tag).desired_width(input_w),
                    );
                    track_field_hover(&r_tag, "设备位号", hovered_hint);
                    if r_tag.has_focus() {
                        meta_editing = true;
                    }
                    if r_tag.lost_focus() {
                        meta_commit = true;
                    }
                },
            );

            glossary_custom_row(
                ui,
                "设备名称",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r_name = ui.add(
                        egui::TextEdit::singleline(&mut meta.equipment_name).desired_width(input_w),
                    );
                    track_field_hover(&r_name, "设备名称", hovered_hint);
                    if r_name.has_focus() {
                        meta_editing = true;
                    }
                    if r_name.lost_focus() {
                        meta_commit = true;
                    }
                },
            );

            glossary_custom_row(
                ui,
                "建设单位",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r_cli =
                        ui.add(egui::TextEdit::singleline(&mut meta.client).desired_width(input_w));
                    track_field_hover(&r_cli, "建设单位", hovered_hint);
                    if r_cli.has_focus() {
                        meta_editing = true;
                    }
                    if r_cli.lost_focus() {
                        meta_commit = true;
                    }
                },
            );

            glossary_prop_row(ui, "设计规范", &meta.design_code, ak, &mut hovered_hint);

            glossary_custom_row(
                ui,
                "壳/管压力(MPa)",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.design_pressure_a_mpa)
                            .range(-0.1..=40.0)
                            .speed(0.05),
                    );
                    track_field_hover(&r1, "壳/管压力(MPa)", hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.design_pressure_b_mpa)
                            .range(-0.1..=40.0)
                            .speed(0.05),
                    );
                    track_field_hover(&r2, "壳/管压力(MPa)", hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                },
            );

            glossary_custom_row(
                ui,
                "壳/管温度(℃)",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.design_temp_a_c)
                            .range(-196.0..=650.0)
                            .speed(2.0),
                    );
                    track_field_hover(&r1, "壳/管温度(℃)", hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.design_temp_b_c)
                            .range(-196.0..=650.0)
                            .speed(2.0),
                    );
                    track_field_hover(&r2, "壳/管温度(℃)", hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                },
            );

            glossary_custom_row(
                ui,
                "腐蚀裕量(mm)",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.corr_allow_a_mm)
                            .range(0.0..=12.0)
                            .speed(0.5),
                    );
                    track_field_hover(&r1, "腐蚀裕量(mm)", hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.corr_allow_b_mm)
                            .range(0.0..=12.0)
                            .speed(0.5),
                    );
                    track_field_hover(&r2, "腐蚀裕量(mm)", hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                },
            );

            glossary_custom_row(
                ui,
                "工作介质",
                PROP_CUSTOM_ROW_H,
                ak,
                &mut hovered_hint,
                |ui, hovered_hint| {
                    let r_med =
                        ui.add(egui::TextEdit::singleline(&mut meta.medium).desired_width(input_w));
                    track_field_hover(&r_med, "工作介质", hovered_hint);
                    if r_med.has_focus() {
                        meta_editing = true;
                    }
                    if r_med.lost_focus() {
                        meta_commit = true;
                    }
                },
            );

            glossary_prop_row(
                ui,
                "金属总净重",
                &format!("{:.1} kg", s.dry_weight_kg),
                ak,
                &mut hovered_hint,
            );
            glossary_prop_row(
                ui,
                "操作总重",
                &format!("{:.1} kg", s.operating_weight_kg),
                ak,
                &mut hovered_hint,
            );
            glossary_prop_row(
                ui,
                "充水试压重",
                &format!("{:.1} kg", s.hydro_test_weight_kg),
                ak,
                &mut hovered_hint,
            );
            glossary_prop_row(
                ui,
                "总内容积",
                &format!("{:.3} m³", s.total_internal_vol_m3),
                ak,
                &mut hovered_hint,
            );
            glossary_prop_row(
                ui,
                "整机重心 XYZ",
                &format!(
                    "({:.0}, {:.0}, {:.0}) mm",
                    s.cg_world_mm[0], s.cg_world_mm[1], s.cg_world_mm[2]
                ),
                ak,
                &mut hovered_hint,
            );
        });

        let meta_actually_differs = {
            let cur = &tab.doc.meta;
            cur.equipment_tag != meta.equipment_tag
                || cur.equipment_name != meta.equipment_name
                || cur.client != meta.client
                || cur.medium != meta.medium
                || (cur.design_pressure_a_mpa - meta.design_pressure_a_mpa).abs() > 1e-6
                || (cur.design_pressure_b_mpa - meta.design_pressure_b_mpa).abs() > 1e-6
                || (cur.design_temp_a_c - meta.design_temp_a_c).abs() > 1e-6
                || (cur.design_temp_b_c - meta.design_temp_b_c).abs() > 1e-6
                || (cur.corr_allow_a_mm - meta.corr_allow_a_mm).abs() > 1e-6
                || (cur.corr_allow_b_mm - meta.corr_allow_b_mm).abs() > 1e-6
        };
        if meta_commit && meta_actually_differs {
            meta_to_dispatch = Some(meta);
        } else if meta_editing {
            meta_draft_next = Some((active_tab_uid, meta));
        }
    }
    if let Some(meta) = meta_to_dispatch {
        if app.can_mutate_geometry("修改整机工程参数") {
            app.dispatch_core_command(EngineCommand::UpdateProjectMeta { meta });
        }
        app.ui.inspector_meta_draft = None;
    } else if meta_draft_touched {
        app.ui.inspector_meta_draft = meta_draft_next;
    }

    // 3. 「附加/用户」子页签（工程附加参数 + 用户自定义数据 + GHPV 来源溯源）
    if subtab == 2 {
        super::extra_params_tab::render_extra_user_tab(
            app,
            ui,
            active_hint_key.as_deref(),
            &mut hovered_hint,
        );
    }

    // 4. 「DRC 门禁」子页签
    let mut focus_drc_node: Option<NodeId> = None;
    let mut fix_drc_cmd: Option<EngineCommand> = None;
    let cached_drc = (subtab == 3).then(|| app.cached_drc_issues());
    if let Some((err_cnt, issues)) = cached_drc
        && let Some(tab) = app.engine.current()
    {
        Frame::new()
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                let warn_cnt = issues
                    .iter()
                    .filter(|i| i.severity == IssueSeverity::Warning)
                    .count();
                if issues.is_empty() {
                    Frame::new()
                        .fill(Color32::from_rgb(238, 250, 242))
                        .stroke(Stroke::new(0.8, theme::WORKSHOP_GREEN))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new("✓ 实时 DRC 制造门禁：0 错误 / 0 告警")
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::from_rgb(16, 122, 54)),
                            );
                        });
                } else {
                    let hdr_col = if err_cnt > 0 {
                        Color32::from_rgb(198, 42, 42)
                    } else {
                        Color32::from_rgb(186, 102, 16)
                    };
                    egui::CollapsingHeader::new(
                        RichText::new(format!(
                            "⚠ 实时 DRC 制造门禁：{err_cnt} 错误 / {warn_cnt} 告警"
                        ))
                        .size(11.5)
                        .strong()
                        .color(hdr_col),
                    )
                    .id_salt("inspector_drc_gates_hdr")
                    .default_open(false)
                    .show(ui, |ui| {
                        let show_all_id = ui.scope_id().with("pv_drc_show_all");
                        let show_all = ui
                            .ctx()
                            .data_mut(|d| d.get_temp::<bool>(show_all_id))
                            .unwrap_or(false);
                        let visible_cnt = if show_all {
                            issues.len()
                        } else {
                            issues.len().min(DRC_INITIAL_VISIBLE)
                        };
                        ScrollArea::vertical()
                            .id_salt("inspector_drc_issues_scroll")
                            .max_height(DRC_LIST_MAX_H)
                            .auto_shrink([false, true])
                            .show_rows(ui, DRC_ROW_H, visible_cnt, |ui, range| {
                                for idx in range {
                                    render_drc_issue_row(
                                        ui,
                                        &issues[idx],
                                        &tab.doc,
                                        &mut focus_drc_node,
                                        &mut fix_drc_cmd,
                                        &mut open_edit,
                                    );
                                }
                            });
                        if issues.len() > DRC_INITIAL_VISIBLE {
                            let label = if show_all {
                                format!("仅显示前 {DRC_INITIAL_VISIBLE} 条")
                            } else {
                                format!("显示全部 {} 条", issues.len())
                            };
                            if ui.small_button(label).clicked() {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(show_all_id, !show_all);
                                });
                            }
                        }
                    });
                }
            });
    }

    if let Some(hint) = hovered_hint {
        app.ui.active_field_hint = Some(hint);
    }

    if let Some(nid) = focus_drc_node {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(nid);
        }
        app.ui.selected_sub_part = None;
        app.ui.selected_assembly_idx = None;
        app.engine.fit_selected_node();
    }
    if let Some(cmd) = fix_drc_cmd {
        app.dispatch_core_command(cmd);
    }

    if open_edit {
        app.open_edit_dialog_for_selected();
    } else if open_tech_spec {
        app.open_tech_spec_dialog();
    }
}

/// 绘制单条定高 DRC 问题行：标题/摘要各一行（悬浮看全文）+ 一键定位/修复按钮。
///
/// 固定高度以配合 [`ScrollArea::show_rows`] 行虚拟化，长列表只布局可视行；
/// 定位、编辑与一键修复的交互语义与旧卡片布局保持一致。
fn render_drc_issue_row(
    ui: &mut Ui,
    issue: &ValidationIssue,
    doc: &PvDocument,
    focus_drc_node: &mut Option<NodeId>,
    fix_drc_cmd: &mut Option<EngineCommand>,
    open_edit: &mut bool,
) {
    let (bg, border, col) = match issue.severity {
        IssueSeverity::Error => (
            Color32::from_rgb(255, 242, 242),
            Color32::from_rgb(220, 120, 120),
            Color32::from_rgb(192, 36, 36),
        ),
        IssueSeverity::Warning => (
            Color32::from_rgb(255, 249, 236),
            Color32::from_rgb(226, 174, 86),
            Color32::from_rgb(168, 92, 12),
        ),
        IssueSeverity::Info => (
            theme::SURFACE_TOP,
            theme::BORDER_LIGHT,
            theme::TEXT_SECONDARY,
        ),
    };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), DRC_ROW_H),
        egui::Sense::hover(),
    );
    let card_rect = rect.shrink2(egui::vec2(0.0, 2.0));
    ui.painter().rect(
        card_rect,
        CornerRadius::same(4),
        bg,
        Stroke::new(0.8, border),
        egui::StrokeKind::Inside,
    );

    let mut row_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(card_rect.shrink2(egui::vec2(6.0, 4.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    row_ui.set_clip_rect(card_rect.shrink(1.0));
    row_ui.spacing_mut().item_spacing.y = 2.0;

    let matched_id = find_issue_node_id(doc, &issue.component_tag, issue.node_id);
    let drc3_fix = if issue.title.contains("[DRC-3]")
        && let Some(nid) = matched_id
        && let Some(att) = doc.find_attachment(nid)
        && let AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_spec,
        } = &att.kind
    {
        let rec = parse_recommended_projection_mm(&issue.message).unwrap_or_else(|| {
            let parent_r_out = find_parent_outer_radius(doc, nid).unwrap_or(500.0);
            parent_r_out + pv_engine::recommend_nozzle_projection_mm(*dn_mm, *pn_mpa, 0.0)
        });
        Some((
            nid,
            att.name.clone(),
            att.material.clone(),
            AttachmentKind::Nozzle {
                dn_mm: *dn_mm,
                projection_mm: rec.max(*projection_mm),
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
                flange_spec: flange_spec.clone(),
            },
        ))
    } else {
        None
    };
    let drc_coil_fix = if issue.title.contains("[DRC-COIL]")
        && let Some(nid) = matched_id
        && let Some(suggested_axial) = parse_suggested_coil_axial_mm(&issue.message)
        && let Some(att) = doc.find_attachment(nid)
        && let AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } = &att.kind
    {
        Some((
            nid,
            att.name.clone(),
            att.material.clone(),
            AttachmentKind::Nozzle {
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: suggested_axial,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
                flange_spec: flange_spec.clone(),
            },
        ))
    } else {
        None
    };

    let title = format!("[{}] {}", issue.component_tag, issue.title);
    row_ui
        .add(egui::Label::new(RichText::new(&title).size(11.0).strong().color(col)).truncate())
        .on_hover_text(&title);
    row_ui
        .add(
            egui::Label::new(
                RichText::new(&issue.message)
                    .size(10.3)
                    .color(theme::TEXT_SECONDARY),
            )
            .truncate(),
        )
        .on_hover_text(&issue.message);

    if matched_id.is_some() || drc3_fix.is_some() || drc_coil_fix.is_some() {
        row_ui.horizontal(|ui| {
            if let Some(nid) = matched_id
                && ui
                    .small_button("定位")
                    .on_hover_text("在元件树和 3D 视口中选中该构件")
                    .clicked()
            {
                *focus_drc_node = Some(nid);
            }
            if let Some(nid) = matched_id
                && ui
                    .small_button("编辑")
                    .on_hover_text("选中该构件并直接打开其参数弹窗修改")
                    .clicked()
            {
                *focus_drc_node = Some(nid);
                *open_edit = true;
            }
            if let Some((nid, name, material, kind)) = drc3_fix
                && ui
                    .small_button("一键修复外伸")
                    .on_hover_text("按建议值更新管口外伸高度")
                    .clicked()
            {
                *focus_drc_node = Some(nid);
                *fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                    node_id: nid,
                    name,
                    material,
                    kind,
                });
            }
            if let Some((nid, name, material, kind)) = drc_coil_fix
                && ui
                    .small_button("一键避让盘管")
                    .on_hover_text("将管口轴向偏移移至相邻盘管正中避让位")
                    .clicked()
            {
                *focus_drc_node = Some(nid);
                *fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                    node_id: nid,
                    name,
                    material,
                    kind,
                });
            }
        });
    }
}

fn find_issue_node_id(
    doc: &PvDocument,
    component_tag: &str,
    node_id: Option<NodeId>,
) -> Option<NodeId> {
    // 优先使用校验器直接给出的节点 ID，彻底避开中文名字符串前缀/分隔符反查
    if let Some(id) = node_id {
        return Some(id);
    }
    let raw = component_tag
        .strip_prefix("管口 ")
        .unwrap_or(component_tag)
        .trim();
    let first = raw
        .split(" / ")
        .next()
        .and_then(|s| s.split(" ↔ ").next())
        .map(str::trim)
        .unwrap_or(raw);
    if first.is_empty() {
        return None;
    }
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.name == first {
                return Some(mc.id);
            }
            for att in &mc.attachments {
                if att.name == first {
                    return Some(att.id);
                }
            }
        }
    }
    None
}

fn find_parent_outer_radius(doc: &PvDocument, att_id: NodeId) -> Option<f64> {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.attachments.iter().any(|a| a.id == att_id) {
                let thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::Skirt { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. } => thickness_mm,
                    _ => 0.0,
                };
                return Some(mc.kind.end_diameter_mm() * 0.5 + thk);
            }
        }
    }
    None
}

fn parse_recommended_projection_mm(msg: &str) -> Option<f64> {
    let idx = msg.find('≥')?;
    let rest = &msg[idx + '≥'.len_utf8()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v > 0.0)
}

fn render_main_extra_meta_rows(
    ui: &mut PropGridUi<'_>,
    extra: &MainPartExtraMeta,
    active_hint_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    if !extra.head_type.trim().is_empty() {
        glossary_prop_row(
            ui,
            "封头型式",
            &extra.head_type,
            active_hint_key,
            hovered_hint,
        );
    }
    if !extra.forming_method.trim().is_empty() {
        glossary_prop_row(
            ui,
            "封头成形方法",
            &extra.forming_method,
            active_hint_key,
            hovered_hint,
        );
    }
    if extra.thinning_pct > 0.0 {
        glossary_prop_row(
            ui,
            "投料减薄率",
            &format!("{:.1}%", extra.thinning_pct),
            active_hint_key,
            hovered_hint,
        );
    }
    if !extra.shell_kind.trim().is_empty() {
        glossary_prop_row(
            ui,
            "筒体类型",
            &extra.shell_kind,
            active_hint_key,
            hovered_hint,
        );
    }
    if let (Some(l1), Some(d1)) = (
        extra.cyl_trim_start_len_mm.filter(|v| *v > 0.0),
        extra.cyl_trim_start_thk_mm.filter(|v| *v > 0.0),
    ) {
        glossary_prop_row(
            ui,
            "始端削边 (L1 / δ1)",
            &format!("L1={l1:.0} mm / δ1={d1:.1} mm"),
            active_hint_key,
            hovered_hint,
        );
    }
    if let (Some(l2), Some(d2)) = (
        extra.cyl_trim_end_len_mm.filter(|v| *v > 0.0),
        extra.cyl_trim_end_thk_mm.filter(|v| *v > 0.0),
    ) {
        glossary_prop_row(
            ui,
            "末端削边 (L2 / δ2)",
            &format!("L2={l2:.0} mm / δ2={d2:.1} mm"),
            active_hint_key,
            hovered_hint,
        );
    }
    if !extra.cone_kind.trim().is_empty() {
        glossary_prop_row(
            ui,
            "锥壳型式",
            &extra.cone_kind,
            active_hint_key,
            hovered_hint,
        );
    }
    if extra.cone_r1_mm > 0.0 || extra.cone_r2_mm > 0.0 {
        glossary_prop_row(
            ui,
            "折边半径 r1 / r2",
            &format!("{:.0} / {:.0} mm", extra.cone_r1_mm, extra.cone_r2_mm),
            active_hint_key,
            hovered_hint,
        );
    }
    let cone_h1 = extra.cone_h1_mm.unwrap_or(0.0);
    let cone_h2 = extra.cone_h2_mm.unwrap_or(0.0);
    if cone_h1 > 0.0 || cone_h2 > 0.0 {
        glossary_prop_row(
            ui,
            "直边高度 h1 / h2",
            &format!("{cone_h1:.0} / {cone_h2:.0} mm"),
            active_hint_key,
            hovered_hint,
        );
    }
    if let Some(az) = extra.cone_eccentric_azimuth_deg
        && (extra.cone_kind.contains("偏心") || az.abs() > 0.0)
    {
        glossary_prop_row(
            ui,
            "偏心方位角",
            &format!("{az:.0}°"),
            active_hint_key,
            hovered_hint,
        );
    }
    if extra.cone_flipped.unwrap_or(false) {
        glossary_prop_row(
            ui,
            "锥壳朝向",
            "上下翻转（大/小端对调）",
            active_hint_key,
            hovered_hint,
        );
    }
    if !extra.flange_type_label.trim().is_empty() || !extra.flange_standard.trim().is_empty() {
        glossary_prop_row(
            ui,
            "法兰标准与型式",
            format!(
                "{} {}",
                extra.flange_standard.trim(),
                extra.flange_type_label.trim()
            )
            .trim(),
            active_hint_key,
            hovered_hint,
        );
    }
    if extra.flange_bcd_mm > 0.0 || !extra.flange_bolt_spec.trim().is_empty() {
        glossary_prop_row(
            ui,
            "螺栓孔中心圆 BCD",
            &format!(
                "BCD={:.0} mm  {}",
                extra.flange_bcd_mm,
                extra.flange_bolt_spec.trim()
            ),
            active_hint_key,
            hovered_hint,
        );
    }
    if extra.flange_ring_thickness_mm.is_some_and(|v| v > 0.0)
        || extra.flange_neck_height_h2_mm.is_some_and(|v| v > 0.0)
        || extra.flange_straight_height_h1_mm.is_some_and(|v| v > 0.0)
    {
        glossary_prop_row(
            ui,
            "法兰细部 (δ/h2/h1/R)",
            &format!(
                "δ={:.0} / h2={:.0} / h1={:.0} / R={:.0} mm",
                extra.flange_ring_thickness_mm.unwrap_or(0.0),
                extra.flange_neck_height_h2_mm.unwrap_or(0.0),
                extra.flange_straight_height_h1_mm.unwrap_or(0.0),
                extra.flange_fillet_r_mm.unwrap_or(0.0),
            ),
            active_hint_key,
            hovered_hint,
        );
    }
    if let Some(fd) = extra.flange_facing_d_mm.filter(|v| *v > 0.0) {
        glossary_prop_row(
            ui,
            "密封面细部 (d/f1/f2/f3)",
            &format!(
                "d={fd:.0} / f1={:.1} / f2={:.1} / f3={:.1} mm",
                extra.flange_facing_f1_mm.unwrap_or(0.0),
                extra.flange_facing_f2_mm.unwrap_or(0.0),
                extra.flange_facing_f3_mm.unwrap_or(0.0),
            ),
            active_hint_key,
            hovered_hint,
        );
    }
    if let Some(stud_l) = extra.flange_stud_length_mm.filter(|v| *v > 0.0) {
        glossary_prop_row(
            ui,
            "螺柱标准长度 L",
            &format!("{stud_l:.0} mm"),
            active_hint_key,
            hovered_hint,
        );
    }
}

fn parse_suggested_coil_axial_mm(msg: &str) -> Option<f64> {
    let key = "调整至 L=";
    let idx = msg.find(key)?;
    let rest = &msg[idx + key.len()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v >= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drc_parsers_extract_coil_axial_and_projection_values() {
        let coil_msg =
            "管口 N1 (θ=180°) 与外半管盘管干涉，建议将轴向偏移调整至 L=1125.5mm 避开盘管";
        assert_eq!(parse_suggested_coil_axial_mm(coil_msg), Some(1125.5));
        assert_eq!(parse_suggested_coil_axial_mm("调整至 L=0mm"), Some(0.0));
        assert_eq!(parse_suggested_coil_axial_mm("无建议位"), None);

        let drc3_msg = "接管外伸不足，按 SEC-15 建议外伸 ≥285mm";
        assert_eq!(parse_recommended_projection_mm(drc3_msg), Some(285.0));
        assert_eq!(parse_recommended_projection_mm("外伸不足"), None);
    }

    #[test]
    fn find_issue_node_id_resolves_single_slash_and_coil_tags() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let (nozzle_id, nozzle_name) = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .find(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            .map(|a| (a.id, a.name.clone()))
            .ok_or("preset should contain at least one nozzle")?;

        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name}"), None),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} / 鞍座1"), None),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} ↔ 半管盘管1"), None),
            Some(nozzle_id)
        );
        assert_eq!(find_issue_node_id(&doc, "不存在的构件", None), None);
        // 校验器直接给出 node_id 时，即使名称含分隔符/被用户改名也能精确定位
        assert_eq!(
            find_issue_node_id(&doc, "任意改名 / 含分隔符 ↔ 与前缀", Some(nozzle_id)),
            Some(nozzle_id)
        );
        Ok(())
    }

    #[test]
    fn summarize_assembly_point_computes_counts_length_and_max_diameter() -> Result<(), &'static str>
    {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let ap = doc
            .assemblies
            .first()
            .ok_or("preset should have at least one assembly point")?;
        let (main_cnt, att_cnt, total_len, max_di) = summarize_assembly_point(ap);
        assert!(main_cnt > 0, "主构件数应大于 0");
        assert!(att_cnt > 0, "附属件数应大于 0");
        assert!(total_len > 1000.0, "轴向总长应大于 1000 mm");
        assert!(max_di >= 600.0, "最大包络内径应不小于 600 mm");
        Ok(())
    }

    #[test]
    fn clamped_key_col_clamps_ratio_and_falls_back_on_non_finite() {
        // 默认比例 0.24 × 1020 ≈ 244.8
        let default_w = clamped_key_col(KEY_COL_DEFAULT_RATIO, 1020.0);
        assert!(
            (default_w - 244.8).abs() < 0.5,
            "默认左列宽应约 244.8px，实际 {default_w}"
        );
        // 极小比例 → 下限 80px
        assert!(
            (clamped_key_col(0.001, 1020.0) - 80.0).abs() < 0.001,
            "极小比例应钳到下限 80px"
        );
        // 过大比例 → 不超过 0.45 × base_w
        let big = clamped_key_col(0.9, 1020.0);
        assert!(
            (80.0..=1020.0 * KEY_COL_MAX_RATIO + 0.001).contains(&big),
            "过大比例应钳到 {:+.1} 以内，实际 {big}",
            1020.0 * KEY_COL_MAX_RATIO
        );
        // NaN 比例 → 回落默认比例 0.24 口径
        let nan = clamped_key_col(f32::NAN, 1020.0);
        assert!(
            (nan - default_w).abs() < 0.001,
            "非有限比例应回落默认口径，实际 {nan}"
        );
        // 非有限基准宽 → 回落 102px 兜底
        let bad_base = clamped_key_col(0.5, f32::NAN);
        assert!(
            (bad_base - 102.0).abs() < 0.001,
            "非有限基准宽应回落 102px 兜底，实际 {bad_base}"
        );
        // 窄面板：下限 80px 与 0.45×base 竞争时保 80px（与原 KEY_COL_W.min 口径一致）
        assert!(
            (clamped_key_col(0.24, 150.0) - 80.0).abs() < 0.001,
            "窄面板下左列宽应保住 80px 下限"
        );
    }

    #[test]
    fn key_col_width_roundtrips_through_persisted_context() {
        let ctx = egui::Context::default();
        // 首读：无 persisted 记录时应为默认比例 0.24 口径
        let first = key_col_width(1020.0, &ctx);
        let expected_default = clamped_key_col(KEY_COL_DEFAULT_RATIO, 1020.0);
        assert!(
            (first - expected_default).abs() < 0.001,
            "首读应为默认比例口径 {expected_default}，实际 {first}"
        );
        // 模拟拖拽侧写入 persisted（若错误地只写 temp，此读数不会变化）
        ctx.data_mut(|d| {
            d.insert_persisted(egui::Id::NULL.with("pv_prop_key_col_ratio"), 0.5_f32);
        });
        let second = key_col_width(1020.0, &ctx);
        let expected_dragged = clamped_key_col(0.5, 1020.0);
        assert!(
            (second - expected_dragged).abs() < 0.001,
            "写入 persisted 后再读应为 {expected_dragged}，实际 {second}"
        );
    }

    #[test]
    fn prop_grid_rows_uses_local_counter_and_cached_key_ratio() {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| {
            d.insert_persisted(egui::Id::NULL.with("pv_prop_key_col_ratio"), 0.5_f32);
        });
        let rows = PropGridRows::new(&ctx);
        // 行号由表内局部计数器递增，不再依赖 ctx.data
        assert_eq!(rows.next_row_index(), 0);
        assert_eq!(rows.next_row_index(), 1);
        assert_eq!(rows.next_row_index(), 2);
        // 列宽比例在建表时只读取一次，行级计算为纯函数
        let expected = clamped_key_col(0.5, 1020.0);
        assert!(
            (rows.key_col_width(1020.0) - expected).abs() < 0.001,
            "表内缓存列宽应为 {expected}，实际 {}",
            rows.key_col_width(1020.0)
        );
    }
}
