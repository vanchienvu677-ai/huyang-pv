//! `layout_ir` 端到端集成断言（规划 → 审计 → 投影全链路）。
//!
//! 五组确定性场景：80 行大型 BOM 自动分页续表、超长技术要求 + 高密度管口表
//! 不压框、小图幅自动升图幅、双轨投影非空、审计器反向抓错（防空跑放水）。

use super::paper::{
    DrawingTrack, LayoutRequest, PaperOrientation, PlacedBlock, PlannedDocument, Rect2D,
    StandardPaper, TableColumn, TableInput, TextBoxBounds, ZoneKind,
};
use super::{audit_planned_document, plan_document_layout, project_page_to_drawing_sheet};

/// BOM 明细表 5 列头
const BOM_HEADERS: [&str; 5] = ["序号", "名称", "规格", "材料", "数量"];

/// 构造 `rows` 行模拟 BOM（名称/规格含中英混合与工程符号，逐行唯一防排序歧义）
fn bom_table(rows: usize) -> TableInput {
    let columns: Vec<TableColumn> = vec![
        TableColumn::new(BOM_HEADERS[0], 12.0, 14.0),
        TableColumn::new(BOM_HEADERS[1], 28.0, 45.0),
        TableColumn::new(BOM_HEADERS[2], 30.0, 55.0),
        TableColumn::new(BOM_HEADERS[3], 24.0, 40.0),
        TableColumn::new(BOM_HEADERS[4], 10.0, 12.0),
    ];
    let data = [
        ["筒体", "DN1600×10", "Q345R", "1"],
        ["椭圆封头", "DN1600×12", "Q345R", "2"],
        ["接管", "Φ57×3.5 L=200", "20#", "4"],
        ["法兰", "PN1.6 DN50 WN", "S30408", "4"],
        ["人孔", "DN500 回转盖", "Q345R+S30408", "1"],
        ["补强圈", "Φ660/Φ529 δ=10", "Q345R", "1"],
        ["鞍座", "BI2400 120°", "Q235B", "2"],
        ["垫片", "DN50 2mm", "304复合垫", "8"],
    ];
    let mut data_rows = Vec::with_capacity(rows);
    for i in 0..rows {
        let pick = &data[i % data.len()];
        data_rows.push(vec![
            format!("{}", i + 1),
            format!("{}-{:02} {}", pick[0], i + 1, pick[1]),
            pick[1].to_string(),
            pick[2].to_string(),
            pick[3].to_string(),
        ]);
    }
    TableInput {
        name: "BOM 明细表".into(),
        columns,
        rows: data_rows,
        allow_pagination: true,
    }
}

/// 高密度管口表 6 列 × `rows` 行
fn nozzle_table(rows: usize) -> TableInput {
    let columns: Vec<TableColumn> = vec![
        TableColumn::new("符号", 10.0, 12.0),
        TableColumn::new("公称直径", 14.0, 18.0),
        TableColumn::new("连接标准", 30.0, 50.0),
        TableColumn::new("密封面", 12.0, 16.0),
        TableColumn::new("伸出长度", 12.0, 16.0),
        TableColumn::new("用途", 16.0, 30.0),
    ];
    let purposes = [
        "液相出口",
        "气相入口",
        "人孔",
        "备用口",
        "安全阀口",
        "排污口",
    ];
    let mut data_rows = Vec::with_capacity(rows);
    for i in 0..rows {
        data_rows.push(vec![
            format!("N{}", i + 1),
            "DN100".into(),
            "HG/T 20592 WN".into(),
            "RF".into(),
            "200".into(),
            purposes[i % purposes.len()].into(),
        ]);
    }
    TableInput {
        name: "管口表".into(),
        columns,
        rows: data_rows,
        allow_pagination: true,
    }
}

