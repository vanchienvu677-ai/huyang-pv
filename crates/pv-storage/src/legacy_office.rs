//! 老式 Office 二进制文档读取器（`.xls` BIFF8 / XML / HTML 表格 + `.doc` OLE2 / RTF / 文本）
//!
//! - `.xls`：纯安全 Rust 解析 OLE2 CFB 容器与 BIFF8 工作簿记录（`SST`/`LABELSST`/`NUMBER`/`RK`/`MULRK`/`STRING`），
//!   同时兼容企业软件常见的伪装 `.xls`（SpreadsheetML XML / HTML `<table>` / TSV），输出统一 `Vec<XlsxSheetRows>`；
//! - `.doc`：macOS 优先复用内建 `/usr/bin/textutil`；跨平台及异常时由纯 Rust CFB + Word97-2003 FIB/CLX 提取器
//!   与 RTF / HTML 文本剥离兜底。

use crate::error::StorageError;
use crate::xlsx_text::XlsxSheetRows;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const CFB_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const NO_STREAM: u32 = 0xFFFF_FFFF;
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
const FREE_SECT: u32 = 0xFFFF_FFFF;

/// 从本地 `.xls` 文件提取全部工作表行数据
pub fn extract_xls_sheets(path: impl AsRef<Path>) -> Result<Vec<XlsxSheetRows>, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }
    let bytes = std::fs::read(target)
        .map_err(|e| StorageError::Io(format!("读取 .xls 文件失败 {}: {e}", target.display())))?;
    extract_xls_sheets_from_bytes(&bytes)
}

/// 从内存字节切片提取 `.xls`（OLE2 BIFF8 / 伪装 XML 或 HTML 表格 / CSV）工作表
pub fn extract_xls_sheets_from_bytes(bytes: &[u8]) -> Result<Vec<XlsxSheetRows>, StorageError> {
    if bytes.starts_with(b"PK\x03\x04") {
        return crate::xlsx_text::extract_xlsx_sheets_from_bytes(bytes);
    }
    if bytes.len() >= 512 && bytes[..8] == CFB_MAGIC {
        let archive = CfbArchive::parse(bytes)?;
        let stream = archive
            .read_stream_ci("Workbook")
            .or_else(|| archive.read_stream_ci("Book"))
            .ok_or_else(|| {
                StorageError::Deserialize(".xls 容器内未找到 Workbook/Book 工作簿流".to_string())
            })?;
        return parse_biff8_workbook(&stream);
    }
    let text = decode_text_fallback(bytes);
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        let sheets = extract_markup_table_sheets(&text);
        if !sheets.is_empty() {
            return Ok(sheets);
        }
    }
    let rows = parse_delimited_rows(&text);
    if !rows.is_empty() {
        return Ok(vec![XlsxSheetRows {
            name: "Sheet1".to_string(),
            rows,
        }]);
    }
    Err(StorageError::Deserialize(
        "无法识别的 .xls 文件结构（既非标准 OLE2 BIFF8 也非文本/HTML 表格）".to_string(),
    ))
}

/// 从本地 `.doc` 文件提取纯文本与表格文本
pub fn extract_doc_plain_text(path: impl AsRef<Path>) -> Result<String, StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("/usr/bin/textutil")
            .arg("-convert")
            .arg("txt")
            .arg("-stdout")
            .arg(target)
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !text.is_empty() {
                return Ok(text);
            }
        }
    }

    let bytes = std::fs::read(target)
        .map_err(|e| StorageError::Io(format!("读取 .doc 文件失败 {}: {e}", target.display())))?;
    extract_doc_text_from_bytes(&bytes)
}

/// 从内存字节切片提取 `.doc` 纯文本（支持 OLE2 CFB、误名 DOCX、RTF、HTML 与纯文本）
pub fn extract_doc_text_from_bytes(bytes: &[u8]) -> Result<String, StorageError> {
    if bytes.starts_with(b"PK\x03\x04") {
        return crate::docx_text::extract_docx_text_from_bytes(bytes);
    }
    if bytes.len() >= 512 && bytes[..8] == CFB_MAGIC {
        let archive = CfbArchive::parse(bytes)?;
        if let Some(word_stream) = archive.read_stream_ci("WordDocument") {
            let text = parse_word_binary_doc(&archive, &word_stream)?;
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
        return Err(StorageError::Deserialize(
            ".doc 容器中未提取到有效的正文文本".to_string(),
        ));
    }

    let text = decode_text_fallback(bytes);
    let trimmed = text.trim_start();
    if trimmed.starts_with("{\\rtf") {
        let stripped = strip_rtf_text(&text);
        if !stripped.trim().is_empty() {
            return Ok(stripped);
        }
    }
    if trimmed.starts_with('<') {
        let stripped = strip_html_text(&text);
        if !stripped.trim().is_empty() {
            return Ok(stripped);
        }
    }
    if !text.trim().is_empty() {
        return Ok(text);
    }
    Err(StorageError::Deserialize(
        "无法识别的 .doc 文件内容".to_string(),
    ))
}

// ============================================================================
// OLE2 / Compound File Binary (CFB) 容器读取器（零 unsafe）
// ============================================================================

struct CfbDirEntry {
    name: String,
    obj_type: u8,
    start_sector: u32,
    stream_size: u64,
}

struct CfbArchive<'a> {
    bytes: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: u32,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<CfbDirEntry>,
}

