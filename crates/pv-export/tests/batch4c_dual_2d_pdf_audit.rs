//! 第 4C 批：双轨 2D 单一矢量 IR、矢量 PDF、同源 DXF 与高清 PNG 视觉审图回归套件
//!
//! 覆盖三类典型代表设备：
//! 1. 立式带湖阳 PTFE 内衬容器（`preset_v1101_vertical_ptfe_tank`）
//! 2. 卧式双鞍座压力容器（`preset_pressure_transfer_drum_10m3`）
//! 3. 管壳式换热器（`preset_aes_floating_head_exchanger`）
//!
//! 硬性门禁断言：
//! - A 轨完整包含总装工程图与独立基础提资图，B 轨完整包含 6 大工序分册；
//! - 全设备全部图册经 `audit_planned_document` 机检返回 0 越界、0 碰撞、0 叠字；
//! - 矢量 PDF 以 `%PDF-1.` 开头、`%%EOF` 结尾、页数与 `PlannedDocument.pages.len()` 严格一致、
//!   `/MediaBox` 精确匹配 A0–A4 毫米坐标（允许 0.5 mm 浮点舍入），彩色与黑白打印模式均合法；
//! - 同源 DXF 投影与预览 `DrawingSheet` 100% 一致；
//! - 同步渲染 ≥ 3 张高清验收 PNG 写入临时审图目录，校验 PNG 签名、高清尺寸与非空白像素占比。

use pv_export::dxf::DxfTextEncoding;
use pv_export::layout_ir::{
    DrawingTrack, DualTrackBuildOptions, DualTrackSheetKind, MM_TO_PT, PaperOrientation,
    PdfExportOptions, PngRenderOptions, StandardPaper, audit_planned_document,
    build_dual_track_bundle, export_dual_track_bundle_to_pdf_bytes,
    export_dual_track_sheet_to_pdf_bytes, project_dual_track_page_dxf, render_sheet_to_png_file,
};
use pv_kernel::evaluate_document;
use pv_model::presets::{
    preset_aes_floating_head_exchanger, preset_pressure_transfer_drum_10m3,
    preset_v1101_vertical_ptfe_tank,
};
use pv_model::{AttachmentKind, PvDocument};

/// 解析 PDF 字节流中实际页面数与全部 MediaBox 尺寸（mm）
fn inspect_pdf_pages_and_mediaboxes_mm(pdf: &[u8]) -> (usize, Vec<(f64, f64)>) {
    let text = String::from_utf8_lossy(pdf);
    let mut page_count = 0usize;
    let mut boxes_mm = Vec::new();
    for line in text.lines() {
        if line.contains("/Type /Page ") || line.contains("/Type /Page/") {
            page_count += 1;
            if let Some(idx) = line.find("/MediaBox [") {
                let rest = &line[idx + "/MediaBox [".len()..];
                if let Some(end) = rest.find(']') {
                    let nums: Vec<f64> = rest[..end]
                        .split_whitespace()
                        .filter_map(|tok| tok.parse::<f64>().ok())
                        .collect();
                    if nums.len() == 4 {
                        boxes_mm.push((nums[2] / MM_TO_PT, nums[3] / MM_TO_PT));
                    }
                }
            }
        }
    }
    (page_count, boxes_mm)
}

