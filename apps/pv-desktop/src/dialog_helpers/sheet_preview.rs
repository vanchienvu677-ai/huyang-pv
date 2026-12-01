//! 弹窗内「国标图纸」矢量预览共享助手（架构解耦 Phase 2-3）
//!
//! 统一封装 `SheetPreviewCache`（100ms 防抖 + `generation_id` 防乱序）、
//! 紧凑区域画布渲染及按需放大独立预览窗，避免各弹窗重复样板代码。

use egui::{Context, Id, RichText, Ui, Vec2};
use pv_export::dxf::sheet::DrawingSheet;
use pv_ui_kit::canvas_2d::{
    DialogSheetCacheKey, DrawingCanvasOptions, LayerMask, SheetPreviewCache,
    draw_drawing_sheet_canvas_in,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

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
    .on_hover_text("切换为 pv-export 纯参数国标工程图纸（支持滚轮缩放、拖拽与双击复位）");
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
}