impl<'a> CfbArchive<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, StorageError> {
        if bytes.len() < 512 || bytes[..8] != CFB_MAGIC {
            return Err(StorageError::Deserialize(
                "无效 OLE2 CFB 文件头".to_string(),
            ));
        }
        let major_ver = read_u16_le(bytes, 26);
        let sector_shift = read_u16_le(bytes, 30);
        let mini_shift = read_u16_le(bytes, 32);
        if !(9..=12).contains(&sector_shift) || !(3..=9).contains(&mini_shift) {
            return Err(StorageError::Deserialize("CFB 扇区位移非法".to_string()));
        }
        let sector_size = 1usize << sector_shift;
        let mini_sector_size = 1usize << mini_shift;
        let num_fat_sectors = read_u32_le(bytes, 44) as usize;
        let first_dir_sector = read_u32_le(bytes, 48);
        let mini_cutoff = read_u32_le(bytes, 56).max(64);
        let first_mini_fat = read_u32_le(bytes, 60);
        let num_mini_fat = read_u32_le(bytes, 64) as usize;
        let first_difat = read_u32_le(bytes, 68);
        let num_difat = read_u32_le(bytes, 72) as usize;

        let mut fat_sectors = Vec::with_capacity(num_fat_sectors.min(4096));
        for i in 0..109 {
            let sid = read_u32_le(bytes, 76 + i * 4);
            if sid != FREE_SECT && sid != END_OF_CHAIN {
                fat_sectors.push(sid);
            }
        }
        let mut difat_sid = first_difat;
        let mut difat_steps = 0usize;
        while difat_sid < 0xFFFF_FFFC && difat_steps < num_difat.saturating_add(16) {
            difat_steps += 1;
            let Some(sec) = sector_slice(bytes, sector_size, difat_sid) else {
                break;
            };
            let ptrs_per_sec = sector_size / 4;
            for j in 0..ptrs_per_sec.saturating_sub(1) {
                let sid = read_u32_le(sec, j * 4);
                if sid != FREE_SECT && sid != END_OF_CHAIN {
                    fat_sectors.push(sid);
                }
            }
            difat_sid = read_u32_le(sec, (ptrs_per_sec - 1) * 4);
        }

        let mut fat = Vec::with_capacity(fat_sectors.len() * (sector_size / 4));
        for sid in fat_sectors.into_iter().take(num_fat_sectors.max(1)) {
            if let Some(sec) = sector_slice(bytes, sector_size, sid) {
                for &chunk in sec.as_chunks::<4>().0 {
                    fat.push(u32::from_le_bytes(chunk));
                }
            }
        }

        let dir_bytes = read_chain(bytes, sector_size, &fat, first_dir_sector, None);
        let mut entries = Vec::new();
        for chunk in dir_bytes.as_chunks::<128>().0 {
            let obj_type = chunk[66];
            if obj_type == 0 {
                continue;
            }
            let name_len = (read_u16_le(chunk, 64) as usize).min(64);
            let name = decode_utf16le(&chunk[..name_len])
                .trim_end_matches('\0')
                .to_string();
            let start_sector = read_u32_le(chunk, 116);
            let stream_size = if major_ver >= 4 {
                read_u64_le(chunk, 120)
            } else {
                u64::from(read_u32_le(chunk, 120))
            };
            entries.push(CfbDirEntry {
                name,
                obj_type,
                start_sector,
                stream_size,
            });
        }

        let mini_fat = if first_mini_fat < 0xFFFF_FFFC && num_mini_fat > 0 {
            let mf_bytes = read_chain(bytes, sector_size, &fat, first_mini_fat, None);
            mf_bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| u32::from_le_bytes(c))
                .collect()
        } else {
            Vec::new()
        };

        let mini_stream = entries
            .iter()
            .find(|e| e.obj_type == 5)
            .map(|root| {
                read_chain(
                    bytes,
                    sector_size,
                    &fat,
                    root.start_sector,
                    Some(root.stream_size as usize),
                )
            })
            .unwrap_or_default();

        Ok(Self {
            bytes,
            sector_size,
            mini_sector_size,
            mini_cutoff,
            fat,
            mini_fat,
            mini_stream,
            entries,
        })
    }

    fn read_stream_ci(&self, name: &str) -> Option<Vec<u8>> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.obj_type == 2 && e.name.eq_ignore_ascii_case(name))?;
        let target_len = usize::try_from(entry.stream_size).ok()?;
        if entry.start_sector >= 0xFFFF_FFFC || target_len == 0 {
            return Some(Vec::new());
        }
        if entry.stream_size < u64::from(self.mini_cutoff)
            && !self.mini_stream.is_empty()
            && !self.mini_fat.is_empty()
        {
            Some(read_mini_chain(
                &self.mini_stream,
                self.mini_sector_size,
                &self.mini_fat,
                entry.start_sector,
                target_len,
            ))
        } else {
            Some(read_chain(
                self.bytes,
                self.sector_size,
                &self.fat,
                entry.start_sector,
                Some(target_len),
            ))
        }
    }
}

