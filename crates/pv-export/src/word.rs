//! Word (.docx) 技术特性表导出（v2.4.0 票2 T5）
//!
//! 基于仓库已有的 `zip` 依赖手写最小 OOXML，不引入 `docx` 等新依赖（无 GUI 依赖、零网络取包）。
//! 表格黑白全框线、标题黑体、正文宋体、数字 Times New Roman；字段与 CSV / Excel 共用
//! [`crate::csv::TechSpecTable`]，保证设计参数区与制造检验要求区逐行一致。

use crate::csv::{TechSpecRow, TechSpecTable};
use crate::dto::{ExportReport, ExportStats, ExportTechSummary};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use std::io::{Cursor, Write as _};
use std::path::Path;

const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

/// OOXML 文本转义（同时剔除非法 XML 控制字符，防止导出包损坏）
#[must_use]
pub fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// 把 OOXML 部件打包为 zip 字节流（docx / xlsx 共用，复用 pv-export 现有 zip 依赖）
pub(crate) fn build_ooxml_zip(parts: &[(&str, String)]) -> Result<Vec<u8>, ExportError> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let zip_err = |e: zip::result::ZipError| ExportError::Io(format!("OOXML 压缩打包失败: {e}"));
    let io_err = |e: std::io::Error| ExportError::Io(format!("OOXML 写入失败: {e}"));
    for (name, body) in parts {
        writer.start_file(*name, opts).map_err(zip_err)?;
        writer.write_all(body.as_bytes()).map_err(io_err)?;
    }
    let finished = writer.finish().map_err(zip_err)?;
    Ok(finished.into_inner())
}

fn content_types_xml() -> String {
    format!(
        "{XML_DECL}<Types xmlns=\"{CT_NS}\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
         <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         </Types>\n"
    )
}

fn root_rels_xml() -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         </Relationships>\n"
    )
}

fn document_rels_xml() -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"{PKG_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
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

/// Word 样式：黑体标题、宋体正文、Times New Roman 数字（字体使用标准中文名）
fn styles_xml() -> String {
    format!(
        "{XML_DECL}<w:styles xmlns:w=\"{W_NS}\">\
         <w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"Times New Roman\" w:eastAsia=\"宋体\" w:hAnsi=\"Times New Roman\"/>\
         <w:sz w:val=\"21\"/></w:rPr></w:rPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
         <w:name w:val=\"Normal\"/></w:style></w:styles>\n"
    )
}

fn run_xml(text: &str, font: &str, bold: bool, size: u16) -> String {
    let bold_tag = if bold { "<w:b/>" } else { "" };
    format!(
        "<w:r><w:rPr><w:rFonts w:ascii=\"{font}\" w:eastAsia=\"{font}\" w:hAnsi=\"{font}\"/>\
         {bold_tag}<w:sz w:val=\"{size}\"/></w:rPr>\
         <w:t xml:space=\"preserve\">{}</w:t></w:r>",
        escape_xml(text)
    )
}

fn heading_xml(text: &str, size: u16) -> String {
    format!(
        "<w:p><w:pPr><w:spacing w:before=\"120\" w:after=\"60\"/></w:pPr>{}</w:p>",
        run_xml(text, "黑体", true, size)
    )
}

fn cell_xml(row: &TechSpecRow, is_label: bool) -> String {
    let font = if row.numeric && !is_label {
        "Times New Roman"
    } else {
        "宋体"
    };
    let text = if is_label { &row.label } else { &row.value };
    format!(
        "<w:tc><w:tcPr><w:tcW w:w=\"4500\" w:type=\"dxa\"/></w:tcPr>\
         <w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr>{}</w:p></w:tc>",
        run_xml(text, font, false, 21)
    )
}

