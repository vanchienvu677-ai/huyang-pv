//! 弹窗内「国标图纸」矢量预览共享助手（架构解耦 Phase 2-3）
//!
//! 统一封装 `SheetPreviewCache`（100ms 防抖 + `generation_id` 防乱序）、
//! 紧凑区域画布渲染及按需放大独立预览窗，避免各弹窗重复样板代码。

use egui::{Context, Id, RichText, Ui, Vec2};
#[cfg(test)]
use pv_export::dxf::dialog_sheets::{TubesheetLayoutSheetParams, build_tubesheet_layout_sheet};
use pv_export::dxf::sheet::{DrawingSheet, TextAlign};
use pv_ui_kit::canvas_2d::{
    DialogSheetCacheKey, DrawingCanvasOptions, LayerMask, SheetPreviewCache,
    draw_drawing_sheet_canvas_in,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

/// 票 4 T4-B 第 2 批 7 类弹窗参数化矢量图纸视图种类码（不与 `view_kind::*` `1..=6` 冲突）
pub mod extra_view_kind {
    /// 筒体纵剖工程图
    pub const CYLINDER: u32 = 101;
    /// 锥壳正/偏心缩径剖视图
    pub const CONE: u32 = 102;
    /// 裙座及基础环地脚螺栓图
    pub const SKIRT: u32 = 103;
    /// 平盖封头及焊缝坡口图
    pub const FLAT_COVER: u32 = 104;
    /// 管板与布管图纸（复用 `pv_export::build_tubesheet_layout_sheet`）
    #[cfg(test)]
    pub const TUBESHEET: u32 = 105;
    /// 支柱腿 / 耳式支座视图
    pub const SUPPORT_LEG_LUG: u32 = 106;
    /// 外压加强圈断面与包络图
    pub const STIFFENING_RING: u32 = 107;
}

/// 参数键稳定多久后才允许重建（ms）：拖拽滑杆/连续输入期间不逐帧同步出图
const SHEET_PREVIEW_COMMIT_DELAY_MS: u64 = 80;

/// 参数键抖动或指针拖拽中不重建，交互结束且键稳定超过防抖窗才提交重建
fn sheet_preview_can_commit(pointer_down: bool, key_stable_ms: u64) -> bool {
    !pointer_down && key_stable_ms >= SHEET_PREVIEW_COMMIT_DELAY_MS
}

/// 弹窗国标图纸预览的瞬态 UI 状态（按弹窗 `egui::Id` 存放于 `Context` 临时存储）
#[derive(Debug, Clone)]
struct DialogSheetPreviewState {
    show_std_sheet: bool,
    show_enlarged: bool,
    zoom: f32,
    pan: Vec2,
    enlarged_zoom: f32,
    enlarged_pan: Vec2,
    cache: SheetPreviewCache<DialogSheetCacheKey, DrawingSheet>,
    /// 待重建的参数键（拖动/输入过程中只记录最新值，稳定后才真正出图）
    pending_key: Option<DialogSheetCacheKey>,
    /// 待重建键首次出现的时间（ms）
    pending_since_ms: u64,
}

impl Default for DialogSheetPreviewState {
    fn default() -> Self {
        Self {
            show_std_sheet: false,
            show_enlarged: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            enlarged_zoom: 1.0,
            enlarged_pan: Vec2::ZERO,
            cache: SheetPreviewCache::new(100),
            pending_key: None,
            pending_since_ms: 0,
        }
    }
}

/// 弹窗国标图纸预览调用描述
pub struct DialogSheetPreviewSpec<'a> {
    /// 弹窗专属缓存键 ID（建议结合弹窗名称与 `edit_id`）
    pub cache_id: Id,
    /// 当前文档标签 UID（无激活文档时传 `0`）
    pub tab_uid: u64,
    /// 当前弹窗参数签名哈希（参数变化即刷新缓存）
    pub params_hash: u64,
    /// 视图种类码（`pv_ui_kit::canvas_2d::view_kind::*`）
    pub view_kind: u32,
    /// 主预览框尺寸（逻辑像素）
    pub desired_size: Vec2,
    /// 放大预览窗标题
    pub enlarged_title: &'a str,
}