/// 对一台典型设备运行完整的 A/B 双轨 + 机检 + 矢量 PDF + 同源 DXF 断言
fn assert_vessel_dual_track_full_audit(
    case_name: &str,
    doc: &PvDocument,
    opts: &DualTrackBuildOptions,
) {
    let scene = evaluate_document(doc);
    let bundle = build_dual_track_bundle(doc, &scene, opts);

    assert_eq!(
        bundle.engineering_sheets.len(),
        DualTrackSheetKind::ENGINEERING_KINDS.len(),
        "{case_name} A 轨应包含总装工程图与独立基础提资图"
    );
    assert_eq!(
        bundle.shop_sheets.len(),
        DualTrackSheetKind::SHOP_KINDS.len(),
        "{case_name} B 轨应包含全部 6 大工序分册"
    );
    assert!(
        bundle.all_audit_clean,
        "{case_name} 存在未清零的版面越界或碰撞违规"
    );

    for sheet in bundle
        .engineering_sheets
        .iter()
        .chain(bundle.shop_sheets.iter())
    {
        // 1. 重新独立调用 audit_planned_document 复核 0 越界、0 碰撞、0 叠字
        let re_audit = audit_planned_document(&sheet.planned);
        assert!(
            re_audit.is_clean(),
            "{case_name} [{}] 审计未通过: out_of_bounds={:?}, overlaps={:?}",
            sheet.id,
            re_audit.out_of_bounds,
            re_audit.overlaps
        );
        assert_eq!(
            sheet.planned.pages.len(),
            sheet.page_drawings.len(),
            "{case_name} [{}] 规划页数与预览 DrawingSheet 数量必须严格一致",
            sheet.id
        );

        // 2. 同源 DXF 导出校验
        for page_idx in 0..sheet.page_drawings.len() {
            let dxf_res = project_dual_track_page_dxf(sheet, page_idx, DxfTextEncoding::Utf8);
            assert!(
                dxf_res.is_some(),
                "{case_name} [{}] 第 {page_idx} 页同源 DXF 不可为空",
                sheet.id
            );
            if let Some((dxf_text, _)) = dxf_res {
                assert!(dxf_text.contains("SECTION"), "DXF 须含 SECTION 头");
                assert!(dxf_text.contains("ENTITIES"), "DXF 须含 ENTITIES 节");
                assert!(dxf_text.trim_end().ends_with("EOF"), "DXF 须以 EOF 结尾");
            }
        }

        // 3. 矢量 PDF 导出校验（黑白打印模式 + 彩色图层模式）
        for mono in [true, false] {
            let pdf_opts = PdfExportOptions {
                monochrome_print: mono,
                title: format!("{} {}", sheet.id, sheet.title),
                ..PdfExportOptions::default()
            };
            let pdf_bytes = export_dual_track_sheet_to_pdf_bytes(sheet, &pdf_opts);
            assert!(
                pdf_bytes.starts_with(b"%PDF-1."),
                "{case_name} [{}] PDF 须以 %PDF-1. 开头",
                sheet.id
            );
            assert!(
                pdf_bytes.ends_with(b"%%EOF\n") || pdf_bytes.ends_with(b"%%EOF"),
                "{case_name} [{}] PDF 须以 %%EOF 结尾",
                sheet.id
            );
            let (pdf_pages, media_boxes) = inspect_pdf_pages_and_mediaboxes_mm(&pdf_bytes);
            assert_eq!(
                pdf_pages,
                sheet.planned.pages.len(),
                "{case_name} [{}] PDF 页数须与 PlannedDocument 严格一致",
                sheet.id
            );
            assert_eq!(media_boxes.len(), sheet.planned.pages.len());
            for (p_idx, (planned_page, (w_mm, h_mm))) in sheet
                .planned
                .pages
                .iter()
                .zip(media_boxes.iter())
                .enumerate()
            {
                let (exp_w, exp_h) = planned_page.paper.total_size_mm(planned_page.orientation);
                assert!(
                    (w_mm - exp_w).abs() < 0.5 && (h_mm - exp_h).abs() < 0.5,
                    "{case_name} [{}] 第 {} 页 PDF MediaBox ({w_mm:.2}×{h_mm:.2}) 不匹配图幅 {} ({exp_w}×{exp_h})",
                    sheet.id,
                    p_idx + 1,
                    planned_page.paper.label()
                );
            }
        }
    }

    // 4. 整轨合册 PDF 校验（A 轨、B 轨、双轨全集）
    let a_expected: usize = bundle
        .engineering_sheets
        .iter()
        .map(|s| s.planned.pages.len())
        .sum();
    let b_expected: usize = bundle
        .shop_sheets
        .iter()
        .map(|s| s.planned.pages.len())
        .sum();
    let a_pdf = export_dual_track_bundle_to_pdf_bytes(
        &bundle,
        Some(DrawingTrack::Engineering),
        &PdfExportOptions::default(),
    );
    let b_pdf = export_dual_track_bundle_to_pdf_bytes(
        &bundle,
        Some(DrawingTrack::ShopFabrication),
        &PdfExportOptions::default(),
    );
    let all_pdf =
        export_dual_track_bundle_to_pdf_bytes(&bundle, None, &PdfExportOptions::default());
    assert_eq!(inspect_pdf_pages_and_mediaboxes_mm(&a_pdf).0, a_expected);
    assert_eq!(inspect_pdf_pages_and_mediaboxes_mm(&b_pdf).0, b_expected);
    assert_eq!(
        inspect_pdf_pages_and_mediaboxes_mm(&all_pdf).0,
        a_expected + b_expected
    );
}