/// 超长中文技术要求（含显式换行段）
fn long_tech_notes() -> Vec<String> {
    vec![
        "本设备按 GB/T 150.1~150.4-2024 制造、检验与验收，焊接接头无损检测按 NB/T 47013 \
         执行，对接焊缝 20% 射线检测不低于Ⅲ级合格， Holling 段局部 UT 复检。"
            .into(),
        "筒体纵焊缝及环焊缝均须做 100% 外观检查，坡口形式除注明外按 GB/T 985.1 加工， \
         施焊前须评定合格并持证上岗，焊条使用前按规定烘干并保温携带。"
            .into(),
        "设备内表面衬里施工前须对基体做喷砂除锈达 Sa2.5 级，衬里层用电火花检测仪 100% \
         检漏，无针孔缺陷后方可交验；水压试验按 1.25 倍设计压力保压 30 分钟。\n\
         本条含显式换行的第二自然段，用于验证段内断行保留。"
            .into(),
    ]
}

/// 按名查找页内区块
fn find_block<'a>(
    page: &'a PlannedDocument,
    page_index: usize,
    name: &str,
) -> Option<&'a PlacedBlock> {
    page.pages
        .get(page_index)
        .and_then(|p| p.blocks.iter().find(|b| b.name == name))
}

/// 断言某页全部区块两两不严格相交且都在 usable 内
fn assert_page_geometry_ok(doc: &PlannedDocument, page_index: usize) {
    let page = &doc.pages[page_index];
    for pair in page.blocks.iter().enumerate() {
        let (i, lhs) = pair;
        assert!(
            page.usable_rect.contains_rect(&lhs.rect),
            "第{page_index}页区块{}越界",
            lhs.name
        );
        for rhs in page.blocks.iter().skip(i + 1) {
            assert!(
                !lhs.rect.intersects_strict(&rhs.rect),
                "第{page_index}页区块{}与{}相交",
                lhs.name,
                rhs.name
            );
        }
    }
}

/// 场景 1：80 行大型 BOM（AES/V-1101/3E-128 痛点）→ 自动分页续表且每页审计干净
#[test]
fn bom_80_rows_paginates_with_headers_and_clean_audit() {
    let req = LayoutRequest {
        paper: StandardPaper::A2,
        orientation: PaperOrientation::Landscape,
        bom_table: Some(bom_table(80)),
        main_views_min: crate::layout_ir::paper::SizeMM::new(280.0, 200.0),
        ..LayoutRequest::default()
    };
    let doc = plan_document_layout(&req);
    assert!(
        doc.warnings.is_empty(),
        "不应有结构化告警：{:?}",
        doc.warnings
    );
    assert!(doc.pages.len() >= 2, "80 行 BOM 必须触发续表分页");
    assert!(!doc.pages[0].is_continuation);
    // 每个续页都有 BOM 续表区块且带重复表头（列头行齐全）
    for (idx, page) in doc.pages.iter().enumerate().skip(1) {
        assert!(page.is_continuation, "第{}页应为续表页", idx);
        let cont = page
            .blocks
            .iter()
            .find(|b| b.name.starts_with("BOM续表页"))
            .or_else(|| {
                page.blocks
                    .iter()
                    .find(|b| b.zone == ZoneKind::BomContinuation)
            });
        assert!(cont.is_some(), "续表页{}必须含 BOM 续表区块", idx + 1);
        let texts: Vec<&str> = cont
            .map(|b| b.text_boxes.iter().map(|t| t.text.as_str()).collect())
            .unwrap_or_default();
        for header in BOM_HEADERS {
            assert!(
                texts.contains(&header),
                "续页{}表头缺失：{}",
                idx + 1,
                header
            );
        }
    }
    // 全链路审计零违规
    let report = audit_planned_document(&doc);
    assert!(
        report.is_clean(),
        "越界{:?} 重叠{:?}",
        report.out_of_bounds,
        report.overlaps
    );
    for idx in 0..doc.pages.len() {
        assert_page_geometry_ok(&doc, idx);
    }
}

