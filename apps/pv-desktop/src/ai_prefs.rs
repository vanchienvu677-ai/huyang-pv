//! AI 工艺建模非敏感偏好持久化（白名单五项；`api_key` 与自动批准开关读写均不触碰）。
//!
//! 白名单仅含：`run_mode` / `acp_preset` / `custom_command` / `custom_args` /
//! `attach_mcp_server`，序列化 JSON 恰含这 5 个键。密钥（`api_key`）与任何
//! 自动批准开关（`auto_approve_all` / `auto_approve_mcp_tools`）永不写入、永不读回。

use crate::acp_client::{AcpAgentPreset, AcpConfig};
use crate::ai_modeling_panel::{AiModelingState, AiRunMode};

/// AI 非敏感偏好白名单结构（与 `ai_prefs.json` 的 5 个键一一对应）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AiPrefs {
    pub run_mode: AiRunMode,
    pub acp_preset: AcpAgentPreset,
    pub custom_command: String,
    pub custom_args: String,
    pub attach_mcp_server: bool,
}

/// 偏好文件路径：与最近文件记录同目录（`ai_prefs.json`）
pub(crate) fn prefs_path() -> std::path::PathBuf {
    crate::project_dialogs::recent_files_path().with_file_name("ai_prefs.json")
}

/// 从状态抽取白名单偏好快照（恰含 5 键的 JSON 文本）
pub(crate) fn prefs_snapshot(state: &AiModelingState) -> String {
    serde_json::json!({
        "run_mode": run_mode_to_str(state.run_mode),
        "acp_preset": preset_to_str(state.acp_config.preset),
        "custom_command": state.acp_config.custom_command,
        "custom_args": state.acp_config.custom_args,
        "attach_mcp_server": state.acp_config.attach_mcp_server,
    })
    .to_string()
}

/// 解析偏好 JSON：整体解析失败返回 None；单键缺失/非法回落默认值。
/// 白名单外的键（含 `api_key`、`auto_approve_all`、`auto_approve_mcp_tools`）一律忽略。
pub(crate) fn prefs_from_json(raw: &str) -> Option<AiPrefs> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let obj = value.as_object()?;
    let run_mode = obj
        .get("run_mode")
        .and_then(serde_json::Value::as_str)
        .and_then(run_mode_from_str)
        .unwrap_or(AiRunMode::Offline);
    let acp_preset = obj
        .get("acp_preset")
        .and_then(serde_json::Value::as_str)
        .and_then(preset_from_str)
        .unwrap_or(AcpAgentPreset::Codex);
    let custom_command = obj
        .get("custom_command")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let custom_args = obj
        .get("custom_args")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let attach_mcp_server = obj
        .get("attach_mcp_server")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or_else(|| AcpConfig::default().attach_mcp_server);
    Some(AiPrefs {
        run_mode,
        acp_preset,
        custom_command,
        custom_args,
        attach_mcp_server,
    })
}

/// 将白名单偏好套用到状态（与界面口径一致：OpenAI 兼容 API 模式才点亮 LLM 开关）
pub(crate) fn apply_prefs(state: &mut AiModelingState, prefs: &AiPrefs) {
    state.run_mode = prefs.run_mode;
    state.acp_config.preset = prefs.acp_preset;
    state.acp_config.custom_command = prefs.custom_command.clone();
    state.acp_config.custom_args = prefs.custom_args.clone();
    state.acp_config.attach_mcp_server = prefs.attach_mcp_server;
    state.agent_config.enabled_llm = prefs.run_mode == AiRunMode::OpenAiApi;
}

/// 零堆分配白名单偏好 FNV-1a 指纹：空闲帧直接比较 u64 指纹，免除每帧 JSON 序列化开销
#[must_use]
pub(crate) fn prefs_fingerprint(state: &AiModelingState) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0100_0000_01b3);
    };
    feed(run_mode_to_str(state.run_mode).as_bytes());
    feed(preset_to_str(state.acp_config.preset).as_bytes());
    feed(state.acp_config.custom_command.as_bytes());
    feed(state.acp_config.custom_args.as_bytes());
    feed(&[u8::from(state.acp_config.attach_mcp_server)]);
    h
}

/// AI 偏好同步入口：首帧加载磁盘偏好并套用，此后空闲帧仅做零分配指纹比对，变更即原子写盘。
pub(crate) fn sync_ai_prefs(state: &mut AiModelingState) {
    if !state.prefs_loaded {
        state.prefs_loaded = true;
        let raw = std::fs::read_to_string(prefs_path()).ok();
        if let Some(prefs) = raw.as_deref().and_then(prefs_from_json) {
            apply_prefs(state, &prefs);
        }
        state.saved_prefs_snapshot = prefs_snapshot(state);
        state.saved_prefs_hash = prefs_fingerprint(state);
        return;
    }
    let fp = prefs_fingerprint(state);
    if fp == state.saved_prefs_hash && !state.saved_prefs_snapshot.is_empty() {
        return;
    }
    let snapshot = prefs_snapshot(state);
    if snapshot != state.saved_prefs_snapshot {
        write_prefs_atomic(&snapshot);
        state.saved_prefs_snapshot = snapshot;
    }
    state.saved_prefs_hash = fp;
}

