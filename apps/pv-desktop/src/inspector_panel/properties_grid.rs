//! 属性面板网格原语与释义行控件（列宽/网格框架/属性行/悬停释义，自 properties.rs 拆出）

use super::{KEY_COL_DEFAULT_RATIO, KEY_COL_MAX_RATIO};
use crate::inspector_panel::field_glossary::lookup_field_meaning;
use egui::{Color32, RichText, Stroke, Ui};
use pv_ui_kit::theme;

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
pub fn clamped_key_col(ratio: f32, base_w: f32) -> f32 {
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
pub fn key_col_width(base_w: f32, ctx: &egui::Context) -> f32 {
    let ratio = ctx
        .data_mut(|d| d.get_persisted::<f32>(key_col_ratio_id()))
        .unwrap_or(KEY_COL_DEFAULT_RATIO);
    clamped_key_col(ratio, base_w)
}

/// 属性表左缘 6px 纵向拖拽命中带：横向拖动实时调整左列宽度比例（会话内记忆）。
///
/// 以 `ui.interact` 覆盖式命中（不占用流式布局，参照主窗口面板分隔手柄写法），
/// 默认融入网格线色、悬停加粗、拖拽高亮主题蓝。
pub fn key_col_drag_strip(ui: &mut Ui, ctx: &egui::Context) {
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
pub const PROP_CUSTOM_ROW_H: f32 = 23.0;

/// 单个属性表的行级上下文：左列宽度比例每表只读一次，行号用局部计数器维护，
/// 避免原来每行两次 `ctx.data_mut` 的全局状态查找（属性表是 UI 热路径）。
pub struct PropGridRows {
    row_idx: std::cell::Cell<usize>,
    key_col_ratio: f32,
}

impl PropGridRows {
    pub fn new(ctx: &egui::Context) -> Self {
        let key_col_ratio = ctx
            .data_mut(|d| d.get_persisted::<f32>(key_col_ratio_id()))
            .unwrap_or(KEY_COL_DEFAULT_RATIO);
        Self {
            row_idx: std::cell::Cell::new(0),
            key_col_ratio,
        }
    }

    pub fn next_row_index(&self) -> usize {
        let idx = self.row_idx.get();
        self.row_idx.set(idx + 1);
        idx
    }

    pub fn key_col_width(&self, base_w: f32) -> f32 {
        clamped_key_col(self.key_col_ratio, base_w)
    }
}

/// 属性表行级 UI 包装：`Deref` 到 egui `Ui`，同时携带本表的行号与列宽上下文，
/// 使既有行渲染代码无需逐行访问 `Context`。
pub struct PropGridUi<'a> {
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
pub fn cad_prop_grid(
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
pub fn glossary_prop_row(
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
pub fn glossary_custom_row(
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
pub fn track_field_hover(
    resp: &egui::Response,
    key: &str,
    hovered_hint: &mut Option<(String, String)>,
) {
    if resp.hovered() || resp.has_focus() {
        let meaning = lookup_field_meaning(key);
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}