/// 计算弹窗参数签名哈希，驱动参数微调后的图纸重建
#[must_use]
pub fn sheet_params_hash(feed: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut hasher = DefaultHasher::new();
    feed(&mut hasher);
    hasher.finish()
}

/// 渲染「国标图纸」开关与（开启时的）「放大」小按钮，返回当前是否启用国标图纸预览
pub fn dialog_sheet_toggle_ui(ui: &mut Ui, ctx: &Context, cache_id: Id) -> bool {
    let mut state = ctx
        .data_mut(|d| d.get_temp::<DialogSheetPreviewState>(cache_id))
        .unwrap_or_default();
    ui.checkbox(
        &mut state.show_std_sheet,
        RichText::new("国标图纸").size(10.5),
    )
    .on_hover_text("切换为纯参数国标工程图纸（支持滚轮缩放、拖拽与双击复位）");
    if state.show_std_sheet
        && ui
            .small_button(if state.show_enlarged {
                "收起大图"
            } else {
                "放大"
            })
            .on_hover_text("在独立窗口中放大查看工程图纸与标注文字")
            .clicked()
    {
        state.show_enlarged = !state.show_enlarged;
    }
    let active = state.show_std_sheet;
    ctx.data_mut(|d| d.insert_temp(cache_id, state));
    active
}

/// 渲染弹窗国标图纸矢量预览（内部走 `SheetPreviewCache` 防乱序缓存）
pub fn render_dialog_sheet_preview(
    ui: &mut Ui,
    ctx: &Context,
    spec: &DialogSheetPreviewSpec<'_>,
    build_fn: impl FnOnce() -> DrawingSheet,
) {
    let mut state = ctx
        .data_mut(|d| d.get_temp::<DialogSheetPreviewState>(spec.cache_id))
        .unwrap_or_default();
    let now_ms = (ctx.input(|i| i.time) * 1000.0) as u64;
    let key = DialogSheetCacheKey {
        tab_id: spec.tab_uid,
        doc_revision: spec.params_hash,
        view_kind: spec.view_kind,
        layer_mask: LayerMask::all(),
        theme: 1,
    };
    if state.cache.cached(&key).is_none() {
        let stable_since = match state.pending_key.as_ref() {
            Some(pending) if *pending == key => state.pending_since_ms,
            _ => {
                state.pending_key = Some(key.clone());
                state.pending_since_ms = now_ms;
                now_ms
            }
        };
        let stable_ms = now_ms.saturating_sub(stable_since);
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        if sheet_preview_can_commit(pointer_down, stable_ms) {
            if let Some(generation_id) = state.cache.begin_regeneration(&key, now_ms) {
                let sheet = build_fn();
                state.cache.publish(key.clone(), generation_id, sheet);
            }
            state.pending_key = None;
        } else {
            // 参数仍在抖动或用户仍按住指针：保持加载态，等交互结束后的防抖窗再出图
            let wait_ms = SHEET_PREVIEW_COMMIT_DELAY_MS
                .saturating_sub(stable_ms)
                .max(16);
            ctx.request_repaint_after(std::time::Duration::from_millis(wait_ms));
        }
    }

    let opts = DrawingCanvasOptions {
        dark_bg: false,
        monochrome_print: false,
        layer_mask: LayerMask::all(),
    };
    if let Some(sheet) = state.cache.cached(&key).cloned() {
        draw_drawing_sheet_canvas_in(
            ui,
            spec.desired_size,
            &sheet,
            &mut state.zoom,
            &mut state.pan,
            &opts,
        );
        if state.show_enlarged {
            let mut open = state.show_enlarged;
            egui::Window::new(spec.enlarged_title)
                .id(spec.cache_id.with("enlarged_win"))
                .open(&mut open)
                .default_size([560.0, 440.0])
                .resizable(true)
                .collapsible(false)
                .show(ctx, |ui| {
                    let avail = ui.available_size();
                    draw_drawing_sheet_canvas_in(
                        ui,
                        Vec2::new(avail.x.max(360.0), (avail.y - 4.0).max(320.0)),
                        &sheet,
                        &mut state.enlarged_zoom,
                        &mut state.enlarged_pan,
                        &opts,
                    );
                });
            state.show_enlarged = open;
        }
    } else {
        ui.allocate_ui(spec.desired_size, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("国标图纸生成中…").size(11.5));
            });
        });
    }

    ctx.data_mut(|d| d.insert_temp(spec.cache_id, state));
}

