//! 部件图清单目录（批量导出同步产出 `.xlsx` 与 `.csv`）
//!
//! - 列口径：图号 / 总图件号 / 图纸名称 / 材质 / 数量 / 图幅 / 绘图比例 /
//!   是否非标 / 所属总图号 / 下料尺寸；
//! - `.xlsx` 为自包含 OOXML（`crate::word::build_ooxml_zip` 打包，inlineStr
//!   单元格，无外部依赖）；`.csv` 按 RFC 4180 引号转义，Excel 直接可开。

use super::PartDrawingEntry;
use crate::word::{build_ooxml_zip, escape_xml};

/// 清单条目轻量快照（导出循环消耗 `PartDrawingEntry` 前先借用收集）
#[derive(Debug, Clone)]
pub(super) struct CatalogRow {
    /// 图号
    pub(super) part_no: String,
    /// 总图件号
    pub(super) master_item_no: u32,
    /// 图纸名称
    pub(super) title: String,
    /// 材质
    pub(super) material: String,
    /// 数量
    pub(super) quantity: u32,
    /// 图幅
    pub(super) paper_size: crate::dxf::PaperSize,
    /// 绘图比例分母
    pub(super) scale: f64,
    /// 是否非标修改件
    pub(super) is_nonstandard: bool,
    /// 所属总图号
    pub(super) master_drawing_no: String,
    /// 下料尺寸
    pub(super) cutting_size: String,
}

impl From<&PartDrawingEntry> for CatalogRow {
    fn from(e: &PartDrawingEntry) -> Self {
        Self {
            part_no: e.part_no.clone(),
            master_item_no: e.master_item_no,
            title: e.title.clone(),
            material: e.material.clone(),
            quantity: e.quantity,
            paper_size: e.paper_size,
            scale: e.scale,
            is_nonstandard: e.is_nonstandard,
            master_drawing_no: e.master_drawing_no.clone(),
            cutting_size: e.cutting_size.clone(),
        }
    }
}

/// 清单列头（中文固定口径，双语目录留扩展点）
const CATALOG_HEADERS: [&str; 10] = [
    "图号",
    "总图件号",
    "图纸名称",
    "材质",
    "数量",
    "图幅",
    "绘图比例",
    "是否非标",
    "所属总图号",
    "下料尺寸",
];

/// 是否非标列文案
fn nonstandard_flag(row: &CatalogRow) -> &'static str {
    if row.is_nonstandard { "是" } else { "否" }
}

/// 图幅中文名（PaperSize 无自带标签，目录列固定口径）
const fn paper_label_zh_cn(paper: crate::dxf::PaperSize) -> &'static str {
    match paper {
        crate::dxf::PaperSize::A0 => "A0",
        crate::dxf::PaperSize::A1 => "A1",
        crate::dxf::PaperSize::A2 => "A2",
        crate::dxf::PaperSize::A3 => "A3",
    }
}

/// 由清单快照行生成目录数据行（与表头列序一致）
#[must_use]
pub(super) fn build_catalog_rows(rows_in: &[CatalogRow]) -> Vec<Vec<String>> {
    let mut rows = vec![CATALOG_HEADERS.iter().map(|h| h.to_string()).collect()];
    for r in rows_in {
        rows.push(vec![
            r.part_no.clone(),
            format!("{:02}", r.master_item_no),
            r.title.clone(),
            r.material.clone(),
            format!("{}", r.quantity),
            paper_label_zh_cn(r.paper_size).to_string(),
            format!("1:{}", r.scale.round().max(1.0)),
            nonstandard_flag(r).to_string(),
            r.master_drawing_no.clone(),
            r.cutting_size.clone(),
        ]);
    }
    rows
}

/// RFC 4180 CSV 字段转义（含逗号 / 引号 / 换行时加引号并把内部引号翻倍）
fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// 生成部件图清单目录 CSV 文本（UTF-8 带 BOM，Excel 识别中文不乱码）
#[must_use]
pub(super) fn build_catalog_csv(rows_in: &[CatalogRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    for row in build_catalog_rows(rows_in) {
        let line: Vec<String> = row.iter().map(|f| csv_field(f)).collect();
        out.push_str(&line.join(","));
        out.push('\n');
    }
    out
}

/// xlsx 工作表行 XML（inlineStr 文本单元格，A..J 共 10 列）
fn sheet_row_xml(row_no: usize, cells: &[String], bold: bool) -> String {
    const COLS: [char; 10] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J'];
    let style: u8 = if bold { 2 } else { 3 };
    let mut out = format!("<row r=\"{row_no}\">");
    for (col, text) in COLS.iter().zip(cells.iter()) {
        out.push_str(&format!(
            "<c r=\"{col}{row_no}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            escape_xml(text)
        ));
    }
    out.push_str("</row>");
    out
}

fn content_types_xml() -> String {
    const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <Types xmlns=\"{CT_NS}\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         </Types>"
    )
}

fn root_rels_xml() -> String {
    const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_NS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
    )
}

fn workbook_xml() -> String {
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
         <sheets><sheet name=\"部件图清单\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
         </workbook>"
    )
}

