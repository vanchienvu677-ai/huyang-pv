//! 修正样本捕获（产品侧最小切片，仅本地）。
//!
//! 用户修改规划器给出的规格后，保存"建议值 → 确认值"差异到 `corrections.jsonl`
//! （追加写、不外发、不入 .pvdoc）。经用户确认的样本可由 `pv-cli ai-bench promote`
//! 转为基准用例草稿（ai-bench/pending/，人工审定后才计分）。

use std::path::Path;

/// 单条修正样本
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CorrectionRecord {
    /// 自增 id
    pub id: u64,
    /// 字段路径（对齐 DesignSpec 评分点位表，如 `shell.thickness_mm`）
    pub field_path: String,
    /// 规划器建议值（序列化字面量）
    pub suggested: String,
    /// 用户确认值（序列化字面量）
    pub confirmed: String,
    /// 记录时间（本地 RFC3339 近似：unix 秒）
    pub recorded_at_unix: u64,
}

fn corrections_path(dir: &Path) -> std::path::PathBuf {
    dir.join("corrections.jsonl")
}

/// 追加一条修正样本，返回自增 id
pub fn append_correction(
    dir: &Path,
    field_path: &str,
    suggested: &str,
    confirmed: &str,
) -> Result<u64, String> {
    let existing = load_corrections(dir)?;
    let id = existing.last().map(|r| r.id + 1).unwrap_or(1);
    let rec = CorrectionRecord {
        id,
        field_path: field_path.to_string(),
        suggested: suggested.to_string(),
        confirmed: confirmed.to_string(),
        recorded_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let line = serde_json::to_string(&rec).map_err(|e| format!("序列化修正样本失败: {e}"))?;
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(corrections_path(dir))
        .map_err(|e| format!("打开修正样本文件失败: {e}"))?;
    writeln!(f, "{line}").map_err(|e| format!("写修正样本失败: {e}"))?;
    Ok(id)
}

/// 回读全部修正样本（按 id 升序）
pub fn load_corrections(dir: &Path) -> Result<Vec<CorrectionRecord>, String> {
    let path = corrections_path(dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读修正样本失败: {e}"))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let rec: CorrectionRecord =
            serde_json::from_str(line).map_err(|e| format!("解析修正样本行失败: {e}"))?;
        out.push(rec);
    }
    Ok(out)
}
