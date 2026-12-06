//! 通用多工作表 `.xlsx` 写入器（第 4D-1 批）
//!
//! 复用 [`crate::word::build_ooxml_zip`] 与 `zip` 依赖手写最小 OOXML，零新增依赖、
//! 零 GUI 依赖。与既有 [`crate::excel`]（单表技术特性表）差异：
//! - 支持任意数量中文命名工作表（含「设备 BOM」「采购汇总」「报价」等多 Sheet 工作簿）；
//! - 单元格三态：文本 `inlineStr` / 数值 `<v>` / **真实 Excel 公式 `<f>`**（SUM、
//!   SUMIF、IF、跨 Sheet 引用如 `'设备 BOM'!J26`，由 Excel 打开时重算）；
//! - 样式沿用技术特性表同款五套（标题黑体 / 分区黑体 / 宋体正文 / Times New Roman
//!   数字 / 黑体数字合计），保证多工作簿观感一致。
//!
//! 公式单元格不写缓存值（无 `<v>`）：Excel/WPS 打开时自动重算；解析侧只校验
//! `<f>` 公式文本与结构合法性。

use crate::error::ExportError;
use crate::word::{build_ooxml_zip, escape_xml};

const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

/// 样式索引：0 默认、1 黑体 16 标题、2 黑体 11 分区/表头、3 宋体 11 正文、
/// 4 Times New Roman 11 数字、5 黑体 11 数字合计（全部带全框线，1 起边框四边细线）
pub const STYLE_TITLE: u8 = 1;
pub const STYLE_SECTION: u8 = 2;
pub const STYLE_BODY: u8 = 3;
pub const STYLE_NUM: u8 = 4;
pub const STYLE_NUM_BOLD: u8 = 5;

/// 单元格内容三态（文本 / 数值 / 公式）+ 空（保持框线连续）
#[derive(Debug, Clone, PartialEq)]
pub enum XlsxCellKind {
    /// inlineStr 文本单元格
    Text(String),
    /// 数值单元格（`<v>`，可被 SUM 等公式聚合）
    Number(f64),
    /// 公式单元格（`<f>`，不含前导 `=`）
    Formula(String),
    /// 空单元格（仅样式与框线）
    Empty,
}

/// 带样式索引的单个单元格
#[derive(Debug, Clone, PartialEq)]
pub struct XlsxCell {
    /// 单元格内容
    pub kind: XlsxCellKind,
    /// 样式索引（见 `STYLE_*` 常量）
    pub style: u8,
}

impl XlsxCell {
    /// 宋体正文文本单元格
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: XlsxCellKind::Text(text.into()),
            style: STYLE_BODY,
        }
    }

    /// 黑体分区/表头文本单元格
    #[must_use]
    pub fn section(text: impl Into<String>) -> Self {
        Self {
            kind: XlsxCellKind::Text(text.into()),
            style: STYLE_SECTION,
        }
    }

    /// 黑体 16 标题单元格（整行合并用）
    #[must_use]
    pub fn title(text: impl Into<String>) -> Self {
        Self {
            kind: XlsxCellKind::Text(text.into()),
            style: STYLE_TITLE,
        }
    }

    /// Times New Roman 数值单元格
    #[must_use]
    pub fn num(value: f64) -> Self {
        Self {
            kind: XlsxCellKind::Number(value),
            style: STYLE_NUM,
        }
    }

    /// 黑体加粗数值（合计行）
    #[must_use]
    pub fn num_bold(value: f64) -> Self {
        Self {
            kind: XlsxCellKind::Number(value),
            style: STYLE_NUM_BOLD,
        }
    }

    /// Times New Roman 公式单元格（公式不含前导 `=`）
    #[must_use]
    pub fn formula(formula: impl Into<String>) -> Self {
        Self {
            kind: XlsxCellKind::Formula(formula.into()),
            style: STYLE_NUM,
        }
    }

    /// 黑体加粗公式（合计行）
    #[must_use]
    pub fn formula_bold(formula: impl Into<String>) -> Self {
        Self {
            kind: XlsxCellKind::Formula(formula.into()),
            style: STYLE_NUM_BOLD,
        }
    }

    /// 空单元格（默认正文样式，保持框线连续）
    #[must_use]
    pub fn blank() -> Self {
        Self {
            kind: XlsxCellKind::Empty,
            style: STYLE_BODY,
        }
    }

    /// 指定样式的空单元格（合计行右侧留白）
    #[must_use]
    pub fn blank_styled(style: u8) -> Self {
        Self {
            kind: XlsxCellKind::Empty,
            style,
        }
    }
}