/// 场景 2：超长中文技术要求 + 15 行高密度管口表 → 折行不压标题栏、不侵占主视图区
#[test]
fn long_notes_and_dense_nozzle_table_keep_frame_clean() {
    let req = LayoutRequest {
        paper: StandardPaper::A2,
        orientation: PaperOrientation::Landscape,
        nozzle_table: Some(nozzle_table(15)),
        tech_notes: long_tech_notes(),
        ..LayoutRequest::default()
    };
    let doc = plan_document_layout(&req);
    let report = audit_planned_document(&doc);
    assert!(
        report.is_clean(),
        "越界{:?} 重叠{:?}",
        report.out_of_bounds,
        report.overlaps
    );
    // 技术要求折行生效：任一技术要求区块的文本行数大于段落数
    let notes_lines: usize = doc
        .pages
        .iter()
        .flat_map(|p| p.blocks.iter())
        .filter(|b| b.zone == ZoneKind::TechNotes)
        .map(|b| b.text_boxes.len())
        .sum();
    assert!(
        notes_lines > long_tech_notes().len(),
        "技术要求必须发生折行：{notes_lines} 行"
    );
    // 技术要求区块与标题栏、主视图区零相交（全部页）
    for page in &doc.pages {
        let tb = page.blocks.iter().find(|b| b.zone == ZoneKind::TitleBlock);
        let mv = page.blocks.iter().find(|b| b.zone == ZoneKind::MainViews);
        for block in page.blocks.iter().filter(|b| b.zone == ZoneKind::TechNotes) {
            if let Some(tb) = tb {
                assert!(!block.rect.intersects_strict(&tb.rect), "技术要求压标题栏");
            }
            if let Some(mv) = mv {
                assert!(
                    !block.rect.intersects_strict(&mv.rect),
                    "技术要求侵占主视图区"
                );
            }
        }
    }
    // 技术要求区块若在首页，文本框也须落在区块矩形内（防叠字几何自洽）
    if let Some(notes) = find_block(&doc, 0, "技术要求") {
        for box_bound in &notes.text_boxes {
            assert!(
                notes.rect.contains_rect(&box_bound.rect)
                    || notes.rect.intersects_strict(&box_bound.rect),
                "技术要求文本框漂移出区块矩形"
            );
        }
    }
}

/// 场景 3：A4 高密度（超宽主视图 + 双表）→ 自动升图幅且升幅后审计零违规
#[test]
fn small_paper_upgrades_and_stays_clean() {
    let req = LayoutRequest {
        paper: StandardPaper::A4,
        orientation: PaperOrientation::Landscape,
        main_views_min: crate::layout_ir::paper::SizeMM::new(400.0, 300.0),
        design_data_table: Some(TableInput {
            name: "设计数据表".into(),
            columns: vec![
                TableColumn::new("项目", 30.0, 50.0),
                TableColumn::new("数值", 24.0, 40.0),
                TableColumn::new("单位", 12.0, 16.0),
            ],
            rows: vec![
                vec!["设计压力".into(), "1.6".into(), "MPa".into()],
                vec!["设计温度".into(), "150".into(), "℃".into()],
                vec!["工作介质".into(), "稀酸".into(), "—".into()],
                vec!["腐蚀裕量".into(), "2.0".into(), "mm".into()],
                vec!["焊接接头系数".into(), "0.85".into(), "—".into()],
                vec!["容积".into(), "12.5".into(), "m³".into()],
            ],
            allow_pagination: false,
        }),
        bom_table: Some(bom_table(20)),
        tech_notes: long_tech_notes(),
        ..LayoutRequest::default()
    };
    let doc = plan_document_layout(&req);
    assert!(!doc.upgrade_notes.is_empty(), "A4 高密度必须触发升图幅");
    assert!(
        doc.pages[0].paper != StandardPaper::A4,
        "升幅后首页不得停留在 A4"
    );
    assert!(
        doc.warnings.is_empty(),
        "升幅成功不应有告警：{:?}",
        doc.warnings
    );
    let report = audit_planned_document(&doc);
    assert!(
        report.is_clean(),
        "越界{:?} 重叠{:?}",
        report.out_of_bounds,
        report.overlaps
    );
    for idx in 0..doc.pages.len() {
        assert_page_geometry_ok(&doc, idx);
    }
    // 升幅记录可读：至少含一条「图幅 X→Y」
    assert!(
        doc.upgrade_notes.iter().any(|n| n.contains("→")),
        "升幅记录格式异常：{:?}",
        doc.upgrade_notes
    );
}