/// 清理弹窗国标图纸预览缓存（关闭弹窗时调用）
pub fn clear_dialog_sheet_preview(ctx: &Context, cache_id: Id) {
    ctx.data_mut(|d| d.remove_temp::<DialogSheetPreviewState>(cache_id));
}

/// 第 2 批图纸 #1：筒体纯参数工程图纸（纵剖简图 + 内/外径、长度、壁厚及坡口尺寸标注）
#[must_use]
pub fn build_cylinder_dialog_sheet(
    inner_dia_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    material: &str,
    weld_eff: f64,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let di = inner_dia_mm.max(100.0);
    let t = thickness_mm.max(2.0);
    let l = length_mm.max(100.0);
    let r_i = di * 0.5;
    let r_o = r_i + t;
    let th = (di.max(l) * 0.028).clamp(8.0, 48.0);

    // 筒体上下壁轮廓与端面封线
    sheet.add_rect("PV_OUTLINE", 0.0, r_i, l, t);
    sheet.add_rect("PV_OUTLINE", 0.0, -r_o, l, t);
    sheet.add_line("PV_OUTLINE", 0.0, -r_i, 0.0, r_i);
    sheet.add_line("PV_OUTLINE", l, -r_i, l, r_i);
    // 中心轴线
    sheet.add_line("PV_CENTER", -0.1 * l, 0.0, 1.1 * l, 0.0);

    // 尺寸标注
    sheet.add_horizontal_dim(0.0, l, r_o, r_o + th * 2.2, th, format!("L = {l:.0}"));
    sheet.add_vertical_dim(-r_i, r_i, l, l + th * 2.0, th, format!("Di = {di:.0}"));
    sheet.add_vertical_dim(
        -r_o,
        r_o,
        0.0,
        -th * 2.2,
        th,
        format!("Do = {:.0}", di + 2.0 * t),
    );
    sheet.add_text(
        "PV_TEXT",
        0.5 * l,
        -r_o - th * 2.8,
        th * 0.9,
        0.0,
        TextAlign::Center,
        format!("筒体 δn={t:.1}mm | 材质:{material} | φ={weld_eff:.2}"),
    );
    sheet
}

/// 第 2 批图纸 #2：锥壳纯参数工程图纸（大/小端直径、锥高、壁厚与半顶角标注）
#[must_use]
pub fn build_cone_dialog_sheet(
    d1_mm: f64,
    d2_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    material: &str,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let r1 = d1_mm.max(80.0) * 0.5;
    let r2 = d2_mm.max(80.0) * 0.5;
    let h = height_mm.max(60.0);
    let t = thickness_mm.max(2.0);
    let r_max = r1.max(r2);
    let th = (r_max.max(h) * 0.032).clamp(6.0, 42.0);
    let alpha_deg = ((r1 - r2).abs() / h).atan().to_degrees();

    // 对称梯形锥壳轮廓及内壁虚线
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![(-r1, 0.0), (r1, 0.0), (r2, h), (-r2, h)],
        true,
    );
    let r1_in = (r1 - t).max(20.0);
    let r2_in = (r2 - t).max(20.0);
    sheet.add_line("PV_HIDDEN", -r1_in, 0.0, -r2_in, h);
    sheet.add_line("PV_HIDDEN", r1_in, 0.0, r2_in, h);
    sheet.add_line("PV_CENTER", 0.0, -0.15 * h, 0.0, 1.15 * h);

    sheet.add_horizontal_dim(-r1, r1, 0.0, -th * 2.0, th, format!("D1 = {d1_mm:.0}"));
    sheet.add_horizontal_dim(-r2, r2, h, h + th * 2.0, th, format!("D2 = {d2_mm:.0}"));
    sheet.add_vertical_dim(0.0, h, r_max, r_max + th * 2.4, th, format!("H = {h:.0}"));
    sheet.add_text(
        "PV_TEXT",
        0.0,
        -th * 4.2,
        th * 0.9,
        0.0,
        TextAlign::Center,
        format!("锥壳 δn={t:.1}mm | α={alpha_deg:.1}° | {material}"),
    );
    sheet
}

