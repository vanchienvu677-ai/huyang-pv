//! 纯 Rust 零新增依赖 `.xlsx` Excel 工艺条件表与管口表读取器
//!
//! 复用工作区已有的 `zip` 依赖读取 `xl/sharedStrings.xml` 与 `xl/worksheets/sheet*.xml`，
//! 按工作表顺序提取每个单元格（共享字符串、内联字符串与数值），输出结构化行文本，
//! 供 AI 建模规划器解析设备数据表与多列管口表。

use crate::error::StorageError;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

/// 单个工作表提取结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XlsxSheetRows {
    /// 工作表文件标识（如 `sheet1`）
    pub name: String,
    /// 按行排列的单元格文本（空行已过滤）
    pub rows: Vec<Vec<String>>,
}

/// 从本地 `.xlsx` 文件提取全部工作表行数据
pub fn extract_xlsx_sheets(path: impl AsRef<Path>) -> Result<Vec<XlsxSheetRows>, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }
    let file = File::open(target)
        .map_err(|e| StorageError::Io(format!("打开 .xlsx 文件失败 {}: {e}", target.display())))?;
    extract_xlsx_sheets_from_reader(BufReader::new(file))
}

/// 从内存字节切片提取 `.xlsx` 工作表行数据（便于单元测试与服务端复用）
pub fn extract_xlsx_sheets_from_bytes(bytes: &[u8]) -> Result<Vec<XlsxSheetRows>, StorageError> {
    extract_xlsx_sheets_from_reader(Cursor::new(bytes))
}

/// 将 `.xlsx` 全部工作表合并为「TSV 行 + 自然语言摘要」文本，供 AI 建模规划器直接消费
pub fn extract_xlsx_plain_text(path: impl AsRef<Path>) -> Result<String, StorageError> {
    let sheets = extract_xlsx_sheets(path)?;
    Ok(format_xlsx_sheets_as_text(&sheets))
}

/// 将已解析的 `.xlsx` 工作表格式化为制表符分隔的多表文本
#[must_use]
pub fn format_xlsx_sheets_as_text(sheets: &[XlsxSheetRows]) -> String {
    let mut lines = Vec::new();
    for sheet in sheets {
        if sheet.rows.is_empty() {
            continue;
        }
        lines.push(format!("# Sheet: {}", sheet.name));
        for row in &sheet.rows {
            lines.push(row.join("\t"));
        }
    }
    lines.join("\n")
}

const MAX_XLSX_SHEETS: usize = 64;
const MAX_XLSX_XML_ENTRY_BYTES: u64 = 16 * 1024 * 1024;

fn extract_xlsx_sheets_from_reader<R: Read + Seek>(
    reader: R,
) -> Result<Vec<XlsxSheetRows>, StorageError> {
    let mut zip = ZipArchive::new(reader)
        .map_err(|e| StorageError::Io(format!("无法以 ZIP 格式解压 .xlsx 文件: {e}")))?;
    let mut budget = crate::safe_zip::SafeZipBudget::with_default_limits();
    budget.validate_archive(&mut zip)?;

    // 1. 读取可选共享字符串表 xl/sharedStrings.xml（有界解压）
    let shared_strings = if zip.by_name("xl/sharedStrings.xml").is_ok() {
        let xml = budget.read_entry_string(
            &mut zip,
            "xl/sharedStrings.xml",
            Some(MAX_XLSX_XML_ENTRY_BYTES),
        )?;
        parse_shared_strings(&xml)
    } else {
        Vec::new()
    };

    // 2. 收集全部 xl/worksheets/sheet*.xml 并按编号自然排序（限制最大工作表数）
    let mut sheet_paths: Vec<String> = Vec::new();
    for idx in 0..zip.len() {
        if let Ok(entry) = zip.by_index(idx)
            && let Ok(name_cow) = entry.name()
        {
            let name = name_cow.into_owned();
            if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
                sheet_paths.push(name);
            }
        }
    }
    if sheet_paths.len() > MAX_XLSX_SHEETS {
        return Err(StorageError::Io(format!(
            ".xlsx 工作表数量超限（{} > {MAX_XLSX_SHEETS}），已拒绝解析",
            sheet_paths.len()
        )));
    }
    sheet_paths.sort_by_key(|p| {
        let stem = p
            .trim_start_matches("xl/worksheets/sheet")
            .trim_end_matches(".xml");
        (stem.parse::<u32>().unwrap_or(u32::MAX), p.clone())
    });

    if sheet_paths.is_empty() {
        return Err(StorageError::Io(
            ".xlsx 中未找到 xl/worksheets/sheet*.xml 工作表".to_string(),
        ));
    }

    let mut out = Vec::with_capacity(sheet_paths.len());
    for sp in sheet_paths {
        let xml = budget.read_entry_string(&mut zip, &sp, Some(MAX_XLSX_XML_ENTRY_BYTES))?;
        let rows = parse_worksheet_rows(&xml, &shared_strings);
        let sheet_name = sp
            .trim_start_matches("xl/worksheets/")
            .trim_end_matches(".xml")
            .to_string();
        out.push(XlsxSheetRows {
            name: sheet_name,
            rows,
        });
    }
    Ok(out)
}

