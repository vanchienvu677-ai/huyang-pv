//! 无暗幕轻悬浮参数弹窗、实时 3D 预览与弹窗几何钳位共享纯逻辑（票 4 泳道 T4-B）
//!
//! - 轻悬浮弹窗默认停靠 3D 视口侧边（为右栏检查器留位），按弹窗类型会话级记忆位置；
//! - 元件参数弹窗「新建 / 编辑」双态实时预览的 80ms 防抖判定；
//! - 弹窗宽高按屏幕安全钳位与正文滚动区高度比例（表驱动骨架弹窗共用）；
//! - 配合 `PvEngine::begin_undo_transaction` 实现「取消回滚零 Undo 污染、确定只记 1 步 Undo」。

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_ui_kit::theme;

use super::{exact_gb150_material, infer_material_delivery_condition};

/// 实时 3D 预览参数稳定窗（ms）：拖拽/连续输入期间不逐帧派发引擎命令
pub const LIVE_PREVIEW_DEBOUNCE_MS: u64 = 80;

/// 参数键抖动或指针拖拽中不派发实时预览命令，交互结束且键稳定超过防抖窗才提交
#[must_use]
pub fn live_preview_can_dispatch(pointer_down: bool, key_stable_ms: u64) -> bool {
    !pointer_down && key_stable_ms >= LIVE_PREVIEW_DEBOUNCE_MS
}

/// 实时 3D 预览防抖状态机（按弹窗缓存键存放于 `Context` 临时存储）
#[derive(Debug, Clone)]
pub struct LivePreviewDebounce {
    /// 待派发的参数签名（调参过程中只记录最新值）
    pending_hash: Option<u64>,
    /// 待派发签名首次出现的时间戳（ms）
    pending_since_ms: u64,
    /// 上一次成功派发的参数签名（相同签名不重复派发）
    last_dispatched: Option<u64>,
}

impl LivePreviewDebounce {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            pending_hash: None,
            pending_since_ms: 0,
            last_dispatched: None,
        }
    }

    /// 记录最新参数签名；返回 `true` 表示本轮调参产生了新待派发值
    pub fn note_params(&mut self, params_hash: u64, now_ms: u64) -> bool {
        if self.last_dispatched == Some(params_hash) {
            // 与上次已派发值一致（如弹窗重开回显），无需再派发
            self.pending_hash = None;
            return false;
        }
        if self.pending_hash == Some(params_hash) {
            return false;
        }
        self.pending_hash = Some(params_hash);
        self.pending_since_ms = now_ms;
        true
    }

    /// 防抖窗到期且指针已释放时取出待派发签名；否则返回 `None` 并请求按剩余等待时间重绘
    pub fn take_due(
        &mut self,
        ctx: &egui::Context,
        now_ms: u64,
        pointer_down: bool,
    ) -> Option<u64> {
        let hash = self.pending_hash?;
        let stable_ms = now_ms.saturating_sub(self.pending_since_ms);
        if live_preview_can_dispatch(pointer_down, stable_ms) {
            self.pending_hash = None;
            self.last_dispatched = Some(hash);
            Some(hash)
        } else {
            let wait_ms = LIVE_PREVIEW_DEBOUNCE_MS.saturating_sub(stable_ms).max(16);
            ctx.request_repaint_after(std::time::Duration::from_millis(wait_ms));
            None
        }
    }
}

impl Default for LivePreviewDebounce {
    fn default() -> Self {
        Self::new()
    }
}

/// 轻悬浮弹窗为窗口右栏（检查器面板）预留的停靠让位宽度（px）
pub const FLOATING_DOCK_RIGHT_RESERVE: f32 = 300.0;
/// 轻悬浮弹窗与屏幕边缘的最小间距（px）
pub const FLOATING_DOCK_MARGIN: f32 = 12.0;

/// 轻悬浮弹窗默认停靠位置：贴 3D 视口右缘（让位右栏面板），垂直居中
#[must_use]
pub fn floating_dock_default_pos(screen: egui::Rect, size: [f32; 2]) -> egui::Pos2 {
    let x = (screen.right() - size[0] - FLOATING_DOCK_RIGHT_RESERVE - FLOATING_DOCK_MARGIN)
        .max(screen.left() + FLOATING_DOCK_MARGIN);
    let y = screen.top() + ((screen.height() - size[1]) * 0.5).max(FLOATING_DOCK_MARGIN);
    egui::pos2(x, y)
}