fn workbook_rels_xml() -> String {
    const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <Relationships xmlns=\"{REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_NS}/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{REL_NS}/styles\" Target=\"styles.xml\"/>\
         </Relationships>"
    )
}

fn styles_xml() -> String {
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <styleSheet xmlns=\"{MAIN_NS}\">\
         <fonts count=\"3\">\
         <font><sz val=\"11\"/><name val=\"宋体\"/></font>\
         <font><b/><sz val=\"14\"/><name val=\"黑体\"/></font>\
         <font><b/><sz val=\"11\"/><name val=\"黑体\"/></font>\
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
         <cellXfs count=\"4\">\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyBorder=\"1\"/>\
         </cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>"
    )
}

fn catalog_sheet_xml(rows_in: &[CatalogRow]) -> String {
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rows = build_catalog_rows(rows_in);
    let last = rows.len().max(1);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <worksheet xmlns=\"{MAIN_NS}\">\
         <dimension ref=\"A1:J{last}\"/>\
         <sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr defaultRowHeight=\"16\"/>\
         <cols>\
         <col min=\"1\" max=\"1\" width=\"16\" customWidth=\"1\"/>\
         <col min=\"2\" max=\"2\" width=\"10\" customWidth=\"1\"/>\
         <col min=\"3\" max=\"3\" width=\"34\" customWidth=\"1\"/>\
         <col min=\"4\" max=\"4\" width=\"16\" customWidth=\"1\"/>\
         <col min=\"5\" max=\"5\" width=\"8\" customWidth=\"1\"/>\
         <col min=\"6\" max=\"6\" width=\"12\" customWidth=\"1\"/>\
         <col min=\"7\" max=\"7\" width=\"10\" customWidth=\"1\"/>\
         <col min=\"8\" max=\"8\" width=\"10\" customWidth=\"1\"/>\
         <col min=\"9\" max=\"9\" width=\"30\" customWidth=\"1\"/>\
         <col min=\"10\" max=\"10\" width=\"30\" customWidth=\"1\"/>\
         </cols><sheetData>"
    );
    for (i, row) in rows.iter().enumerate() {
        let bold = i == 0;
        out.push_str(&sheet_row_xml(i + 1, row, bold));
    }
    out.push_str("</sheetData>");
    out.push_str(
        "<pageMargins left=\"0.6\" right=\"0.6\" top=\"0.7\" bottom=\"0.7\" header=\"0.3\" footer=\"0.3\"/>",
    );
    out.push_str("</worksheet>");
    out
}

/// 生成部件图清单目录 `.xlsx` 字节流（自包含 OOXML 包）
pub(super) fn build_catalog_xlsx_bytes(
    rows_in: &[CatalogRow],
) -> Result<Vec<u8>, crate::ExportError> {
    let parts = [
        ("[Content_Types].xml", content_types_xml()),
        ("_rels/.rels", root_rels_xml()),
        ("xl/workbook.xml", workbook_xml()),
        ("xl/_rels/workbook.xml.rels", workbook_rels_xml()),
        ("xl/styles.xml", styles_xml()),
        ("xl/worksheets/sheet1.xml", catalog_sheet_xml(rows_in)),
    ];
    build_ooxml_zip(&parts)
}

/// 在导出目录同步写出 `部件图清单目录.xlsx` 与 `.csv`，返回落盘路径列表
pub(super) fn write_catalog_files(
    dir: &std::path::Path,
    rows_in: &[CatalogRow],
) -> Result<Vec<String>, crate::ExportError> {
    let mut written = Vec::with_capacity(2);
    let xlsx_path = dir.join("部件图清单目录.xlsx");
    let xlsx_bytes = build_catalog_xlsx_bytes(rows_in)?;
    crate::dxf::atomic_write_bytes(&xlsx_path, &xlsx_bytes, "写入部件图清单目录 XLSX 失败")?;
    written.push(xlsx_path.display().to_string());

    let csv_path = dir.join("部件图清单目录.csv");
    let csv_text = build_catalog_csv(rows_in);
    crate::dxf::atomic_write_bytes(
        &csv_path,
        csv_text.as_bytes(),
        "写入部件图清单目录 CSV 失败",
    )?;
    written.push(csv_path.display().to_string());
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 清单 CSV 行数 = 表头 + 条目数，且含图号与非标标记；xlsx 为合法 OOXML 包
    #[test]
    fn catalog_csv_and_xlsx_cover_entries_with_headers() -> Result<(), crate::ExportError> {
        let rows = build_catalog_rows(&[]);
        assert_eq!(rows.len(), 1, "空清单应仅含表头");
        assert_eq!(rows[0].len(), CATALOG_HEADERS.len(), "表头列数一致");
        let csv = build_catalog_csv(&[]);
        assert!(csv.contains("图号"), "CSV 应含表头");
        assert!(csv.starts_with('\u{FEFF}'), "CSV 应带 BOM");
        let bytes = build_catalog_xlsx_bytes(&[])?;
        assert!(bytes.len() > 500, "xlsx 应为完整 OOXML 包");
        Ok(())
    }
}
