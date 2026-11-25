//! 纯 Rust 零新增依赖 `.docx` 工艺条件书文本提取器
//!
//! 复用工作区已有的 `zip` 依赖读取 `word/document.xml`，按段落与表格单元格还原可读文本，
//! 供 AI 建模规划器提取设计压力、温度、介质、尺寸、材质与管口条件。

use crate::error::StorageError;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

/// 从本地 `.docx` 文件提取纯文本（段落以换行分隔，表格单元格以制表符分隔）
pub fn extract_docx_plain_text(path: impl AsRef<Path>) -> Result<String, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }
    let file = File::open(target)
        .map_err(|e| StorageError::Io(format!("打开 .docx 文件失败 {}: {e}", target.display())))?;
    extract_docx_text_from_reader(BufReader::new(file))
}

/// 从内存字节切片提取 `.docx` 纯文本（便于单元测试与服务端复用）
pub fn extract_docx_text_from_bytes(bytes: &[u8]) -> Result<String, StorageError> {
    extract_docx_text_from_reader(Cursor::new(bytes))
}

fn extract_docx_text_from_reader<R: Read + Seek>(reader: R) -> Result<String, StorageError> {
    let mut zip = ZipArchive::new(reader)
        .map_err(|e| StorageError::Io(format!("无法以 ZIP 格式解压 .docx 文件: {e}")))?;
    let mut xml = String::new();
    {
        let mut doc_xml = zip
            .by_name("word/document.xml")
            .map_err(|e| StorageError::Io(format!(".docx 中未找到 word/document.xml: {e}")))?;
        doc_xml
            .read_to_string(&mut xml)
            .map_err(|e| StorageError::Io(format!("读取 word/document.xml 失败: {e}")))?;
    }
    Ok(extract_text_from_word_xml(&xml))
}

/// 轻量状态机：解析 WordprocessingML 中的 `<w:t>`、`<w:tab/>`、`<w:br/>`、`</w:tc>`、`</w:p>`
fn extract_text_from_word_xml(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    let mut in_text_run = false;
    let mut rest = xml;

    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        if in_text_run && !before.is_empty() {
            out.push_str(&decode_xml_entities(before));
        }
        let after_lt = &rest[lt + 1..];
        let Some(gt) = after_lt.find('>') else {
            break;
        };
        let tag = after_lt[..gt].trim();
        rest = &after_lt[gt + 1..];

        let tag_name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match tag_name {
            "w:t" => in_text_run = true,
            "/w:t" => in_text_run = false,
            "w:tab" => out.push('\t'),
            "w:br" | "w:cr" | "/w:p" | "/w:tr" => {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            }
            "/w:tc" if !out.ends_with('\t') && !out.ends_with('\n') && !out.is_empty() => {
                out.push('\t');
            }
            _ => {}
        }
    }

    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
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
    fn extracts_paragraphs_and_table_cells_from_docx_zip() -> Result<(), StorageError> {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>位号 V-301 立式容器 &amp; 条件书</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>内径 1600mm</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>直段长 4000mm</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:p><w:r><w:t>设计压力 1.6 MPa，材料 Q345R</w:t></w:r></w:p>
  </w:body>
</w:document>"#;

        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("word/document.xml", opts)
                .map_err(|e| StorageError::Io(e.to_string()))?;
            zip.write_all(xml.as_bytes())
                .map_err(|e| StorageError::Io(e.to_string()))?;
            zip.finish().map_err(|e| StorageError::Io(e.to_string()))?;
        }
        let text = extract_docx_text_from_bytes(&buf.into_inner())?;
        assert!(text.contains("位号 V-301 立式容器 & 条件书"));
        assert!(text.contains("内径 1600mm"));
        assert!(text.contains("直段长 4000mm"));
        assert!(text.contains("设计压力 1.6 MPa，材料 Q345R"));
        Ok(())
    }
}