/// 单行横向合并（start_col..=end_col，0 起列下标）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowMerge {
    row: usize,
    start_col: usize,
    end_col: usize,
}

/// 一张中文命名工作表（列宽 + 行集合 + 单行合并）
#[derive(Debug, Clone, PartialEq)]
pub struct XlsxSheet {
    name: String,
    col_widths: Vec<f64>,
    rows: Vec<Vec<XlsxCell>>,
    merges: Vec<RowMerge>,
}

impl XlsxSheet {
    /// 创建工作表（校验 Sheet 名合法性：长度 ≤ 31 且不含 `[ ] : * ? / \`）
    ///
    /// # Errors
    /// Sheet 名为空、超长或含非法字符时返回 [`ExportError::InvalidParameter`]。
    pub fn new(name: &str, col_widths: Vec<f64>) -> Result<Self, ExportError> {
        validate_sheet_name(name)?;
        Ok(Self {
            name: name.to_string(),
            col_widths,
            rows: Vec::new(),
            merges: Vec::new(),
        })
    }

    /// Sheet 名
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 追加一行，返回 1 起行号
    pub fn push_row(&mut self, cells: Vec<XlsxCell>) -> usize {
        self.rows.push(cells);
        self.rows.len()
    }

    /// 当前行数（= 最后一个行号）
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// 把某行 start_col..=end_col 合并为一格（0 起列下标；仅 end_col > start_col 时生效）
    pub fn merge_row(&mut self, row: usize, start_col: usize, end_col: usize) {
        if end_col > start_col {
            self.merges.push(RowMerge {
                row,
                start_col,
                end_col,
            });
        }
    }
}

/// 校验 Excel Sheet 名（长度 ≤ 31，不含 `[ ] : * ? / \`，不以撇号开头/结尾）
fn validate_sheet_name(name: &str) -> Result<(), ExportError> {
    let invalid =
        |reason: &str| ExportError::InvalidParameter(format!("非法工作表名「{name}」：{reason}"));
    if name.trim().is_empty() {
        return Err(invalid("不能为空"));
    }
    if name.chars().count() > 31 {
        return Err(invalid("超过 31 字符上限"));
    }
    if ['[', ']', ':', '*', '?', '/', '\\']
        .iter()
        .any(|c| name.contains(*c))
    {
        return Err(invalid("含保留字符 [ ] : * ? / \\"));
    }
    if name.starts_with('\'') || name.ends_with('\'') {
        return Err(invalid("不能以撇号开头或结尾"));
    }
    Ok(())
}

