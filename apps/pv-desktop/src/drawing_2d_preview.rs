//! 双轨 2D 工程图与辅助车间生产图实时矢量预览弹窗（主入口，瘦身拆分子模块）
//!
//! 架构：
//! - 顶层切换 `工程图（A轨） | 车间生产图（B轨 6工序）`，消费单一 `DualTrackBundle` 快照；
//! - 完整缓存键覆盖图幅/方向/展开参数/部件单张覆盖，消除预览与导出分叉；
//! - 子模块分工：
//!   - [`toolbar`]：顶部双轨切换栏、参数调节与同源 PDF/DXF/DWG 导出；
//!   - [`dual_track_panel`]：左侧全品类页签目录、件号/焊缝跨页跳转高亮与独立底部状态栏；
//!   - [`part_drawings_bar`]：独立部件图集分类勾选与单张覆盖栏。

mod dual_track_panel;
mod part_drawings_bar;
mod toolbar;
mod view_cache;

#[cfg(test)]
mod view_cache_tests;

use crate::PvStudioApp;
use crate::drawing_2d_preview::view_cache::PreviewViewCache;
use egui::{Color32, Context, RichText};
use pv_engine::{DrawingSheet, DxfExportOptions, FabricationDxfOptions, ShellWeldSeamReport};
use pv_export::layout_ir::{
    DrawingTrack, DualTrackBuildOptions, DualTrackBundle, Rect2D, build_dual_track_bundle,
};
use pv_ui_kit::canvas_2d::{self, DrawingCanvasOptions};
use pv_ui_kit::theme;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// 2D 预览弹窗模式（保持对外枚举签名零破坏，同时由 `use_dual_track_ir` 驱动双轨全品类）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    #[default]
    Engineering,
    PartDrawings,
    FabUnfold,
    VisibleProjection,
}

impl PreviewMode {
    const fn label(self) -> &'static str {
        match self {
            PreviewMode::Engineering => "工程图(A轨)",
            PreviewMode::PartDrawings => "部件详图",
            PreviewMode::FabUnfold => "车间生产图(B轨)",
            PreviewMode::VisibleProjection => "投影轮廓",
        }
    }
}

/// 2D 图纸预览完整缓存键（纳入全部影响版面的参数，彻底消除预览与导出分叉）
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing2DPreviewCacheKey {
    pub tab_uid: u64,
    pub active_tab: usize,
    pub scene_revision: u64,
    pub mode: PreviewMode,
    pub use_dual_track_ir: bool,
    pub active_track: DrawingTrack,
    pub dual_track_opts: DualTrackBuildOptions,
    pub opts: DxfExportOptions,
    pub fab_opts: FabricationDxfOptions,
    pub part_paper_overrides: BTreeMap<String, pv_export::dxf::part_drawings::PartPaperTarget>,
    pub part_scale_overrides_bits: BTreeMap<String, u64>,
    pub part_machining_not_to_scale: bool,
}

/// 2D 图纸预览缓存体（同时承载双轨 `DualTrackBundle` 与兼容单图快照）
#[derive(Debug, Clone)]
pub struct Drawing2DPreviewCache {
    pub key: Drawing2DPreviewCacheKey,
    pub sheet: Result<Arc<DrawingSheet>, String>,
    pub dual_track: Option<Arc<DualTrackBundle>>,
    pub part_sheets: Vec<(
        String,
        String,
        pv_engine::PartDrawingKind,
        Arc<DrawingSheet>,
    )>,
    pub seam_report: Option<ShellWeldSeamReport>,
}

