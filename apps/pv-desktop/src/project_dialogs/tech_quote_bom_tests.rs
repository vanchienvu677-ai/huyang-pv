//! BOM 明细 Excel 导出非标高亮与双击聚焦查找单元测试
//!
//! 第 2C-B 批自 `tech_quote_bom.rs` 内联测试模块拆出为独立测试文件，
//! 为超限旧文件的行数棘轮腾挪空间（测试本体逻辑零改动）。

use super::tech_quote_bom::{build_bom_detail_xlsx_bytes, find_matching_node_id};
use pv_engine::QuoteEngine;
use pv_standards::{DimDeviation, StandardConformance};

#[test]
fn test_bom_excel_export_highlights_nonstandard_and_deviations() {
    let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let tab = pv_engine::DocumentTab::from_document(doc.clone());
    let rep = QuoteEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile);
    assert!(rep.is_ok());
    if let Ok(mut report) = rep {
        // 构造一条偏离标准的非标改制项用于验证 Excel 非标列与红字样式导出
        if let Some(first) = report.bom.items.first_mut() {
            first.standard_status = StandardConformance::ModifiedFromStandard {
                base_standard: "HG/T 20592-2009".to_string(),
                deviations: vec![DimDeviation {
                    field: "外径D".to_string(),
                    actual_mm: 230.0,
                    standard_mm: 220.0,
                }],
                custom_drawing_no: None,
            };
        }
        let bytes_res = build_bom_detail_xlsx_bytes(&report, "V-1101", "衬氟立式储罐");
        assert!(bytes_res.is_ok());
        if let Ok(bytes) = bytes_res {
            let arch_res = zip::ZipArchive::new(std::io::Cursor::new(bytes));
            assert!(arch_res.is_ok());
            if let Ok(mut arch) = arch_res {
                use std::io::Read as _;
                let mut sheet_xml = String::new();
                let s1 = arch.by_name("xl/worksheets/sheet1.xml");
                assert!(s1.is_ok());
                if let Ok(mut f) = s1 {
                    let _ = f.read_to_string(&mut sheet_xml);
                }
                assert!(sheet_xml.contains("标准符合性"));
                assert!(sheet_xml.contains("偏差说明"));
                assert!(sheet_xml.contains("非标(改自 HG/T 20592-2009)"));
                assert!(sheet_xml.contains("s=\"2\""));
            }
        }
    }
    // 双击聚焦查找可用性测试
    doc.assemblies[0].name = "主装配".to_string();
    if let Some(mc) = doc.assemblies[0].main_chain.first() {
        let found = find_matching_node_id(&doc, &mc.name, None);
        assert_eq!(found, Some(mc.id));
    }
}