/// 第 2 批图纸 #3：裙座及基础环工程图纸（NB/T 47041 剖面 + 基础环板地脚螺栓孔略图）
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn build_skirt_dialog_sheet(
    top_dia_mm: f64,
    bottom_dia_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thk_mm: f64,
    anchor_bolt_count: u32,
    anchor_bolt_circle_mm: f64,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let rt = top_dia_mm.max(200.0) * 0.5;
    let rb = bottom_dia_mm.max(200.0) * 0.5;
    let r_base = base_ring_od_mm.max(bottom_dia_mm + 40.0) * 0.5;
    let h = height_mm.max(200.0);
    let th = (r_base.max(h) * 0.028).clamp(8.0, 48.0);

    // 左半/上方：裙座立面轮廓与基础环板
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![(-rt, h), (rt, h), (rb, 0.0), (-rb, 0.0)],
        true,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        -r_base,
        -base_ring_thk_mm,
        r_base * 2.0,
        base_ring_thk_mm,
    );
    sheet.add_line("PV_CENTER", 0.0, -th * 2.0, 0.0, h + th * 1.5);
    sheet.add_horizontal_dim(-rt, rt, h, h + th * 2.0, th, format!("Dt={top_dia_mm:.0}"));
    sheet.add_horizontal_dim(
        -r_base,
        r_base,
        -base_ring_thk_mm,
        -base_ring_thk_mm - th * 2.2,
        th,
        format!("基础环 OD={base_ring_od_mm:.0}"),
    );
    sheet.add_vertical_dim(0.0, h, r_base, r_base + th * 2.2, th, format!("H={h:.0}"));

    // 右侧并排：基础环螺栓孔分度圆略图
    let pc_x = r_base * 2.45;
    let pc_y = h * 0.5;
    let r_bolt = anchor_bolt_circle_mm.max(bottom_dia_mm + 10.0) * 0.5;
    sheet.add_circle("PV_OUTLINE", pc_x, pc_y, r_base * 0.65);
    sheet.add_circle("PV_HIDDEN", pc_x, pc_y, rb * 0.65);
    sheet.add_circle("PV_CENTER", pc_x, pc_y, r_bolt * 0.65);
    let n = anchor_bolt_count.clamp(4, 36);
    for i in 0..n {
        let ang = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        let hx = pc_x + r_bolt * 0.65 * ang.cos();
        let hy = pc_y + r_bolt * 0.65 * ang.sin();
        sheet.add_circle("PV_OUTLINE", hx, hy, (th * 0.45).max(8.0));
    }
    sheet.add_text(
        "PV_TEXT",
        0.5 * pc_x,
        -base_ring_thk_mm - th * 4.5,
        th * 0.88,
        0.0,
        TextAlign::Center,
        format!(
            "裙座 δ={thickness_mm:.1} | 环厚={base_ring_thk_mm:.0} | 地脚螺栓 {anchor_bolt_count}-PCD{anchor_bolt_circle_mm:.0}"
        ),
    );
    sheet
}

/// 第 2 批图纸 #4：平盖封头纯参数工程图纸（外径、计算/名义厚度、边缘焊接坡口断面）
#[must_use]
pub fn build_flat_cover_dialog_sheet(
    outer_dia_mm: f64,
    thickness_mm: f64,
    rec_std_thk_mm: f64,
    weld_groove: &str,
    material: &str,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let do_mm = outer_dia_mm.max(100.0);
    let r = do_mm * 0.5;
    let t = thickness_mm.max(4.0);
    let th = (do_mm * 0.032).clamp(6.0, 38.0);

    sheet.add_rect("PV_OUTLINE", -r, 0.0, do_mm, t);
    sheet.add_line("PV_CENTER", 0.0, -th * 1.6, 0.0, t + th * 1.6);
    // 示意倒角焊接坡口
    let bevel = (t * 0.3).min(12.0);
    sheet.add_line("PV_WELD", -r, 0.0, -r + bevel, bevel);
    sheet.add_line("PV_WELD", r, 0.0, r - bevel, bevel);

    sheet.add_horizontal_dim(-r, r, t, t + th * 2.0, th, format!("OD = {do_mm:.0}"));
    sheet.add_vertical_dim(0.0, t, r, r + th * 2.2, th, format!("δn = {t:.1}"));
    sheet.add_text(
        "PV_TEXT",
        0.0,
        -th * 2.8,
        th * 0.9,
        0.0,
        TextAlign::Center,
        format!(
            "平盖 GB/T 150.3 | {material} | 坡口:{weld_groove} | 规范推荐≥{rec_std_thk_mm:.1}mm"
        ),
    );
    sheet
}

