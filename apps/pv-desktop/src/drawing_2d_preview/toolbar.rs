//! 双轨 2D 预览窗口顶部工具栏与同源 PDF/DXF/DWG 导出触发逻辑

use crate::PvStudioApp;
use crate::drawing_2d_preview::{Drawing2DPreviewState, PreviewMode};
use egui::{Color32, RichText, Ui};
use pv_engine::ExportCommand;
use pv_export::layout_ir::{
    DrawingTrack, PaperOrientation as LayoutOrientation, PdfExportOptions, StandardPaper,
    export_dual_track_bundle_to_pdf_file, export_dual_track_sheet_to_pdf_file,
    project_dual_track_page_dxf,
};
use pv_ui_kit::canvas_2d;
use pv_ui_kit::theme;

/// 渲染顶部双轨主切换、图幅/打印控制与同源导出按钮栏
pub(super) fn show_top_toolbar(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    cmds: &mut Vec<pv_engine::AppCommand>,
) {
    let prev_mode = state.mode;
    let prev_track = state.active_track;
    let prev_dual = state.use_dual_track_ir;

    ui.horizontal_wrapped(|ui| {
        // 顶层双轨主切：工程图（A轨） | 车间生产图（B轨 6工序）
        let is_eng_track =
            state.use_dual_track_ir && state.active_track == DrawingTrack::Engineering;
        if ui
            .selectable_label(is_eng_track, RichText::new("工程图（A轨）").strong())
            .on_hover_text("单一矢量 IR A 轨：总装工程图（自动续表）+ 独立基础提资图")
            .clicked()
        {
            state.use_dual_track_ir = true;
            state.active_track = DrawingTrack::Engineering;
            state.mode = PreviewMode::Engineering;
            state.selected_dual_sheet_idx = 0;
            state.selected_dual_page_idx = 0;
            state.highlighted_rect = None;
        }
        let is_shop_track =
            state.use_dual_track_ir && state.active_track == DrawingTrack::ShopFabrication;
        if ui
            .selectable_label(
                is_shop_track,
                RichText::new("车间生产图（B轨 6工序）").strong(),
            )
            .on_hover_text("单一矢量 IR B 轨：展开排板/接管马鞍/焊缝NDT/铆焊放线/机加支座/内衬展开")
            .clicked()
        {
            state.use_dual_track_ir = true;
            state.active_track = DrawingTrack::ShopFabrication;
            state.mode = PreviewMode::FabUnfold;
            state.selected_dual_sheet_idx = 0;
            state.selected_dual_page_idx = 0;
            state.highlighted_rect = None;
        }
        ui.separator();

        // 保留既有 4 种经典专项预览入口（零破坏兼容）
        for (target_mode, label) in [
            (PreviewMode::PartDrawings, "独立部件图"),
            (PreviewMode::VisibleProjection, "3D可见轮廓"),
            (PreviewMode::Engineering, "传统总装对照"),
            (PreviewMode::FabUnfold, "传统展开对照"),
        ] {
            let selected = !state.use_dual_track_ir && state.mode == target_mode;
            if ui.selectable_label(selected, label).clicked() {
                state.use_dual_track_ir = false;
                state.mode = target_mode;
            }
        }
        if state.mode != prev_mode
            || state.active_track != prev_track
            || state.use_dual_track_ir != prev_dual
        {
            state.zoom = 1.0;
            state.pan = egui::Vec2::ZERO;
        }
        ui.separator();

        // 双轨图幅与方向参数（全量纳入缓存键，实时驱动同源排版与 PDF 导出）
        if state.use_dual_track_ir {
            ui.label("基准图幅:");
            for p in [
                StandardPaper::A4,
                StandardPaper::A3,
                StandardPaper::A2,
                StandardPaper::A1,
            ] {
                ui.selectable_value(&mut state.dual_track_opts.paper, p, p.label());
            }
            ui.selectable_value(
                &mut state.dual_track_opts.orientation,
                LayoutOrientation::Landscape,
                "横放",
            );
            ui.selectable_value(
                &mut state.dual_track_opts.orientation,
                LayoutOrientation::Portrait,
                "竖放",
            );
            ui.separator();
        } else if state.mode == PreviewMode::FabUnfold {
            ui.label("钢板幅宽(mm):");
            let w_resp = ui.add(
                egui::DragValue::new(&mut state.fab_opts_draft.plate_width_mm)
                    .range(1000.0..=4000.0)
                    .speed(50.0),
            );
            ui.label("最小错缝(mm):");
            let s_resp = ui.add(
                egui::DragValue::new(&mut state.fab_opts_draft.min_long_seam_stagger_mm)
                    .range(100.0..=1200.0)
                    .speed(20.0),
            );
            if (w_resp.drag_stopped()
                || w_resp.lost_focus()
                || s_resp.drag_stopped()
                || s_resp.lost_focus())
                && state.fab_opts_draft != state.fab_opts
            {
                state.fab_opts = state.fab_opts_draft.clone();
                state.dual_track_opts.plate_width_mm = state.fab_opts.plate_width_mm;
                state.dual_track_opts.min_long_seam_stagger_mm =
                    state.fab_opts.min_long_seam_stagger_mm;
            }
            ui.separator();
        }

        // 显示模式与缩放控制
        if ui.checkbox(&mut state.dark_cad_bg, "CAD黑底").clicked() && state.dark_cad_bg {
            state.monochrome_print = false;
        }
        if ui
            .checkbox(&mut state.monochrome_print, "黑白打印检查")
            .on_hover_text("模拟工程出图黑白打印线宽比（同步作用于矢量 PDF 导出）")
            .clicked()
            && state.monochrome_print
        {
            state.dark_cad_bg = false;
        }
        ui.separator();
        if ui.small_button("-").clicked() {
            state.zoom = (state.zoom * 0.8).clamp(0.25, 18.0);
        }
        if ui
            .small_button(format!("{:.0}%", state.zoom * 100.0))
            .clicked()
        {
            state.zoom = 1.0;
            state.pan = egui::Vec2::ZERO;
        }
        if ui.small_button("+").clicked() {
            state.zoom = (state.zoom * 1.25).clamp(0.25, 18.0);
        }

        // 右侧导出操作按钮（优先同源消费当前已预览快照）
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            show_export_buttons(app, ui, state, cmds);
        });
    });
}