fn sector_slice(bytes: &[u8], sector_size: usize, sid: u32) -> Option<&[u8]> {
    let start = (sid as usize).checked_add(1)?.checked_mul(sector_size)?;
    let end = start.checked_add(sector_size)?;
    bytes.get(start..end)
}

fn read_chain(
    bytes: &[u8],
    sector_size: usize,
    fat: &[u32],
    start_sid: u32,
    max_len: Option<usize>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    let mut sid = start_sid;
    let limit = max_len.unwrap_or(16 * 1024 * 1024);
    while sid < 0xFFFF_FFFC && out.len() < limit && visited.insert(sid) {
        let Some(sec) = sector_slice(bytes, sector_size, sid) else {
            break;
        };
        let remain = limit - out.len();
        out.extend_from_slice(&sec[..remain.min(sec.len())]);
        sid = fat.get(sid as usize).copied().unwrap_or(NO_STREAM);
    }
    out
}

fn read_mini_chain(
    mini_stream: &[u8],
    mini_sec_size: usize,
    mini_fat: &[u32],
    start_sid: u32,
    target_len: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(target_len.min(1024 * 1024));
    let mut visited = HashSet::new();
    let mut sid = start_sid;
    while sid < 0xFFFF_FFFC && out.len() < target_len && visited.insert(sid) {
        let start = (sid as usize).saturating_mul(mini_sec_size);
        let end = start.saturating_add(mini_sec_size).min(mini_stream.len());
        if start >= end {
            break;
        }
        let remain = target_len - out.len();
        out.extend_from_slice(&mini_stream[start..start + remain.min(end - start)]);
        sid = mini_fat.get(sid as usize).copied().unwrap_or(NO_STREAM);
    }
    out
}

// ============================================================================
// BIFF8 (.xls) 解析器
// ============================================================================

struct BoundSheetInfo {
    name: String,
    bof_offset: usize,
}

fn parse_biff8_workbook(stream: &[u8]) -> Result<Vec<XlsxSheetRows>, StorageError> {
    let mut sst: Vec<String> = Vec::new();
    let mut bound_sheets: Vec<BoundSheetInfo> = Vec::new();
    let mut sheets_out: Vec<XlsxSheetRows> = Vec::new();

    // 1. 扫描 Globals 子流，收集 BoundSheet 列表与合并 CONTINUE 的 SST 表
    let records = split_biff_records(stream);
    let mut idx = 0usize;
    while idx < records.len() {
        let (op, _off, payload) = &records[idx];
        match *op {
            0x0085 => {
                // BOUNDSHEET
                if payload.len() >= 8 {
                    let bof_off = read_u32_le(payload, 0) as usize;
                    let name = decode_biff8_short_str(&payload[6..]);
                    bound_sheets.push(BoundSheetInfo {
                        name: if name.is_empty() {
                            format!("Sheet{}", bound_sheets.len() + 1)
                        } else {
                            name
                        },
                        bof_offset: bof_off,
                    });
                }
            }
            0x00FC => {
                // SST（可能带一个或多个 0x003C CONTINUE）
                let mut chunks = vec![payload.as_slice()];
                let mut next = idx + 1;
                while next < records.len() && records[next].0 == 0x003C {
                    chunks.push(records[next].2.as_slice());
                    next += 1;
                }
                sst = parse_biff8_sst(&chunks);
                idx = next;
                continue;
            }
            0x000A => break, // EOF of globals
            _ => {}
        }
        idx += 1;
    }

    if bound_sheets.is_empty() {
        // 兜底：若缺失 BOUNDSHEET，按流内顺序提取首个 Worksheet
        if let Some(ws) = parse_biff_worksheet(stream, 0, "Sheet1", &sst)
            && !ws.rows.is_empty()
        {
            sheets_out.push(ws);
        }
    } else {
        for bs in bound_sheets {
            if bs.bof_offset < stream.len()
                && let Some(ws) = parse_biff_worksheet(stream, bs.bof_offset, &bs.name, &sst)
                && !ws.rows.is_empty()
            {
                sheets_out.push(ws);
            }
        }
    }

    Ok(sheets_out)
}

fn split_biff_records(stream: &[u8]) -> Vec<(u16, usize, Vec<u8>)> {
    let mut recs = Vec::new();
    let mut pos = 0usize;
    while pos + 4 <= stream.len() {
        let op = read_u16_le(stream, pos);
        let len = read_u16_le(stream, pos + 2) as usize;
        let end = pos + 4 + len;
        if end > stream.len() {
            break;
        }
        recs.push((op, pos, stream[pos + 4..end].to_vec()));
        pos = end;
    }
    recs
}

struct SstCursor<'a> {
    chunks: &'a [&'a [u8]],
    chunk_idx: usize,
    pos: usize,
}

