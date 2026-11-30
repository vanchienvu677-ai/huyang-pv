//! 2D 工程施工图 & 3D 直出筒体环纵焊缝展开图实时矢量预览弹窗与画布渲染器
//!
//! 从 `project_dialogs.rs` 独立拆出，聚焦 2D 矢量图元缓存、视口裁剪、预裁剪线型与 14 图层显隐控制。

use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, RichText, Stroke};
use pv_engine::{
    DrawingLanguage, DrawingSheet, DxfExportOptions, Entity2D, ExportCommand,
    FabricationDxfOptions, PaperSize, ShellWeldSeamReport, TextAlign,
};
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
    pub mode: PreviewMode,
    /// 独立部件图模式下当前选中的部件图索引
    pub selected_part_idx: usize,
    /// 当前部件图勾选状态绑定的文档 `tab_uid`（切换文档时自动重置，防止跨文档串态）
    pub parts_tab_uid: Option<u64>,
    /// 独立部件图模式下用户勾选待导出的零件图号集合
    pub checked_parts: std::collections::BTreeSet<String>,
    /// 已见过的零件图号集合（新增部件图默认自动勾选，不覆盖用户手动取消的项）
    pub known_parts: std::collections::BTreeSet<String>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    pub dark_cad_bg: bool,
    /// VCAD 白底纯黑打印校对模式（按 2:1 粗细比模拟出图效果）
    pub monochrome_print: bool,
    pub layer_mask: [bool; 14],
    pub cache: Option<Box<Drawing2DPreviewCache>>,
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
            mode,
            selected_part_idx: 0,
            parts_tab_uid: None,
            checked_parts: std::collections::BTreeSet::new(),
            known_parts: std::collections::BTreeSet::new(),
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            dark_cad_bg: true,
            monochrome_print: false,
            layer_mask: [true; 14],
            cache: None,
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
        mode,
        selected_part_idx,
        parts_tab_uid,
        checked_parts,
        known_parts,
        zoom,
        pan,
        dark_cad_bg,
        monochrome_print,
        layer_mask,
        cache,
    } = state;

    let prev_mode = *mode;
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
                        ui.add(
                            egui::DragValue::new(&mut fab_opts.plate_width_mm)
                                .range(1000.0..=4000.0)
                                .speed(50.0),
                        );
                        ui.label("最小错缝(mm):");
                        ui.add(
                            egui::DragValue::new(&mut fab_opts.min_long_seam_stagger_mm)
                                .range(100.0..=1200.0)
                                .speed(20.0),
                        );
                    }
                    PreviewMode::Engineering => {
                        ui.label("图幅:");
                        ui.selectable_value(&mut opts.paper_size, None, "自动");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A0), "A0");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A1), "A1");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A2), "A2");
                        ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A3), "A3");
                        ui.separator();
                        ui.label("比例:");
                        ui.selectable_value(&mut opts.forced_scale, None, "自动");
                        for s in [10.0, 20.0, 25.0, 50.0] {
                            ui.selectable_value(&mut opts.forced_scale, Some(s), format!("1:{s:.0}"));
                        }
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
                                cmds.push(ExportCommand::ExportPartDrawings {
                                    output_dir,
                                    encoding: opts.encoding,
                                    also_export_dwg: true,
                                    dwg_version: pv_engine::DwgVersion::R2018,
                                    selected_part_nos: Some(selected),
                                }
                                .into());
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
                    let mut part_sheets = Vec::new();
                    let sheet = match *mode {
                        PreviewMode::FabUnfold => tab
                            .build_fabrication_dxf_preview_sheet(fab_opts)
                            .map(Arc::new),
                        PreviewMode::VisibleProjection => {
                            tab.build_visible_projection_preview_sheet().map(Arc::new)
                        }
                        PreviewMode::Engineering => tab.build_dxf_preview_sheet(opts).map(Arc::new),
                        PreviewMode::PartDrawings => {
                            part_sheets = tab.build_part_drawing_preview_entries();
                            let active_nos: std::collections::BTreeSet<&str> = part_sheets
                                .iter()
                                .map(|(pno, _, _, _)| pno.as_str())
                                .collect();
                            checked_parts.retain(|p| active_nos.contains(p.as_str()));
                            known_parts.retain(|p| active_nos.contains(p.as_str()));
                            for (pno, _, _, _) in &part_sheets {
                                if known_parts.insert(pno.clone()) {
                                    checked_parts.insert(pno.clone());
                                }
                            }
                            part_sheets
                                .first()
                                .map(|(_, _, _, s)| Arc::clone(s))
                                .ok_or_else(|| "当前设备未识别到可拆分的独立部件图".to_string())
                        }
                    };
                    let seam_report = if *mode == PreviewMode::FabUnfold {
                        Some(tab.analyze_shell_weld_seams(fab_opts))
                    } else {
                        None
                    };
                    *cache = Some(Box::new(Drawing2DPreviewCache {
                        key: desired_key,
                        sheet,
                        part_sheets,
                        seam_report,
                    }));
                }
            } else {
                *cache = None;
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

            // CAD 14 标准工程图层独立显隐切换栏
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("图层:")
                        .size(11.0)
                        .color(theme::TEXT_SECONDARY),
                );
                let labels = [
                    "图框",
                    "轮廓",
                    "隐藏线",
                    "中心线",
                    "尺寸",
                    "表格",
                    "文字",
                    "管口位号",
                    "剖面线",
                    "内衬",
                    "焊缝",
                    "基准点",
                    "水印",
                ];
                for (idx, lbl) in labels.iter().enumerate() {
                    ui.checkbox(&mut layer_mask[idx], RichText::new(*lbl).size(11.0));
                }
                if ui.small_button("全显").clicked() {
                    *layer_mask = [true; 14];
                }
                if ui.small_button("仅轮廓").clicked() {
                    *layer_mask = [false; 14];
                    layer_mask[0] = true;
                    layer_mask[1] = true;
                    layer_mask[3] = true;
                    layer_mask[4] = true;
                    layer_mask[7] = true;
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
                    render_2d_drawing_canvas(
                        ui,
                        sheet,
                        zoom,
                        pan,
                        *dark_cad_bg,
                        *monochrome_print,
                        *layer_mask,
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
        },
    );
}

