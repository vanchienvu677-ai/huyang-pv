//! 第 4D-1 批回归测试：多 Sheet Excel（设备 BOM / 采购汇总 / 报价）与 Rev 设计变更对比单引擎

use pv_export::{
    BomWorkbookInput, ChangeKind, DesignRevisionSnapshot, ExcelBomLine, ExcelBomSnapshot,
    ExcelProcurementRow, ExcelProcurementSource, ExcelProcurementUnit, ExcelQuoteColumns,
    ExcelQuoteSummary, ExcelStandardMark, ExportError, RevParam, ShellWeldSeamEntry,
    derive_procurement_from_snapshot, diff_revisions, export_bom_workbook_xlsx_to_bytes,
    export_rev_diff_xlsx_to_bytes, export_tech_spec_xlsx_to_bytes, rev_diff_report_csv,
    rev_diff_report_markdown,
};
use pv_kernel::evaluate_document;
use pv_model::presets::preset_3e_128_kettle_exchanger;
use std::io::{Cursor, Read as _};

/// 从 `.xlsx` 字节流中读取指定 OOXML 部件文本
fn read_xlsx_part(bytes: &[u8], part_name: &str) -> Result<String, ExportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ExportError::Io(format!("解包 xlsx 失败: {e}")))?;
    let mut entry = archive
        .by_name(part_name)
        .map_err(|e| ExportError::Io(format!("缺少部件 {part_name}: {e}")))?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|e| ExportError::Io(format!("读取部件 {part_name} 失败: {e}")))?;
    Ok(text)
}

/// 从 worksheet XML 中按列前缀提取数字单元格 `<v>` 值列表（如提取 A 列件号）
fn extract_numeric_col_values(sheet_xml: &str, col_letter: &str) -> Vec<u32> {
    let mut values = Vec::new();
    let mut cursor = sheet_xml;
    let marker = format!("<c r=\"{col_letter}");
    while let Some(pos) = cursor.find(&marker) {
        let rest = &cursor[pos + marker.len()..];
        // 跳过行号数字直到引号结束
        let Some(quote_end) = rest.find('"') else {
            break;
        };
        let row_digits = &rest[..quote_end];
        if !row_digits.chars().all(|c| c.is_ascii_digit()) {
            cursor = rest;
            continue;
        }
        let after_ref = &rest[quote_end + 1..];
        let Some(cell_end) = after_ref.find("</c>") else {
            break;
        };
        let cell_body = &after_ref[..cell_end];
        if let Some(v_start) = cell_body.find("<v>")
            && let Some(v_end) = cell_body[v_start + 3..].find("</v>")
            && let Ok(num) = cell_body[v_start + 3..v_start + 3 + v_end].parse::<u32>()
        {
            values.push(num);
        }
        cursor = &after_ref[cell_end + 4..];
    }
    values
}