/// 渲染导出按钮（一键矢量 PDF + 同源 DXF + 兼容原有 DWG/部件图集导出）
fn show_export_buttons(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    cmds: &mut Vec<pv_engine::AppCommand>,
) {
    let tag = app
        .engine
        .current()
        .map(|t| t.doc.meta.equipment_tag.clone())
        .unwrap_or_else(|| "vessel".to_string());

    if state.use_dual_track_ir {
        let bundle_opt = state
            .cache
            .as_deref()
            .and_then(|c| c.dual_track.as_ref())
            .cloned();
        let has_bundle = bundle_opt.is_some();

        // 一键导出整轨矢量 PDF
        let track_tag = match state.active_track {
            DrawingTrack::Engineering => "A轨工程图",
            DrawingTrack::ShopFabrication => "B轨车间6工序",
        };
        if ui
            .add_enabled(
                has_bundle,
                egui::Button::new(
                    RichText::new(format!("导出{track_tag}矢量 PDF")).color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(186, 48, 38)),
            )
            .on_hover_text("直接从当前预览快照导出多页规范矢量 PDF（真实 ISO 线宽与图幅）")
            .clicked()
            && let Some(bundle) = bundle_opt.as_ref()
        {
            let path = app.export_file_path(&format!("{tag}_{track_tag}.pdf"));
            let pdf_opts = PdfExportOptions {
                monochrome_print: state.monochrome_print,
                layer_mask: state.layer_mask,
                fill_table_headers: true,
                title: format!("{tag} {track_tag}"),
                author: "PVStudio".to_string(),
            };
            match export_dual_track_bundle_to_pdf_file(
                &path,
                bundle,
                Some(state.active_track),
                &pdf_opts,
            ) {
                Ok(bytes) => {
                    let msg = format!("已导出矢量 PDF ({} KB) → {path}", bytes.div_ceil(1024));
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
                Err(e) => {
                    let msg = format!("矢量 PDF 导出失败: {e}");
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
            }
        }

        // 导出当前页签 PDF + 同源 DXF
        if ui
            .add_enabled(
                has_bundle,
                egui::Button::new(RichText::new("导出当前图册 PDF").color(Color32::WHITE))
                    .fill(theme::ACCENT_BLUE),
            )
            .clicked()
            && let Some(bundle) = bundle_opt.as_ref()
            && let Some(sheet) = bundle
                .sheets_for_track(state.active_track)
                .get(state.selected_dual_sheet_idx)
        {
            let path = app.export_file_path(&format!("{}.pdf", sheet.id));
            let pdf_opts = PdfExportOptions {
                monochrome_print: state.monochrome_print,
                layer_mask: state.layer_mask,
                fill_table_headers: true,
                title: format!("{} {}", sheet.id, sheet.title),
                author: "PVStudio".to_string(),
            };
            match export_dual_track_sheet_to_pdf_file(&path, sheet, &pdf_opts) {
                Ok(bytes) => {
                    let msg = format!(
                        "已导出 {} ({} 页, {} KB) → {path}",
                        sheet.id,
                        sheet.planned.pages.len(),
                        bytes.div_ceil(1024)
                    );
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
                Err(e) => {
                    let msg = format!("PDF 导出失败: {e}");
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
            }
        }

        if ui
            .add_enabled(has_bundle, egui::Button::new("导出同源 DXF"))
            .on_hover_text("由当前已预览的同一张矢量 IR 页面直接写出 R12 DXF")
            .clicked()
            && let Some(bundle) = bundle_opt.as_ref()
            && let Some(sheet) = bundle
                .sheets_for_track(state.active_track)
                .get(state.selected_dual_sheet_idx)
            && let Some((dxf_str, _)) = project_dual_track_page_dxf(
                sheet,
                state.selected_dual_page_idx,
                state.opts.encoding,
            )
        {
            let path = app.export_file_path(&format!(
                "{}_P{}.dxf",
                sheet.id,
                state.selected_dual_page_idx + 1
            ));
            match std::fs::write(&path, dxf_str.as_bytes()) {
                Ok(()) => {
                    let msg = format!("已导出同源 DXF → {path}");
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
                Err(e) => {
                    let msg = format!("同源 DXF 写入失败: {e}");
                    state.last_pdf_export_note = Some(msg.clone());
                    app.engine.status_message = msg;
                }
            }
        }
        return;
    }

    // 兼容模式导出按钮
    if state.mode == PreviewMode::Engineering
        && ui
            .add(
                egui::Button::new(RichText::new("导出原生 DWG").color(Color32::WHITE))
                    .fill(Color32::from_rgb(24, 128, 72)),
            )
            .clicked()
    {
        let path = app.export_file_path(&format!("{tag}.dwg"));
        cmds.push(
            ExportCommand::ExportDwg {
                path,
                options: pv_engine::DwgExportOptions {
                    dxf_options: state.opts.clone(),
                    ..Default::default()
                },
            }
            .into(),
        );
    }

    let checked_part_cnt = state.cache.as_deref().map_or(0, |c| {
        c.part_sheets
            .iter()
            .filter(|(pno, _, _, _)| state.checked_parts.contains(pno))
            .count()
    });
    let btn_txt = match state.mode {
        PreviewMode::FabUnfold => "导出环纵焊缝展开图 DXF".to_string(),
        PreviewMode::VisibleProjection => "导出当前可见轮廓 DXF".to_string(),
        PreviewMode::PartDrawings => format!("导出已勾选部件图 ({checked_part_cnt}张 DXF+DWG)"),
        PreviewMode::Engineering => "导出当前 DXF".to_string(),
    };
    let enabled = state.mode != PreviewMode::PartDrawings || checked_part_cnt > 0;
    if ui
        .add_enabled(
            enabled,
            egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE))
                .fill(theme::ACCENT_BLUE),
        )
        .clicked()
    {
        match state.mode {
            PreviewMode::FabUnfold => {
                let path = app.export_file_path(&format!("{tag}_环纵焊缝展开图.dxf"));
                cmds.push(
                    ExportCommand::ExportFabricationDxf {
                        path,
                        options: state.fab_opts.clone(),
                    }
                    .into(),
                );
            }
            PreviewMode::VisibleProjection => {
                let path = app.export_file_path(&format!("{tag}_可见轮廓.dxf"));
                cmds.push(
                    ExportCommand::ExportVisibleProjectionDxf {
                        path,
                        encoding: state.opts.encoding,
                    }
                    .into(),
                );
            }
            PreviewMode::PartDrawings => {
                trigger_part_drawings_export(app, state, &tag);
            }
            PreviewMode::Engineering => {
                let path = app.export_file_path(&format!("{tag}.dxf"));
                cmds.push(
                    ExportCommand::ExportDxf {
                        path,
                        options: state.opts.clone(),
                    }
                    .into(),
                );
            }
        }
    }
}

/// 触发部件图集后台导出（携带与预览缓存完全一致的单张覆盖参数）
fn trigger_part_drawings_export(
    app: &mut PvStudioApp,
    state: &mut Drawing2DPreviewState,
    tag: &str,
) {
    let output_dir = app.export_file_path(&format!("{tag}_部件图集"));
    let selected: Vec<String> = state
        .cache
        .as_deref()
        .map(|c| {
            c.part_sheets
                .iter()
                .filter(|(pno, _, _, _)| state.checked_parts.contains(pno))
                .map(|(pno, _, _, _)| pno.clone())
                .collect()
        })
        .unwrap_or_default();
    if let Some(tab) = app.engine.current() {
        let mut paper_overrides = state.part_paper_overrides.clone();
        paper_overrides.retain(|k, _| selected.iter().any(|s| s == k));
        let mut scale_overrides = state.part_scale_overrides.clone();
        scale_overrides.retain(|k, _| selected.iter().any(|s| s == k));
        let collect_opts = pv_export::dxf::part_drawings::PartDrawingCollectOptions {
            language: pv_engine::DrawingLanguage::Chinese,
            paper_overrides,
            scale_overrides,
            machining_mode: if state.part_machining_not_to_scale {
                pv_export::dxf::part_drawings::MachiningDrawingMode::NotToScaleSchematic
            } else {
                pv_export::dxf::part_drawings::MachiningDrawingMode::Proportional
            },
        };
        let doc_snap = tab.doc.clone();
        let scene_snap = tab.scene.clone();
        let uid = tab.tab_uid;
        let rev = tab.scene.revision;
        let encoding = state.opts.encoding;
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
        let hint = format!("已后台导出部件图集（{sel_count} 张 DXF+DWG）→ {output_dir}");
        state.last_part_export_note = Some(hint.clone());
        app.engine.status_message = hint;
    }
}

/// 渲染 CAD 14 标准图层显隐切换栏
pub(super) fn show_layer_mask_bar(ui: &mut Ui, layer_mask: &mut canvas_2d::LayerMask) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("图层:")
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
        );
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
        if ui.small_button("轮廓与标注").clicked() {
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
}
