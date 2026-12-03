//! PDF 文档与图片 OCR 工程文本读取器（零新增外部依赖）
//!
//! - PDF：
//!   1. 若系统已安装 `pdftotext`，优先提取保留列排版的矢量文本；
//!   2. macOS 使用内建 `PDFKit` 按页抽字，对扫描页/纯图像页自动渲染高分位图并经
//!      `Vision.framework`（`zh-Hans` + `en-US`）执行离线 OCR；
//!   3. 内置纯 Rust 轻量级 PDF `BT...ET` 文本算子提取器作全平台基础兜底。
//! - 图片（`.png` / `.jpg` / `.jpeg` / `.webp` / `.bmp` / `.tif` / `.tiff`）：
//!   macOS 优先使用原生 `Vision` 离线中英文 OCR（按坐标行聚合成制表符分隔的表格行）；
//!   其他平台兼容 `tesseract` 命令行 OCR。

use crate::error::StorageError;
use std::path::Path;

/// 判断扩展名是否为受支持的图片 OCR 格式
#[must_use]
pub fn is_supported_image_ext(ext_lower: &str) -> bool {
    matches!(
        ext_lower,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff"
    )
}

/// 从 PDF 文档提取工程文本（自动融合矢量抽字与扫描件 OCR）
pub fn extract_pdf_plain_text(path: impl AsRef<Path>) -> Result<String, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }

    if let Some(txt) = try_pdftotext(target)
        && txt.chars().filter(|c| !c.is_whitespace()).count() >= 24
    {
        return Ok(txt);
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(txt) = try_macos_pdfkit_and_vision_ocr(target)
            && !txt.trim().is_empty()
        {
            return Ok(txt);
        }
    }

    let bytes = std::fs::read(target)
        .map_err(|e| StorageError::Io(format!("读取 PDF 文件失败 {}: {e}", target.display())))?;
    let fallback = extract_pdf_text_from_bytes(&bytes)?;
    if !fallback.trim().is_empty() {
        return Ok(fallback);
    }

    Err(StorageError::Deserialize(
        "未能从 PDF 提取出有效文本（若为加密 PDF 或纯扫图，请确认未设打开密码或系统 OCR 可用）"
            .to_string(),
    ))
}

/// 从图片文件提取文字与表格行（macOS 内建 Apple Vision 中文+英文离线 OCR / Tesseract 兜底）
pub fn extract_image_plain_text(path: impl AsRef<Path>) -> Result<String, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(txt) = try_macos_vision_image_ocr(target)
            && !txt.trim().is_empty()
        {
            return Ok(txt);
        }
    }

    if let Some(txt) = try_tesseract_ocr(target)
        && !txt.trim().is_empty()
    {
        return Ok(txt);
    }

    Err(StorageError::Deserialize(
        "未能从图片识别出有效文字（请确保图片清晰；非 macOS 环境需本机安装 tesseract OCR）"
            .to_string(),
    ))
}