/// 第 2 批图纸 #5：管板工程图纸（直接复用生产级 `pv_export::build_tubesheet_layout_sheet`）
#[cfg(test)]
#[must_use]
pub fn build_tubesheet_dialog_sheet(
    name: &str,
    tubesheet_od_mm: f64,
    tube_od_mm: f64,
    tube_pitch_mm: f64,
    hole_count: u32,
) -> DrawingSheet {
    let ts_od = tubesheet_od_mm.max(150.0);
    let d_tube = tube_od_mm.clamp(6.0, 89.0);
    let pitch = tube_pitch_mm.max(d_tube * 1.25);
    let outer_limit = (ts_od - 60.0).max(ts_od * 0.72);
    let r_limit = outer_limit * 0.5 - d_tube * 0.6;
    let mut centers = Vec::new();
    let row_step = pitch * 0.866_025_4;
    let max_rows = ((r_limit / row_step).ceil() as i32).clamp(1, 24);
    for row in -max_rows..=max_rows {
        let y = f64::from(row) * row_step;
        let x_off = if row.rem_euclid(2) != 0 {
            0.5 * pitch
        } else {
            0.0
        };
        let max_cols = ((r_limit / pitch).ceil() as i32).clamp(1, 24);
        for col in -max_cols..=max_cols {
            let x = f64::from(col) * pitch + x_off;
            if x * x + y * y <= r_limit * r_limit && centers.len() < (hole_count as usize).max(1) {
                centers.push((x, y));
            }
        }
    }
    build_tubesheet_layout_sheet(&TubesheetLayoutSheetParams {
        name,
        bundle_kind_label: "固定管板",
        layout_pattern_label: "正三角形",
        tube_od_mm: d_tube,
        pitch_mm: pitch,
        outer_limit_dia_mm: outer_limit,
        tubesheet_od_mm: ts_od,
        pass_partition_lanes: 0,
        tube_centers: &centers,
        tie_rod_centers: &[],
        tie_rod_dia_mm: 12.0,
        tube_count: hole_count.max(centers.len() as u32),
    })
}