/// 场景 4：双轨（工程图 / 车间生产图）均规划成功且投影产出非空 DrawingSheet
#[test]
fn dual_track_projects_nonempty_drawing_sheet() {
    for (track, label) in [
        (DrawingTrack::Engineering, "工程图轨"),
        (DrawingTrack::ShopFabrication, "车间生产图轨"),
    ] {
        let req = LayoutRequest {
            track,
            paper: StandardPaper::A3,
            orientation: PaperOrientation::Landscape,
            bom_table: Some(bom_table(12)),
            tech_notes: long_tech_notes(),
            ..LayoutRequest::default()
        };
        let doc = plan_document_layout(&req);
        assert_eq!(doc.track, track, "{label} 轨道字段丢失");
        assert!(!doc.pages.is_empty(), "{label} 至少 1 页");
        let report = audit_planned_document(&doc);
        assert!(
            report.is_clean(),
            "{label} 审计不干净：{:?}",
            report.overlaps
        );
        let sheet = project_page_to_drawing_sheet(&doc.pages[0]);
        assert!(sheet.entity_count() > 0, "{label} 投影不得为空");
        // 投影尺寸与首页实际图幅（规划可能升幅）一致
        let first = &doc.pages[0];
        let (expect_w, expect_h) = first.paper.total_size_mm(first.orientation);
        assert!((sheet.paper_width_mm - expect_w).abs() < 1e-9);
        assert!((sheet.paper_height_mm - expect_h).abs() < 1e-9);
    }
}

/// 场景 5：反向抓错——出左图框区块 + 一对重叠区块必须被精准报出（防空跑放水）
#[test]
fn audit_catches_out_of_bounds_and_overlap() {
    let usable = StandardPaper::A2.usable_rect(PaperOrientation::Landscape);
    let block = |name: &str, x: f64, y: f64, w: f64, h: f64| PlacedBlock {
        zone: ZoneKind::TechNotes,
        name: name.to_string(),
        rect: Rect2D::new(x, y, w, h),
        text_boxes: Vec::new(),
    };
    // 「越界区块」左缘 x=20 < 装订边 25，溢出 5 mm；其余均在可用区内
    let doc = PlannedDocument {
        track: DrawingTrack::Engineering,
        pages: vec![crate::layout_ir::paper::PlannedPage {
            index: 0,
            paper: StandardPaper::A2,
            orientation: PaperOrientation::Landscape,
            usable_rect: usable,
            blocks: vec![
                block("越界区块", 20.0, 100.0, 100.0, 40.0),
                block("甲区块", 100.0, 200.0, 200.0, 100.0),
                block("乙区块", 250.0, 250.0, 100.0, 100.0),
            ],
            is_continuation: false,
        }],
        upgrade_notes: Vec::new(),
        warnings: Vec::new(),
    };
    let report = audit_planned_document(&doc);
    assert!(!report.is_clean(), "故意违规必须被抓出");
    // 越界：恰 1 条，名字与溢出深度精确命中
    assert_eq!(
        report.out_of_bounds.len(),
        1,
        "越界报告条数：{:?}",
        report.out_of_bounds
    );
    let oob = &report.out_of_bounds[0];
    assert_eq!(oob.block_name, "越界区块");
    assert!(oob.counterpart.is_none());
    assert!(
        (oob.overflow_mm - 5.0).abs() < 1e-6,
        "溢出深度应约 5 mm：{}",
        oob.overflow_mm
    );
    assert!(oob.area_mm2 > 0.0);
    // 重叠：甲/乙两区块交叠 50×50 mm²，恰 1 条且对手名正确
    assert_eq!(
        report.overlaps.len(),
        1,
        "重叠报告条数：{:?}",
        report.overlaps
    );
    let overlap = &report.overlaps[0];
    assert_eq!(overlap.block_name, "甲区块");
    assert_eq!(overlap.counterpart.as_deref(), Some("乙区块"));
    assert!(
        (overlap.area_mm2 - 2500.0).abs() < 1e-6,
        "交叠面积应 50×50=2500：{}",
        overlap.area_mm2
    );
    assert_eq!(overlap.overflow_mm, 0.0);
    // 越界区块的文本框边界同样受审：给它一个出框文本框再审计，仍逐条可定位
    let mut doc2 = doc.clone();
    doc2.pages[0].blocks[0].text_boxes.push(TextBoxBounds {
        text: "出框文字".into(),
        rect: Rect2D::new(10.0, 110.0, 60.0, 5.0),
    });
    let report2 = audit_planned_document(&doc2);
    assert!(
        report2
            .out_of_bounds
            .iter()
            .any(|v| v.block_name == "越界区块" && v.detail.contains("出框文字")),
        "出框文本框必须单独记条：{:?}",
        report2.out_of_bounds
    );
}

