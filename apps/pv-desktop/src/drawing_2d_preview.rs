//! 2D 工程施工图 & 3D 直出筒体环纵焊缝展开图实时矢量预览弹窗
//!
//! 从 `project_dialogs.rs` 独立拆出，聚焦 2D 矢量图元缓存与预览弹窗编排；
//! 画布渲染（f64 视图变换、视口裁剪、预裁剪线型、14 图层显隐、坐标 HUD）
//! 统一复用 `pv_ui_kit::canvas_2d`（架构解耦 Phase 1-1）。

use crate::PvStudioApp;
use egui::{Color32, Context, RichText};
use pv_engine::{
    DrawingLanguage, DrawingSheet, DxfExportOptions, ExportCommand, FabricationDxfOptions,
    PaperSize, ShellWeldSeamReport,
};
use pv_export::dxf::{BalloonOrder, DrawingScaleMode, PaperOrientation, TitleBlockStyle};
use pv_ui_kit::canvas_2d::{self, DrawingCanvasOptions};
use pv_ui_kit::theme;
use std::sync::Arc;

/// 2D 预览弹窗四模式切换（总装施工图 / 独立部件图 / 环纵焊缝展开图 / 3D 可见构件消隐投影轮廓）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    /// GB/T 14689 2D 工程总装施工图
    #[default]
    Engineering,
    /// 独立部件图集（管板 / 支座 / 裙座 / 法兰人孔 / 筒节封头）
    PartDrawings,
    /// 3D 直出筒体环纵焊缝展开排板图
    FabUnfold,
    /// 3D 当前可见构件正交消隐轮廓投影
    VisibleProjection,
}

impl PreviewMode {
    const fn label(self) -> &'static str {
        match self {
            PreviewMode::Engineering => "施工总图",
            PreviewMode::PartDrawings => "部件详图",
            PreviewMode::FabUnfold => "焊缝展开",
            PreviewMode::VisibleProjection => "投影轮廓",
        }
    }
}

/// 2D 图纸预览缓存键（仅文档版本或出图参数变更时重建图纸）
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing2DPreviewCacheKey {
    pub tab_uid: u64,
    pub active_tab: usize,
    pub scene_revision: u64,
    pub mode: PreviewMode,
    pub opts: DxfExportOptions,
    pub fab_opts: FabricationDxfOptions,
}

/// 2D 图纸预览缓存体（避免平移/缩放/悬停时每帧重建全量图纸与焊缝分析）
#[derive(Debug, Clone)]
pub struct Drawing2DPreviewCache {
    pub key: Drawing2DPreviewCacheKey,
    pub sheet: Result<Arc<DrawingSheet>, String>,
    pub part_sheets: Vec<(
        String,
        String,
        pv_engine::PartDrawingKind,
        Arc<DrawingSheet>,
    )>,
    pub seam_report: Option<ShellWeldSeamReport>,
}

/// 2D 工程施工图 / 独立部件图 / 环纵焊缝展开图 / 可见轮廓投影实时矢量预览弹窗状态
#[derive(Debug, Clone)]
pub struct Drawing2DPreviewState {
    pub opts: DxfExportOptions,
    pub fab_opts: FabricationDxfOptions,
    /// 环纵焊缝展开图滑杆草稿：拖动/输入期间只更新草稿，drag_stopped/lost_focus 后才提交重建
    pub fab_opts_draft: FabricationDxfOptions,
    /// 参数已变更但图纸尚未重建（跨帧显示加载态，避免拖动滑杆时每帧同步重建）
    pub rebuild_deferred: bool,
    pub mode: PreviewMode,
    /// 独立部件图模式下当前选中的部件图索引
    pub selected_part_idx: usize,
    /// 当前部件图勾选状态绑定的文档 `tab_uid`（切换文档时自动重置，防止跨文档串态）
    pub parts_tab_uid: Option<u64>,
    /// 独立部件图模式下用户勾选待导出的零件图号集合
    pub checked_parts: std::collections::BTreeSet<String>,
    /// 已见过的零件图号集合（新增部件图默认自动勾选，不覆盖用户手动取消的项）
    pub known_parts: std::collections::BTreeSet<String>,
    /// 单张部件图图幅覆盖（图号 → 目标图幅语义；未覆盖走自动图幅）
    pub part_paper_overrides:
        std::collections::BTreeMap<String, pv_export::dxf::part_drawings::PartPaperTarget>,
    /// 单张部件图比例覆盖（图号 → 比例分母；未覆盖走自动比例）
    pub part_scale_overrides: std::collections::BTreeMap<String, f64>,
    /// 非标加工图是否按不按比例示意图绘制（true = 放大示意防压字，false = 按比例真图）
    pub part_machining_not_to_scale: bool,
    /// 最近一次部件图集直调导出的结果摘要（供弹窗底部信息行显示）
    pub last_part_export_note: Option<String>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub dark_cad_bg: bool,
    /// 白底纯黑打印校对模式（按 2:1 粗细比模拟出图效果，参考同类 CAD 软件）
    pub monochrome_print: bool,
    pub layer_mask: canvas_2d::LayerMask,
    pub cache: Option<Box<Drawing2DPreviewCache>>,
    /// 正在后台线程重建中的 2D 预览缓存键（避免同参数多帧重复派发）
    pub pending_key: Option<Drawing2DPreviewCacheKey>,
    /// 用户取消或构建失败的 2D 预览缓存键（抑制下一帧立刻自动重生；参数变更或手动重算即清零）
    pub cancelled_key: Option<Drawing2DPreviewCacheKey>,
}