impl<'a> SstCursor<'a> {
    fn new(chunks: &'a [&'a [u8]]) -> Self {
        Self {
            chunks,
            chunk_idx: 0,
            pos: 0,
        }
    }

    fn current(&self) -> Option<&'a [u8]> {
        self.chunks.get(self.chunk_idx).copied()
    }

    fn read_bytes(&mut self, n: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(n);
        let mut remain = n;
        while remain > 0 {
            let chunk = self.current()?;
            if self.pos >= chunk.len() {
                self.chunk_idx += 1;
                self.pos = 0;
                continue;
            }
            let take = remain.min(chunk.len() - self.pos);
            out.extend_from_slice(&chunk[self.pos..self.pos + take]);
            self.pos += take;
            remain -= take;
        }
        Some(out)
    }

    fn read_u8(&mut self) -> Option<u8> {
        self.read_bytes(1).map(|b| b[0])
    }

    fn read_u16(&mut self) -> Option<u16> {
        self.read_bytes(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Option<u32> {
        self.read_bytes(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_biff8_string(&mut self) -> Option<String> {
        let char_count = self.read_u16()? as usize;
        let flags = self.read_u8()?;
        let has_rich = (flags & 0x08) != 0;
        let has_ext = (flags & 0x04) != 0;
        let rich_runs = if has_rich {
            self.read_u16()? as usize
        } else {
            0
        };
        let ext_len = if has_ext {
            self.read_u32()? as usize
        } else {
            0
        };

        let mut is_utf16 = (flags & 0x01) != 0;
        let mut out = String::with_capacity(char_count);
        let mut remaining_chars = char_count;

        while remaining_chars > 0 {
            let chunk = self.current()?;
            if self.pos >= chunk.len() {
                self.chunk_idx += 1;
                self.pos = 0;
                let cont_flag = self.read_u8()?;
                is_utf16 = (cont_flag & 0x01) != 0;
                continue;
            }
            let avail_bytes = chunk.len() - self.pos;
            let bytes_per_char = if is_utf16 { 2 } else { 1 };
            let chars_here = remaining_chars.min(avail_bytes / bytes_per_char);
            if chars_here == 0 {
                self.chunk_idx += 1;
                self.pos = 0;
                let cont_flag = self.read_u8()?;
                is_utf16 = (cont_flag & 0x01) != 0;
                continue;
            }
            let slice = &chunk[self.pos..self.pos + chars_here * bytes_per_char];
            if is_utf16 {
                out.push_str(&decode_utf16le(slice));
            } else {
                for &b in slice {
                    out.push(char::from(b));
                }
            }
            self.pos += chars_here * bytes_per_char;
            remaining_chars -= chars_here;
        }

        let skip = rich_runs.saturating_mul(4).saturating_add(ext_len);
        if skip > 0 {
            let _ = self.read_bytes(skip)?;
        }
        Some(out)
    }
}

fn parse_biff8_sst(chunks: &[&[u8]]) -> Vec<String> {
    let mut cur = SstCursor::new(chunks);
    let _total_refs = cur.read_u32().unwrap_or(0);
    let unique_cnt = cur.read_u32().unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(unique_cnt.min(65536));
    for _ in 0..unique_cnt.min(200_000) {
        match cur.read_biff8_string() {
            Some(s) => out.push(s),
            None => break,
        }
    }
    out
}

fn parse_biff_worksheet(
    stream: &[u8],
    bof_offset: usize,
    name: &str,
    sst: &[String],
) -> Option<XlsxSheetRows> {
    let mut pos = bof_offset;
    let mut cells: BTreeMap<u16, BTreeMap<u16, String>> = BTreeMap::new();
    let mut last_formula_cell: Option<(u16, u16)> = None;
    let mut depth = 0usize;

    while pos + 4 <= stream.len() {
        let op = read_u16_le(stream, pos);
        let len = read_u16_le(stream, pos + 2) as usize;
        let end = pos + 4 + len;
        if end > stream.len() {
            break;
        }
        let p = &stream[pos + 4..end];
        pos = end;

        match op {
            0x0809 => depth += 1,
            0x000A => {
                if depth <= 1 {
                    break;
                }
                depth -= 1;
            }
            0x00FD if p.len() >= 10 => {
                // LABELSST
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                let idx = read_u32_le(p, 6) as usize;
                if let Some(s) = sst.get(idx) {
                    set_cell(&mut cells, r, c, s.clone());
                }
            }
            0x0204 | 0x00D6 if p.len() >= 9 => {
                // LABEL / RSTRING
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                let s = decode_biff8_u16_str(&p[6..]);
                set_cell(&mut cells, r, c, s);
            }
            0x0203 if p.len() >= 14 => {
                // NUMBER
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                let v = f64::from_le_bytes([p[6], p[7], p[8], p[9], p[10], p[11], p[12], p[13]]);
                set_cell(&mut cells, r, c, format_excel_num(v));
            }
            0x027E if p.len() >= 10 => {
                // RK
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                let v = decode_rk(read_u32_le(p, 6));
                set_cell(&mut cells, r, c, format_excel_num(v));
            }
            0x00BD if p.len() >= 6 => {
                // MULRK
                let r = read_u16_le(p, 0);
                let first_col = read_u16_le(p, 2);
                let mut cur = 4usize;
                let mut col = first_col;
                while cur + 6 <= p.len().saturating_sub(2) {
                    let v = decode_rk(read_u32_le(p, cur + 2));
                    set_cell(&mut cells, r, col, format_excel_num(v));
                    cur += 6;
                    col = col.saturating_add(1);
                }
            }
            0x0205 if p.len() >= 8 => {
                // BOOLERR
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                if p[7] == 0 {
                    set_cell(
                        &mut cells,
                        r,
                        c,
                        if p[6] != 0 { "TRUE" } else { "FALSE" }.to_string(),
                    );
                }
            }
            0x0006 if p.len() >= 20 => {
                // FORMULA：记住坐标并先尝试取内嵌数值
                let r = read_u16_le(p, 0);
                let c = read_u16_le(p, 2);
                last_formula_cell = Some((r, c));
                let is_special = p[12] == 0xFF && p[13] == 0xFF;
                if !is_special {
                    let v =
                        f64::from_le_bytes([p[6], p[7], p[8], p[9], p[10], p[11], p[12], p[13]]);
                    set_cell(&mut cells, r, c, format_excel_num(v));
                }
            }
            0x0207 if p.len() >= 3 => {
                // STRING（紧跟 FORMULA 的字符串缓存值）
                if let Some((r, c)) = last_formula_cell.take() {
                    let s = decode_biff8_u16_str(p);
                    set_cell(&mut cells, r, c, s);
                }
            }
            _ => {
                if op != 0x0006 {
                    last_formula_cell = None;
                }
            }
        }
    }

    let mut rows = Vec::new();
    for (_r, cols) in cells {
        let max_c = cols.keys().next_back().copied().unwrap_or(0) as usize;
        let mut row = vec![String::new(); (max_c + 1).min(128)];
        for (c, val) in cols {
            if (c as usize) < row.len() {
                row[c as usize] = val;
            }
        }
        while row.last().is_some_and(|s| s.is_empty()) {
            row.pop();
        }
        if row.iter().any(|s| !s.is_empty()) {
            rows.push(row);
        }
    }

    Some(XlsxSheetRows {
        name: name.to_string(),
        rows,
    })
}

fn set_cell(cells: &mut BTreeMap<u16, BTreeMap<u16, String>>, r: u16, c: u16, val: String) {
    let trimmed = val.trim().to_string();
    if !trimmed.is_empty() {
        cells.entry(r).or_default().insert(c, trimmed);
    }
}

fn decode_rk(rk: u32) -> f64 {
    let div100 = (rk & 0x01) != 0;
    let is_int = (rk & 0x02) != 0;
    let val = if is_int {
        f64::from((rk as i32) >> 2)
    } else {
        let bits = u64::from(rk & 0xFFFF_FFFC) << 32;
        f64::from_bits(bits)
    };
    if div100 { val / 100.0 } else { val }
}

fn format_excel_num(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let rounded = v.round();
    if (v - rounded).abs() < 1e-9 && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        let s = format!("{v:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn decode_biff8_short_str(data: &[u8]) -> String {
    if data.len() < 2 {
        return String::new();
    }
    let len = data[0] as usize;
    let is_utf16 = (data[1] & 0x01) != 0;
    let rest = &data[2..];
    if is_utf16 {
        decode_utf16le(&rest[..rest.len().min(len * 2)])
    } else {
        rest[..rest.len().min(len)]
            .iter()
            .map(|&b| char::from(b))
            .collect()
    }
}

fn decode_biff8_u16_str(data: &[u8]) -> String {
    if data.len() < 3 {
        return String::new();
    }
    let len = read_u16_le(data, 0) as usize;
    let is_utf16 = (data[2] & 0x01) != 0;
    let rest = &data[3..];
    if is_utf16 {
        decode_utf16le(&rest[..rest.len().min(len * 2)])
    } else {
        rest[..rest.len().min(len)]
            .iter()
            .map(|&b| char::from(b))
            .collect()
    }
}

// ============================================================================
// Word 97-2003 (.doc) Piece Table + RTF / HTML / XML 表格兜底
// ============================================================================

fn parse_word_binary_doc(
    archive: &CfbArchive<'_>,
    word_stream: &[u8],
) -> Result<String, StorageError> {
    if word_stream.len() < 512 {
        return Err(StorageError::Deserialize("WordDocument 流过短".to_string()));
    }
    let flags = read_u16_le(word_stream, 0x0A);
    let table_name = if (flags & 0x0200) != 0 {
        "1Table"
    } else {
        "0Table"
    };
    let ccp_text = read_u32_le(word_stream, 0x4C) as usize;

    // 读取 FIB 中指向 CLX（Piece Table）的位置
    let clx_pair = find_word_fib_clx(word_stream);
    if let (Some((fc_clx, lcb_clx)), Some(table_stream)) =
        (clx_pair, archive.read_stream_ci(table_name))
        && fc_clx + lcb_clx <= table_stream.len()
        && let Some(text) = extract_piece_table_text(
            word_stream,
            &table_stream[fc_clx..fc_clx + lcb_clx],
            ccp_text,
        )
        && !text.trim().is_empty()
    {
        return Ok(text);
    }

    // 兜底：若 FIB 版本偏老或 Clx 缺失，直接按 UTF-16LE/ASCII 连续可读段落扫描 WordDocument
    let fc_min = (read_u32_le(word_stream, 0x18) as usize).min(word_stream.len());
    let fallback = scan_printable_doc_runs(&word_stream[fc_min..]);
    if fallback.trim().is_empty() {
        return Err(StorageError::Deserialize(
            "未能从 WordDocument 流中解析出可用文本".to_string(),
        ));
    }
    Ok(fallback)
}

fn find_word_fib_clx(ws: &[u8]) -> Option<(usize, usize)> {
    // 跳过 FibBase (32) + csw (2) + FibRgW (csw*2) + cslw (2) + FibRgLw (cslw*4) + cbRgFcLcb (2)
    let mut off = 32usize;
    let csw = read_u16_le(ws, off) as usize;
    off += 2 + csw * 2;
    let cslw = read_u16_le(ws, off) as usize;
    off += 2 + cslw * 4;
    let cb_fc_lcb = read_u16_le(ws, off) as usize;
    off += 2;
    // FibRgFcLcb97 第 33 项为 fcClx / lcbClx（每项 8 字节）
    if cb_fc_lcb > 33 && off + 34 * 8 <= ws.len() {
        let fc_clx = read_u32_le(ws, off + 33 * 8) as usize;
        let lcb_clx = read_u32_le(ws, off + 33 * 8 + 4) as usize;
        if lcb_clx > 0 {
            return Some((fc_clx, lcb_clx));
        }
    }
    None
}

fn extract_piece_table_text(word_stream: &[u8], clx: &[u8], ccp_text: usize) -> Option<String> {
    let mut pos = 0usize;
    while pos < clx.len() {
        match clx[pos] {
            0x01 => {
                // Prc（跳过属性修饰块）
                if pos + 3 > clx.len() {
                    break;
                }
                let cb = read_u16_le(clx, pos + 1) as usize;
                pos += 3 + cb;
            }
            0x02 => {
                // Pcdt（4 字节 lcb + PlcPcd）
                if pos + 5 > clx.len() {
                    break;
                }
                let lcb = read_u32_le(clx, pos + 1) as usize;
                let plc = clx.get(pos + 5..pos + 5 + lcb)?;
                // n * 4 (CP[0..=n]) + n * 8 (PCD[0..n]) => (lcb - 4) / 12
                if lcb < 16 {
                    return None;
                }
                let n = (lcb - 4) / 12;
                let pcd_base = (n + 1) * 4;
                let mut raw = String::new();
                for i in 0..n {
                    let cp_start = read_u32_le(plc, i * 4) as usize;
                    let cp_end = read_u32_le(plc, (i + 1) * 4) as usize;
                    if cp_end <= cp_start || (ccp_text > 0 && cp_start >= ccp_text) {
                        continue;
                    }
                    let char_cnt = cp_end - cp_start;
                    let fc_raw = read_u32_le(plc, pcd_base + i * 8 + 2);
                    let compressed = (fc_raw & 0x4000_0000) != 0;
                    let fc = (fc_raw & 0x3FFF_FFFF) as usize;
                    if compressed {
                        let start = fc / 2;
                        let end = start.saturating_add(char_cnt).min(word_stream.len());
                        if start < end {
                            for &b in &word_stream[start..end] {
                                raw.push(char::from(b));
                            }
                        }
                    } else {
                        let start = fc;
                        let end = start.saturating_add(char_cnt * 2).min(word_stream.len());
                        if start < end {
                            raw.push_str(&decode_utf16le(&word_stream[start..end]));
                        }
                    }
                }
                return Some(clean_word_control_chars(&raw));
            }
            _ => break,
        }
    }
    None
}

fn clean_word_control_chars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_cell = false;
    for ch in raw.chars() {
        match ch {
            '\r' | '\x0B' | '\x0C' => {
                out.push('\n');
                prev_cell = false;
            }
            '\x07' => {
                if prev_cell {
                    out.push('\n');
                    prev_cell = false;
                } else {
                    out.push('\t');
                    prev_cell = true;
                }
            }
            '\x13' | '\x14' | '\x15' | '\x01' | '\x08' => {}
            '\0'..='\x1F' if ch != '\t' && ch != '\n' => {}
            _ => {
                out.push(ch);
                prev_cell = false;
            }
        }
    }
    out
}

fn scan_printable_doc_runs(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    clean_word_control_chars(&text)
        .lines()
        .map(str::trim)
        .filter(|l| l.chars().filter(|c| !c.is_control()).count() >= 4)
        .take(500)
        .collect::<Vec<_>>()
        .join("\n")
}

fn extract_markup_table_sheets(text: &str) -> Vec<XlsxSheetRows> {
    let mut rows = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(tr_start) = lower[cursor..].find("<tr") {
        let abs_start = cursor + tr_start;
        let Some(tr_end_rel) = lower[abs_start..].find("</tr>") else {
            break;
        };
        let row_slice = &text[abs_start..abs_start + tr_end_rel];
        let row_lower = &lower[abs_start..abs_start + tr_end_rel];
        let mut cells = Vec::new();
        let mut cell_cur = 0usize;
        while let Some(c_idx) = find_next_cell_tag(&row_lower[cell_cur..]) {
            let tag_abs = cell_cur + c_idx;
            let Some(gt_rel) = row_lower[tag_abs..].find('>') else {
                break;
            };
            let content_start = tag_abs + gt_rel + 1;
            let end_rel = row_lower[content_start..]
                .find("</td>")
                .or_else(|| row_lower[content_start..].find("</th>"))
                .unwrap_or(row_lower.len() - content_start);
            let cell_txt = strip_html_text(&row_slice[content_start..content_start + end_rel]);
            cells.push(cell_txt.trim().to_string());
            cell_cur = content_start + end_rel;
        }
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push(cells);
        }
        cursor = abs_start + tr_end_rel + 5;
    }
    if rows.is_empty() {
        Vec::new()
    } else {
        vec![XlsxSheetRows {
            name: "Sheet1".to_string(),
            rows,
        }]
    }
}

fn find_next_cell_tag(lower: &str) -> Option<usize> {
    match (lower.find("<td"), lower.find("<th")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn parse_delimited_rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let sep = if l.contains('\t') { '\t' } else { ',' };
            l.split(sep).map(|c| c.trim().to_string()).collect()
        })
        .collect()
}

fn strip_html_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn strip_rtf_text(rtf: &str) -> String {
    let mut out = String::new();
    let bytes = rtf.as_bytes();
    let mut i = 0usize;
    let mut skip_group_depth = 0usize;
    let mut depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                if skip_group_depth == depth {
                    skip_group_depth = 0;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                if bytes[i] == b'\\' || bytes[i] == b'{' || bytes[i] == b'}' {
                    if skip_group_depth == 0 {
                        out.push(char::from(bytes[i]));
                    }
                    i += 1;
                } else if bytes[i] == b'u'
                    && bytes
                        .get(i + 1)
                        .is_some_and(|c| c.is_ascii_digit() || *c == b'-')
                {
                    let start = i + 1;
                    let mut end = start;
                    if bytes.get(end) == Some(&b'-') {
                        end += 1;
                    }
                    while end < bytes.len() && bytes[end].is_ascii_digit() {
                        end += 1;
                    }
                    if let Ok(code) = std::str::from_utf8(&bytes[start..end])
                        .unwrap_or("")
                        .parse::<i32>()
                    {
                        let u = if code < 0 {
                            (code + 65536) as u32
                        } else {
                            code as u32
                        };
                        if skip_group_depth == 0
                            && let Some(c) = char::from_u32(u)
                        {
                            out.push(c);
                        }
                    }
                    i = end;
                    if bytes.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    if bytes.get(i) == Some(&b'?') {
                        i += 1;
                    }
                } else {
                    let start = i;
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                    if bytes.get(i) == Some(&b'-') {
                        i += 1;
                    }
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if bytes.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    match word {
                        "par" | "line" | "row" => {
                            if skip_group_depth == 0 {
                                out.push('\n');
                            }
                        }
                        "tab" | "cell" => {
                            if skip_group_depth == 0 {
                                out.push('\t');
                            }
                        }
                        "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object" => {
                            skip_group_depth = depth;
                        }
                        _ => {}
                    }
                }
            }
            b'\r' | b'\n' => i += 1,
            ch => {
                if skip_group_depth == 0 {
                    out.push(char::from(ch));
                }
                i += 1;
            }
        }
    }
    out
}