/// 原子写盘偏好（同目录临时文件 + rename，仿最近文件列表写法）
fn write_prefs_atomic(json: &str) {
    let target = prefs_path();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = target.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, json.as_bytes()).is_ok() {
        if std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::write(&target, json.as_bytes());
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn run_mode_to_str(mode: AiRunMode) -> &'static str {
    match mode {
        AiRunMode::Acp => "acp",
        AiRunMode::OpenAiApi => "api",
        AiRunMode::Offline => "offline",
    }
}

fn run_mode_from_str(s: &str) -> Option<AiRunMode> {
    match s {
        "acp" => Some(AiRunMode::Acp),
        "api" => Some(AiRunMode::OpenAiApi),
        "offline" => Some(AiRunMode::Offline),
        _ => None,
    }
}

fn preset_to_str(preset: AcpAgentPreset) -> &'static str {
    match preset {
        AcpAgentPreset::Codex => "codex",
        AcpAgentPreset::ClaudeCode => "claude_code",
        AcpAgentPreset::OpenCode => "opencode",
        AcpAgentPreset::Gemini => "gemini",
        AcpAgentPreset::Custom => "custom",
    }
}

fn preset_from_str(s: &str) -> Option<AcpAgentPreset> {
    match s {
        "codex" => Some(AcpAgentPreset::Codex),
        "claude_code" => Some(AcpAgentPreset::ClaudeCode),
        "opencode" => Some(AcpAgentPreset::OpenCode),
        "gemini" => Some(AcpAgentPreset::Gemini),
        "custom" => Some(AcpAgentPreset::Custom),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp_client::{AcpAgentPreset, AcpConfig};
    use crate::ai_modeling_panel::AiRunMode;

    #[test]
    fn prefs_snapshot_roundtrips() -> Result<(), &'static str> {
        let json = prefs_snapshot_for_test();
        let prefs = prefs_from_json(&json).ok_or("偏好快照应能解析回偏好结构")?;
        assert_eq!(prefs.run_mode, AiRunMode::OpenAiApi, "运行模式应往返一致");
        assert_eq!(
            prefs.acp_preset,
            AcpAgentPreset::ClaudeCode,
            "ACP 预设应往返一致"
        );
        assert_eq!(prefs.custom_command, "my-agent", "自定义命令应往返一致");
        assert_eq!(prefs.custom_args, "--trace 1", "自定义参数应往返一致");
        assert!(!prefs.attach_mcp_server, "MCP 挂载开关应往返一致");
        Ok(())
    }

    #[test]
    fn prefs_json_never_contains_forbidden_fields() -> Result<(), &'static str> {
        let json = prefs_snapshot_for_test();
        for banned in ["api_key", "auto_approve_all", "auto_approve_mcp_tools"] {
            assert!(
                !json.contains(banned),
                "偏好快照严禁出现敏感/违禁字段 {banned}，实际：{json}"
            );
        }
        assert!(
            prefs_from_json("not json").is_none(),
            "非 JSON 输入应整体解析为 None"
        );
        Ok(())
    }

    #[test]
    fn prefs_json_missing_fields_fall_back_to_defaults() -> Result<(), &'static str> {
        let prefs = prefs_from_json("{}").ok_or("空对象应解析成功并回落默认值")?;
        assert_eq!(
            prefs.attach_mcp_server,
            AcpConfig::default().attach_mcp_server,
            "缺失的 MCP 挂载开关应回落 AcpConfig::default() 口径"
        );
        assert_eq!(prefs.custom_command, "", "缺失的自定义命令应回落空串");
        assert_eq!(prefs.custom_args, "", "缺失的自定义参数应回落空串");
        Ok(())
    }

    #[test]
    fn prefs_fingerprint_detects_whitelist_changes_and_ignores_forbidden_flags() {
        let mut st = AiModelingState::default();
        let h0 = prefs_fingerprint(&st);
        st.acp_config.auto_approve_all = !st.acp_config.auto_approve_all;
        assert_eq!(prefs_fingerprint(&st), h0, "非白名单敏感开关不得扰动指纹");

        st.acp_config.custom_command.push_str(" --fast");
        assert_ne!(prefs_fingerprint(&st), h0, "白名单字段变化必须立即改变指纹");
    }

    /// 构造一份带非默认白名单取值（并置位违禁自动批准开关）的真实快照 JSON，
    /// 验证序列化仅输出白名单 5 键
    fn prefs_snapshot_for_test() -> String {
        let state = AiModelingState {
            run_mode: AiRunMode::OpenAiApi,
            acp_config: AcpConfig {
                preset: AcpAgentPreset::ClaudeCode,
                custom_command: "my-agent".to_string(),
                custom_args: "--trace 1".to_string(),
                attach_mcp_server: false,
                auto_approve_readonly_tools: true,
                auto_approve_mcp_tools: true,
                auto_approve_all: true,
            },
            ..AiModelingState::default()
        };
        prefs_snapshot(&state)
    }
}
