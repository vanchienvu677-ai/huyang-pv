//! 桌面端可观测性与诊断包（架构解耦 Phase 2-1）
//!
//! - 全链路 `op_id` 事件追踪与脱敏滚动日志（写入 `AppPaths::resolve().log_dir`）
//! - UI 心跳看门狗（记录慢帧 > 50ms 与卡顿 > 3s 告警）
//! - 一键导出脱敏诊断包（`.zip`，剔除本机用户名路径与商业敏感字段）

use serde::Serialize;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_RING_LINES: usize = 300;
const MAX_LOG_BYTES: u64 = 1024 * 1024;
const SLOW_FRAME_MS: f64 = 50.0;
const STUTTER_GAP_MS: f64 = 3000.0;

/// 将路径或文本中的本机用户主目录前缀脱敏为 `<HOME>`
#[must_use]
pub fn sanitize_sensitive_paths(input: &str) -> String {
    let mut out = input.to_string();
    for env_key in ["HOME", "USERPROFILE"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                out = out.replace(trimmed, "<HOME>");
            }
        }
    }
    out = mask_home_prefix(&out, "/Users/", '/');
    out = mask_home_prefix(&out, "/home/", '/');
    out = mask_home_prefix(&out, "C:\\Users\\", '\\');
    out = mask_home_prefix(&out, "C:/Users/", '/');
    out
}

fn mask_home_prefix(text: &str, prefix: &str, sep: char) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find(prefix) {
        result.push_str(&rest[..idx]);
        let after = &rest[idx + prefix.len()..];
        let user_end = after
            .find(|c: char| c == sep || c == '/' || c == '\\' || c.is_whitespace() || c == '"')
            .unwrap_or(after.len());
        if user_end == 0 {
            result.push_str(prefix);
            rest = after;
        } else {
            result.push_str("<HOME>");
            rest = &after[user_end..];
        }
    }
    result.push_str(rest);
    result
}

/// 脱敏后的当前模型诊断摘要（不导出客户/合同号/绝对路径）
#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticDocSummary {
    pub equipment_type: String,
    pub design_code: String,
    pub work_mode: String,
    pub assembly_count: usize,
    pub main_component_count: usize,
    pub attachment_count: usize,
    pub tsg21_category: String,
    pub drc_error_count: usize,
    pub drc_total_count: usize,
    pub drc_titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct DiagnosticManifest {
    app_version: &'static str,
    os: &'static str,
    arch: &'static str,
    exported_unix_secs: u64,
    total_op_id: u64,
    slow_frame_count: u64,
    stutter_count: u64,
    last_frame_ms: f64,
    log_line_count: usize,
}

/// 桌面端运行时诊断与滚动脱敏日志中心
#[derive(Debug)]
pub struct DiagnosticsRuntime {
    next_op_id: u64,
    last_frame_at: Instant,
    pub last_frame_ms: f64,
    pub slow_frame_count: u64,
    pub stutter_count: u64,
    ring: VecDeque<String>,
    log_path: PathBuf,
    write_to_disk: bool,
}

impl DiagnosticsRuntime {
    /// 初始化诊断中心（日志落盘至 `AppPaths::resolve().log_dir`）
    #[must_use]
    pub fn new() -> Self {
        let log_dir = pv_storage::app_paths::AppPaths::resolve().log_dir;
        Self::with_log_dir(log_dir, true)
    }

    /// 供测试使用的无磁盘副作用构造器
    #[must_use]
    pub fn new_in_memory() -> Self {
        Self::with_log_dir(PathBuf::from(".pvstudio-diag-mem"), false)
    }

    fn with_log_dir(log_dir: PathBuf, write_to_disk: bool) -> Self {
        let mut rt = Self {
            next_op_id: 1,
            last_frame_at: Instant::now(),
            last_frame_ms: 0.0,
            slow_frame_count: 0,
            stutter_count: 0,
            ring: VecDeque::with_capacity(MAX_RING_LINES),
            log_path: log_dir.join("pvstudio.log"),
            write_to_disk,
        };
        rt.record_event(0, "INFO", "lifecycle", "PVStudio 桌面端诊断日志初始化完成");
        rt
    }

    /// 分配单调递增的全链路操作编号
    pub fn next_op_id(&mut self) -> u64 {
        let id = self.next_op_id;
        self.next_op_id = self.next_op_id.saturating_add(1);
        id
    }

    /// 记录一条结构化脱敏日志，必要时滚动写盘
    pub fn record_event(&mut self, op_id: u64, level: &str, target: &str, message: &str) {
        let ts = unix_secs();
        let safe_msg = sanitize_sensitive_paths(message);
        let line = format!("[{ts}] [{level}] [op={op_id}] [{target}] {safe_msg}");
        if self.ring.len() >= MAX_RING_LINES {
            self.ring.pop_front();
        }
        self.ring.push_back(line.clone());
        if self.write_to_disk {
            self.append_line_rolling(&line);
        }
    }

    /// 更新 UI 心跳看门狗；间隔超过 3s 记录卡顿告警，单帧超 50ms 累加慢帧计数
    pub fn tick_frame_watchdog(&mut self, frame_ms: f64) {
        let now = Instant::now();
        let gap_ms = now.duration_since(self.last_frame_at).as_secs_f64() * 1000.0;
        self.last_frame_at = now;
        self.last_frame_ms = frame_ms;
        if frame_ms > SLOW_FRAME_MS {
            self.slow_frame_count = self.slow_frame_count.saturating_add(1);
        }
        if gap_ms > STUTTER_GAP_MS {
            self.record_stutter_gap(gap_ms);
        }
    }