fn table_xml(rows: &[TechSpecRow]) -> String {
    let mut out =
        String::from("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>");
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        out.push_str(&format!(
            "<w:{side} w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"000000\"/>"
        ));
    }
    out.push_str("</w:tblBorders></w:tblPr>");
    for row in rows {
        out.push_str("<w:tr>");
        out.push_str(&cell_xml(row, true));
        out.push_str(&cell_xml(row, false));
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    out
}

/// 生成 Word 技术特性表 OOXML 主文档部件
#[must_use]
pub fn build_document_xml(table: &TechSpecTable) -> String {
    let mut out = format!(
        "{XML_DECL}<w:document xmlns:w=\"{W_NS}\"><w:body>\
         <w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>{}</w:p>",
        run_xml(&table.title, "黑体", true, 32)
    );
    out.push_str(&heading_xml("设计参数区", 28));
    out.push_str(&table_xml(&table.design_rows));
    out.push_str(&heading_xml("制造检验要求区", 28));
    out.push_str(&table_xml(&table.inspection_rows));
    out.push_str(
        "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
         <w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/></w:sectPr>\
         </w:body></w:document>\n",
    );
    out
}

/// 生成技术特性表 `.docx` 字节流（可直接写文件或由交付包消费）
pub fn export_tech_spec_docx_to_bytes(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<(Vec<u8>, ExportStats), ExportError> {
    let table = TechSpecTable::from_document(doc, scene, tech);
    let count = table.all_rows().len();
    let parts = [
        ("[Content_Types].xml", content_types_xml()),
        ("_rels/.rels", root_rels_xml()),
        ("word/document.xml", build_document_xml(&table)),
        ("word/_rels/document.xml.rels", document_rels_xml()),
        ("word/styles.xml", styles_xml()),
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

/// 写出技术特性表 Word 文件
pub fn export_tech_spec_docx_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<ExportReport, ExportError> {
    let path = path.as_ref();
    let (bytes, stats) = export_tech_spec_docx_to_bytes(doc, scene, tech)?;
    std::fs::write(path, &bytes)
        .map_err(|e| ExportError::Io(format!("技术特性表 DOCX 写入失败: {e}")))?;
    Ok(ExportReport {
        format: "技术特性表 DOCX".to_string(),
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
    use std::io::Read as _;

    #[test]
    fn docx_has_black_borders_standard_fonts_and_two_sections() -> Result<(), ExportError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        doc.meta.medium = "<script>alert(1)</script>".to_string();
        let scene = evaluate_document(&doc);
        let (bytes, stats) = export_tech_spec_docx_to_bytes(&doc, &scene, None)?;
        assert!(bytes.len() > 1000);
        assert_eq!(
            stats.entity_count,
            TechSpecTable::from_document(&doc, &scene, None)
                .all_rows()
                .len()
        );

        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| ExportError::Io(format!("解包 docx 失败: {e}")))?;
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/document.xml",
            "word/styles.xml",
        ] {
            assert!(archive.by_name(part).is_ok(), "docx 缺少部件：{part}");
        }
        let mut document = String::new();
        archive
            .by_name("word/document.xml")
            .map_err(|e| ExportError::Io(format!("读取文档失败: {e}")))?
            .read_to_string(&mut document)
            .map_err(|e| ExportError::Io(format!("读取文档文本失败: {e}")))?;
        assert!(document.contains("设计参数区"));
        assert!(document.contains("制造检验要求区"));
        assert!(document.contains("w:val=\"single\""));
        assert!(document.contains("w:color=\"000000\""));
        assert!(document.contains("宋体"));
        assert!(document.contains("黑体"));
        assert!(document.contains("Times New Roman"));
        assert!(document.contains("&lt;script&gt;"));
        assert!(!document.contains("<script>"));
        Ok(())
    }

    #[test]
    fn escape_xml_neutralizes_injection_and_control_chars() {
        assert_eq!(escape_xml("<&\"'\n>"), "&lt;&amp;&quot;&apos; &gt;");
        assert_eq!(escape_xml("a\u{0001}b"), "a b");
    }
}