/// 轻悬浮弹窗位置钳位：整体保持在屏幕可见范围内（至少保留标题栏可抓取）
#[must_use]
pub fn floating_pos_clamped(pos: egui::Pos2, size: [f32; 2], screen: egui::Rect) -> egui::Pos2 {
    let min_x = screen.left() - size[0] + 80.0;
    let max_x = (screen.right() - 80.0).max(min_x);
    egui::pos2(
        pos.x.clamp(min_x, max_x),
        pos.y
            .clamp(screen.top(), (screen.bottom() - 44.0).max(screen.top())),
    )
}

/// 轻悬浮弹窗尺寸钳位：不小于最小可用尺寸，不大于屏幕可用范围
#[must_use]
pub fn floating_size_clamped(size: egui::Vec2, screen: egui::Rect) -> egui::Vec2 {
    egui::Vec2::new(
        size.x.clamp(
            320.0,
            (screen.width() - 2.0 * FLOATING_DOCK_MARGIN).max(320.0),
        ),
        size.y.clamp(
            180.0,
            (screen.height() - 2.0 * FLOATING_DOCK_MARGIN).max(180.0),
        ),
    )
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

/// 「左表单 + 右示意图」弹窗左栏宽度下限（px）：窄屏 / 窄弹窗时为右侧示意图让位
const GH_FORM_LEFT_COL_MIN_W: f32 = 300.0;
/// 「左表单 + 右示意图」弹窗左栏宽度上限（px）：弹窗拉宽后余量留给自适应示意图
const GH_FORM_LEFT_COL_MAX_W: f32 = 520.0;
/// 右侧示意图的预留宽度（px）：须覆盖「右栏宽 + 列间距 + 弹窗内边距」。预留不足时
/// 左栏 = 可用宽 − 预留 仍比「左栏内容 + 右栏足迹」窄，窗口被内容顶宽后左栏跟着变宽，
/// 每帧比可用宽再多出约 1px，形成逐帧正反馈，直到左栏顶到 520 上限，窗口停在
/// 「520 + 右栏 + 26」的稳态（实测锥壳 786 / 椭圆封头·筒体 855 即由此而来）。
/// 取 340 覆盖现有右栏最大 310：720 规格宽下左栏稳定得 360px，平衡点不再超出规格
const GH_FORM_DIAGRAM_RESERVE_W: f32 = 340.0;

/// 「左表单 + 右示意图」弹窗左栏宽度：随弹窗内容宽度弹性伸缩，钳位 `[300, 520]`。
///
/// 取代写死的 `set_width(375 / 380)`：默认弹窗宽度下与原设计一致；弹窗被拉宽时左栏
/// 随之增宽（上限 520px，余量交给自适应示意图）；窄屏或弹窗被收窄时收缩到 300px 下限，
/// 为右侧示意图让出空间，不再把示意图裁切出弹窗。自 `dialog_helpers/mod.rs` 原地搬入。
#[must_use]
pub fn gh_form_left_column_width(available_w: f32) -> f32 {
    let available_w = if available_w.is_finite() {
        available_w
    } else {
        0.0
    };
    (available_w - GH_FORM_DIAGRAM_RESERVE_W).clamp(GH_FORM_LEFT_COL_MIN_W, GH_FORM_LEFT_COL_MAX_W)
}

/// 渲染材料标准号、交货状态及设计温度力学性能联动卡片（对标高惠 PV 材料联动）。
///
/// 固定语义分行：标准 / 规格与交货 / 力学值 / 偏差与温度，各行在 357px 左栏内单行
/// 放下，不再随栏宽随机折行。自 `dialog_helpers/mod.rs` 原地搬入。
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
                RichText::new(q.standard_full.clone())
                    .size(10.5)
                    .color(theme::ACCENT_DARK),
            );
            ui.label(
                RichText::new(format!("{}  |  交货状态: {cond}", q.thickness_range_label))
                    .size(10.5)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(format!(
                    "[σ]20≈{:.0} → [σ]t={:.1} MPa  |  Et={:.0} GPa",
                    q.sigma_20_mpa,
                    q.sigma_t_mpa,
                    q.elastic_modulus_mpa / 1000.0,
                ))
                .size(10.5)
                .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new(format!(
                    "负偏差 C1={:.2} mm  |  Tmax≤{:.0}℃",
                    q.mill_tolerance_mm, q.max_temp_c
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

/// 「主控件 + 快选」两段式布局的快选行：固定 4px 间距整行流式折行。
///
/// 左栏收窄后主控件与快选挤一行必然折行且断点随内容宽度漂移（快选末枚孤行悬在
/// 任意位置）；调用方把主控件独立成行后，快选用本行承接，折行断点与左对齐位置
/// 从此固定（配 `ui.vertical` 使用）。
pub fn gh_quick_picks_row(ui: &mut Ui, quick: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        quick(ui);
    });
}

/// 读取指定「轻悬浮参数弹窗」最近一次实际尺寸（会话级记忆），供无头测试断言窗口宽度。
///
/// 键与 `cad_floating_param_dialog` 的会话级尺寸记忆一致；该弹窗本次会话尚未显示过
/// （或显示时未产出窗口响应）时返回 `None`。
#[cfg(test)]
#[must_use]
pub fn floating_last_size(ctx: &egui::Context, kind: &str) -> Option<egui::Vec2> {
    let win_id = egui::Id::NULL.with(("pv_floating_param_win", kind));
    ctx.data(|d| d.get_temp::<egui::Vec2>(win_id.with("manual_size")))
}

/// 三段式弹窗正文滚动区最大高度占屏幕高度的比例：高屏上保留上下余量，弹窗不再贴边拉满
const GH_MODAL_BODY_MAX_SCREEN_RATIO: f32 = 0.85;
/// 三段式弹窗固定 chrome（标题栏 + 上下边距 + Footer）与居中起始偏移的合计安全余量（px）；
/// 矮屏上正文高度必须让出这段余量，Footer 才不出屏
const GH_MODAL_BODY_SCREEN_RESERVE: f32 = 108.0;
/// 三段式弹窗正文滚动区最小高度（px）
const GH_MODAL_BODY_MIN_H: f32 = 220.0;

/// 三段式弹窗正文滚动区最大高度：按屏幕高度比例钳位。
///
/// 取 `min(屏高 × 0.85, 屏高 − 108px)` 再保底 220px：高屏上正文不再无限拉长（原固定
/// 扣减在 2000px 高屏会放任正文长到 1892px）；矮于 720px 的屏幕上 0.85 倍已超过固定
/// 扣减，此时取更小的固定扣减，标题栏 + 正文 + Footer 才始终落在屏幕内。只依赖屏幕
/// 高度、不绑定 `available_height`，不存在逐帧塌缩风险。
#[must_use]
pub fn gh_modal_body_max_height(screen_h: f32) -> f32 {
    let screen_h = if screen_h.is_finite() { screen_h } else { 0.0 };
    ((screen_h * GH_MODAL_BODY_MAX_SCREEN_RATIO).min(screen_h - GH_MODAL_BODY_SCREEN_RESERVE))
        .max(GH_MODAL_BODY_MIN_H)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 矮屏属性式断言（原 modal_layout_tests 覆盖随函数下沉回归）：任意屏高下
    /// 正文加 chrome 余量不超屏，或回落 220px 保底
    #[test]
    fn modal_body_height_holds_invariant_across_short_screens() {
        for screen_h in [300.0_f32, 520.0, 680.0, 719.0] {
            let body = gh_modal_body_max_height(screen_h);
            assert!(
                body + GH_MODAL_BODY_SCREEN_RESERVE <= screen_h || body == GH_MODAL_BODY_MIN_H,
                "{screen_h}px 矮屏正文 {body}px 加上 chrome 不得超出屏幕"
            );
        }
    }

    /// 弹窗宽高钳位属性式断言：任意期望尺寸经钳位后不超安全边界
    #[test]
    fn window_clamp_size_holds_invariant() {
        let ctx = egui::Context::default();
        for (w, h) in [
            (1200.0_f32, 900.0_f32),
            (460.0, 320.0),
            (100.0, 50.0),
            (5000.0, 3000.0),
        ] {
            let [cw, ch] = gh_window_clamp_size(&ctx, w, h);
            assert!(
                cw <= w.max(460.0) && ch <= h.max(320.0),
                "{w}x{h} → {cw}x{ch} 越界"
            );
        }
    }

    /// 80ms 防抖判定：指针按住或窗口未满时不得派发，交互结束且稳定到期才放行
    #[test]
    fn live_preview_debounce_requires_stable_window_and_pointer_release() {
        assert!(
            !live_preview_can_dispatch(true, u64::MAX),
            "指针拖拽中（滑杆/输入）不得派发实时预览命令"
        );
        assert!(
            !live_preview_can_dispatch(false, LIVE_PREVIEW_DEBOUNCE_MS - 1),
            "参数键稳定不足 80ms 时不得派发实时预览命令"
        );
        assert!(
            live_preview_can_dispatch(false, LIVE_PREVIEW_DEBOUNCE_MS),
            "指针释放且参数键稳定满 80ms 后应允许派发实时预览命令"
        );
    }

    /// 防抖状态机：调参中只保留最新待派发值，同值不重复派发，到期取走后清空
    #[test]
    fn live_preview_debounce_keeps_latest_params_and_dedups_dispatch() {
        let ctx = egui::Context::default();
        let mut debounce = LivePreviewDebounce::new();
        assert!(debounce.note_params(111, 1000), "首次调参应登记待派发签名");
        assert!(
            debounce.note_params(222, 1030),
            "抖动切换新参数应更新最新签名"
        );
        assert!(!debounce.note_params(222, 1035), "相同待派发签名不重复登记");
        assert_eq!(
            debounce.pending_hash,
            Some(222),
            "调参抖动期间应只保留最新参数签名"
        );
        // 未过防抖窗：取不到派发值
        assert_eq!(debounce.take_due(&ctx, 1050, true), None);
        assert_eq!(debounce.take_due(&ctx, 1050, false), None);
        // 指针释放且稳定满 80ms：取走最新签名并清空待派发
        assert_eq!(debounce.take_due(&ctx, 1110, false), Some(222));
        assert_eq!(debounce.pending_hash, None);
        // 同签名再次登记不重复派发（如弹窗重开回显同值）
        assert!(!debounce.note_params(222, 1200));
        assert!(debounce.note_params(333, 1200), "新参数应重新登记");
    }

    /// 轻悬浮默认停靠：贴 3D 视口右缘并为右栏让位，垂直居中
    #[test]
    fn floating_dialog_docks_to_viewport_right_with_inspector_reserve() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
        let size = [520.0, 420.0];
        let pos = floating_dock_default_pos(screen, size);
        assert!(
            (pos.x - (1920.0 - 520.0 - FLOATING_DOCK_RIGHT_RESERVE - FLOATING_DOCK_MARGIN)).abs()
                < 1e-3,
            "默认停靠 x 应贴 3D 视口右缘并让位右栏: {}",
            pos.x
        );
        assert!(
            (pos.y - (1080.0 - 420.0) * 0.5).abs() < 1e-3,
            "默认停靠 y 应垂直居中: {}",
            pos.y
        );
        // 窄屏（小于 弹窗宽 + 让位宽）时收缩到左缘最小间距，不越屏
        let small = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 520.0));
        let pos_small = floating_dock_default_pos(small, size);
        assert!(
            pos_small.x >= small.left() + FLOATING_DOCK_MARGIN - 1e-3,
            "窄屏默认停靠不得越过屏幕左缘"
        );
    }

    /// 拖动后的位置记忆钳位：整体保持在屏幕可见范围内
    #[test]
    fn floating_dialog_pos_memory_is_clamped_into_screen() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        let size = [480.0, 360.0];
        // 拖出右边界：钳回保留 80px 可抓取
        let out_right = floating_pos_clamped(egui::pos2(1400.0, 200.0), size, screen);
        assert!(
            out_right.x <= screen.right() - 80.0,
            "拖出右缘应被钳回: {}",
            out_right.x
        );
        // 拖出下边界：保留 44px 标题栏可抓取
        let out_bottom = floating_pos_clamped(egui::pos2(300.0, 900.0), size, screen);
        assert!(
            out_bottom.y <= screen.bottom() - 44.0,
            "拖出下缘应保留标题栏可见: {}",
            out_bottom.y
        );
        // 正常位置不被误移
        let normal = floating_pos_clamped(egui::pos2(300.0, 200.0), size, screen);
        assert_eq!(normal, egui::pos2(300.0, 200.0));
    }

    /// 轻悬浮尺寸钳位：边缘拖拽缩放的下限与屏幕上限
    #[test]
    fn floating_dialog_resize_is_clamped_between_min_and_screen() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
        assert_eq!(
            floating_size_clamped(egui::vec2(100.0, 100.0), screen),
            egui::Vec2::new(320.0, 180.0),
            "缩到过小应钳到最小可用尺寸"
        );
        assert_eq!(
            floating_size_clamped(egui::vec2(3000.0, 2000.0), screen),
            egui::Vec2::new(1256.0, 776.0),
            "放大超过屏幕应钳到屏幕可用范围"
        );
    }
}