/// 解析 `xl/sharedStrings.xml` 中的每个 `<si>...</si>` 字符串项（支持富文本多 `<t>` 拼接）
fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = xml;
    while let Some(si_start) = rest.find("<si") {
        let after_si = &rest[si_start..];
        let Some(si_end) = after_si.find("</si>") else {
            break;
        };
        let block = &after_si[..si_end];
        items.push(extract_all_t_runs(block));
        rest = &after_si[si_end + 5..];
    }
    items
}

/// 提取 `<t ...>...</t>` 全部文本片段并解码 XML 实体
fn extract_all_t_runs(block: &str) -> String {
    let mut buf = String::new();
    let mut rest = block;
    while let Some(pos) = rest.find("<t") {
        let after_tag = &rest[pos + 2..];
        let Some(next_ch) = after_tag.chars().next() else {
            break;
        };
        if !matches!(next_ch, '>' | ' ' | '/') {
            rest = after_tag;
            continue;
        }
        let Some(gt) = after_tag.find('>') else {
            break;
        };
        if after_tag[..gt].ends_with('/') {
            rest = &after_tag[gt + 1..];
            continue;
        }
        let content = &after_tag[gt + 1..];
        let Some(end) = content.find("</t>") else {
            break;
        };
        buf.push_str(&decode_xml_entities(&content[..end]));
        rest = &content[end + 4..];
    }
    buf.trim().to_string()
}

/// 将 Excel 单元格坐标（如 `A1`、`C5`、`AA12`）解析为 0-based 列索引
fn parse_col_index(cell_ref: &str) -> Option<usize> {
    let mut col: usize = 0;
    let mut saw_letter = false;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            saw_letter = true;
            let digit = (b.to_ascii_uppercase() - b'A') as usize + 1;
            col = col.checked_mul(26)?.checked_add(digit)?;
        } else {
            break;
        }
    }
    saw_letter.then(|| col.saturating_sub(1))
}