/// 第 2 批图纸 #6：支柱腿 / 耳座参数化工程图纸（支腿柱高+底板 或 耳座高宽+筋板/螺栓孔）
#[must_use]
pub fn build_support_leg_lug_dialog_sheet(
    is_lug: bool,
    width_or_dia_mm: f64,
    height_or_thickness_mm: f64,
    extra_dim_mm: f64,
    count: u32,
    material: &str,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    if is_lug {
        let w = width_or_dia_mm.max(60.0);
        let h = height_or_thickness_mm.max(80.0);
        let plate_t = extra_dim_mm.max(8.0);
        let th = (w.max(h) * 0.04).clamp(4.0, 24.0);
        // 耳座正面+底板
        sheet.add_rect("PV_OUTLINE", -w * 0.5, 0.0, w, plate_t);
        sheet.add_rect("PV_OUTLINE", -plate_t * 0.5, plate_t, plate_t, h);
        sheet.add_line("PV_OUTLINE", -w * 0.4, plate_t, -plate_t * 0.5, h);
        sheet.add_line("PV_OUTLINE", w * 0.4, plate_t, plate_t * 0.5, h);
        sheet.add_circle("PV_CENTER", 0.0, plate_t * 0.5, (th * 0.3).max(4.0));
        sheet.add_horizontal_dim(-w * 0.5, w * 0.5, 0.0, -th * 2.0, th, format!("B = {w:.0}"));
        sheet.add_vertical_dim(
            0.0,
            h + plate_t,
            w * 0.5,
            w * 0.5 + th * 2.2,
            th,
            format!("H = {h:.0}"),
        );
        sheet.add_text(
            "PV_TEXT",
            0.0,
            -th * 4.0,
            th * 0.9,
            0.0,
            TextAlign::Center,
            format!("NB/T 47065.3 耳式支座 | {count}件 | 材:{material}"),
        );
    } else {
        let pipe_d = width_or_dia_mm.max(40.0);
        let h = height_or_thickness_mm.max(150.0);
        let pad_d = extra_dim_mm.max(pipe_d + 40.0);
        let th = (pad_d.max(h) * 0.032).clamp(6.0, 36.0);
        sheet.add_rect("PV_OUTLINE", -pipe_d * 0.5, 16.0, pipe_d, h - 16.0);
        sheet.add_rect("PV_OUTLINE", -pad_d * 0.5, 0.0, pad_d, 16.0);
        sheet.add_line("PV_CENTER", 0.0, -th * 1.5, 0.0, h + th * 1.5);
        sheet.add_horizontal_dim(
            -pad_d * 0.5,
            pad_d * 0.5,
            0.0,
            -th * 2.0,
            th,
            format!("底板={pad_d:.0}"),
        );
        sheet.add_horizontal_dim(
            -pipe_d * 0.5,
            pipe_d * 0.5,
            h,
            h + th * 2.0,
            th,
            format!("柱φ{pipe_d:.0}"),
        );
        sheet.add_vertical_dim(
            0.0,
            h,
            pad_d * 0.5,
            pad_d * 0.5 + th * 2.2,
            th,
            format!("H={h:.0}"),
        );
        sheet.add_text(
            "PV_TEXT",
            0.0,
            -th * 4.0,
            th * 0.9,
            0.0,
            TextAlign::Center,
            format!("NB/T 47065.2 支柱腿 | {count}根 | 材:{material}"),
        );
    }
    sheet
}