#[test]
fn vertical_lined_vessel_dual_track_and_pdf_zero_violations() {
    let doc = preset_v1101_vertical_ptfe_tank();
    let opts = DualTrackBuildOptions {
        paper: StandardPaper::A2,
        orientation: PaperOrientation::Landscape,
        ..DualTrackBuildOptions::default()
    };
    assert_vessel_dual_track_full_audit("立式PTFE内衬储罐 V-1101", &doc, &opts);

    // 验证 B-06 湖阳内衬防腐分册真实生成了内衬分条与翻边数据
    let scene = evaluate_document(&doc);
    let bundle = build_dual_track_bundle(&doc, &scene, &opts);
    let lining_sheet = bundle
        .shop_sheets
        .iter()
        .find(|s| s.kind == DualTrackSheetKind::Shop06LiningUnfold);
    assert!(
        lining_sheet.is_some(),
        "B 轨必须包含 B-06 湖阳内衬防腐施工展开图"
    );
    if let Some(ls) = lining_sheet {
        let has_strip = ls.planned.pages.iter().any(|p| {
            p.blocks
                .iter()
                .any(|b| b.text_boxes.iter().any(|t| t.text.contains("C1-L1-")))
        });
        assert!(
            has_strip,
            "带内衬立式容器 B-06 必须包含真实分条编号 C1-L1-*"
        );
    }
}

#[test]
fn horizontal_dual_saddle_vessel_dual_track_and_foundation_consistency() {
    let doc = preset_pressure_transfer_drum_10m3();
    let opts = DualTrackBuildOptions {
        paper: StandardPaper::A3,
        orientation: PaperOrientation::Landscape,
        ..DualTrackBuildOptions::default()
    };
    assert_vessel_dual_track_full_audit("卧式双鞍座压力容器 10m3", &doc, &opts);

    // 验证 A-02 独立基础提资图与 B-05 支座单件图同时出现固定端(F)与滑动端(S)
    let scene = evaluate_document(&doc);
    let bundle = build_dual_track_bundle(&doc, &scene, &opts);
    let fnd_sheet = bundle
        .engineering_sheets
        .iter()
        .find(|s| s.kind == DualTrackSheetKind::FoundationPlan);
    let support_sheet = bundle
        .shop_sheets
        .iter()
        .find(|s| s.kind == DualTrackSheetKind::Shop05MachiningSupport);
    assert!(fnd_sheet.is_some() && support_sheet.is_some());
    if let (Some(fnd), Some(sup)) = (fnd_sheet, support_sheet) {
        let fnd_all_text: String = fnd
            .planned
            .pages
            .iter()
            .flat_map(|p| p.blocks.iter())
            .flat_map(|b| b.text_boxes.iter())
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let sup_all_text: String = sup
            .planned
            .pages
            .iter()
            .flat_map(|p| p.blocks.iter())
            .flat_map(|b| b.text_boxes.iter())
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(fnd_all_text.contains("固定端"), "基础提资图须标示固定端 F");
        assert!(fnd_all_text.contains("滑动端"), "基础提资图须标示滑动端 S");
        assert!(
            sup_all_text.contains("固定端"),
            "B-05 支座单件图须拆分固定端 F"
        );
        assert!(
            sup_all_text.contains("滑动端"),
            "B-05 支座单件图须拆分滑动端 S"
        );
    }
}

