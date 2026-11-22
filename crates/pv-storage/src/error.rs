//! `pv-storage` 统一错误类型（基于 `thiserror`，全线零 panic）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 持久化存储层错误枚举
#[derive(Debug, Clone, Error, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum StorageError {
    /// 文件系统 I/O 错误
    #[error("存储 I/O 错误: {0}")]
    Io(String),

    /// JSON 序列化失败
    #[error("数据序列化失败: {0}")]
    Serialize(String),

    /// JSON 反序列化失败
    #[error("数据反序列化失败: {0}")]
    Deserialize(String),

    /// 目标记录或文档不存在
    #[error("未找到目标记录: {0}")]
    NotFound(String),

    /// 非法标识（防路径穿越等安全风险）
    #[error("非法记录标识: {0}")]
    InvalidId(String),

    /// `.pvdoc` 版本号不受支持
    #[error("不支持的 .pvdoc 模式版本: {0}")]
    UnsupportedSchemaVersion(u32),

    /// `.ghpv` 兼容工程文件解析失败
    #[error(".ghpv 兼容工程包解析失败: {0}")]
    Ghpv(String),
}