/// 2D 双轨工程图 / 车间 6 工序图 / 部件图集实时矢量预览窗口状态
#[derive(Debug, Clone)]
pub struct Drawing2DPreviewState {
    pub opts: DxfExportOptions,
    pub fab_opts: FabricationDxfOptions,
    pub fab_opts_draft: FabricationDxfOptions,
    pub rebuild_deferred: bool,
    pub mode: PreviewMode,
    /// 是否处于双轨单一矢量 IR 全品类预览模式（默认开启）
    pub use_dual_track_ir: bool,
    /// 当前激活的双轨（A 轨工程图 / B 轨车间 6 工序生产图）
    pub active_track: DrawingTrack,
    /// 双轨排版构建参数（纳入缓存键）
    pub dual_track_opts: DualTrackBuildOptions,
    /// 当前选中的双轨图册索引与页码索引
    pub selected_dual_sheet_idx: usize,
    pub selected_dual_page_idx: usize,
    /// 跨页件号 / 管口 / 焊缝筛选词与高亮状态
    pub cross_ref_filter: String,
    pub highlighted_item_id: Option<String>,
    pub highlighted_rect: Option<Rect2D>,
    /// 最近一次矢量 PDF / 同源 DXF 导出结果摘要
    pub last_pdf_export_note: Option<String>,
    pub selected_part_idx: usize,
    pub parts_tab_uid: Option<u64>,
    pub checked_parts: BTreeSet<String>,
    pub known_parts: BTreeSet<String>,
    pub part_paper_overrides: BTreeMap<String, pv_export::dxf::part_drawings::PartPaperTarget>,
    pub part_scale_overrides: BTreeMap<String, f64>,
    pub part_machining_not_to_scale: bool,
    pub last_part_export_note: Option<String>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub dark_cad_bg: bool,
    pub monochrome_print: bool,
    pub layer_mask: canvas_2d::LayerMask,
    /// 逐帧离散缓存（悬停命中测试与遥测，同键零重离散）
    pub view_cache: PreviewViewCache,
    pub cache: Option<Box<Drawing2DPreviewCache>>,
    pub pending_key: Option<Drawing2DPreviewCacheKey>,
    pub cancelled_key: Option<Drawing2DPreviewCacheKey>,
}

impl Drawing2DPreviewState {
    /// 构造默认 2D 双轨实时预览状态（`preview_fab_unfold=true` 直入 B 轨车间 6 工序）
    #[must_use]
    pub fn new(preview_fab_unfold: bool) -> Self {
        Self::new_with_mode(if preview_fab_unfold {
            PreviewMode::FabUnfold
        } else {
            PreviewMode::Engineering
        })
    }

    /// 按指定预览模式构造 2D 图纸实时预览状态
    #[must_use]
    pub fn new_with_mode(mode: PreviewMode) -> Self {
        let (use_dual_track_ir, active_track) = match mode {
            PreviewMode::Engineering => (true, DrawingTrack::Engineering),
            PreviewMode::FabUnfold => (true, DrawingTrack::ShopFabrication),
            PreviewMode::PartDrawings | PreviewMode::VisibleProjection => {
                (false, DrawingTrack::Engineering)
            }
        };
        Self {
            opts: DxfExportOptions::default(),
            fab_opts: FabricationDxfOptions::default(),
            fab_opts_draft: FabricationDxfOptions::default(),
            rebuild_deferred: false,
            mode,
            use_dual_track_ir,
            active_track,
            dual_track_opts: DualTrackBuildOptions::default(),
            selected_dual_sheet_idx: 0,
            selected_dual_page_idx: 0,
            cross_ref_filter: String::new(),
            highlighted_item_id: None,
            highlighted_rect: None,
            last_pdf_export_note: None,
            selected_part_idx: 0,
            parts_tab_uid: None,
            checked_parts: BTreeSet::new(),
            known_parts: BTreeSet::new(),
            part_paper_overrides: BTreeMap::new(),
            part_scale_overrides: BTreeMap::new(),
            part_machining_not_to_scale: false,
            last_part_export_note: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            dark_cad_bg: false,
            monochrome_print: false,
            layer_mask: canvas_2d::LayerMask::all(),
            view_cache: PreviewViewCache::default(),
            cache: None,
            pending_key: None,
            cancelled_key: None,
        }
    }

    /// 组装当前完整缓存键（保证预览、DXF、PDF 全部绑定同一份参数快照）
    fn build_cache_key(
        &self,
        tab_uid: u64,
        active_tab: usize,
        rev: u64,
    ) -> Drawing2DPreviewCacheKey {
        let scale_bits = self
            .part_scale_overrides
            .iter()
            .map(|(k, v)| (k.clone(), v.to_bits()))
            .collect();
        Drawing2DPreviewCacheKey {
            tab_uid,
            active_tab,
            scene_revision: rev,
            mode: self.mode,
            use_dual_track_ir: self.use_dual_track_ir,
            active_track: self.active_track,
            dual_track_opts: self.dual_track_opts.clone(),
            opts: self.opts.clone(),
            fab_opts: self.fab_opts.clone(),
            part_paper_overrides: self.part_paper_overrides.clone(),
            part_scale_overrides_bits: scale_bits,
            part_machining_not_to_scale: self.part_machining_not_to_scale,
        }
    }
}