impl Drawing2DPreviewState {
    /// 构造默认 2D 图纸实时预览状态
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
        Self {
            opts: DxfExportOptions::default(),
            fab_opts: FabricationDxfOptions::default(),
            fab_opts_draft: FabricationDxfOptions::default(),
            rebuild_deferred: false,
            mode,
            selected_part_idx: 0,
            parts_tab_uid: None,
            checked_parts: std::collections::BTreeSet::new(),
            known_parts: std::collections::BTreeSet::new(),
            part_paper_overrides: std::collections::BTreeMap::new(),
            part_scale_overrides: std::collections::BTreeMap::new(),
            part_machining_not_to_scale: false,
            last_part_export_note: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            dark_cad_bg: true,
            monochrome_print: false,
            layer_mask: canvas_2d::LayerMask::all(),
            cache: None,
            pending_key: None,
            cancelled_key: None,
        }
    }
}

/// 渲染 2D 工程施工图 / 3D 直出环纵焊缝展开图 / 可见轮廓投影实时预览窗口
pub fn show_drawing_2d_preview_window(
    app: &mut PvStudioApp,
    ctx: &Context,
    keep_open: &mut bool,
    default_size: [f32; 2],
    state: &mut Drawing2DPreviewState,
    cmds: &mut Vec<pv_engine::AppCommand>,
) {
    let Drawing2DPreviewState {
        opts,
        fab_opts,
        fab_opts_draft,
        rebuild_deferred,
        mode,
        selected_part_idx,
        parts_tab_uid,
        checked_parts,
        known_parts,
        part_paper_overrides,
        part_scale_overrides,
        part_machining_not_to_scale,
        last_part_export_note,
        zoom,
        pan,
        dark_cad_bg,
        monochrome_print,
        layer_mask,
        cache,
        pending_key,
        cancelled_key,
    } = state;

    let prev_mode = *mode;
    // 预览即真源：帧首快照出图选项，帧尾发现变更时同步到全局导出偏好
    let opts_before = opts.clone();
    crate::dialog_helpers::cad_floating_window_canvas(
        ctx,
        "pv_dlg_drawing_2d",
        "2D 工程施工图 / 独立部件图 / 环纵焊缝展开图 / 3D 可见轮廓实时矢量预览",
        default_size,
        keep_open,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(mode, PreviewMode::Engineering, "总装施工图");
                ui.selectable_value(mode, PreviewMode::PartDrawings, "独立部件图");
                ui.selectable_value(mode, PreviewMode::FabUnfold, "筒体环纵焊缝展开图");
                ui.selectable_value(mode, PreviewMode::VisibleProjection, "3D当前可见轮廓");
                if *mode != prev_mode {
                    *zoom = 1.0;
                    *pan = egui::Vec2::ZERO;
                }
                ui.separator();
                match *mode {
                    PreviewMode::FabUnfold => {
                        ui.label("钢板幅宽(mm):");
                        let width_resp = ui.add(
                            egui::DragValue::new(&mut fab_opts_draft.plate_width_mm)
                                .range(1000.0..=4000.0)
                                .speed(50.0),
                        );
                        ui.label("最小错缝(mm):");
                        let stagger_resp = ui.add(
                            egui::DragValue::new(&mut fab_opts_draft.min_long_seam_stagger_mm)
                                .range(100.0..=1200.0)
                                .speed(20.0),
                        );
                        // 拖动/输入过程中只更新草稿；提交后才改缓存键并触发重建，
                        // 避免滑杆每一帧都同步重建整张展开排板图。
                        let commit_fab = width_resp.drag_stopped()
                            || width_resp.lost_focus()
                            || stagger_resp.drag_stopped()
                            || stagger_resp.lost_focus();
                        if commit_fab && *fab_opts_draft != *fab_opts {
                            *fab_opts = fab_opts_draft.clone();
                        }
                    }
                    PreviewMode::Engineering => {
                        // 图幅：A4~A0 基本幅面 + GB/T 14689 加长幅
                        ui.label("图幅:");
                        ui.selectable_value(&mut opts.paper_size, None, "自动");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A4), "A4");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A3), "A3");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A2), "A2");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A1), "A1");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A0), "A0");
                        ui.selectable_value(
                            &mut opts.paper_size,
                            Some(PaperSize::A3PlusHalf),
                            "A3+1/2",
                        );
                        ui.selectable_value(
                            &mut opts.paper_size,
                            Some(PaperSize::A2PlusHalf),
                            "A2+1/2",
                        );
                        ui.selectable_value(
                            &mut opts.paper_size,
                            Some(PaperSize::A1PlusHalf),
                            "A1+1/2",
                        );
                        ui.selectable_value(
                            &mut opts.paper_size,
                            Some(PaperSize::A0PlusQuarter),
                            "A0+1/4",
                        );
                        ui.selectable_value(
                            &mut opts.paper_size,
                            Some(PaperSize::A0PlusHalf),
                            "A0+1/2",
                        );
                        ui.separator();
                        // 方向：横放 / 竖放（竖放按 GB/T 14689 宽高互换）
                        ui.label("方向:");
                        ui.selectable_value(
                            &mut opts.orientation,
                            PaperOrientation::Landscape,
                            "横放",
                        );
                        ui.selectable_value(
                            &mut opts.orientation,
                            PaperOrientation::Portrait,
                            "竖放",
                        );
                        ui.separator();
                        // 图框模板：标准装订 / 无装订紧凑 / 化工双签 / 双语出口
                        ui.label("图框:");
                        ui.selectable_value(
                            &mut opts.title_block_style,
                            TitleBlockStyle::GbStandardBinding,
                            "国标装订",
                        );
                        ui.selectable_value(
                            &mut opts.title_block_style,
                            TitleBlockStyle::GbCompactNoBinding,
                            "无装订紧凑",
                        );
                        ui.selectable_value(
                            &mut opts.title_block_style,
                            TitleBlockStyle::ChemicalDesignDualSign,
                            "化工双签",
                        );
                        ui.selectable_value(
                            &mut opts.title_block_style,
                            TitleBlockStyle::BilingualExport,
                            "双语出口",
                        );
                        ui.separator();
                        // 比例模式：模型空间 1:1 / 图纸空间 1:1（DIMLFAC 双比例）
                        ui.label("比例模式:");
                        ui.selectable_value(
                            &mut opts.scale_mode,
                            DrawingScaleMode::Model1To1ScaledFrame,
                            "模型1:1",
                        );
                        ui.selectable_value(
                            &mut opts.scale_mode,
                            DrawingScaleMode::Paper1To1ScaledEntityWithDimlfac,
                            "图纸1:1",
                        );
                        ui.separator();
                        // 出图比例：完整 GB/T 标准比例序列 1:5~1:100
                        ui.label("比例:");
                        ui.selectable_value(&mut opts.forced_scale, None, "自动");
                        for s in [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 50.0, 100.0] {
                            ui.selectable_value(&mut opts.forced_scale, Some(s), format!("1:{s:.0}"));
                        }
                        ui.separator();
                        // 标注与件号样式：字高 / 箭头 / 引线 / 件号排序 / 方位符号
                        ui.label("字高:");
                        ui.add(
                            egui::DragValue::new(&mut opts.dim_style.text_height_mm)
                                .range(2.0..=8.0)
                                .speed(0.1)
                                .suffix("mm"),
                        );
                        ui.label("箭头:");
                        ui.add(
                            egui::DragValue::new(&mut opts.dim_style.arrow_len_mm)
                                .range(2.0..=6.0)
                                .speed(0.1),
                        );
                        ui.label("引线:");
                        ui.add(
                            egui::DragValue::new(&mut opts.dim_style.leader_len_mm)
                                .range(12.0..=48.0)
                                .speed(0.5),
                        );
                        ui.label("件号:");
                        ui.selectable_value(
                            &mut opts.dim_style.balloon_order,
                            BalloonOrder::ByCategory,
                            "按类",
                        );
                        ui.selectable_value(
                            &mut opts.dim_style.balloon_order,
                            BalloonOrder::Clockwise,
                            "顺时针",
                        );
                        ui.selectable_value(
                            &mut opts.dim_style.balloon_order,
                            BalloonOrder::BottomToTop,
                            "自下而上",
                        );
                        ui.checkbox(
                            &mut opts.dim_style.show_orientation_symbol,
                            "方位符号",
                        );
                        ui.separator();
                        // 超长设备断开缩短画法（L/D 超阈值自动 + 手动强制）
                        ui.checkbox(&mut opts.break_view.force_enabled, "断开画法")
                            .on_hover_text(format!(
                                "超长设备断开缩短画法（自动阈值 L/D>{:.1}，勾选后强制启用；总长与标高标注仍显示真实毫米值）",
                                opts.break_view.auto_ld_ratio
                            ));
                        ui.separator();
                        // 可勾选焊接与结构节点图库（坡口 / 管板 / 补强圈通气孔 / 衬里翻边 / 结构节点）
                        ui.checkbox(&mut opts.weld_node_library.enabled, "节点图库")
                            .on_hover_text("关闭后仅保留模型自动挂接的最小节点集");
                        ui.collapsing("节点库开关", |ui| {
                            ui.checkbox(&mut opts.weld_node_library.groove_series, "坡口系列(A/B/C/D)");
                            ui.checkbox(&mut opts.weld_node_library.tubesheet_grooves, "管板节点(a~g)");
                            ui.checkbox(&mut opts.weld_node_library.repad_vent_hole, "补强圈与通气孔");
                            ui.checkbox(&mut opts.weld_node_library.lining_flare, "衬里翻边");
                            ui.checkbox(&mut opts.weld_node_library.structure_nodes, "结构节点(GB/T 150 附录D)");
                        });
                        ui.separator();
                        for lang in DrawingLanguage::ALL {
                            ui.selectable_value(&mut opts.language, lang, lang.label());
                        }
                        ui.separator();
                        ui.checkbox(&mut opts.separate_nozzle_bom, "主体/管口分表");
                        ui.checkbox(&mut opts.include_nozzle_orientation_view, "管口方位图");
                        ui.checkbox(&mut opts.include_unfold_sheet, "展开排板");
                    }
                    PreviewMode::PartDrawings => {
                        ui.label(
                            RichText::new("管板 / 支座 / 裙座 / 法兰人孔 / 筒节封头独立 A2/A3 零件图预览")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                    PreviewMode::VisibleProjection => {
                        ui.label(
                            RichText::new("实时投影当前 3D 视口中所有可见构件（可在左侧树或视口隔离/隐藏构件后刷新）")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                }
                if ui.checkbox(dark_cad_bg, "CAD黑底").clicked() && *dark_cad_bg {
                    *monochrome_print = false;
                }
                if ui.checkbox(monochrome_print, "打印校对").on_hover_text("工程出图线宽比校对（白底纯黑，粗实线:细实线 = 2:1）").clicked() && *monochrome_print {
                    *dark_cad_bg = false;
                }
                ui.separator();
                if ui.small_button("-").on_hover_text("缩小").clicked() {
                    *zoom = (*zoom * 0.8).clamp(0.25, 18.0);
                }
                if ui
                    .small_button(format!("{:.0}%", *zoom * 100.0))
                    .on_hover_text("重置 100% 适应图幅")
                    .clicked()
                {
                    *zoom = 1.0;
                    *pan = egui::Vec2::ZERO;
                }
                if ui.small_button("+").on_hover_text("放大").clicked() {
                    *zoom = (*zoom * 1.25).clamp(0.25, 18.0);
                }
                if ui.small_button("图签").on_hover_text("快速放大至右下角标题栏/明细表区域核对图号与签名").clicked() {
                    *zoom = 2.6;
                    *pan = egui::vec2(-340.0, -180.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tag = app
                        .engine
                        .current()
                        .map(|t| t.doc.meta.equipment_tag.clone())
                        .unwrap_or_else(|| "vessel".to_string());
                    if *mode == PreviewMode::Engineering
                        && ui
                            .add(
                                egui::Button::new(RichText::new("导出原生 DWG").color(Color32::WHITE))
                                    .fill(Color32::from_rgb(24, 128, 72)),
                            )
                            .on_hover_text("直接导出原生 AutoCAD 2018 (.dwg) 二进制工程施工图")
                            .clicked()
                    {
                        let path = app.export_file_path(&format!("{tag}.dwg"));
                        cmds.push(ExportCommand::ExportDwg {
                            path,
                            options: pv_engine::DwgExportOptions {
                                dxf_options: opts.clone(),
                                ..Default::default()
                            },
                        }
                        .into());
                    }
                    let checked_part_cnt = cache.as_deref().map_or(0, |c| {
                        c.part_sheets
                            .iter()
                            .filter(|(pno, _, _, _)| checked_parts.contains(pno))
                            .count()
                    });
                    let btn_txt = match *mode {
                        PreviewMode::FabUnfold => "导出环纵焊缝展开图 DXF".to_string(),
                        PreviewMode::VisibleProjection => "导出当前可见轮廓 DXF".to_string(),
                        PreviewMode::PartDrawings => format!("导出已勾选部件图 ({checked_part_cnt}张 DXF+DWG)"),
                        PreviewMode::Engineering => "导出当前 DXF".to_string(),
                    };
                    let export_enabled = *mode != PreviewMode::PartDrawings || checked_part_cnt > 0;
                    if ui
                        .add_enabled(
                            export_enabled,
                            egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        match *mode {
                            PreviewMode::FabUnfold => {
                                let path = app.export_file_path(&format!("{tag}_环纵焊缝展开图.dxf"));
                                cmds.push(ExportCommand::ExportFabricationDxf {
                                    path,
                                    options: fab_opts.clone(),
                                }
                                .into());
                            }
                            PreviewMode::VisibleProjection => {
                                let path = app.export_file_path(&format!("{tag}_可见轮廓.dxf"));
                                cmds.push(ExportCommand::ExportVisibleProjectionDxf {
                                    path,
                                    encoding: opts.encoding,
                                }
                                .into());
                            }
                            PreviewMode::PartDrawings => {
                                let output_dir = app.export_file_path(&format!("{tag}_部件图集"));
                                let selected: Vec<String> = cache
                                    .as_deref()
                                    .map(|c| {
                                        c.part_sheets
                                            .iter()
                                            .filter(|(pno, _, _, _)| checked_parts.contains(pno))
                                            .map(|(pno, _, _, _)| pno.clone())
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                // 部件图集后台导出：携带单张图幅/比例覆盖与加工图模式，避免大图集阻塞 UI 主循环
                                if let Some(tab) = app.engine.current() {
                                    let mut paper_overrides = part_paper_overrides.clone();
                                    paper_overrides.retain(|k, _| selected.iter().any(|s| s == k));
                                    let mut scale_overrides = part_scale_overrides.clone();
                                    scale_overrides.retain(|k, _| selected.iter().any(|s| s == k));
                                    let collect_opts = pv_export::dxf::part_drawings::PartDrawingCollectOptions {
                                        language: DrawingLanguage::Chinese,
                                        paper_overrides,
                                        scale_overrides,
                                        machining_mode: if *part_machining_not_to_scale {
                                            pv_export::dxf::part_drawings::MachiningDrawingMode::NotToScaleSchematic
                                        } else {
                                            pv_export::dxf::part_drawings::MachiningDrawingMode::Proportional
                                        },
                                    };
                                    let doc_snap = tab.doc.clone();
                                    let scene_snap = tab.scene.clone();
                                    let uid = tab.tab_uid;
                                    let rev = tab.scene.revision;
                                    let encoding = opts.encoding;
                                    let sel_count = selected.len();
                                    let out_dir_bg = output_dir.clone();
                                    crate::background_tasks::spawn_cancellable_export_job(
                                        &mut app.io.bg_pipeline,
                                        crate::background_tasks::TaskKind::DwgExport,
                                        uid,
                                        rev,
                                        "部件图集导出".to_string(),
                                        Box::new(move || {
                                            let rep = pv_export::dxf::part_drawings::export_part_drawings_bundle(
                                                &out_dir_bg,
                                                &doc_snap,
                                                &scene_snap,
                                                encoding,
                                                true,
                                                pv_engine::DwgVersion::R2018,
                                                Some(&selected),
                                                Some(&collect_opts),
                                                None,
                                            )
                                            .map_err(|e| format!("部件图集导出失败: {e}"))?;
                                            Ok(format!(
                                                "部件图集导出完成：{} 张图纸 + {} 个清单目录 → {}",
                                                rep.part_count,
                                                rep.catalog_files.len(),
                                                rep.output_dir
                                            ))
                                        }),
                                    );
                                    let hint = format!(
                                        "⏳ 已在后台导出部件图集（{sel_count} 张 DXF+DWG）→ {output_dir}（可继续建模或从状态栏取消）"
                                    );
                                    *last_part_export_note = Some(hint.clone());
                                    app.engine.status_message = hint;
                                }
                            }
                            PreviewMode::Engineering => {
                                let path = app.export_file_path(&format!("{tag}.dxf"));
                                cmds.push(ExportCommand::ExportDxf {
                                    path,
                                    options: opts.clone(),
                                }
                                .into());
                            }
                        }
                    }
                });
            });

            // 仅当文档 revision、激活标签或预览参数变化时重建 2D 图纸与焊缝报告
            let mut rebuilding_now = false;
            let mut cancelled_now = false;
            if let Some(tab) = app.engine.current() {
                if *parts_tab_uid != Some(tab.tab_uid) {
                    *parts_tab_uid = Some(tab.tab_uid);
                    *selected_part_idx = 0;
                    checked_parts.clear();
                    known_parts.clear();
                }
                let desired_key = Drawing2DPreviewCacheKey {
                    tab_uid: tab.tab_uid,
                    active_tab: app.engine.active_tab,
                    scene_revision: tab.scene.revision,
                    mode: *mode,
                    opts: opts.clone(),
                    fab_opts: fab_opts.clone(),
                };
                let need_rebuild = cache.as_ref().is_none_or(|c| c.key != desired_key);
                if need_rebuild {
                    if cancelled_key.as_ref() == Some(&desired_key) {
                        cancelled_now = true;
                        *pending_key = None;
                        *rebuild_deferred = false;
                    } else {
                        let active_matches = pending_key.as_ref() == Some(&desired_key)
                            && app.io.bg_pipeline.active_job_revision(
                                crate::background_tasks::TaskKind::Preview2DRebuild,
                            ) == Some((tab.tab_uid, tab.scene.revision));
                        if !active_matches {
                            *pending_key = Some(desired_key.clone());
                            let tab_snap = tab.clone();
                            let key_clone = desired_key;
                            let mode_val = *mode;
                            let opts_clone = opts.clone();
                            let fab_clone = fab_opts.clone();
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
                                    let sheet = match mode_val {
                                        PreviewMode::FabUnfold => tab_snap
                                            .build_fabrication_dxf_preview_sheet(&fab_clone)
                                            .map(Arc::new),
                                        PreviewMode::VisibleProjection => tab_snap
                                            .build_visible_projection_preview_sheet()
                                            .map(Arc::new),
                                        PreviewMode::Engineering => tab_snap
                                            .build_dxf_preview_sheet(&opts_clone)
                                            .map(Arc::new),
                                        PreviewMode::PartDrawings => {
                                            part_sheets =
                                                tab_snap.build_part_drawing_preview_entries();
                                            part_sheets
                                                .first()
                                                .map(|(_, _, _, s)| Arc::clone(s))
                                                .ok_or_else(|| {
                                                    "当前设备未识别到可拆分的独立部件图".to_string()
                                                })
                                        }
                                    };
                                    if token.is_cancelled() {
                                        return Err("2D 预览重建已取消".to_string());
                                    }
                                    progress.set_pct(75);
                                    let seam_report = if mode_val == PreviewMode::FabUnfold {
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
                        rebuilding_now = true;
                        *rebuild_deferred = false;
                    }
                } else {
                    *rebuild_deferred = false;
                    *pending_key = None;
                    *cancelled_key = None;
                }
            } else {
                *cache = None;
                *rebuild_deferred = false;
                *pending_key = None;
                *cancelled_key = None;
            }

            // 独立部件图模式下的分类勾选与逐张部件详图勾选切换栏
            if *mode == PreviewMode::PartDrawings
                && let Some(c) = cache.as_deref()
                && !c.part_sheets.is_empty()
            {
                if *selected_part_idx >= c.part_sheets.len() {
                    *selected_part_idx = 0;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("勾选生成部件详图:")
                            .size(11.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    if ui.small_button("全选").clicked() {
                        for (pno, _, _, _) in &c.part_sheets {
                            checked_parts.insert(pno.clone());
                        }
                    }
                    if ui.small_button("全不选").clicked() {
                        checked_parts.clear();
                    }
                    ui.separator();
                    for cat in [
                        pv_engine::PartDrawingKind::FlangeOrManhole,
                        pv_engine::PartDrawingKind::Tubesheet,
                        pv_engine::PartDrawingKind::Support,
                        pv_engine::PartDrawingKind::ShellOrHead,
                        pv_engine::PartDrawingKind::Machining,
                        pv_engine::PartDrawingKind::LugRingInternals,
                        pv_engine::PartDrawingKind::LadderPlatform,
                        pv_engine::PartDrawingKind::CustomOrLining,
                    ] {
                        let cat_nos: Vec<&String> = c
                            .part_sheets
                            .iter()
                            .filter(|(_, _, k, _)| *k == cat)
                            .map(|(pno, _, _, _)| pno)
                            .collect();
                        if cat_nos.is_empty() {
                            continue;
                        }
                        let mut all_checked =
                            cat_nos.iter().all(|pno| checked_parts.contains(*pno));
                        if ui
                            .checkbox(
                                &mut all_checked,
                                RichText::new(format!("{}({})", cat.label_zh(), cat_nos.len()))
                                    .size(11.0),
                            )
                            .changed()
                        {
                            for pno in cat_nos {
                                if all_checked {
                                    checked_parts.insert(pno.clone());
                                } else {
                                    checked_parts.remove(pno);
                                }
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("部件图预览/勾选:")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    for (idx, (pno, title, _, _)) in c.part_sheets.iter().enumerate() {
                        let mut is_checked = checked_parts.contains(pno);
                        if ui.checkbox(&mut is_checked, "").changed() {
                            if is_checked {
                                checked_parts.insert(pno.clone());
                            } else {
                                checked_parts.remove(pno);
                            }
                        }
                        if ui
                            .selectable_label(*selected_part_idx == idx, format!("{pno} {title}"))
                            .clicked()
                        {
                            *selected_part_idx = idx;
                            *zoom = 1.0;
                            *pan = egui::Vec2::ZERO;
                        }
                    }
                });

                // 单张部件图幅 / 比例覆盖与非标加工图绘制模式（作用于导出时的归集选项）
                if let Some((sel_no, _, _, sel_sheet)) = c.part_sheets.get(*selected_part_idx) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("单张覆盖 [{sel_no}]:"))
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        // 图幅覆盖（「自动」= 移除覆盖项，其余为目标图幅语义）
                        let current_paper = part_paper_overrides.get(sel_no).copied();
                        egui::ComboBox::from_label("图幅")
                            .selected_text(match current_paper {
                                Some(p) => format!("{p:?}"),
                                None => "自动".to_string(),
                            })
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(current_paper.is_none(), "自动")
                                    .clicked()
                                {
                                    part_paper_overrides.remove(sel_no);
                                }
                                for target in [
                                    pv_export::dxf::part_drawings::PartPaperTarget::A0,
                                    pv_export::dxf::part_drawings::PartPaperTarget::A1,
                                    pv_export::dxf::part_drawings::PartPaperTarget::A2,
                                    pv_export::dxf::part_drawings::PartPaperTarget::A3,
                                    pv_export::dxf::part_drawings::PartPaperTarget::A4,
                                ] {
                                    if ui
                                        .selectable_label(
                                            current_paper == Some(target),
                                            format!("{target:?}"),
                                        )
                                        .clicked()
                                    {
                                        part_paper_overrides.insert(sel_no.clone(), target);
                                    }
                                }
                            });
                        // 比例覆盖（拖改即写入；「自动」= 无覆盖项时显示当前自动比例）
                        let mut scale_draft = part_scale_overrides
                            .get(sel_no)
                            .copied()
                            .unwrap_or_else(|| sel_sheet.scale.max(1.0));
                        let scale_resp = ui
                            .add(
                                egui::DragValue::new(&mut scale_draft)
                                    .prefix("1:")
                                    .range(1.0..=500.0)
                                    .speed(0.5),
                            )
                            .on_hover_text("比例分母（拖动或输入；1:5 表示放大 5 倍绘制）");
                        if scale_resp.changed() {
                            let rounded = scale_draft.round().max(1.0);
                            part_scale_overrides.insert(sel_no.clone(), rounded);
                        }
                        if ui.small_button("清除比例覆盖").clicked() {
                            part_scale_overrides.remove(sel_no);
                        }
                        ui.separator();
                        // 非标加工图绘制模式（按比例真图 / 不按比例防压字示意）
                        if ui
                            .checkbox(part_machining_not_to_scale, "加工图不按比例(防压字)")
                            .changed()
                        {
                            // 勾选状态即时生效，导出时映射为 MachiningDrawingMode
                        }
                    });
                }
            }

            if *mode == PreviewMode::FabUnfold
                && let Some(seam_rep) = cache.as_ref().and_then(|c| c.seam_report.as_ref())
            {
                let warn_col =
                    if seam_rep.near_opening_count > 0 || !seam_rep.cross_course_stagger_ok {
                        Color32::from_rgb(196, 102, 16)
                    } else {
                        Color32::from_rgb(16, 132, 58)
                    };
                let cross_note = match seam_rep.cross_course_min_stagger_mm {
                    Some(v) => format!(
                        " | 跨筒节最小错缝 {:.0} mm({})",
                        v,
                        if seam_rep.cross_course_stagger_ok {
                            "合规"
                        } else {
                            "超限"
                        }
                    ),
                    None => String::new(),
                };
                ui.label(
                    RichText::new(format!(
                        "环纵焊缝汇总：筒节 {} 段 / 分带 {} 圈 | A类纵缝总长 {:.2} m | B类环缝总长 {:.2} m | 错缝门禁 ≥ {:.0} mm{} | 邻孔100%RT预警 {} 处",
                        seam_rep.course_count,
                        seam_rep.band_count,
                        seam_rep.total_a_length_m,
                        seam_rep.total_b_length_m,
                        seam_rep.min_required_stagger_mm,
                        cross_note,
                        seam_rep.near_opening_count,
                    ))
                    .size(11.5)
                    .strong()
                    .color(warn_col),
                );
            }

            // 部件图集直调导出结果摘要（独立部件图模式）
            if *mode == PreviewMode::PartDrawings
                && let Some(note) = last_part_export_note
            {
                ui.label(
                    RichText::new(note.as_str())
                        .size(11.0)
                        .color(theme::ACCENT_DARK),
                );
            }

            // CAD 14 标准工程图层独立显隐切换栏
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("图层:")
                        .size(11.0)
                        .color(theme::TEXT_SECONDARY),
                );
                // UI 展示顺序与 LayerMask 位序解耦：逐层显式绑定，含义不变
                let ui_layers = [
                    (canvas_2d::BuiltinLayer::Frame, "图框"),
                    (canvas_2d::BuiltinLayer::Outline, "轮廓"),
                    (canvas_2d::BuiltinLayer::Hidden, "隐藏线"),
                    (canvas_2d::BuiltinLayer::Center, "中心线"),
                    (canvas_2d::BuiltinLayer::Dim, "尺寸"),
                    (canvas_2d::BuiltinLayer::Table, "表格"),
                    (canvas_2d::BuiltinLayer::Text, "文字"),
                    (canvas_2d::BuiltinLayer::NozzleTag, "管口位号"),
                    (canvas_2d::BuiltinLayer::Hatch, "剖面线"),
                    (canvas_2d::BuiltinLayer::Lining, "内衬"),
                    (canvas_2d::BuiltinLayer::Weld, "焊缝"),
                    (canvas_2d::BuiltinLayer::Defpoints, "基准点"),
                    (canvas_2d::BuiltinLayer::Watermark, "水印"),
                ];
                for (layer, lbl) in ui_layers {
                    let mut visible = layer_mask.is_visible(canvas_2d::CadLayer::Builtin(layer));
                    if ui
                        .checkbox(&mut visible, RichText::new(lbl).size(11.0))
                        .changed()
                    {
                        layer_mask.set_visible(layer, visible);
                    }
                }
                if ui.small_button("全显").clicked() {
                    *layer_mask = canvas_2d::LayerMask::all();
                }
                if ui.small_button("仅轮廓").clicked() {
                    *layer_mask = canvas_2d::LayerMask::default();
                    for layer in [
                        canvas_2d::BuiltinLayer::Frame,
                        canvas_2d::BuiltinLayer::Outline,
                        canvas_2d::BuiltinLayer::Center,
                        canvas_2d::BuiltinLayer::Dim,
                        canvas_2d::BuiltinLayer::NozzleTag,
                    ] {
                        layer_mask.set_visible(layer, true);
                    }
                }
            });
            ui.separator();

            let active_sheet: Option<Result<&Arc<DrawingSheet>, &str>> =
                cache.as_deref().map(|c| {
                    if *mode == PreviewMode::PartDrawings {
                        c.part_sheets
                            .get(*selected_part_idx)
                            .map(|(_, _, _, s)| s)
                            .ok_or("当前设备未识别到可拆分的独立部件图")
                    } else {
                        c.sheet.as_ref().map_err(String::as_str)
                    }
                });
            if cancelled_now {
                ui.allocate_ui(egui::vec2(ui.available_width(), 160.0), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.label(
                            RichText::new(
                                "已暂停当前 2D 图纸后台重建（参数或版本未变更时不重复启动）",
                            )
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(8.0);
                        if ui.button("重新生成 2D 预览").clicked() {
                            *cancelled_key = None;
                        }
                    });
                });
            } else if rebuilding_now {
                ui.allocate_ui(egui::vec2(ui.available_width(), 160.0), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("图纸重建中…")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                });
            } else {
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
                            sheet,
                            zoom,
                            pan,
                            &DrawingCanvasOptions {
                                dark_bg: *dark_cad_bg,
                                monochrome_print: *monochrome_print,
                                layer_mask: *layer_mask,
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
        },
    );

    // 本弹窗内任何出图选项变更即时同步到全局导出偏好（export_prefs.json），改完即刷新
    if *opts != opts_before {
        app.io.export_prefs.dxf_opts = opts.clone();
    }
}
