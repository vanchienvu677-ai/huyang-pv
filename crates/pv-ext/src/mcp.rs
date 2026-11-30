//! MCP 工具调用三级权限校验与 IPC 端点地址抽象（无头纯函数，零 I/O）
//!
//! 三级权限模型（方案解耦五第 3 条）：
//! 1. **只读**（`ReadOnly`）：仅允许无副作用的查询类工具；
//! 2. **画布内可逆**（`CanvasReversible`）：允许经 L4 纯文档原语执行的、可被
//!    单步撤销覆盖的变更（导出/文件 I/O 域不在其列）；
//! 3. **全权**（`FullAccess`）：允许导出/文件 I/O 域；**高危域任何级别都拒绝**
//!    （防高危操作静默放行红线，与桌面端 ACP 三护栏同口径）。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// MCP 工具权限级别（只增不改；序列化为稳定英文代号）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpPermissionLevel {
    /// 只读：查询/测量/清单类工具
    ReadOnly,
    /// 画布内可逆：纯文档原语变更（可单步撤销）
    CanvasReversible,
    /// 全权：含导出与文件 I/O 域
    FullAccess,
}

/// 工具风险域（决定权限级别的判定维度）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolRiskDomain {
    /// 只读查询
    Read,
    /// 纯文档原语变更（`EngineCommand` 域，可撤销）
    CoreMutation,
    /// 导出 / 文件 I/O（`ExportCommand` 域）
    ExportIo,
    /// 高危：任意级别一律拒绝（进程执行、删除、网络出站等）
    HighRisk,
}

/// 单条权限校验结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDecision {
    pub allowed: bool,
    /// 拒绝原因（`allowed == true` 时为空）
    pub denial_reason: Option<&'static str>,
}

impl PermissionDecision {
    const fn allow() -> Self {
        Self {
            allowed: true,
            denial_reason: None,
        }
    }

    const fn deny(reason: &'static str) -> Self {
        Self {
            allowed: false,
            denial_reason: Some(reason),
        }
    }
}

/// 三级权限校验（纯函数：级别 × 风险域 → 决策；高危域无条件拒绝）
#[must_use]
pub fn check_permission(level: McpPermissionLevel, domain: ToolRiskDomain) -> PermissionDecision {
    match domain {
        ToolRiskDomain::HighRisk => PermissionDecision::deny("高危域任何权限级别一律拒绝"),
        ToolRiskDomain::Read => PermissionDecision::allow(),
        ToolRiskDomain::CoreMutation => {
            if level >= McpPermissionLevel::CanvasReversible {
                PermissionDecision::allow()
            } else {
                PermissionDecision::deny("只读级别不允许文档变更，需提升至 canvas_reversible")
            }
        }
        ToolRiskDomain::ExportIo => {
            if level >= McpPermissionLevel::FullAccess {
                PermissionDecision::allow()
            } else {
                PermissionDecision::deny("导出/文件 I/O 需 full_access 级别")
            }
        }
    }
}

/// 解析调用方声明的权限级别（稳定英文代号；未知代号拒绝而非降级——静默降级红线）
pub fn parse_permission_level(raw: &Value) -> Result<McpPermissionLevel, String> {
    let code = raw
        .as_str()
        .ok_or_else(|| "权限级别必须为字符串代号".to_string())?;
    serde_json::from_value(Value::String(code.to_owned())).map_err(|_| {
        format!("未知权限级别代号 {code}（合法：read_only/canvas_reversible/full_access）")
    })
}

/// OS 命名 IPC 端点地址（Unix Domain Socket / Named Pipe 的平台抽象，纯字符串构造）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcEndpoint {
    /// Unix Domain Socket 路径
    UnixSocket(String),
    /// Windows Named Pipe 名
    NamedPipe(String),
}

impl IpcEndpoint {
    /// 按宿主 OS 构造默认端点（零 I/O，仅字符串装配）
    #[must_use]
    pub fn default_for_host_os(instance_tag: &str) -> Self {
        if cfg!(windows) {
            Self::NamedPipe(format!("\\\\.\\pipe\\pvstudio-mcp-{instance_tag}"))
        } else {
            let tmp = std::env::temp_dir().display().to_string();
            Self::UnixSocket(format!("{tmp}/pvstudio-mcp-{instance_tag}.sock"))
        }
    }

    /// 端点描述串（日志/诊断用）
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::UnixSocket(p) => format!("uds:{p}"),
            Self::NamedPipe(n) => format!("pipe:{n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三级权限矩阵：只读仅放 Read；Canvas 放 Read+Core；Full 放 Read+Core+Export；HighRisk 全拒
    #[test]
    fn permission_matrix_enforces_three_levels() {
        let cases = [
            (McpPermissionLevel::ReadOnly, ToolRiskDomain::Read, true),
            (
                McpPermissionLevel::ReadOnly,
                ToolRiskDomain::CoreMutation,
                false,
            ),
            (
                McpPermissionLevel::ReadOnly,
                ToolRiskDomain::ExportIo,
                false,
            ),
            (
                McpPermissionLevel::CanvasReversible,
                ToolRiskDomain::CoreMutation,
                true,
            ),
            (
                McpPermissionLevel::CanvasReversible,
                ToolRiskDomain::ExportIo,
                false,
            ),
            (
                McpPermissionLevel::FullAccess,
                ToolRiskDomain::ExportIo,
                true,
            ),
            (
                McpPermissionLevel::FullAccess,
                ToolRiskDomain::HighRisk,
                false,
            ),
        ];
        for (level, domain, expected) in cases {
            let d = check_permission(level, domain);
            assert_eq!(
                d.allowed, expected,
                "级别 {level:?} × 域 {domain:?} 应为 {expected}：{d:?}"
            );
        }
        // 高危域任何级别拒绝且带理由
        let d = check_permission(McpPermissionLevel::FullAccess, ToolRiskDomain::HighRisk);
        assert!(d.denial_reason.is_some());
    }

    /// 未知权限代号拒绝而非降级（静默降级红线）
    #[test]
    fn unknown_level_code_is_rejected_not_downgraded() {
        assert!(parse_permission_level(&Value::from("read_only")).is_ok());
        assert!(parse_permission_level(&Value::from("full_access")).is_ok());
        assert!(parse_permission_level(&Value::from("sudo")).is_err());
        assert!(parse_permission_level(&Value::from(3)).is_err());
    }

    /// IPC 端点平台装配：描述串前缀区分 uds/pipe
    #[test]
    fn ipc_endpoint_describes_by_platform_kind() {
        let uds = IpcEndpoint::UnixSocket("/tmp/x.sock".to_string());
        let pipe = IpcEndpoint::NamedPipe("\\\\.\\pipe\\pvstudio-mcp-a".to_string());
        assert!(uds.describe().starts_with("uds:"));
        assert!(pipe.describe().starts_with("pipe:"));
        // 默认端点按平台可构造（纯字符串，无 I/O）
        let _ = IpcEndpoint::default_for_host_os("t1");
    }
}