/// 渲染双轨 2D 工程图 / 车间 6 工序生产图 / 部件图集实时矢量预览窗口
pub fn show_drawing_2d_preview_window(
    app: &mut PvStudioApp,
    ctx: &Context,
    keep_open: &mut bool,
    default_size: [f32; 2],
    state: &mut Drawing2DPreviewState,
    cmds: &mut Vec<pv_engine::AppCommand>,
) {
    let opts_before = state.opts.clone();
    crate::dialog_helpers::cad_floating_window_canvas(
        ctx,
        "pv_dlg_drawing_2d",
        "双轨 2D 工程图与车间生产图实时预览",
        default_size,
        keep_open,
        |ui| {
            toolbar::show_top_toolbar(app, ui, state, cmds);
            let (rebuilding_now, cancelled_now) = sync_preview_background_job(app, state);
            toolbar::show_layer_mask_bar(ui, &mut state.layer_mask);
            ui.separator();

            if cancelled_now {
                show_cancelled_placeholder(ui, state);
                return;
            }
            if rebuilding_now {
                ui.allocate_ui(egui::vec2(ui.available_width(), 160.0), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("双轨 2D 单一矢量 IR 快照构建中…")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                });
                return;
            }

            if state.use_dual_track_ir {
                let bundle_opt = state
                    .cache
                    .as_deref()
                    .and_then(|c| c.dual_track.as_ref())
                    .cloned();
                if let Some(bundle) = bundle_opt {
                    dual_track_panel::show_dual_track_workspace(ui, state, &bundle);
                } else {
                    ui.label("当前无打开的设备文档或双轨图册快照");
                }
                return;
            }

            // 兼容专项预览模式（独立部件图 / 3D可见轮廓 / 传统总装与展开对照）
            if state.mode == PreviewMode::PartDrawings
                && let Some(cache_snap) = state.cache.clone()
            {
                part_drawings_bar::show_part_drawings_controls(ui, state, &cache_snap);
            }
            show_legacy_single_sheet_canvas(ui, state);
        },
    );

    if state.opts != opts_before {
        app.io.export_prefs.dxf_opts = state.opts.clone();
    }
}

/// 后台重建调度：仅当完整缓存键变化时在后台线程生成双轨 `DualTrackBundle` 或兼容图页
fn sync_preview_background_job(
    app: &mut PvStudioApp,
    state: &mut Drawing2DPreviewState,
) -> (bool, bool) {
    let Some(tab) = app.engine.current() else {
        state.cache = None;
        state.rebuild_deferred = false;
        state.pending_key = None;
        state.cancelled_key = None;
        return (false, false);
    };

    if state.parts_tab_uid != Some(tab.tab_uid) {
        state.parts_tab_uid = Some(tab.tab_uid);
        state.selected_part_idx = 0;
        state.selected_dual_sheet_idx = 0;
        state.selected_dual_page_idx = 0;
        state.highlighted_item_id = None;
        state.highlighted_rect = None;
        state.checked_parts.clear();
        state.known_parts.clear();
    }

    let desired_key = state.build_cache_key(tab.tab_uid, app.engine.active_tab, tab.scene.revision);
    let need_rebuild = state.cache.as_ref().is_none_or(|c| c.key != desired_key);
    if !need_rebuild {
        state.rebuild_deferred = false;
        state.pending_key = None;
        state.cancelled_key = None;
        return (false, false);
    }
    if state.cancelled_key.as_ref() == Some(&desired_key) {
        state.pending_key = None;
        state.rebuild_deferred = false;
        return (false, true);
    }

    let active_matches = state.pending_key.as_ref() == Some(&desired_key)
        && app
            .io
            .bg_pipeline
            .active_job_revision(crate::background_tasks::TaskKind::Preview2DRebuild)
            == Some((tab.tab_uid, tab.scene.revision));
    if !active_matches {
        state.pending_key = Some(desired_key.clone());
        let tab_snap = tab.background_snapshot();
        let key_clone = desired_key;
        let mode_val = state.mode;
        let use_dual = state.use_dual_track_ir;
        let dual_opts = state.dual_track_opts.clone();
        let opts_clone = state.opts.clone();
        let fab_clone = state.fab_opts.clone();
        let uid = tab_snap.tab_uid;
        let rev = tab_snap.scene.revision;
        app.io.bg_pipeline.spawn_job_with_payload(
            crate::background_tasks::TaskKind::Preview2DRebuild,
            uid,
            rev,
            format!("2D 预览({})", mode_val.label()),
            Box::new(move |token, progress| {
                if token.is_cancelled() {
                    return Err("2D 预览重建已取消".to_string());
                }
                progress.set_pct(20);
                let mut part_sheets = Vec::new();
                let mut dual_track = None;
                let sheet = if use_dual {
                    let bundle = Arc::new(build_dual_track_bundle(
                        &tab_snap.doc,
                        &tab_snap.scene,
                        &dual_opts,
                    ));
                    let first = bundle
                        .engineering_sheets
                        .first()
                        .and_then(|s| s.page_drawings.first())
                        .cloned()
                        .map(Arc::new)
                        .ok_or_else(|| "未能生成双轨 2D 矢量图页".to_string());
                    dual_track = Some(bundle);
                    first
                } else {
                    match mode_val {
                        PreviewMode::FabUnfold => tab_snap
                            .build_fabrication_dxf_preview_sheet(&fab_clone)
                            .map(Arc::new),
                        PreviewMode::VisibleProjection => tab_snap
                            .build_visible_projection_preview_sheet()
                            .map(Arc::new),
                        PreviewMode::Engineering => {
                            tab_snap.build_dxf_preview_sheet(&opts_clone).map(Arc::new)
                        }
                        PreviewMode::PartDrawings => {
                            part_sheets = tab_snap.build_part_drawing_preview_entries();
                            part_sheets
                                .first()
                                .map(|(_, _, _, s)| Arc::clone(s))
                                .ok_or_else(|| "当前设备未识别到可拆分的独立部件图".to_string())
                        }
                    }
                };
                if token.is_cancelled() {
                    return Err("2D 预览重建已取消".to_string());
                }
                progress.set_pct(80);
                let seam_report = if !use_dual && mode_val == PreviewMode::FabUnfold {
                    Some(tab_snap.analyze_shell_weld_seams(&fab_clone))
                } else {
                    None
                };
                let part_nos: Vec<String> = part_sheets
                    .iter()
                    .map(|(pno, _, _, _)| pno.clone())
                    .collect();
                let built = Drawing2DPreviewCache {
                    key: key_clone,
                    sheet,
                    dual_track,
                    part_sheets,
                    seam_report,
                };
                progress.set_pct(100);
                Ok((
                    format!("2D 预览重建完成：{}", mode_val.label()),
                    Box::new(crate::background_tasks::AsyncPreview2DPayload {
                        cache: Box::new(built),
                        part_nos,
                    }),
                ))
            }),
        );
    }
    state.rebuild_deferred = false;
    (true, false)
}