    /// 显式记录一次 UI 心跳卡顿（提取供看门狗及测试共用）
    pub fn record_stutter_gap(&mut self, gap_ms: f64) {
        self.stutter_count = self.stutter_count.saturating_add(1);
        let op = self.next_op_id();
        self.record_event(
            op,
            "WARN",
            "watchdog",
            &format!("检测到 UI 心跳间隔过长：{gap_ms:.0} ms（阈值 {STUTTER_GAP_MS:.0} ms）"),
        );
    }

    /// 最近脱敏日志条目快照
    #[must_use]
    pub fn recent_logs(&self) -> Vec<String> {
        self.ring.iter().cloned().collect()
    }

    /// 将脱敏日志、系统摘要与脱敏模型信息打包写入 `.zip`
    pub fn export_diagnostic_bundle(
        &mut self,
        target_zip: &Path,
        doc_summary: Option<DiagnosticDocSummary>,
    ) -> Result<usize, String> {
        let op = self.next_op_id();
        self.record_event(op, "INFO", "diagnostics", "正在生成脱敏诊断包 (.zip)");
        if let Some(parent) = target_zip.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建诊断包目录失败: {e}"))?;
        }

        let manifest = DiagnosticManifest {
            app_version: env!("CARGO_PKG_VERSION"),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            exported_unix_secs: unix_secs(),
            total_op_id: self.next_op_id.saturating_sub(1),
            slow_frame_count: self.slow_frame_count,
            stutter_count: self.stutter_count,
            last_frame_ms: self.last_frame_ms,
            log_line_count: self.ring.len(),
        };
        let manifest_json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("序列化诊断清单失败: {e}"))?;
        let logs_body = self.recent_logs().join("\n");
        let summary_json = serde_json::to_string_pretty(&doc_summary)
            .map_err(|e| format!("序列化模型摘要失败: {e}"))?;

        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts)
                .map_err(|e| format!("写入诊断清单失败: {e}"))?;
            zip.write_all(manifest_json.as_bytes())
                .map_err(|e| format!("写入诊断清单内容失败: {e}"))?;

            zip.start_file("logs/pvstudio_recent.log", opts)
                .map_err(|e| format!("写入脱敏日志失败: {e}"))?;
            zip.write_all(logs_body.as_bytes())
                .map_err(|e| format!("写入脱敏日志内容失败: {e}"))?;

            zip.start_file("model_summary.json", opts)
                .map_err(|e| format!("写入模型摘要失败: {e}"))?;
            zip.write_all(summary_json.as_bytes())
                .map_err(|e| format!("写入模型摘要内容失败: {e}"))?;

            zip.finish().map_err(|e| format!("封包诊断归档失败: {e}"))?;
        }
        let bytes = cursor.into_inner();
        let len = bytes.len();
        pv_storage::atomic_fs::write_atomic(target_zip, &bytes)
            .map_err(|e| format!("落盘诊断包失败: {e}"))?;
        Ok(len)
    }

    fn append_line_rolling(&self, line: &str) {
        if let Some(parent) = self.log_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(meta) = std::fs::metadata(&self.log_path)
            && meta.len() >= MAX_LOG_BYTES
        {
            let rotated = self.log_path.with_extension("log.1");
            let _ = std::fs::rename(&self.log_path, rotated);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

impl Default for DiagnosticsRuntime {
    fn default() -> Self {
        Self::new()
    }
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_sensitive_paths_masks_unix_and_windows_home_dirs() {
        let unix = sanitize_sensitive_paths("打开文件 /Users/alice/Desktop/项目/vessel.pvdoc");
        assert!(!unix.contains("alice"));
        assert!(unix.contains("<HOME>/Desktop"));

        let win = sanitize_sensitive_paths("导出至 C:\\Users\\bob\\Documents\\out.dxf");
        assert!(!win.contains("bob"));
        assert!(win.contains("<HOME>\\Documents"));
    }

    #[test]
    fn watchdog_records_stutter_above_three_seconds() {
        let mut diag = DiagnosticsRuntime::new_in_memory();
        diag.record_stutter_gap(3500.0);
        assert_eq!(diag.stutter_count, 1);
        assert!(
            diag.recent_logs()
                .iter()
                .any(|line| line.contains("UI 心跳间隔过长"))
        );
    }

    #[test]
    fn export_diagnostic_bundle_writes_valid_zip_with_sanitized_logs() -> Result<(), String> {
        let mut diag = DiagnosticsRuntime::new_in_memory();
        let op = diag.next_op_id();
        diag.record_event(op, "INFO", "io", "加载 /Users/tester/secret/a.pvdoc 成功");

        let tmp = std::env::temp_dir().join(format!("pv_diag_test_{}.zip", unix_secs()));
        let bytes = diag.export_diagnostic_bundle(
            &tmp,
            Some(DiagnosticDocSummary {
                equipment_type: "立式塔器".to_string(),
                design_code: "GB/T 150-2024".to_string(),
                work_mode: "Design".to_string(),
                assembly_count: 1,
                main_component_count: 3,
                attachment_count: 4,
                tsg21_category: "I类".to_string(),
                drc_error_count: 0,
                drc_total_count: 0,
                drc_titles: Vec::new(),
            }),
        )?;
        assert!(bytes > 0);
        let raw = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(raw)).map_err(|e| e.to_string())?;
        let mut log_str = String::new();
        {
            let mut f = zip
                .by_name("logs/pvstudio_recent.log")
                .map_err(|e| e.to_string())?;
            std::io::Read::read_to_string(&mut f, &mut log_str).map_err(|e| e.to_string())?;
        }
        assert!(!log_str.contains("tester"));
        assert!(log_str.contains("<HOME>/secret/a.pvdoc"));
        let _ = std::fs::remove_file(&tmp);
        Ok(())
    }
}
