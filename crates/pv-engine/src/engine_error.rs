//! L4 引擎强类型错误域（解耦四第 1 条：废除以中文子串驱动控制流的判错）
//!
//! `PvEngine::try_dispatch` / `try_dispatch_export` 以 `EngineError` 变体
//! 表达失败原因；调用方按变体或结构化字段分流，不再猜测 `status_message`
//! 中文文案。`Display` 文案与旧状态栏失败提示保持一致，保证旧调用方的
//! 观感行为不变。

/// 引擎命令执行失败的强类型原因
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// 当前无激活文档标签页（如新建前误触编辑命令）
    NoActiveDocument,
    /// 参数或前置条件校验失败（`message` 为面向状态栏的人类可读原因）
    ValidationFailed {
        /// 人类可读失败原因（与旧状态栏文案一致）
        message: String,
    },
    /// 目标节点、批注、检查点或资源不存在
    NotFound {
        /// 人类可读失败原因（与旧状态栏文案一致）
        message: String,
    },
    /// 磁盘文件读写失败（保存 / 加载 / 导出 / 参考底模读取）
    IoFailed {
        /// 人类可读失败原因（与旧状态栏文案一致）
        message: String,
    },
}

impl EngineError {
    /// 人类可读失败文案（与旧 `status_message` 文案约定一致）
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::NoActiveDocument => "当前无激活文档",
            Self::ValidationFailed { message } | Self::NotFound { message } => message,
            Self::IoFailed { message } => message,
        }
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for EngineError {}

impl From<EngineError> for String {
    fn from(err: EngineError) -> Self {
        err.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::EngineError;

    #[test]
    fn engine_error_display_keeps_legacy_copy() {
        let validation = EngineError::ValidationFailed {
            message: "至少保留 1 个装配点，无法删除".to_string(),
        };
        assert_eq!(validation.to_string(), "至少保留 1 个装配点，无法删除");
        assert_eq!(EngineError::NoActiveDocument.to_string(), "当前无激活文档");
        let io = EngineError::IoFailed {
            message: "保存文档失败：磁盘已满".to_string(),
        };
        assert_eq!(io.message(), "保存文档失败：磁盘已满");
        assert_eq!(
            validation,
            EngineError::ValidationFailed {
                message: "至少保留 1 个装配点，无法删除".to_string()
            }
        );
        let _: String = io.clone().into();
    }
}