/// 解析单个工作表 XML 中的 `<row>` 与 `<c>` 单元格（按 `r="C5"` 严格保留列对齐，防空列左移）
fn parse_worksheet_rows(xml: &str, shared_strings: &[String]) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut rest = xml;
    while let Some(row_start) = rest.find("<row") {
        let after_row = &rest[row_start..];
        let Some(row_end) = after_row.find("</row>") else {
            break;
        };
        let row_block = &after_row[..row_end];
        let mut cells: Vec<String> = Vec::new();
        let mut c_rest = row_block;
        while let Some(c_pos) = c_rest.find("<c") {
            let after_c = &c_rest[c_pos + 2..];
            let Some(next_ch) = after_c.chars().next() else {
                break;
            };
            if !matches!(next_ch, '>' | ' ' | '/') {
                c_rest = after_c;
                continue;
            }
            let Some(gt) = after_c.find('>') else {
                break;
            };
            let attrs = &after_c[..gt];
            if attrs.ends_with('/') {
                c_rest = &after_c[gt + 1..];
                continue;
            }
            let body_start = &after_c[gt + 1..];
            let Some(c_end) = body_start.find("</c>") else {
                break;
            };
            let cell_body = &body_start[..c_end];
            let cell_type = extract_attr(attrs, "t").unwrap_or("");
            let text = match cell_type {
                "s" => extract_v_text(cell_body)
                    .and_then(|idx_str| idx_str.parse::<usize>().ok())
                    .and_then(|idx| shared_strings.get(idx))
                    .cloned()
                    .unwrap_or_default(),
                "inlineStr" => extract_all_t_runs(cell_body),
                "b" => match extract_v_text(cell_body).as_deref() {
                    Some("1") => "TRUE".to_string(),
                    Some("0") => "FALSE".to_string(),
                    _ => String::new(),
                },
                _ => extract_v_text(cell_body).unwrap_or_default(),
            };
            let trimmed = text.trim().to_string();
            if !trimmed.is_empty() {
                if let Some(col_idx) = extract_attr(attrs, "r").and_then(parse_col_index) {
                    if col_idx < 256 {
                        if cells.len() <= col_idx {
                            cells.resize(col_idx + 1, String::new());
                        }
                        cells[col_idx] = trimmed;
                    }
                } else {
                    cells.push(trimmed);
                }
            }
            c_rest = &body_start[c_end + 4..];
        }
        while cells.last().is_some_and(String::is_empty) {
            cells.pop();
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        rest = &after_row[row_end + 6..];
    }
    rows
}

fn extract_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let pos = attrs.find(&needle)?;
    let rest = &attrs[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn extract_v_text(cell_body: &str) -> Option<String> {
    let pos = cell_body.find("<v")?;
    let after = &cell_body[pos + 2..];
    let gt = after.find('>')?;
    let content = &after[gt + 1..];
    let end = content.find("</v>")?;
    Some(decode_xml_entities(&content[..end]))
}

fn decode_xml_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_shared_strings_inline_strings_and_numbers_across_sheets() -> Result<(), StorageError>
    {
        let shared_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <si><t>位号</t></si>
  <si><t>V-401</t></si>
  <si><t>卧式储罐</t></si>
  <si><t>N1</t></si>
</sst>"#;
        let sheet1_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="s"><v>0</v></c>
      <c r="B1" t="s"><v>1</v></c>
      <c r="C1" t="s"><v>2</v></c>
    </row>
    <row r="2">
      <c r="A2" t="inlineStr"><is><t>内径</t></is></c>
      <c r="B2"><v>1800</v></c>
    </row>
  </sheetData>
</worksheet>"#;
        let sheet2_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="s"><v>3</v></c>
      <c r="B1"><v>150</v></c>
      <c r="D1"><v>950</v></c>
    </row>
  </sheetData>
</worksheet>"#;

        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in [
                ("xl/sharedStrings.xml", shared_xml),
                ("xl/worksheets/sheet1.xml", sheet1_xml),
                ("xl/worksheets/sheet2.xml", sheet2_xml),
            ] {
                zip.start_file(name, opts)
                    .map_err(|e| StorageError::Io(e.to_string()))?;
                zip.write_all(body.as_bytes())
                    .map_err(|e| StorageError::Io(e.to_string()))?;
            }
            zip.finish().map_err(|e| StorageError::Io(e.to_string()))?;
        }

        let sheets = extract_xlsx_sheets_from_bytes(&buf.into_inner())?;
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[0].name, "sheet1");
        assert_eq!(sheets[0].rows[0], vec!["位号", "V-401", "卧式储罐"]);
        assert_eq!(sheets[0].rows[1], vec!["内径", "1800"]);
        assert_eq!(sheets[1].name, "sheet2");
        // C1 为空时须保留空占位，禁止 D1 左移覆盖 C 列
        assert_eq!(sheets[1].rows[0], vec!["N1", "150", "", "950"]);

        let flat = format_xlsx_sheets_as_text(&sheets);
        assert!(flat.contains("# Sheet: sheet1"));
        assert!(flat.contains("N1\t150\t\t950"));
        Ok(())
    }
}