fn show_cancelled_placeholder(ui: &mut egui::Ui, state: &mut Drawing2DPreviewState) {
    ui.allocate_ui(egui::vec2(ui.available_width(), 160.0), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                RichText::new("已暂停当前 2D 图纸后台重建（参数或版本未变更时不重复启动）")
                    .size(12.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            if ui.button("重新生成 2D 预览").clicked() {
                state.cancelled_key = None;
            }
        });
    });
}

fn show_legacy_single_sheet_canvas(ui: &mut egui::Ui, state: &mut Drawing2DPreviewState) {
    if state.mode == PreviewMode::PartDrawings
        && let Some(note) = &state.last_part_export_note
    {
        ui.label(
            RichText::new(note.as_str())
                .size(11.0)
                .color(theme::ACCENT_DARK),
        );
    }
    let active_sheet: Option<Result<Arc<DrawingSheet>, String>> = state.cache.as_deref().map(|c| {
        if state.mode == PreviewMode::PartDrawings {
            c.part_sheets
                .get(state.selected_part_idx)
                .map(|(_, _, _, s)| Arc::clone(s))
                .ok_or_else(|| "当前设备未识别到可拆分的独立部件图".to_string())
        } else {
            c.sheet.clone()
        }
    });
    match active_sheet {
        Some(Ok(sheet)) => {
            ui.label(
                RichText::new(format!(
                    "图幅 {:.0}×{:.0} mm | 比例 1:{:.0} | 矢量图元 {} 个 | 滚轮缩放 · 拖曳平移 · 双击复位",
                    sheet.paper_width_mm,
                    sheet.paper_height_mm,
                    sheet.scale,
                    sheet.entities.len()
                ))
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
            );
            canvas_2d::draw_drawing_sheet_canvas(
                ui,
                &sheet,
                &mut state.zoom,
                &mut state.pan,
                &DrawingCanvasOptions {
                    dark_bg: state.dark_cad_bg,
                    monochrome_print: state.monochrome_print,
                    layer_mask: state.layer_mask,
                },
            );
        }
        Some(Err(err)) => {
            ui.label(
                RichText::new(format!("无法生成 2D 预览：{err}"))
                    .color(Color32::from_rgb(206, 42, 42)),
            );
        }
        None => {
            ui.label("当前无打开的设备文档");
        }
    }
}