/// Liang-Barsky 2D 线段视口裁剪（在 CPU 端先裁掉视口外线段，杜绝放大时虚线/点划线分段爆炸）
fn clip_segment_to_rect(
    a: egui::Pos2,
    b: egui::Pos2,
    clip: egui::Rect,
) -> Option<(egui::Pos2, egui::Pos2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;

    let checks = [
        (-dx, a.x - clip.min.x),
        (dx, clip.max.x - a.x),
        (-dy, a.y - clip.min.y),
        (dy, clip.max.y - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((
        egui::pos2(a.x + t0 * dx, a.y + t0 * dy),
        egui::pos2(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

/// 绘制已裁剪至视口内的 CAD 点划线（中心线）或虚线（内衬/隐藏线）
fn draw_cad_patterned_line(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    stroke: Stroke,
    dash_dot: bool,
) {
    const MAX_DASH_SEGMENTS: usize = 256;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 2.0 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    // 当单条可见线段极长时自动放大步长，确保单线分段数有硬上限
    let min_step = len / (MAX_DASH_SEGMENTS as f32);
    let gap = 3.5_f32.max(min_step * 0.35);
    let mut t = 0.0_f32;
    let mut long_seg = true;
    let mut count = 0_usize;
    while t < len && count < MAX_DASH_SEGMENTS {
        let base_seg: f32 = if dash_dot {
            if long_seg { 10.0 } else { 2.0 }
        } else {
            6.0
        };
        let seg = base_seg.max(min_step * 0.65);
        let t1 = (t + seg).min(len);
        painter.line_segment(
            [
                egui::pos2(a.x + ux * t, a.y + uy * t),
                egui::pos2(a.x + ux * t1, a.y + uy * t1),
            ],
            stroke,
        );
        t = t1 + gap;
        long_seg = !long_seg;
        count += 1;
    }
}

/// 所见即所得 2D CAD 工程图纸矢量画布渲染器（光标中心滚轮缩放 + 拖曳平移 + 视口裁剪 + 图层显隐 + 线型 + 坐标 HUD）
fn render_2d_drawing_canvas(
    ui: &mut egui::Ui,
    sheet: &DrawingSheet,
    zoom: &mut f32,
    pan: &mut egui::Vec2,
    dark_cad_bg: bool,
    monochrome_print: bool,
    layer_mask: [bool; 14],
) {
    let desired = egui::vec2(
        ui.available_width().max(320.0),
        (ui.available_height() - 6.0).max(380.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());
    if resp.double_clicked() {
        *zoom = 1.0;
        *pan = egui::Vec2::ZERO;
    }
    if resp.dragged() {
        *pan += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_zoom = *zoom;
            let factor = (1.0 + scroll * 0.0018).clamp(0.75, 1.35);
            let new_zoom = (old_zoom * factor).clamp(0.25, 18.0);
            if let Some(pointer) = resp.hover_pos() {
                let rel = pointer - (rect.center() + *pan);
                *pan -= rel * (new_zoom / old_zoom - 1.0);
            }
            *zoom = new_zoom;
        }
    }

    let bg = if monochrome_print {
        Color32::WHITE
    } else if dark_cad_bg {
        Color32::from_rgb(20, 24, 30)
    } else {
        Color32::from_rgb(252, 253, 255)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(3), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    if !sheet.extents.is_valid() {
        return;
    }

    let world_w = sheet.extents.width().max(1.0) as f32;
    let world_h = sheet.extents.height().max(1.0) as f32;
    let pad = 18.0_f32;
    let base_scale = ((rect.width() - 2.0 * pad) / world_w)
        .min((rect.height() - 2.0 * pad) / world_h)
        .max(1e-5);
    let px_per_mm = base_scale * (*zoom);

    let world_cx = 0.5 * (sheet.extents.min_x + sheet.extents.max_x) as f32;
    let world_cy = 0.5 * (sheet.extents.min_y + sheet.extents.max_y) as f32;
    let center = rect.center() + *pan;

    let to_screen = |wx: f64, wy: f64| -> egui::Pos2 {
        egui::pos2(
            center.x + ((wx as f32) - world_cx) * px_per_mm,
            center.y - ((wy as f32) - world_cy) * px_per_mm,
        )
    };

    let clip_rect = rect.expand(3.0);
    let text_clip_rect = rect.expand2(egui::vec2(260.0, 40.0));

    let layer_visible = |layer: &str| -> bool {
        let idx = match layer {
            "PV_FRAME" => 0,
            "PV_OUTLINE" => 1,
            "PV_HIDDEN" => 2,
            "PV_CENTER" => 3,
            "PV_DIM" => 4,
            "PV_TABLE" => 5,
            "PV_TEXT" => 6,
            "PV_NOZZLE_TAG" => 7,
            "PV_HATCH" => 8,
            "PV_LINING" => 9,
            "PV_WELD" => 10,
            "PV_DEFPOINTS" => 11,
            "PV_WATERMARK" => 12,
            _ => return true,
        };
        layer_mask[idx]
    };

    let layer_color = |layer: &str| -> Color32 {
        if monochrome_print {
            match layer {
                "PV_FRAME" | "PV_OUTLINE" => Color32::from_rgb(12, 14, 18),
                "PV_HIDDEN" | "PV_HATCH" => Color32::from_rgb(96, 102, 112),
                "PV_WATERMARK" => Color32::from_rgba_unmultiplied(150, 155, 165, 90),
                _ => Color32::from_rgb(28, 32, 38),
            }
        } else if dark_cad_bg {
            match layer {
                "PV_FRAME" => Color32::from_rgb(185, 200, 218),
                "PV_OUTLINE" => Color32::from_rgb(245, 248, 252),
                "PV_HIDDEN" => Color32::from_rgb(142, 156, 174),
                "PV_CENTER" => Color32::from_rgb(232, 92, 92),
                "PV_DIM" => Color32::from_rgb(76, 212, 128),
                "PV_TABLE" => Color32::from_rgb(138, 178, 224),
                "PV_TEXT" => Color32::from_rgb(240, 224, 136),
                "PV_NOZZLE_TAG" => Color32::from_rgb(112, 198, 255),
                "PV_HATCH" => Color32::from_rgb(132, 146, 162),
                "PV_LINING" => Color32::from_rgb(236, 128, 216),
                "PV_WELD" => Color32::from_rgb(245, 166, 66),
                "PV_WATERMARK" => Color32::from_rgba_unmultiplied(150, 160, 175, 72),
                _ => Color32::from_rgb(200, 210, 220),
            }
        } else {
            match layer {
                "PV_FRAME" => Color32::from_rgb(45, 58, 74),
                "PV_OUTLINE" => Color32::from_rgb(18, 24, 34),
                "PV_HIDDEN" => Color32::from_rgb(112, 124, 138),
                "PV_CENTER" => Color32::from_rgb(196, 42, 42),
                "PV_DIM" => Color32::from_rgb(18, 138, 66),
                "PV_TABLE" => Color32::from_rgb(48, 92, 152),
                "PV_TEXT" => Color32::from_rgb(30, 40, 56),
                "PV_NOZZLE_TAG" => Color32::from_rgb(18, 96, 186),
                "PV_HATCH" => Color32::from_rgb(122, 134, 148),
                "PV_LINING" => Color32::from_rgb(168, 36, 148),
                "PV_WELD" => Color32::from_rgb(198, 108, 16),
                "PV_WATERMARK" => Color32::from_rgba_unmultiplied(140, 150, 165, 88),
                _ => Color32::from_rgb(60, 72, 86),
            }
        }
    };

    for ent in &sheet.entities {
        let ent_layer = match ent {
            Entity2D::Line { layer, .. }
            | Entity2D::Circle { layer, .. }
            | Entity2D::Arc { layer, .. }
            | Entity2D::Polyline { layer, .. }
            | Entity2D::Text { layer, .. } => *layer,
        };
        if !layer_visible(ent_layer) {
            continue;
        }
        match ent {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                ..
            } => {
                let p1 = to_screen(*x1, *y1);
                let p2 = to_screen(*x2, *y2);
                let Some((c1, c2)) = clip_segment_to_rect(p1, p2, clip_rect) else {
                    continue;
                };
                let col = layer_color(layer);
                if *layer == "PV_CENTER" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.85, col), true);
                } else if *layer == "PV_LINING" || *layer == "PV_HIDDEN" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.85, col), false);
                } else {
                    let width = if *layer == "PV_OUTLINE" || *layer == "PV_FRAME" {
                        if monochrome_print { 1.75 } else { 1.45 }
                    } else {
                        0.85
                    };
                    painter.line_segment([c1, c2], Stroke::new(width, col));
                }
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
                ..
            } => {
                let r_px = (*radius as f32) * px_per_mm;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                painter.circle_stroke(c, r_px, Stroke::new(1.1, layer_color(layer)));
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                let r_px = (*radius as f32) * px_per_mm;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                let mut span = end_angle_deg - start_angle_deg;
                if span <= 0.0 {
                    span += 360.0;
                }
                let arc_px = r_px * (span as f32).to_radians();
                let segs = ((arc_px / 6.0).ceil() as usize).clamp(4, 48);
                let mut pts = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let ang = (start_angle_deg + span * (i as f64 / segs as f64)).to_radians();
                    pts.push(to_screen(cx + radius * ang.cos(), cy + radius * ang.sin()));
                }
                let col = layer_color(layer);
                if *layer == "PV_CENTER" || *layer == "PV_HIDDEN" || *layer == "PV_LINING" {
                    let dash_dot = *layer == "PV_CENTER";
                    for w in pts.windows(2) {
                        if let Some((c1, c2)) = clip_segment_to_rect(w[0], w[1], clip_rect) {
                            draw_cad_patterned_line(
                                &painter,
                                c1,
                                c2,
                                Stroke::new(0.95, col),
                                dash_dot,
                            );
                        }
                    }
                } else {
                    painter.add(egui::Shape::line(pts, Stroke::new(1.1, col)));
                }
            }
            Entity2D::Polyline {
                layer,
                points,
                closed,
                ..
            } => {
                if points.len() >= 2 {
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for &(x, y) in points {
                        let sp = to_screen(x, y);
                        min_x = min_x.min(sp.x);
                        min_y = min_y.min(sp.y);
                        max_x = max_x.max(sp.x);
                        max_y = max_y.max(sp.y);
                    }
                    if max_x < clip_rect.min.x
                        || min_x > clip_rect.max.x
                        || max_y < clip_rect.min.y
                        || min_y > clip_rect.max.y
                    {
                        continue;
                    }
                    let mut pts = Vec::with_capacity(points.len() + usize::from(*closed));
                    for &(x, y) in points {
                        pts.push(to_screen(x, y));
                    }
                    if *closed && let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                    let col = layer_color(layer);
                    if *layer == "PV_CENTER" || *layer == "PV_HIDDEN" || *layer == "PV_LINING" {
                        let dash_dot = *layer == "PV_CENTER";
                        for w in pts.windows(2) {
                            if let Some((c1, c2)) = clip_segment_to_rect(w[0], w[1], clip_rect) {
                                draw_cad_patterned_line(
                                    &painter,
                                    c1,
                                    c2,
                                    Stroke::new(0.95, col),
                                    dash_dot,
                                );
                            }
                        }
                    } else {
                        let width = if *layer == "PV_OUTLINE" || *layer == "PV_FRAME" {
                            1.3
                        } else {
                            1.05
                        };
                        painter.add(egui::Shape::line(pts, Stroke::new(width, col)));
                    }
                }
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                rotation_deg,
                align,
                content,
                ..
            } => {
                let raw_px = (*height as f32) * px_per_mm * 1.15;
                if raw_px < 4.0 {
                    continue;
                }
                let font_px = raw_px.clamp(5.0, 96.0);
                let sp = to_screen(*x, *y);
                if !text_clip_rect.contains(sp) {
                    continue;
                }
                let col = layer_color(layer);
                if rotation_deg.abs() > 0.5 {
                    let galley = painter.layout_no_wrap(
                        content.clone(),
                        egui::FontId::proportional(font_px),
                        col,
                    );
                    let sz = galley.size();
                    let ox = match align {
                        TextAlign::Left => 0.0,
                        TextAlign::Center => -sz.x * 0.5,
                        TextAlign::Right => -sz.x,
                    };
                    let oy = -sz.y;
                    let angle_rad = -(*rotation_deg as f32).to_radians();
                    let (sin_a, cos_a) = angle_rad.sin_cos();
                    let pos = egui::pos2(
                        sp.x + ox * cos_a - oy * sin_a,
                        sp.y + ox * sin_a + oy * cos_a,
                    );
                    painter
                        .add(egui::epaint::TextShape::new(pos, galley, col).with_angle(angle_rad));
                } else {
                    let anchor = match align {
                        TextAlign::Left => egui::Align2::LEFT_BOTTOM,
                        TextAlign::Center => egui::Align2::CENTER_BOTTOM,
                        TextAlign::Right => egui::Align2::RIGHT_BOTTOM,
                    };
                    painter.text(
                        sp,
                        anchor,
                        content,
                        egui::FontId::proportional(font_px),
                        col,
                    );
                }
            }
        }
    }

    // 右下角 CAD 实时坐标与缩放比 HUD 胶囊
    let hud_text = if let Some(ptr) = resp.hover_pos() {
        let wx = ((ptr.x - center.x) / px_per_mm) + world_cx;
        let wy = ((center.y - ptr.y) / px_per_mm) + world_cy;
        format!(
            "X: {wx:.0} mm   Y: {wy:.0} mm   |   缩放 {:.0}%",
            *zoom * 100.0
        )
    } else {
        format!("比例 1:{:.0}   |   缩放 {:.0}%", sheet.scale, *zoom * 100.0)
    };
    let hud_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 255.0, rect.bottom() - 24.0),
        egui::vec2(248.0, 19.0),
    );
    let hud_bg = if dark_cad_bg {
        Color32::from_rgba_unmultiplied(15, 22, 32, 210)
    } else {
        Color32::from_rgba_unmultiplied(242, 246, 252, 225)
    };
    let hud_fg = if dark_cad_bg {
        Color32::from_rgb(210, 224, 240)
    } else {
        theme::TEXT_PRIMARY
    };
    painter.rect_filled(hud_rect, CornerRadius::same(4), hud_bg);
    painter.rect_stroke(
        hud_rect,
        CornerRadius::same(4),
        Stroke::new(0.8, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
    painter.text(
        hud_rect.center(),
        egui::Align2::CENTER_CENTER,
        hud_text,
        egui::FontId::proportional(10.5),
        hud_fg,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_segment_handles_inside_outside_and_crossing() {
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));

        // 完全在视口外
        assert!(
            clip_segment_to_rect(egui::pos2(-50.0, 10.0), egui::pos2(-10.0, 90.0), clip).is_none()
        );

        // 完全在视口内
        let inside = clip_segment_to_rect(egui::pos2(10.0, 20.0), egui::pos2(80.0, 90.0), clip);
        assert_eq!(
            inside,
            Some((egui::pos2(10.0, 20.0), egui::pos2(80.0, 90.0)))
        );

        // 水平跨越视口左右边界
        let cross = clip_segment_to_rect(egui::pos2(-50.0, 50.0), egui::pos2(150.0, 50.0), clip);
        assert_eq!(
            cross,
            Some((egui::pos2(0.0, 50.0), egui::pos2(100.0, 50.0)))
        );
    }
}