/// 0 起列下标 → Excel 列字母（0→A，25→Z，26→AA，…）
#[must_use]
pub fn xlsx_col_letter(col_idx: usize) -> String {
    let mut idx = col_idx;
    let mut out = Vec::new();
    loop {
        out.push(b'A' + u8::try_from(idx % 26).unwrap_or(0));
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_else(|_| "A".to_string())
}

/// 数值 → 精确文本（至多 6 位小数去尾零；`-0` 归零），供 `<v>` 使用
fn number_text(v: f64) -> String {
    let mut s = format!("{v:.6}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// 数值合法性校验（拒绝 NaN / ±Inf 进 `<v>`，防工作簿损坏）
fn ensure_finite(v: f64, cell_ref: &str) -> Result<String, ExportError> {
    if !v.is_finite() {
        return Err(ExportError::InvalidParameter(format!(
            "单元格 {cell_ref} 含非有限数值，拒绝写入 xlsx"
        )));
    }
    Ok(number_text(v))
}

/// 与技术特性表同款五套样式（额外 5 号黑体数字合计）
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
         <cellXfs count=\"6\">\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
         <xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>\
         <xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>\
         <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"3\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         <xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\
         </cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>\n"
    )
}

/// 按首个非空单元格样式推导行高（标题 26 / 分区 20 / 正文 17）
fn row_height(cells: &[XlsxCell]) -> f64 {
    let style = cells.first().map_or(STYLE_BODY, |c| c.style);
    match style {
        STYLE_TITLE => 26.0,
        STYLE_SECTION => 20.0,
        _ => 17.0,
    }
}

/// XML 元素文本节点转义（仅转义 `&` / `<` / `>`，保留公式与正文的 `'` 和 `"`，对齐 Excel 原生格式）
fn escape_xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// 生成单张工作表 XML（含 `<f>` 公式单元格、列宽与合并）
///
/// 严格遵循 OOXML `CT_Worksheet` 元素顺序：
/// `dimension` → `sheetViews` → `sheetFormatPr` → `cols` → `sheetData` → `mergeCells` → `pageMargins`。
fn sheet_xml(sheet: &XlsxSheet) -> Result<String, ExportError> {
    let max_row_cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let col_count = sheet.col_widths.len().max(max_row_cols).max(1);
    let last_col = xlsx_col_letter(col_count - 1);
    let last_row = sheet.rows.len().max(1);
    let mut out = format!(
        "{XML_DECL}<worksheet xmlns=\"{MAIN_NS}\">\
         <dimension ref=\"A1:{last_col}{last_row}\"/>\
         <sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr defaultRowHeight=\"15\"/>"
    );
    if !sheet.col_widths.is_empty() {
        let cols: String = sheet
            .col_widths
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let min = i + 1;
                format!("<col min=\"{min}\" max=\"{min}\" width=\"{w:.1}\" customWidth=\"1\"/>")
            })
            .collect();
        out.push_str(&format!("<cols>{cols}</cols>"));
    }
    out.push_str("<sheetData>");
    for (row_idx, cells) in sheet.rows.iter().enumerate() {
        let row_no = row_idx + 1;
        let ht = row_height(cells);
        out.push_str(&format!(
            "<row r=\"{row_no}\" ht=\"{ht:.0}\" customHeight=\"1\">"
        ));
        for (col_idx, cell) in cells.iter().enumerate() {
            let col = xlsx_col_letter(col_idx);
            let cell_ref = format!("{col}{row_no}");
            let style = cell.style;
            match &cell.kind {
                XlsxCellKind::Text(t) => out.push_str(&format!(
                    "<c r=\"{cell_ref}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    escape_xml_text(t)
                )),
                XlsxCellKind::Number(v) => {
                    let num = ensure_finite(*v, &cell_ref)?;
                    out.push_str(&format!(
                        "<c r=\"{cell_ref}\" s=\"{style}\"><v>{num}</v></c>"
                    ));
                }
                XlsxCellKind::Formula(f) => out.push_str(&format!(
                    "<c r=\"{cell_ref}\" s=\"{style}\"><f>{}</f></c>",
                    escape_xml_text(f)
                )),
                XlsxCellKind::Empty => {
                    out.push_str(&format!("<c r=\"{cell_ref}\" s=\"{style}\"/>"));
                }
            }
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData>");
    if !sheet.merges.is_empty() {
        let refs: Vec<String> = sheet
            .merges
            .iter()
            .map(|m| {
                format!(
                    "{}{}:{}{}",
                    xlsx_col_letter(m.start_col),
                    m.row,
                    xlsx_col_letter(m.end_col),
                    m.row
                )
            })
            .collect();
        out.push_str(&format!(
            "<mergeCells count=\"{}\">{}</mergeCells>",
            refs.len(),
            refs.iter()
                .map(|r| format!("<mergeCell ref=\"{r}\"/>"))
                .collect::<String>()
        ));
    }
    out.push_str(
        "<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>",
    );
    out.push_str("</worksheet>\n");
    Ok(out)
}

/// 打包多工作表 `.xlsx` 字节流（sheet 顺序 = 工作簿标签顺序）
///
/// # Errors
/// 工作表数超 64、含非法数值或 OOXML 打包失败时返回对应 [`ExportError`]。
pub fn build_workbook_xlsx(sheets: &[XlsxSheet], title: &str) -> Result<Vec<u8>, ExportError> {
    if sheets.is_empty() {
        return Err(ExportError::InvalidParameter(
            "多工作表工作簿至少需要 1 张工作表".to_string(),
        ));
    }
    if sheets.len() > 64 {
        return Err(ExportError::InvalidParameter(format!(
            "工作表数量超限（{} > 64）",
            sheets.len()
        )));
    }
    let mut names: Vec<&str> = Vec::with_capacity(sheets.len());
    for s in sheets {
        if names.contains(&s.name.as_str()) {
            return Err(ExportError::InvalidParameter(format!(
                "工作表名重复：{}",
                s.name
            )));
        }
        names.push(s.name.as_str());
    }

    let n = sheets.len();
    let sheet_overrides: String = (0..n)
        .map(|i| {
            format!(
                "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
                i + 1
            )
        })
        .collect();
    let content_types = format!(
        "{XML_DECL}<Types xmlns=\"{CT_NS}\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         {sheet_overrides}\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         </Types>\n"
    );
    let root_rels = format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{REL_NS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         </Relationships>\n"
    );
    let sheet_tags: String = sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>",
                escape_xml(&s.name),
                i + 1,
                i + 1
            )
        })
        .collect();
    let workbook = format!(
        "{XML_DECL}<workbook xmlns=\"{MAIN_NS}\" xmlns:r=\"{REL_NS}\">\
         <sheets>{sheet_tags}</sheets></workbook>\n"
    );
    let worksheet_rels: String = (0..n)
        .map(|i| {
            format!(
                "<Relationship Id=\"rId{}\" Type=\"{REL_NS}/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
                i + 1,
                i + 1
            )
        })
        .collect();
    let styles_rid = n + 1;
    let workbook_rels = format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         {worksheet_rels}\
         <Relationship Id=\"rId{styles_rid}\" Type=\"{REL_NS}/styles\" Target=\"styles.xml\"/>\
         </Relationships>\n"
    );
    let core_props = format!(
        "{XML_DECL}<cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
         <dc:title>{}</dc:title><dc:creator>PVStudio</dc:creator></cp:coreProperties>\n",
        escape_xml(title)
    );

    let mut parts: Vec<(String, String)> = vec![
        ("[Content_Types].xml".to_string(), content_types),
        ("_rels/.rels".to_string(), root_rels),
        ("xl/workbook.xml".to_string(), workbook),
        ("xl/_rels/workbook.xml.rels".to_string(), workbook_rels),
        ("xl/styles.xml".to_string(), styles_xml()),
        ("docProps/core.xml".to_string(), core_props),
    ];
    for (i, s) in sheets.iter().enumerate() {
        let path = format!("xl/worksheets/sheet{}.xml", i + 1);
        let xml = sheet_xml(s)?;
        parts.push((path, xml));
    }
    let borrowed: Vec<(&str, String)> = parts
        .iter()
        .map(|(path, body)| (path.as_str(), body.clone()))
        .collect();
    build_ooxml_zip(&borrowed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read as _};

    #[test]
    fn col_letters_cover_single_and_double() {
        assert_eq!(xlsx_col_letter(0), "A");
        assert_eq!(xlsx_col_letter(9), "J");
        assert_eq!(xlsx_col_letter(25), "Z");
        assert_eq!(xlsx_col_letter(26), "AA");
        assert_eq!(xlsx_col_letter(27), "AB");
        assert_eq!(xlsx_col_letter(51), "AZ");
        assert_eq!(xlsx_col_letter(52), "BA");
    }

    #[test]
    fn number_text_trims_trailing_zeros_and_negative_zero() {
        assert_eq!(number_text(890.5), "890.5");
        assert_eq!(number_text(2.0), "2");
        assert_eq!(number_text(0.13), "0.13");
        assert_eq!(number_text(-0.0), "0");
    }

    #[test]
    fn sheet_name_validation_rejects_reserved_chars() {
        assert!(XlsxSheet::new("设备 BOM", vec![10.0]).is_ok());
        assert!(XlsxSheet::new("", vec![10.0]).is_err());
        assert!(XlsxSheet::new("a/b", vec![10.0]).is_err());
        assert!(XlsxSheet::new(&"超长工作表名".repeat(6), vec![10.0]).is_err());
    }

    #[test]
    fn multi_sheet_workbook_contains_formula_and_sheet_names() -> Result<(), ExportError> {
        let mut s1 = XlsxSheet::new("设备 BOM", vec![16.0, 12.0, 12.0])?;
        let title_row = s1.push_row(vec![
            XlsxCell::section("设备 BOM 明细"),
            XlsxCell::blank(),
            XlsxCell::blank(),
        ]);
        s1.merge_row(title_row, 0, 2);
        s1.push_row(vec![
            XlsxCell::section("件号"),
            XlsxCell::section("净重(kg)"),
            XlsxCell::section("备注"),
        ]);
        s1.push_row(vec![
            XlsxCell::num(1.0),
            XlsxCell::num(12.5),
            XlsxCell::text("筒体"),
        ]);
        s1.push_row(vec![
            XlsxCell::text("合计"),
            XlsxCell::formula_bold("SUM(B3:B3)"),
            XlsxCell::blank_styled(STYLE_NUM_BOLD),
        ]);
        let mut s2 = XlsxSheet::new("报价", vec![30.0, 16.0])?;
        s2.push_row(vec![
            XlsxCell::text("整机净重(kg)"),
            XlsxCell::formula("'设备 BOM'!B4"),
        ]);

        let bytes = build_workbook_xlsx(&[s1, s2], "测试工作簿")?;
        let mut archive =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| ExportError::Io(e.to_string()))?;
        for part in [
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
            "xl/workbook.xml",
        ] {
            assert!(archive.by_name(part).is_ok(), "缺少部件 {part}");
        }
        let mut wb = String::new();
        archive
            .by_name("xl/workbook.xml")
            .map_err(|e| ExportError::Io(e.to_string()))?
            .read_to_string(&mut wb)
            .map_err(|e| ExportError::Io(e.to_string()))?;
        assert!(wb.contains("设备 BOM"));
        assert!(wb.contains("报价"));
        let mut sheet2 = String::new();
        archive
            .by_name("xl/worksheets/sheet2.xml")
            .map_err(|e| ExportError::Io(e.to_string()))?
            .read_to_string(&mut sheet2)
            .map_err(|e| ExportError::Io(e.to_string()))?;
        assert!(sheet2.contains("<f>'设备 BOM'!B4</f>"));
        let mut sheet1 = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .map_err(|e| ExportError::Io(e.to_string()))?
            .read_to_string(&mut sheet1)
            .map_err(|e| ExportError::Io(e.to_string()))?;
        assert!(sheet1.contains("<f>SUM(B3:B3)</f>"));
        assert!(sheet1.contains("<v>12.5</v>"));
        assert!(sheet1.contains("<v>1</v>"));
        assert!(sheet1.contains("mergeCell"));
        Ok(())
    }

    #[test]
    fn non_finite_number_is_rejected() -> Result<(), ExportError> {
        let mut s = XlsxSheet::new("异常", vec![10.0])?;
        s.push_row(vec![XlsxCell::num(f64::NAN)]);
        assert!(build_workbook_xlsx(&[s], "异常").is_err());
        let mut s2 = XlsxSheet::new("无穷", vec![10.0])?;
        s2.push_row(vec![XlsxCell::num(f64::INFINITY)]);
        assert!(build_workbook_xlsx(&[s2], "无穷").is_err());
        Ok(())
    }
}