fn decode_text_fallback(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16le(&bytes[2..]);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    String::from_utf16_lossy(&units)
}

fn read_u16_le(bytes: &[u8], off: usize) -> u16 {
    bytes
        .get(off..off + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> u32 {
    bytes
        .get(off..off + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64_le(bytes: &[u8], off: usize) -> u64 {
    bytes.get(off..off + 8).map_or(0, |s| {
        u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一个最小合法 OLE2 CFB 文件（含 Root Entry 与指定单流）供单元测试
    fn build_single_stream_cfb(stream_name: &str, payload: &[u8]) -> Vec<u8> {
        let sector_size = 512usize;
        // 排布：sector 0 = FAT, sector 1 = Directory, sector 2.. = Stream
        let stream_sectors = payload.len().div_ceil(sector_size).max(1);
        let total_sectors = 2 + stream_sectors;
        let mut buf = vec![0u8; (1 + total_sectors) * sector_size];

        // Header
        buf[..8].copy_from_slice(&CFB_MAGIC);
        buf[24..26].copy_from_slice(&0x003Eu16.to_le_bytes());
        buf[26..28].copy_from_slice(&0x0003u16.to_le_bytes()); // V3
        buf[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
        buf[30..32].copy_from_slice(&9u16.to_le_bytes()); // 512B
        buf[32..34].copy_from_slice(&6u16.to_le_bytes());
        buf[44..48].copy_from_slice(&1u32.to_le_bytes()); // 1 FAT sector
        buf[48..52].copy_from_slice(&1u32.to_le_bytes()); // first dir = sector 1
        buf[56..60].copy_from_slice(&4096u32.to_le_bytes()); // mini cutoff
        buf[60..64].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
        buf[68..72].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
        for i in 0..109 {
            let val = if i == 0 { 0u32 } else { FREE_SECT };
            buf[76 + i * 4..76 + i * 4 + 4].copy_from_slice(&val.to_le_bytes());
        }

        // FAT (sector 0)
        let fat_off = sector_size;
        for i in 0..128 {
            let entry = if i == 0 {
                0xFFFF_FFFDu32 // FATSECT
            } else if i == 1 {
                END_OF_CHAIN
            } else if i >= 2 && i < 2 + stream_sectors {
                if i + 1 < 2 + stream_sectors {
                    (i + 1) as u32
                } else {
                    END_OF_CHAIN
                }
            } else {
                FREE_SECT
            };
            buf[fat_off + i * 4..fat_off + i * 4 + 4].copy_from_slice(&entry.to_le_bytes());
        }

        // Directory (sector 1): entry 0 Root, entry 1 stream
        let write_dir_entry = |dst: &mut [u8], name: &str, obj_type: u8, start: u32, size: u32| {
            let mut u16s: Vec<u16> = name.encode_utf16().collect();
            u16s.push(0);
            for (idx, u) in u16s.iter().enumerate() {
                dst[idx * 2..idx * 2 + 2].copy_from_slice(&u.to_le_bytes());
            }
            dst[64..66].copy_from_slice(&((u16s.len() * 2) as u16).to_le_bytes());
            dst[66] = obj_type;
            dst[68..72].copy_from_slice(&NO_STREAM.to_le_bytes());
            dst[72..76].copy_from_slice(&NO_STREAM.to_le_bytes());
            dst[76..80]
                .copy_from_slice(&(if obj_type == 5 { 1u32 } else { NO_STREAM }).to_le_bytes());
            dst[116..120].copy_from_slice(&start.to_le_bytes());
            dst[120..124].copy_from_slice(&size.to_le_bytes());
        };
        let dir_off = 2 * sector_size;
        write_dir_entry(
            &mut buf[dir_off..dir_off + 128],
            "Root Entry",
            5,
            END_OF_CHAIN,
            0,
        );
        write_dir_entry(
            &mut buf[dir_off + 128..dir_off + 256],
            stream_name,
            2,
            2,
            payload.len() as u32,
        );

        let stream_off = 3 * sector_size;
        buf[stream_off..stream_off + payload.len()].copy_from_slice(payload);
        buf
    }

    fn biff_rec(op: u16, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + payload.len());
        out.extend_from_slice(&op.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn biff8_xls_cfb_parses_sst_and_rk_numbers() -> Result<(), StorageError> {
        let mut wb = Vec::new();
        // Global BOF
        wb.extend_from_slice(&biff_rec(0x0809, &[0x00, 0x06, 0x05, 0x00]));
        let ws_bof_pos_placeholder_idx = wb.len();
        let mut bs_payload = vec![0u8; 8];
        bs_payload[6] = 2;
        bs_payload[7] = 0;
        bs_payload.extend_from_slice(b"S1");
        wb.extend_from_slice(&biff_rec(0x0085, &bs_payload));

        // SST with "内径" (UTF-16LE) and "1200" (actually let's store "设备")
        let s1: Vec<u16> = "内径".encode_utf16().collect();
        let mut sst = Vec::new();
        sst.extend_from_slice(&1u32.to_le_bytes());
        sst.extend_from_slice(&1u32.to_le_bytes());
        sst.extend_from_slice(&(s1.len() as u16).to_le_bytes());
        sst.push(0x01); // UTF-16LE
        for u in s1 {
            sst.extend_from_slice(&u.to_le_bytes());
        }
        wb.extend_from_slice(&biff_rec(0x00FC, &sst));
        wb.extend_from_slice(&biff_rec(0x000A, &[])); // EOF globals

        let ws_off = wb.len() as u32;
        wb[ws_bof_pos_placeholder_idx + 4..ws_bof_pos_placeholder_idx + 8]
            .copy_from_slice(&ws_off.to_le_bytes());

        // Worksheet BOF
        wb.extend_from_slice(&biff_rec(0x0809, &[0x00, 0x06, 0x10, 0x00]));
        // R0C0 = LABELSST idx 0 ("内径")
        let ls = vec![0u8; 10];
        wb.extend_from_slice(&biff_rec(0x00FD, &ls));
        // R0C1 = RK int 1200 => (1200 << 2) | 0x02
        let mut rk = vec![0u8; 10];
        rk[2..4].copy_from_slice(&1u16.to_le_bytes());
        let rk_val = ((1200i32) << 2) as u32 | 0x02;
        rk[6..10].copy_from_slice(&rk_val.to_le_bytes());
        wb.extend_from_slice(&biff_rec(0x027E, &rk));
        wb.extend_from_slice(&biff_rec(0x000A, &[]));

        // 构造超过 4096 字节的大流避开 MiniStream，测标准 FAT 链路
        wb.resize(5000, 0);
        let cfb = build_single_stream_cfb("Workbook", &wb);
        let sheets = extract_xls_sheets_from_bytes(&cfb)?;
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].rows[0], vec!["内径", "1200"]);
        Ok(())
    }

    #[test]
    fn html_table_disguised_as_xls_and_rtf_disguised_as_doc_are_supported()
    -> Result<(), StorageError> {
        let html_xls = b"<html><body><table><tr><th>\xe4\xbd\x8d\xe5\x8f\xb7</th><th>DN</th></tr><tr><td>N1</td><td>150</td></tr></table></body></html>";
        let sheets = extract_xls_sheets_from_bytes(html_xls)?;
        assert_eq!(sheets[0].rows, vec![vec!["位号", "DN"], vec!["N1", "150"]]);

        let rtf_doc = br"{\rtf1\ansi {\u20869?}\u24452?=1400mm\par}";
        let txt = extract_doc_text_from_bytes(rtf_doc)?;
        assert!(txt.contains("内径=1400mm"), "实际：{txt}");
        Ok(())
    }
}