/// 纯 Rust 轻量 PDF 文本算子提取（处理未压缩内容流里的 `Tj`/`TJ` 字符串与 `<FEFF...>` UTF-16BE Hex 文本）
pub fn extract_pdf_text_from_bytes(bytes: &[u8]) -> Result<String, StorageError> {
    if !bytes.starts_with(b"%PDF-") && !bytes.windows(5).any(|w| w == b"%PDF-") {
        return Err(StorageError::Deserialize("无效 PDF 文件头".to_string()));
    }
    let mut lines: Vec<String> = Vec::new();
    let mut pos = 0usize;
    while let Some(bt_rel) = find_bytes(&bytes[pos..], b"BT") {
        let bt_start = pos + bt_rel + 2;
        let Some(et_rel) = find_bytes(&bytes[bt_start..], b"ET") else {
            break;
        };
        let block = &bytes[bt_start..bt_start + et_rel];
        let mut cur = 0usize;
        let mut segs: Vec<String> = Vec::new();
        while cur < block.len() {
            match block[cur] {
                b'(' => {
                    let (s, next) = read_pdf_literal_string(block, cur + 1);
                    if !s.trim().is_empty() {
                        segs.push(s);
                    }
                    cur = next;
                }
                b'<' if block.get(cur + 1) != Some(&b'<') => {
                    if let Some(gt) = find_bytes(&block[cur + 1..], b">") {
                        let hex_slice = &block[cur + 1..cur + 1 + gt];
                        if let Some(s) = decode_pdf_hex_string(hex_slice)
                            && !s.trim().is_empty()
                        {
                            segs.push(s);
                        }
                        cur = cur + 2 + gt;
                    } else {
                        cur += 1;
                    }
                }
                _ => cur += 1,
            }
        }
        if !segs.is_empty() {
            lines.push(segs.join(" "));
        }
        pos = bt_start + et_rel + 2;
    }
    Ok(lines.join("\n"))
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn read_pdf_literal_string(block: &[u8], mut i: usize) -> (String, usize) {
    let mut raw = Vec::new();
    let mut depth = 1usize;
    while i < block.len() && depth > 0 {
        match block[i] {
            b'\\' if i + 1 < block.len() => {
                let next = block[i + 1];
                match next {
                    b'n' => raw.push(b'\n'),
                    b'r' => raw.push(b'\r'),
                    b't' => raw.push(b'\t'),
                    b'(' | b')' | b'\\' => raw.push(next),
                    _ => raw.push(next),
                }
                i += 2;
            }
            b'(' => {
                depth += 1;
                raw.push(b'(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth > 0 {
                    raw.push(b')');
                }
                i += 1;
            }
            ch => {
                raw.push(ch);
                i += 1;
            }
        }
    }
    (String::from_utf8_lossy(&raw).into_owned(), i)
}

fn decode_pdf_hex_string(hex_bytes: &[u8]) -> Option<String> {
    let hex_only: Vec<u8> = hex_bytes
        .iter()
        .copied()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    if hex_only.len() < 2 {
        return None;
    }
    let mut decoded = Vec::with_capacity(hex_only.len() / 2);
    for pair in hex_only.chunks(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = pair.get(1).copied().and_then(hex_nibble).unwrap_or(0);
        decoded.push((hi << 4) | lo);
    }
    if decoded.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = decoded[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_be_bytes(c))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    Some(String::from_utf8_lossy(&decoded).into_owned())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn try_pdftotext(path: &Path) -> Option<String> {
    let out = std::process::Command::new("pdftotext")
        .arg("-layout")
        .arg(path)
        .arg("-")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn try_tesseract_ocr(path: &Path) -> Option<String> {
    for lang in ["chi_sim+eng", "eng"] {
        if let Ok(out) = std::process::Command::new("tesseract")
            .arg(path)
            .arg("stdout")
            .arg("-l")
            .arg(lang)
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn try_macos_vision_image_ocr(path: &Path) -> Option<String> {
    // 路径通过子进程私有环境变量传递，避免脚本字符串拼接注入风险
    const SCRIPT: &str = r#"
ObjC.import("Foundation");
ObjC.import("Vision");
var p = ObjC.unwrap($.NSProcessInfo.processInfo.environment.objectForKey("PV_OCR_TARGET_PATH"));
if (!p) { ""; } else {
  var url = $.NSURL.fileURLWithPath(p);
  var handler = $.VNImageRequestHandler.alloc.initWithURLOptions(url, $());
  var req = $.VNRecognizeTextRequest.alloc.init;
  req.recognitionLevel = $.VNRequestTextRecognitionLevelAccurate;
  req.usesLanguageCorrection = true;
  req.recognitionLanguages = $(["zh-Hans", "en-US"]);
  var err = Ref();
  var ok = handler.performRequestsError($([req]), err);
  if (!ok) { ""; } else {
    var obs = req.results;
    var items = [];
    for (var i = 0; i < obs.count; i++) {
      var o = obs.objectAtIndex(i);
      var top = o.topCandidates(1);
      if (top.count > 0) {
        var box = o.boundingBox;
        items.push({ x: box.origin.x, y: box.origin.y + box.size.height * 0.5, s: top.objectAtIndex(0).string.js });
      }
    }
    items.sort(function(a, b) { return b.y - a.y; });
    var lines = [];
    var cur = [];
    var lastY = null;
    for (var j = 0; j < items.length; j++) {
      var it = items[j];
      if (lastY === null || Math.abs(it.y - lastY) <= 0.015) {
        cur.push(it);
        if (lastY === null) lastY = it.y;
      } else {
        cur.sort(function(a, b) { return a.x - b.x; });
        lines.push(cur.map(function(k) { return k.s; }).join("\t"));
        cur = [it];
        lastY = it.y;
      }
    }
    if (cur.length > 0) {
      cur.sort(function(a, b) { return a.x - b.x; });
      lines.push(cur.map(function(k) { return k.s; }).join("\t"));
    }
    lines.join("\n");
  }
}
"#;
    run_jxa_with_path(SCRIPT, path)
}

#[cfg(target_os = "macos")]
fn try_macos_pdfkit_and_vision_ocr(path: &Path) -> Option<String> {
    const SCRIPT: &str = r#"
ObjC.import("Foundation");
ObjC.import("PDFKit");
ObjC.import("AppKit");
ObjC.import("Vision");

function ocrTiffData(tiff) {
  var handler = $.VNImageRequestHandler.alloc.initWithDataOptions(tiff, $());
  var req = $.VNRecognizeTextRequest.alloc.init;
  req.recognitionLevel = $.VNRequestTextRecognitionLevelAccurate;
  req.usesLanguageCorrection = true;
  req.recognitionLanguages = $(["zh-Hans", "en-US"]);
  var err = Ref();
  var ok = handler.performRequestsError($([req]), err);
  if (!ok) return "";
  var obs = req.results;
  var items = [];
  for (var i = 0; i < obs.count; i++) {
    var o = obs.objectAtIndex(i);
    var top = o.topCandidates(1);
    if (top.count > 0) {
      var box = o.boundingBox;
      items.push({ x: box.origin.x, y: box.origin.y + box.size.height * 0.5, s: top.objectAtIndex(0).string.js });
    }
  }
  items.sort(function(a, b) { return b.y - a.y; });
  var lines = [], cur = [], lastY = null;
  for (var j = 0; j < items.length; j++) {
    var it = items[j];
    if (lastY === null || Math.abs(it.y - lastY) <= 0.015) {
      cur.push(it);
      if (lastY === null) lastY = it.y;
    } else {
      cur.sort(function(a, b) { return a.x - b.x; });
      lines.push(cur.map(function(k) { return k.s; }).join("\t"));
      cur = [it];
      lastY = it.y;
    }
  }
  if (cur.length > 0) {
    cur.sort(function(a, b) { return a.x - b.x; });
    lines.push(cur.map(function(k) { return k.s; }).join("\t"));
  }
  return lines.join("\n");
}

var p = ObjC.unwrap($.NSProcessInfo.processInfo.environment.objectForKey("PV_OCR_TARGET_PATH"));
if (!p) { ""; } else {
  var url = $.NSURL.fileURLWithPath(p);
  var doc = $.PDFDocument.alloc.initWithURL(url);
  if (!doc || doc.isNil()) { ""; } else {
    var n = Math.min(doc.pageCount, 24);
    var out = [];
    for (var i = 0; i < n; i++) {
      var page = doc.pageAtIndex(i);
      var txt = (ObjC.unwrap(page.string) || "").trim();
      var nonWs = txt.replace(/\s+/g, "");
      if (nonWs.length < 12) {
        var thumb = page.thumbnailOfSizeForBox($.NSMakeSize(1800, 2400), $.kPDFDisplayBoxMediaBox);
        var ocr = ocrTiffData(thumb.TIFFRepresentation);
        if (ocr.length > nonWs.length) txt = ocr;
      }
      if (txt.length > 0) out.push(txt);
    }
    out.join("\n");
  }
}
"#;
    run_jxa_with_path(SCRIPT, path)
}

#[cfg(target_os = "macos")]
fn run_jxa_with_path(script: &str, path: &Path) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/osascript")
        .arg("-l")
        .arg("JavaScript")
        .arg("-e")
        .arg(script)
        .env("PV_OCR_TARGET_PATH", path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_rust_pdf_text_operator_extracts_ascii_and_utf16be() -> Result<(), StorageError> {
        let pdf = b"%PDF-1.4\n1 0 obj << >> stream\nBT /F1 12 Tf (Di=1200mm L=3000mm) Tj <FEFF51855F84> Tj ET\nendstream\n";
        let extracted = extract_pdf_text_from_bytes(pdf)?;
        assert!(
            extracted.contains("Di=1200mm L=3000mm"),
            "实际：{extracted}"
        );
        assert!(extracted.contains("内径"), "实际：{extracted}");
        Ok(())
    }

    #[test]
    fn image_ext_whitelist_matches_common_formats() {
        assert!(is_supported_image_ext("png"));
        assert!(is_supported_image_ext("jpg"));
        assert!(is_supported_image_ext("jpeg"));
        assert!(is_supported_image_ext("webp"));
        assert!(!is_supported_image_ext("xlsx"));
    }
}