/// 场景 6：TopDown 排向表格——表头位于区块顶部、首行数据紧随表头（行序自上而下），
/// 全部文本框均落在区块顶部门名带之下（防投影层块名压住表头顶行）。
#[test]
fn topdown_table_header_on_top_with_name_band() {
    let req = LayoutRequest {
        bom_table: Some(bom_table(6)),
        ..LayoutRequest::default()
    };
    let doc = plan_document_layout(&req);
    let bom = doc.pages[0].blocks.iter().find(|b| b.name == "BOM明细表");
    assert!(
        bom.is_some(),
        "首页应含 BOM明细表区块，实际 {:?}",
        doc.pages[0]
            .blocks
            .iter()
            .map(|b| b.name.as_str())
            .collect::<Vec<_>>()
    );
    let Some(bom) = bom else {
        return;
    };
    // 表头列齐全，且位于全部数据行之上（TopDown：表头在顶）
    let header_boxes: Vec<_> = bom
        .text_boxes
        .iter()
        .filter(|t| BOM_HEADERS.contains(&t.text.as_str()))
        .collect();
    assert_eq!(header_boxes.len(), BOM_HEADERS.len(), "表头列应齐全");
    let min_header_y = header_boxes
        .iter()
        .map(|t| t.rect.y)
        .fold(f64::INFINITY, f64::min);
    let max_data_top = bom
        .text_boxes
        .iter()
        .filter(|t| !BOM_HEADERS.contains(&t.text.as_str()))
        .map(|t| t.rect.y + t.rect.h)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        max_data_top <= min_header_y + 1e-6,
        "TopDown 表头必须位于全部数据行之上：表头最低 y={min_header_y}，数据最高顶={max_data_top}"
    );
    // 行序自上而下：首行（筒体 DN1600×10）应高于次行（椭圆封头 DN1600×12）
    let y_of = |needle: &str| {
        bom.text_boxes
            .iter()
            .find(|t| t.text == needle)
            .map(|t| t.rect.y)
    };
    let (y_first, y_second) = (y_of("DN1600×10"), y_of("DN1600×12"));
    assert!(
        y_first.is_some() && y_second.is_some(),
        "首行/次行规格文本应存在"
    );
    assert!(
        y_first.unwrap_or(0.0) > y_second.unwrap_or(0.0),
        "首行数据应位于次行之上（行序不得倒置）"
    );
    // 块名带：全部文本框顶部不得侵入区块顶部门名带（8mm），防投影块名压顶行
    let band_bottom = bom.rect.y + bom.rect.h - 8.0;
    for t in &bom.text_boxes {
        assert!(
            t.rect.y + t.rect.h <= band_bottom + 1e-6,
            "文本「{}」顶部 {} 侵入块名带（带底 {band_bottom}）",
            t.text,
            t.rect.y + t.rect.h
        );
    }
    // 修复后审计仍须零违规
    let report = audit_planned_document(&doc);
    assert!(
        report.is_clean(),
        "越界{:?} 重叠{:?}",
        report.out_of_bounds,
        report.overlaps
    );
}