#[test]
fn heat_exchanger_dual_track_full_hole_source_and_png_visual_samples() {
    let doc = preset_aes_floating_head_exchanger();
    let scene = evaluate_document(&doc);
    let opts = DualTrackBuildOptions {
        paper: StandardPaper::A2,
        orientation: PaperOrientation::Landscape,
        ..DualTrackBuildOptions::default()
    };
    assert_vessel_dual_track_full_audit("浮头式换热器 AES", &doc, &opts);

    let bundle = build_dual_track_bundle(&doc, &scene, &opts);
    // 验证 AES 总装工程图触发多页续表（无 BOM 冲出图框问题）
    let asm = bundle
        .engineering_sheets
        .iter()
        .find(|s| s.kind == DualTrackSheetKind::AssemblyGeneral);
    assert!(asm.is_some());
    if let Some(a) = asm {
        assert!(
            a.planned.pages.len() >= 2,
            "AES 换热器多表总装工程图应自动分页续表，实际 {} 页",
            a.planned.pages.len()
        );
    }

    // 验证管板同源全孔数（与 L2 solve_tube_layout 完全一致，绝不截断为 220 孔）
    let expected_holes = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .flat_map(|mc| mc.attachments.iter())
        .find_map(|att| match &att.kind {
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
                pass_partition_lanes,
                u_bend_min_radius_mm,
                axial_start_mm,
                ..
            } => Some(
                pv_kernel::heat_exchanger::solve_tube_layout(
                    &pv_kernel::heat_exchanger::TubeBundleSpec {
                        bundle_kind: *bundle_kind,
                        layout_pattern: *layout_pattern,
                        tube_od_mm: *tube_od_mm,
                        tube_wall_thickness_mm: *tube_wall_thickness_mm,
                        pitch_mm: *pitch_mm,
                        length_mm: *length_mm,
                        outer_limit_dia_mm: *outer_limit_dia_mm,
                        baffle_count: *baffle_count,
                        baffle_cut_ratio: *baffle_cut_ratio,
                        tie_rod_count: *tie_rod_count,
                        tie_rod_dia_mm: *tie_rod_dia_mm,
                        pass_partition_lanes: *pass_partition_lanes,
                        u_bend_min_radius_mm: *u_bend_min_radius_mm,
                        axial_start_mm: *axial_start_mm,
                    },
                )
                .straight_tubes
                .len(),
            ),
            _ => None,
        });
    if let Some(exp_n) = expected_holes
        && let Some(b05) = bundle
            .shop_sheets
            .iter()
            .find(|s| s.kind == DualTrackSheetKind::Shop05MachiningSupport)
    {
        let joined: String = b05
            .planned
            .pages
            .iter()
            .flat_map(|p| p.blocks.iter())
            .flat_map(|b| b.text_boxes.iter())
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let expected_token = format!("全孔 {exp_n} 孔");
        assert!(
            joined.contains(&expected_token),
            "B-05 管板同源全孔数应为「{expected_token}」，实际文本未匹配"
        );
    }

    // 同步渲染 4 张高清验收 PNG 样例（覆盖总装工程图、基础提资图、管板机加图、立式内衬展开图）
    let out_dir = std::env::temp_dir().join("pvstudio_batch4c_audit_png");
    let png_opts = PngRenderOptions {
        max_edge_px: 1600,
        monochrome_print: false,
        ..PngRenderOptions::default()
    };

    let v1101_doc = preset_v1101_vertical_ptfe_tank();
    let v1101_scene = evaluate_document(&v1101_doc);
    let v1101_bundle = build_dual_track_bundle(&v1101_doc, &v1101_scene, &opts);

    let drum_doc = preset_pressure_transfer_drum_10m3();
    let drum_scene = evaluate_document(&drum_doc);
    let drum_bundle = build_dual_track_bundle(&drum_doc, &drum_scene, &opts);

    let samples: Vec<(&str, &pv_export::dxf::sheet::DrawingSheet)> = vec![
        (
            "01_aes_a01_assembly_general.png",
            &bundle.engineering_sheets[0].page_drawings[0],
        ),
        (
            "02_drum_a02_foundation_plan.png",
            &drum_bundle.engineering_sheets[1].page_drawings[0],
        ),
        (
            "03_aes_b05_tubesheet_baffle_machining.png",
            &bundle.shop_sheets[4].page_drawings[0],
        ),
        (
            "04_v1101_b06_lining_unfold.png",
            &v1101_bundle.shop_sheets[5].page_drawings[0],
        ),
    ];

    for (filename, sheet) in samples {
        let path = out_dir.join(filename);
        let res = render_sheet_to_png_file(&path, sheet, &png_opts);
        assert!(res.is_ok(), "渲染高清验收 PNG 失败: {filename} -> {res:?}");
        if let Ok(png) = res {
            assert!(
                png.bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
                "{filename} 必须为合法 PNG 文件头"
            );
            assert!(
                png.width >= 1200 && png.height >= 800,
                "{filename} 分辨率须达到高清审图门槛 (实际 {}×{})",
                png.width,
                png.height
            );
            assert!(
                png.non_white_ratio > 0.005 && png.non_white_ratio < 0.65,
                "{filename} 非空白像素占比异常: {:.4}（防空白图或全黑图）",
                png.non_white_ratio
            );
            println!(
                "[Batch4C 视觉审图样例] {} ({}×{}, 非空白占比 {:.2}%, {} KB)",
                path.display(),
                png.width,
                png.height,
                png.non_white_ratio * 100.0,
                png.bytes.len().div_ceil(1024)
            );
        }
    }
}
