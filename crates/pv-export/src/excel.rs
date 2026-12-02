//! Excel (.xlsx) 技术特性表导出（v2.4.0 票2 T5）
//!
//! 复用 [`crate::word::build_ooxml_zip`] 与 `zip` 依赖手写最小 OOXML，不引入 GUI 依赖。
//! 单元格黑白全框线、标题黑体、正文宋体、数字 Times New Roman；
//! 行数据与 [`crate::csv::TechSpecTable`] 完全同源。

use crate::csv::{TechSpecRow, TechSpecTable};
use crate::dto::{ExportReport, ExportStats, ExportTechSummary};
use crate::error::ExportError;
use crate::word::{build_ooxml_zip, escape_xml};
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use std::path::Path;

const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

fn content_types_xml() -> String {
    format!(
        "{XML_DECL}<Types xmlns=\"{CT_NS}\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         </Types>\n"
    )
}

fn root_rels_xml() -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_NS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         </Relationships>\n"
    )
}

fn workbook_xml() -> String {
    format!(
        "{XML_DECL}<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
         <sheets><sheet name=\"技术特性表\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>\n"
    )
}

fn workbook_rels_xml() -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_NS}/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{REL_NS}/styles\" Target=\"styles.xml\"/>\
         </Relationships>\n"
    )
}

fn core_props_xml(title: &str) -> String {
    format!(
        "{XML_DECL}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
         <dc:title>{}</dc:title><dc:creator>PVStudio</dc:creator></cp:coreProperties>\n",
        escape_xml(title)
    )
}

/// 样式：0 默认、1 黑体标题、2 黑体分区、3 宋体正文、4 Times New Roman 数字；
/// 1 号边框为四边 + 内部横竖全框线（黑色细线）
fn styles_xml() -> String {
    format!(
        "{XML_DECL}<styleSheet xmlns=\"{MAIN_NS}\">\
         <fonts count=\"4\">\
         <font><sz val=\"11\"/><name val=\"宋体\"/></font>\
         <font><b/><sz val=\"16\"/><name val=\"黑体\"/></font>\
         <font><b/><sz val=\"11\"/><name val=\"黑体\"/></font>\
         <font><sz val=\"11\"/><name val=\"Times New Roman\"/></font>\
         </fonts>\
         <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
         <fill><patternFill patternType=\"gray125\"/></fill></fills>\
         <borders count=\"2\">\
         <border><left/><right/><top/><bottom/><diagonal/></border>\
         <border><left style=\"thin\"><color rgb=\"FF000000\"/></left>\
         <right style=\"thin\"><color rgb=\"FF000000\"/></right>\
         <top style=\"thin\"><color rgb=\"FF000000\"/></top>\
         <bottom style=\"thin\"><color rgb=\"FF000000\"/></bottom><diagonal/></border>\
         </borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
         <cellXfs count=\"5\">\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>\
         <xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"3\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         </cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>\n"
    )
}

fn inline_cell(col: char, row: usize, style: u8, text: &str) -> String {
    format!(
        "<c r=\"{col}{row}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        escape_xml(text)
    )
}

fn blank_cell(col: char, row: usize, style: u8) -> String {
    format!("<c r=\"{col}{row}\" s=\"{style}\"/>")
}

fn data_cell(col: char, row: usize, row_data: &TechSpecRow, is_label: bool) -> String {
    let style: u8 = if is_label {
        3
    } else if row_data.numeric {
        4
    } else {
        3
    };
    let text = if is_label {
        &row_data.label
    } else {
        &row_data.value
    };
    inline_cell(col, row, style, text)
}