/// 第 2 批图纸 #7：加强圈纯参数工程图纸（壳体基圆 + 加强圈截面高度/宽度 + 双面角焊缝）
#[must_use]
pub fn build_stiffening_ring_dialog_sheet(
    shell_od_mm: f64,
    ring_width_mm: f64,
    ring_thickness_mm: f64,
    section_label: &str,
    material: &str,
) -> DrawingSheet {
    let mut sheet = DrawingSheet::new(0.0, 0.0, 1.0);
    let r_shell = shell_od_mm.max(200.0) * 0.5;
    let rw = ring_width_mm.max(25.0);
    let rt = ring_thickness_mm.max(6.0);
    let r_ring_out = r_shell + rw;
    let th = (r_ring_out * 0.04).clamp(8.0, 44.0);

    // 环向正视与剖面并列
    sheet.add_circle("PV_HIDDEN", 0.0, 0.0, r_shell);
    sheet.add_circle("PV_OUTLINE", 0.0, 0.0, r_ring_out);
    sheet.add_line("PV_CENTER", -r_ring_out * 1.15, 0.0, r_ring_out * 1.15, 0.0);
    sheet.add_line("PV_CENTER", 0.0, -r_ring_out * 1.15, 0.0, r_ring_out * 1.15);

    // 右侧局部放大断面
    let sec_x = r_ring_out * 1.35;
    sheet.add_rect("PV_OUTLINE", sec_x, -rt * 2.0, rt * 2.0, rt * 4.0);
    sheet.add_rect("PV_OUTLINE", sec_x + rt * 2.0, -rt * 0.5, rw, rt);
    sheet.add_horizontal_dim(
        sec_x + rt * 2.0,
        sec_x + rt * 2.0 + rw,
        rt * 0.5,
        rt * 0.5 + th * 1.8,
        th,
        format!("B={rw:.0}"),
    );
    sheet.add_vertical_dim(
        -rt * 0.5,
        rt * 0.5,
        sec_x + rt * 2.0 + rw,
        sec_x + rt * 2.0 + rw + th * 1.8,
        th,
        format!("δ={rt:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        0.5 * sec_x,
        -r_ring_out - th * 2.6,
        th * 0.9,
        0.0,
        TextAlign::Center,
        format!("GB/T 150.3 加强圈 ({section_label}) | 材:{material} | 壳OD={shell_od_mm:.0}"),
    );
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hash;

    #[test]
    fn params_hash_tracks_parameter_changes() {
        let h1 = sheet_params_hash(|h| {
            1000_u64.hash(h);
            "Q345R".hash(h);
        });
        let h2 = sheet_params_hash(|h| {
            1200_u64.hash(h);
            "Q345R".hash(h);
        });
        assert_ne!(h1, h2);
    }

    #[test]
    fn sheet_preview_waits_for_pointer_release_and_stable_key() {
        assert!(
            !sheet_preview_can_commit(true, u64::MAX),
            "指针拖拽中（滑杆/输入）不得同步重建"
        );
        assert!(
            !sheet_preview_can_commit(false, SHEET_PREVIEW_COMMIT_DELAY_MS - 1),
            "参数键抖动未过防抖窗时不得重建"
        );
        assert!(
            sheet_preview_can_commit(false, SHEET_PREVIEW_COMMIT_DELAY_MS),
            "指针释放且参数键稳定后应允许重建"
        );
    }

    #[test]
    fn sheet_preview_cache_covers_all_five_dialog_view_kinds() -> Result<(), String> {
        use pv_export::{
            EllipticalHeadBlankSheetParams, NozzleManholeSheetParams, PipeFlangeSheetParams,
            SaddleSheetParams, VesselFlangeSheetParams, build_elliptical_head_blank_sheet,
            build_nozzle_manhole_sheet, build_pipe_flange_sheet, build_saddle_sheet,
            build_vessel_flange_sheet,
        };
        use pv_ui_kit::canvas_2d::view_kind;

        let cases: Vec<(u32, DrawingSheet)> = vec![
            (
                view_kind::PIPE_FLANGE,
                build_pipe_flange_sheet(&PipeFlangeSheetParams {
                    standard: "HG/T 20592-2009",
                    pressure_label: "PN16",
                    flange_type: "WN",
                    facing: "RF",
                    dn_mm: 100.0,
                    flange_od_mm: 220.0,
                    bolt_circle_k_mm: 180.0,
                    bolt_hole_l_mm: 18.0,
                    bolt_count: 8,
                    bolt_spec: "M16×80",
                    thickness_c_mm: 20.0,
                    total_height_h_mm: 52.0,
                    rf_dia_d_mm: 158.0,
                    f1_mm: 2.0,
                    gasket_thk_mm: 3.0,
                }),
            ),
            (
                view_kind::VESSEL_FLANGE,
                build_vessel_flange_sheet(&VesselFlangeSheetParams {
                    kind_code: "C",
                    facing: "RF",
                    di_mm: 1200.0,
                    do_mm: 1340.0,
                    bolt_circle_k_mm: 1280.0,
                    thickness_c_mm: 52.0,
                    total_height_h_mm: 145.0,
                    bolt_count: 36,
                    bolt_spec: "M24",
                    stud_len_mm: 190.0,
                    standard: "NB/T 47023-2012",
                }),
            ),
            (
                view_kind::NOZZLE_MANHOLE,
                build_nozzle_manhole_sheet(&NozzleManholeSheetParams {
                    tag: "N1",
                    dn_mm: 100.0,
                    pn_mpa: 1.6,
                    projection_mm: 180.0,
                    internal_projection_mm: 0.0,
                    angle_deg: 90.0,
                    tilt_angle_deg: 0.0,
                    has_repad: true,
                    has_blind: false,
                    flange_type: "WN",
                    facing: "RF",
                    flange_standard: "HG/T 20592-2009",
                    flange_od_mm: 220.0,
                    flange_thickness_c_mm: 20.0,
                    flange_total_h_mm: 52.0,
                    pipe_od_mm: 114.3,
                    pipe_wall_mm: 6.0,
                    is_manhole: false,
                    host_label: "Cylinder",
                }),
            ),
            (
                view_kind::ELLIPTICAL_HEAD_BLANK,
                build_elliptical_head_blank_sheet(&EllipticalHeadBlankSheetParams {
                    di_mm: 1600.0,
                    straight_flange_mm: 40.0,
                    nominal_thk_mm: 16.0,
                    min_formed_thk_mm: 13.6,
                    material: "Q345R",
                    standard: "GB/T 25198-2023",
                }),
            ),
            (
                view_kind::SADDLE,
                build_saddle_sheet(&SaddleSheetParams {
                    vessel_od_mm: 1628.0,
                    saddle_type: "BI",
                    wrap_angle_deg: 120.0,
                    saddle_height_mm: 400.0,
                    base_plate_len_b1_mm: 300.0,
                    base_plate_width_b2_mm: 1200.0,
                    web_thickness_mm: 14.0,
                    base_plate_thickness_mm: 20.0,
                    rib_count: 5,
                    bolt_spec: "M24",
                    bolt_hole_count: 2,
                    bolt_hole_dia_mm: 30.0,
                    has_wear_plate: true,
                    standard: "NB/T 47065.1-2018",
                }),
            ),
        ];

        let mut cache = SheetPreviewCache::new(100);
        for (vk, sheet) in cases {
            assert!(!sheet.entities.is_empty());
            let key = DialogSheetCacheKey {
                tab_id: 1,
                doc_revision: 42,
                view_kind: vk,
                layer_mask: LayerMask::all(),
                theme: 1,
            };
            let Some(gen_id) = cache.begin_regeneration(&key, 1000) else {
                return Err(format!("视图 {vk} 应触发重建"));
            };
            assert!(cache.publish(key.clone(), gen_id, sheet));
            assert!(cache.cached(&key).is_some());
        }
        Ok(())
    }

    #[test]
    fn sheet_preview_cache_covers_batch_2_seven_dialog_view_kinds() -> Result<(), String> {
        let cases: Vec<(u32, DrawingSheet)> = vec![
            (
                extra_view_kind::CYLINDER,
                build_cylinder_dialog_sheet(1600.0, 14.0, 2400.0, "Q345R", 1.0),
            ),
            (
                extra_view_kind::CONE,
                build_cone_dialog_sheet(1600.0, 1000.0, 600.0, 16.0, "Q345R"),
            ),
            (
                extra_view_kind::SKIRT,
                build_skirt_dialog_sheet(1600.0, 1800.0, 2200.0, 16.0, 2000.0, 32.0, 16, 1900.0),
            ),
            (
                extra_view_kind::FLAT_COVER,
                build_flat_cover_dialog_sheet(800.0, 28.0, 24.0, "全焊透", "16MnII"),
            ),
            (
                extra_view_kind::TUBESHEET,
                build_tubesheet_dialog_sheet("管板", 1040.0, 25.0, 32.0, 120),
            ),
            (
                extra_view_kind::SUPPORT_LEG_LUG,
                build_support_leg_lug_dialog_sheet(false, 140.0, 1100.0, 240.0, 4, "Q235B"),
            ),
            (
                extra_view_kind::STIFFENING_RING,
                build_stiffening_ring_dialog_sheet(1628.0, 120.0, 14.0, "扁钢", "Q345R"),
            ),
        ];

        assert_eq!(cases.len(), 7, "第 2 批弹窗图纸扩面应精确包含 7 类构件");
        let mut cache = SheetPreviewCache::new(100);
        for (vk, sheet) in cases {
            assert!(
                !sheet.entities.is_empty(),
                "第 2 批视图 {vk} 应产出非空矢量图纸"
            );
            assert!(sheet.extents.is_valid(), "第 2 批视图 {vk} 外包络必须有效");
            let key = DialogSheetCacheKey {
                tab_id: 1,
                doc_revision: 77,
                view_kind: vk,
                layer_mask: LayerMask::all(),
                theme: 1,
            };
            let Some(gen_id) = cache.begin_regeneration(&key, 2000) else {
                return Err(format!("第 2 批视图 {vk} 应触发缓存重建"));
            };
            assert!(cache.publish(key.clone(), gen_id, sheet));
            assert!(cache.cached(&key).is_some());
        }
        Ok(())
    }
}