/// 构造典型卧式储罐 BOM 快照（覆盖钢板、接管钢管、外购标准法兰、非标外购件与临时运输鞍座）
fn sample_horizontal_tank_snapshot() -> ExcelBomSnapshot {
    let lines = vec![
        ExcelBomLine {
            line_id: 1,
            item_no: 1,
            node_id: 1001,
            standard_or_drawing: "GB/T 713-2014".to_string(),
            name: "筒节 C-01".to_string(),
            spec: "Di 1200 × δ 10 × L 3000".to_string(),
            cutting_size: "3802×3000×10".to_string(),
            material: "Q345R".to_string(),
            quantity: 1,
            spare_quantity: 0,
            unit_weight_kg: 890.5,
            total_weight_kg: 890.5,
            blank_weight_kg: Some(962.0),
            net_length_m: None,
            inner_area_m2: 11.31,
            outer_area_m2: 11.50,
            internal_volume_m3: 3.39,
            bolt_count: None,
            process_route: "下料→卷圆→纵缝焊→校圆".to_string(),
            remarks: String::new(),
            section: "一、主体承压构件".to_string(),
            category_label: "钢板".to_string(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::ShopMade,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 2,
            item_no: 2,
            node_id: 1002,
            standard_or_drawing: "GB/T 25198-2023".to_string(),
            name: "椭圆封头 H-01/H-02".to_string(),
            spec: "EHA Di 1200 × δ 12".to_string(),
            cutting_size: "Φ1520×12".to_string(),
            material: "Q345R".to_string(),
            quantity: 2,
            spare_quantity: 0,
            unit_weight_kg: 185.0,
            total_weight_kg: 370.0,
            blank_weight_kg: Some(410.0),
            net_length_m: None,
            inner_area_m2: 3.12,
            outer_area_m2: 3.24,
            internal_volume_m3: 0.45,
            bolt_count: None,
            process_route: "外购冲压→坡口加工".to_string(),
            remarks: String::new(),
            section: "一、主体承压构件".to_string(),
            category_label: "封头(外购冲压件)".to_string(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::PurchasedStandard,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 3,
            item_no: 3,
            node_id: 2001,
            standard_or_drawing: "GB/T 17395-2024".to_string(),
            name: "N1 接管".to_string(),
            spec: "Φ114.3×6.0".to_string(),
            cutting_size: "Φ114.3×6.0 Lnet=220".to_string(),
            material: "20#".to_string(),
            quantity: 1,
            spare_quantity: 0,
            unit_weight_kg: 3.53,
            total_weight_kg: 3.53,
            blank_weight_kg: Some(3.85),
            net_length_m: Some(0.22),
            inner_area_m2: 0.07,
            outer_area_m2: 0.08,
            internal_volume_m3: 0.0,
            bolt_count: None,
            process_route: "切管→马鞍相贯开孔".to_string(),
            remarks: String::new(),
            section: "二、工艺管口及人孔组件".to_string(),
            category_label: "接管(钢管)".to_string(),
            is_nozzle_part: true,
            nozzle_tag: Some("N1".to_string()),
            procurement_source: ExcelProcurementSource::ShopMade,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 4,
            item_no: 4,
            node_id: 2001,
            standard_or_drawing: "HG/T 20592-2009".to_string(),
            name: "N1 管法兰".to_string(),
            spec: "WN DN100 PN16 RF".to_string(),
            cutting_size: "WN DN100 PN16 RF".to_string(),
            material: "20 II".to_string(),
            quantity: 1,
            spare_quantity: 0,
            unit_weight_kg: 6.2,
            total_weight_kg: 6.2,
            blank_weight_kg: None,
            net_length_m: None,
            inner_area_m2: 0.0,
            outer_area_m2: 0.05,
            internal_volume_m3: 0.0,
            bolt_count: Some(8),
            process_route: "外购标准件入库检验".to_string(),
            remarks: String::new(),
            section: "二、工艺管口及人孔组件".to_string(),
            category_label: "管法兰(外购标准件)".to_string(),
            is_nozzle_part: true,
            nozzle_tag: Some("N1".to_string()),
            procurement_source: ExcelProcurementSource::PurchasedStandard,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 5,
            item_no: 5,
            node_id: 3001,
            standard_or_drawing: "NB/T 47065.1-2018".to_string(),
            name: "S1/S2 鞍座".to_string(),
            spec: "DN1200 120° 固定+滑动".to_string(),
            cutting_size: "NB/T 47065.1 A型".to_string(),
            material: "Q235B".to_string(),
            quantity: 2,
            spare_quantity: 0,
            unit_weight_kg: 92.5,
            total_weight_kg: 185.0,
            blank_weight_kg: Some(205.0),
            net_length_m: None,
            inner_area_m2: 0.0,
            outer_area_m2: 2.1,
            internal_volume_m3: 0.0,
            bolt_count: None,
            process_route: "下料→组焊→探伤".to_string(),
            remarks: String::new(),
            section: "三、支座、吊耳及结构附件".to_string(),
            category_label: "鞍座".to_string(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::ShopMade,
            standard_mark: ExcelStandardMark::Exact,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 6,
            item_no: 6,
            node_id: 3002,
            standard_or_drawing: "按图定制".to_string(),
            name: "除沫器组件 IN-01".to_string(),
            spec: "DN1200 H=150 S30408".to_string(),
            cutting_size: "按图定制".to_string(),
            material: "S30408".to_string(),
            quantity: 1,
            spare_quantity: 0,
            unit_weight_kg: 24.5,
            total_weight_kg: 24.5,
            blank_weight_kg: None,
            net_length_m: None,
            inner_area_m2: 0.0,
            outer_area_m2: 0.0,
            internal_volume_m3: 0.0,
            bolt_count: None,
            process_route: "外购非标逐项询价".to_string(),
            remarks: "非标定制件".to_string(),
            section: "三、支座、吊耳及结构附件".to_string(),
            category_label: "内件(非标外购)".to_string(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::PurchasedCustomNonStandard,
            standard_mark: ExcelStandardMark::CustomNonStandard,
            is_temporary_tooling: false,
        },
        ExcelBomLine {
            line_id: 7,
            item_no: 7,
            node_id: 3003,
            standard_or_drawing: "厂内工装图".to_string(),
            name: "临时运输鞍座".to_string(),
            spec: "DN1200 运输工装".to_string(),
            cutting_size: "临时工装".to_string(),
            material: "Q235B".to_string(),
            quantity: 2,
            spare_quantity: 0,
            unit_weight_kg: 55.0,
            total_weight_kg: 110.0,
            blank_weight_kg: None,
            net_length_m: None,
            inner_area_m2: 0.0,
            outer_area_m2: 0.0,
            internal_volume_m3: 0.0,
            bolt_count: None,
            process_route: "运输工装".to_string(),
            remarks: "运输鞍座(临时)".to_string(),
            section: "三、支座、吊耳及结构附件".to_string(),
            category_label: "临时运输鞍座".to_string(),
            is_nozzle_part: false,
            nozzle_tag: None,
            procurement_source: ExcelProcurementSource::TemporaryTooling,
            standard_mark: ExcelStandardMark::ModifiedFromStandard,
            is_temporary_tooling: true,
        },
    ];
    // 纳入整机净重 = 890.5 + 370.0 + 3.53 + 6.2 + 185.0 + 24.5 = 1479.73 kg
    ExcelBomSnapshot {
        equipment_tag: "V-1201".to_string(),
        equipment_name: "卧式储罐".to_string(),
        lines,
        total_weight_kg: 1479.73,
        temp_tooling_weight_kg: 110.0,
    }
}

/// 构造满足 14 列恒等式的报价数据
fn sample_quote_columns(main_mat: f64, std_parts: f64, labor: f64) -> ExcelQuoteColumns {
    let col03 = 3200.0;
    let col04 = 1850.0;
    let col05 = 4600.0;
    let col07 = 2800.0;
    let col08 = 0.0;
    let col09 = 1600.0;
    let col10 = 2400.0;
    let col11 = 3500.0;
    let col12 = main_mat
        + std_parts
        + col03
        + col04
        + col05
        + labor
        + col07
        + col08
        + col09
        + col10
        + col11;
    let col13 = (col12 * 0.12 * 100.0).round() / 100.0;
    let tax_excluded = ((col12 + col13) * 100.0).round() / 100.0;
    let vat_rate = 0.13;
    let vat_amount = (tax_excluded * vat_rate * 100.0).round() / 100.0;
    let col14 = ((tax_excluded * (1.0 + vat_rate)) * 100.0).round() / 100.0;
    ExcelQuoteColumns {
        col01_main_material: main_mat,
        col02_standard_parts: std_parts,
        col03_lining_cost: col03,
        col04_welding_consumables: col04,
        col05_cold_machining: col05,
        col06_welding_labor: labor,
        col07_ndt_inspection: col07,
        col08_pwht: col08,
        col09_surface_coating: col09,
        col10_packing_transport: col10,
        col11_design_mgmt: col11,
        col12_total_cost: col12,
        col13_profit: col13,
        col14_tax_inclusive_total: col14,
        tax_excluded_total: tax_excluded,
        vat_amount,
        vat_rate,
    }
}

#[test]
fn multi_sheet_bom_workbook_parses_sheets_formulas_item_nos_and_conservation()
-> Result<(), ExportError> {
    let snapshot = sample_horizontal_tank_snapshot();
    assert!(
        snapshot.weight_conservation_drift_kg() < 0.01,
        "测试快照自身应满足重量守恒 < 0.01 kg"
    );

    // 派生基础采购行，并追加焊材/油漆/内衬三类按实际采购单位下单的耗材行（本体净重 0）
    let mut procurement = derive_procurement_from_snapshot(&snapshot);
    procurement.push(ExcelProcurementRow {
        material_class: "焊材".to_string(),
        source: ExcelProcurementSource::PurchasedStandard,
        standard: "NB/T 47018.2-2017".to_string(),
        material: "J507R".to_string(),
        spec: "Φ3.2 / Φ4.0 焊条".to_string(),
        unit: ExcelProcurementUnit::Kilogram,
        quantity: 28,
        purchase_qty: Some(28.5),
        net_weight_kg: 0.0,
        blank_weight_kg: None,
        total_net_length_m: 0.0,
        pipe_piece_count: 0,
        pipe_length_margin_m: None,
        requires_inquiry: false,
        bom_item_nos: vec![1, 2],
    });
    procurement.push(ExcelProcurementRow {
        material_class: "油漆涂料".to_string(),
        source: ExcelProcurementSource::PurchasedStandard,
        standard: "HG/T 20679".to_string(),
        material: "环氧富锌底漆".to_string(),
        spec: "干膜 80 μm".to_string(),
        unit: ExcelProcurementUnit::Liter,
        quantity: 12,
        purchase_qty: Some(12.5),
        net_weight_kg: 0.0,
        blank_weight_kg: None,
        total_net_length_m: 0.0,
        pipe_piece_count: 0,
        pipe_length_margin_m: None,
        requires_inquiry: false,
        bom_item_nos: vec![1, 2, 5],
    });
    procurement.push(ExcelProcurementRow {
        material_class: "特种防腐内衬".to_string(),
        source: ExcelProcurementSource::ShopMade,
        standard: "HG/T 20678".to_string(),
        material: "PTFE 衬里".to_string(),
        spec: "δ=3.0 mm".to_string(),
        unit: ExcelProcurementUnit::SquareMeter,
        quantity: 15,
        purchase_qty: Some(14.5),
        net_weight_kg: 0.0,
        blank_weight_kg: None,
        total_net_length_m: 0.0,
        pipe_piece_count: 0,
        pipe_length_margin_m: None,
        requires_inquiry: false,
        bom_item_nos: vec![1, 2],
    });

    // 验证采购主单（剔除临时工装）与快照总净重守恒误差 < 0.01 kg
    let proc_included_kg: f64 = procurement
        .iter()
        .filter(|r| r.source != ExcelProcurementSource::TemporaryTooling)
        .map(|r| r.net_weight_kg)
        .sum();
    let proc_temp_kg: f64 = procurement
        .iter()
        .filter(|r| r.source == ExcelProcurementSource::TemporaryTooling)
        .map(|r| r.net_weight_kg)
        .sum();
    assert!((proc_included_kg - snapshot.total_weight_kg).abs() < 0.01);
    assert!((proc_temp_kg - snapshot.temp_tooling_weight_kg).abs() < 0.01);

    let input = BomWorkbookInput {
        snapshot: snapshot.clone(),
        procurement,
        quote: Some(ExcelQuoteSummary {
            equipment_tag: "V-1201".to_string(),
            equipment_name: "卧式储罐".to_string(),
            profile_name: "标准制造报价".to_string(),
            columns: sample_quote_columns(12800.0, 5400.0, 6200.0),
            tbd_columns: vec![2],
        }),
    };

    let (bytes, stats) = export_bom_workbook_xlsx_to_bytes(&input)?;
    assert!(bytes.len() > 2500);
    assert!(stats.entity_count >= snapshot.lines.len());

    // 1. 解析 workbook.xml 校验三张业务工作表名称
    let wb_xml = read_xlsx_part(&bytes, "xl/workbook.xml")?;
    assert!(wb_xml.contains("name=\"设备 BOM\""));
    assert!(wb_xml.contains("name=\"采购汇总\""));
    assert!(wb_xml.contains("name=\"报价\""));

    // 2. 校验 OOXML 结构顺序（<cols> 位于 <sheetData> 之前）
    let bom_xml = read_xlsx_part(&bytes, "xl/worksheets/sheet1.xml")?;
    let proc_xml = read_xlsx_part(&bytes, "xl/worksheets/sheet2.xml")?;
    let quote_xml = read_xlsx_part(&bytes, "xl/worksheets/sheet3.xml")?;
    for (label, xml) in [
        ("设备 BOM", &bom_xml),
        ("采购汇总", &proc_xml),
        ("报价", &quote_xml),
    ] {
        let cols_pos = xml.find("<cols>");
        let data_pos = xml.find("<sheetData>");
        assert!(
            matches!((cols_pos, data_pos), (Some(c), Some(d)) if c < d),
            "{label} 工作表 <cols> 必须在 <sheetData> 之前"
        );
        assert!(
            xml.contains("<f>"),
            "{label} 工作表必须包含真实 Excel 公式 <f>"
        );
    }

    // 3. 校验「设备 BOM」件号与 BomExportSnapshot 100% 一致
    let expected_item_nos: Vec<u32> = snapshot.lines.iter().map(|l| l.item_no).collect();
    let actual_item_nos = extract_numeric_col_values(&bom_xml, "A");
    assert_eq!(actual_item_nos, expected_item_nos);
    assert!(bom_xml.contains("SUMIF("));
    assert!(bom_xml.contains("守恒 OK"));
    assert!(bom_xml.contains("运输鞍座(临时)"));

    // 4. 校验「采购汇总」分类单位、非标询价门禁、跨 Sheet 守恒核对公式
    assert!(proc_xml.contains("'设备 BOM'!J"));
    assert!(proc_xml.contains("逐项询价"));
    assert!(proc_xml.contains("L"));
    assert!(proc_xml.contains("m²"));
    assert!(proc_xml.contains("28.5"));
    assert!(proc_xml.contains("12.5"));
    assert!(proc_xml.contains("14.5"));
    assert!(proc_xml.contains("守恒 OK"));

    // 5. 校验「报价」跨 Sheet 联动公式、分组小计 SUM、不含税与含税总价公式
    assert!(quote_xml.contains("'设备 BOM'!J"));
    assert!(quote_xml.contains("'采购汇总'!H"));
    assert!(quote_xml.contains("SUM(B"));
    assert!(quote_xml.contains("单吨制造成本"));
    assert!(quote_xml.contains("不含税总报价"));
    assert!(quote_xml.contains("待核定列：第 2 列"));

    // 6. 验证既有技术特性表 Excel 导出 API 向后兼容
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let (tech_bytes, _) = export_tech_spec_xlsx_to_bytes(&doc, &scene, None)?;
    let tech_wb = read_xlsx_part(&tech_bytes, "xl/workbook.xml")?;
    assert!(tech_wb.contains("技术特性表"));
    Ok(())
}

#[test]
fn rev_diff_covers_shell_thickness_nozzle_add_attachment_remove_and_saddle_material()
-> Result<(), ExportError> {
    let base_snap = sample_horizontal_tank_snapshot();
    // 剔除临时工装以便清晰核算 6 条本体件的变更
    let base_lines: Vec<ExcelBomLine> = base_snap
        .lines
        .into_iter()
        .filter(|l| !l.is_temporary_tooling)
        .collect();

    let base_welds = vec![
        ShellWeldSeamEntry {
            seam_code: "A1".to_string(),
            seam_class: "A类纵缝".to_string(),
            course_name: "筒节 C-01".to_string(),
            material: "Q345R".to_string(),
            thickness_mm: 10.0,
            length_mm: 3000.0,
            position_label: "方位 45°".to_string(),
            stagger_ok: true,
            near_opening_rt100: false,
        },
        ShellWeldSeamEntry {
            seam_code: "B1".to_string(),
            seam_class: "B类环缝".to_string(),
            course_name: "筒节 C-01 / 封头 H-01".to_string(),
            material: "Q345R".to_string(),
            thickness_mm: 10.0,
            length_mm: 3801.3,
            position_label: "Z = 0 mm".to_string(),
            stagger_ok: true,
            near_opening_rt100: false,
        },
    ];

    let base = DesignRevisionSnapshot {
        rev: "Rev 0".to_string(),
        timestamp: "2026-12-06T10:00:00+08:00".to_string(),
        equipment_tag: "V-1201".to_string(),
        equipment_name: "卧式储罐".to_string(),
        params: vec![
            RevParam {
                label: "筒体名义壁厚".to_string(),
                value: "10 mm".to_string(),
            },
            RevParam {
                label: "设计压力".to_string(),
                value: "1.6 MPa".to_string(),
            },
            RevParam {
                label: "鞍座材质".to_string(),
                value: "Q235B".to_string(),
            },
        ],
        bom_lines: base_lines.clone(),
        weld_seams: base_welds,
        quote: Some(sample_quote_columns(12800.0, 5400.0, 6200.0)),
    };

    // 构造 Rev A：
    // 1) 修改筒体壁厚 10 -> 12 mm（净重 +178.1 kg，投料重 +192.4 kg）
    // 2) 变更鞍座材质 Q235B -> Q345R（净重不变，字段变更 + 下料单受影响）
    // 3) 删除 1 个附件：line_id=6 除沫器组件 IN-01（净重 -24.5 kg）
    // 4) 新增 1 个接管：line_id=8 N2 接管（净重 +8.4 kg，投料重 +9.2 kg）
    // 5) 其余 3 行（封头、N1 接管、N1 管法兰）保持不变
    let mut target_lines: Vec<ExcelBomLine> =
        base_lines.into_iter().filter(|l| l.line_id != 6).collect();
    for l in &mut target_lines {
        if l.line_id == 1 {
            l.spec = "Di 1200 × δ 12 × L 3000".to_string();
            l.cutting_size = "3808×3000×12".to_string();
            l.unit_weight_kg = 1068.6;
            l.total_weight_kg = 1068.6;
            l.blank_weight_kg = Some(1154.4);
        } else if l.line_id == 5 {
            l.material = "Q345R".to_string();
        }
    }
    target_lines.push(ExcelBomLine {
        line_id: 8,
        item_no: 6,
        node_id: 2002,
        standard_or_drawing: "GB/T 17395-2024".to_string(),
        name: "N2 接管".to_string(),
        spec: "Φ168.3×8.0".to_string(),
        cutting_size: "Φ168.3×8.0 Lnet=260".to_string(),
        material: "20#".to_string(),
        quantity: 1,
        spare_quantity: 0,
        unit_weight_kg: 8.4,
        total_weight_kg: 8.4,
        blank_weight_kg: Some(9.2),
        net_length_m: Some(0.26),
        inner_area_m2: 0.12,
        outer_area_m2: 0.14,
        internal_volume_m3: 0.0,
        bolt_count: None,
        process_route: "切管→马鞍相贯开孔".to_string(),
        remarks: String::new(),
        section: "二、工艺管口及人孔组件".to_string(),
        category_label: "接管(钢管)".to_string(),
        is_nozzle_part: true,
        nozzle_tag: Some("N2".to_string()),
        procurement_source: ExcelProcurementSource::ShopMade,
        standard_mark: ExcelStandardMark::Exact,
        is_temporary_tooling: false,
    });

    let target_welds = vec![
        ShellWeldSeamEntry {
            seam_code: "A1".to_string(),
            seam_class: "A类纵缝".to_string(),
            course_name: "筒节 C-01".to_string(),
            material: "Q345R".to_string(),
            thickness_mm: 12.0,
            length_mm: 3000.0,
            position_label: "方位 45°".to_string(),
            stagger_ok: true,
            near_opening_rt100: true,
        },
        ShellWeldSeamEntry {
            seam_code: "B1".to_string(),
            seam_class: "B类环缝".to_string(),
            course_name: "筒节 C-01 / 封头 H-01".to_string(),
            material: "Q345R".to_string(),
            thickness_mm: 12.0,
            length_mm: 3807.6,
            position_label: "Z = 0 mm".to_string(),
            stagger_ok: true,
            near_opening_rt100: false,
        },
        ShellWeldSeamEntry {
            seam_code: "D2".to_string(),
            seam_class: "D类接管角焊缝".to_string(),
            course_name: "筒节 C-01 / N2".to_string(),
            material: "20#".to_string(),
            thickness_mm: 8.0,
            length_mm: 528.7,
            position_label: "方位 180°".to_string(),
            stagger_ok: true,
            near_opening_rt100: false,
        },
    ];

    let target = DesignRevisionSnapshot {
        rev: "Rev A".to_string(),
        timestamp: "2026-12-07T02:30:00+08:00".to_string(),
        equipment_tag: "V-1201".to_string(),
        equipment_name: "卧式储罐".to_string(),
        params: vec![
            RevParam {
                label: "筒体名义壁厚".to_string(),
                value: "12 mm".to_string(),
            },
            RevParam {
                label: "设计压力".to_string(),
                value: "1.6 MPa".to_string(),
            },
            RevParam {
                label: "鞍座材质".to_string(),
                value: "Q345R".to_string(),
            },
        ],
        bom_lines: target_lines,
        weld_seams: target_welds,
        quote: Some(sample_quote_columns(15400.0, 5600.0, 7100.0)),
    };

    let report = diff_revisions(&base, &target);

    // 1. 主参数变化与受影响构件
    assert_eq!(report.param_changes.len(), 2);
    assert!(
        report
            .param_changes
            .iter()
            .any(|p| p.label == "筒体名义壁厚" && p.target.as_deref() == Some("12 mm"))
    );
    assert!(
        report
            .param_changes
            .iter()
            .any(|p| p.label == "鞍座材质" && p.target.as_deref() == Some("Q345R"))
    );
    assert_eq!(report.affected_components.len(), 4);

    // 2. BOM 增/删/改/未变精确计数
    assert_eq!(report.bom_summary.added_count, 1);
    assert_eq!(report.bom_summary.removed_count, 1);
    assert_eq!(report.bom_summary.modified_count, 2);
    assert_eq!(report.bom_summary.unchanged_count, 3);

    // 验证各变更行类别与单行重量差符号
    let added = report
        .bom_changes
        .iter()
        .find(|c| c.line_id == 8)
        .ok_or_else(|| ExportError::InvalidParameter("缺少新增接管 N2".to_string()))?;
    assert_eq!(added.kind, ChangeKind::Added);
    assert!((added.delta_net_weight_kg - 8.4).abs() < 1e-6);

    let removed = report
        .bom_changes
        .iter()
        .find(|c| c.line_id == 6)
        .ok_or_else(|| ExportError::InvalidParameter("缺少删除附件 IN-01".to_string()))?;
    assert_eq!(removed.kind, ChangeKind::Removed);
    assert!((removed.delta_net_weight_kg - (-24.5)).abs() < 1e-6);

    let shell = report
        .bom_changes
        .iter()
        .find(|c| c.line_id == 1)
        .ok_or_else(|| ExportError::InvalidParameter("缺少修改筒节 C-01".to_string()))?;
    assert_eq!(shell.kind, ChangeKind::Modified);
    assert!((shell.delta_net_weight_kg - 178.1).abs() < 1e-6);
    assert!((shell.delta_blank_weight_kg - 192.4).abs() < 1e-6);

    let saddle = report
        .bom_changes
        .iter()
        .find(|c| c.line_id == 5)
        .ok_or_else(|| ExportError::InvalidParameter("缺少修改鞍座".to_string()))?;
    assert_eq!(saddle.kind, ChangeKind::Modified);
    assert!(
        saddle
            .field_changes
            .iter()
            .any(|f| f.field == "材质" && f.base == "Q235B" && f.target == "Q345R")
    );

    // 3. 总净重差与总投料重差精确性
    // Δ净重 = +178.1 (筒节) + 0 (鞍座) - 24.5 (除沫器) + 8.4 (N2) = +162.0 kg
    // Δ投料重 = +192.4 (筒节) + 9.2 (N2) = +201.6 kg
    assert!((report.bom_summary.delta_net_weight_kg - 162.0).abs() < 1e-6);
    assert!((report.bom_summary.delta_blank_weight_kg - 201.6).abs() < 1e-6);

    // 4. 受影响焊缝与下料单非空且精准
    assert_eq!(report.weld_changes.len(), 3); // A1 修改、B1 修改、D2 新增
    assert!(
        report
            .weld_changes
            .iter()
            .any(|w| w.seam_code == "A1" && w.kind == ChangeKind::Modified)
    );
    assert!(
        report
            .weld_changes
            .iter()
            .any(|w| w.seam_code == "D2" && w.kind == ChangeKind::Added)
    );
    assert_eq!(report.cutting_changes.len(), 4); // 筒节、鞍座(材质变)、除沫器(删)、N2(增)

    // 5. 报价差异准确且为正增长
    let quote_diff = report
        .quote_changes
        .as_ref()
        .ok_or_else(|| ExportError::InvalidParameter("缺少报价差异".to_string()))?;
    assert!(quote_diff.delta_tax_included > 0.0);
    assert!(quote_diff.delta_tax_excluded > 0.0);
    assert!(quote_diff.change_rate_pct.is_some_and(|r| r > 0.0));

    // 6. 导出 Markdown / CSV 文本验证
    let md = rev_diff_report_markdown(&report);
    assert!(md.contains("# 设计变更对比单（Rev 变更单）"));
    assert!(md.contains("Rev 0"));
    assert!(md.contains("Rev A"));
    assert!(md.contains("新增 1 行 / 删除 1 行 / 修改 2 行 / 未变 3 行"));
    assert!(md.contains("+162 kg"));
    assert!(md.contains("Q235B → Q345R"));
    assert!(md.contains("受影响构件"));
    assert!(md.contains("A1"));
    assert!(md.contains("D2"));

    let csv = rev_diff_report_csv(&report);
    assert!(csv.contains("B-008"));
    assert!(csv.contains("B-006"));
    assert!(csv.contains("Q235B → Q345R"));

    // 7. 导出独立 Rev 变更单 `.xlsx` 并解包验证 4 张工作表及公式
    let (xlsx_bytes, stats) = export_rev_diff_xlsx_to_bytes(&report)?;
    assert!(xlsx_bytes.len() > 2500);
    assert!(stats.entity_count >= 10);

    let wb = read_xlsx_part(&xlsx_bytes, "xl/workbook.xml")?;
    assert!(wb.contains("name=\"概览\""));
    assert!(wb.contains("name=\"BOM 变更明细\""));
    assert!(wb.contains("name=\"焊缝与下料影响\""));
    assert!(wb.contains("name=\"报价变化\""));

    let bom_sheet = read_xlsx_part(&xlsx_bytes, "xl/worksheets/sheet2.xml")?;
    let impact_sheet = read_xlsx_part(&xlsx_bytes, "xl/worksheets/sheet3.xml")?;
    let quote_sheet = read_xlsx_part(&xlsx_bytes, "xl/worksheets/sheet4.xml")?;
    assert!(bom_sheet.contains("<f>SUM(H3:H"));
    assert!(bom_sheet.contains("<f>SUM(I3:I"));
    assert!(impact_sheet.contains("<f>SUM(F"));
    assert!(impact_sheet.contains("D2"));
    assert!(quote_sheet.contains("<f>SUM(B3:B13)</f>"));
    assert!(quote_sheet.contains("<f>ROUND(C"));
    Ok(())
}