/// 生成 Excel 工作表 XML（两区全框线表格 + 合并标题行）
#[must_use]
pub fn build_sheet_xml(table: &TechSpecTable) -> String {
    let last = 3 + table.design_rows.len() + table.inspection_rows.len();
    let mut out = format!(
        "{XML_DECL}<worksheet xmlns=\"{MAIN_NS}\">\
         <dimension ref=\"A1:B{last}\"/><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr defaultRowHeight=\"15\"/>\
         <cols><col min=\"1\" max=\"1\" width=\"34\" customWidth=\"1\"/>\
         <col min=\"2\" max=\"2\" width=\"62\" customWidth=\"1\"/></cols><sheetData>"
    );
    let mut merges: Vec<String> = vec![];
    let mut row_no = 1_usize;

    out.push_str(&format!(
        "<row r=\"{row_no}\" ht=\"26\" customHeight=\"1\">{}{}</row>",
        inline_cell('A', row_no, 1, &table.title),
        blank_cell('B', row_no, 1)
    ));
    merges.push(format!("A{row_no}:B{row_no}"));
    row_no += 1;

    for (heading, rows) in [
        ("设计参数区", &table.design_rows),
        ("制造检验要求区", &table.inspection_rows),
    ] {
        out.push_str(&format!(
            "<row r=\"{row_no}\" ht=\"20\" customHeight=\"1\">{}{}</row>",
            inline_cell('A', row_no, 2, heading),
            blank_cell('B', row_no, 2)
        ));
        merges.push(format!("A{row_no}:B{row_no}"));
        row_no += 1;
        for row_data in rows {
            out.push_str(&format!(
                "<row r=\"{row_no}\" ht=\"17\" customHeight=\"1\">{}{}</row>",
                data_cell('A', row_no, row_data, true),
                data_cell('B', row_no, row_data, false)
            ));
            row_no += 1;
        }
    }

    out.push_str("</sheetData>");
    out.push_str(&format!(
        "<mergeCells count=\"{}\">{}</mergeCells>",
        merges.len(),
        merges
            .iter()
            .map(|m| format!("<mergeCell ref=\"{m}\"/>"))
            .collect::<String>()
    ));
    out.push_str(
        "<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>",
    );
    out.push_str("</worksheet>\n");
    out
}

/// 生成技术特性表 `.xlsx` 字节流
pub fn export_tech_spec_xlsx_to_bytes(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<(Vec<u8>, ExportStats), ExportError> {
    let table = TechSpecTable::from_document(doc, scene, tech);
    let count = table.all_rows().len();
    let parts = [
        ("[Content_Types].xml", content_types_xml()),
        ("_rels/.rels", root_rels_xml()),
        ("xl/workbook.xml", workbook_xml()),
        ("xl/_rels/workbook.xml.rels", workbook_rels_xml()),
        ("xl/styles.xml", styles_xml()),
        ("xl/worksheets/sheet1.xml", build_sheet_xml(&table)),
        ("docProps/core.xml", core_props_xml(&table.title)),
    ];
    let bytes = build_ooxml_zip(&parts)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        ExportStats {
            byte_len,
            entity_count: count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
    ))
}

/// 写出技术特性表 Excel 文件
pub fn export_tech_spec_xlsx_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<ExportReport, ExportError> {
    let path = path.as_ref();
    let (bytes, stats) = export_tech_spec_xlsx_to_bytes(doc, scene, tech)?;
    std::fs::write(path, &bytes)
        .map_err(|e| ExportError::Io(format!("技术特性表 XLSX 写入失败: {e}")))?;
    Ok(ExportReport {
        format: "技术特性表 XLSX".to_string(),
        output_path: Some(path.to_string_lossy().to_string()),
        stats,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;
    use std::io::{Cursor, Read as _};

    #[test]
    fn xlsx_has_two_sections_full_borders_and_standard_fonts() -> Result<(), ExportError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        doc.meta.medium = "<script>alert(1)</script>".to_string();
        let scene = evaluate_document(&doc);
        let (bytes, _) = export_tech_spec_xlsx_to_bytes(&doc, &scene, None)?;
        assert!(bytes.len() > 1000);

        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| ExportError::Io(format!("解包 xlsx 失败: {e}")))?;
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "xl/styles.xml",
        ] {
            assert!(archive.by_name(part).is_ok(), "xlsx 缺少部件：{part}");
        }
        let mut sheet = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .map_err(|e| ExportError::Io(format!("读取工作表失败: {e}")))?
            .read_to_string(&mut sheet)
            .map_err(|e| ExportError::Io(format!("读取工作表文本失败: {e}")))?;
        assert!(sheet.contains("设计参数区"));
        assert!(sheet.contains("制造检验要求区"));
        assert!(sheet.contains("容器类别"));
        assert!(sheet.contains("净重(kg)"));
        assert!(sheet.contains("&lt;script&gt;"));
        assert!(!sheet.contains("<script>"));
        // 数字单元格采用 Times New Roman 样式索引 4
        assert!(sheet.contains("s=\"4\""));

        let mut styles = String::new();
        archive
            .by_name("xl/styles.xml")
            .map_err(|e| ExportError::Io(format!("读取样式失败: {e}")))?
            .read_to_string(&mut styles)
            .map_err(|e| ExportError::Io(format!("读取样式文本失败: {e}")))?;
        assert!(styles.contains("宋体"));
        assert!(styles.contains("黑体"));
        assert!(styles.contains("Times New Roman"));
        assert!(styles.contains("style=\"thin\""));
        assert!(styles.contains("FF000000"));
        Ok(())
    }
}
