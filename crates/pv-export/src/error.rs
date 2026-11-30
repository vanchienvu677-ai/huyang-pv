//! `pv-export` 统一错误类型（基于 `thiserror`，全线零 panic）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// STEP / DXF 数字化交付导出错误枚举
#[derive(Debug, Clone, Error, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum ExportError {
    /// 文件系统读写错误
    #[error("文件写入或读取失败: {0}")]
    Io(String),

    /// 待导出场景为空（无任何有效构件或装配点）
    #[error("待导出场景为空: {0}")]
    EmptyScene(String),

    /// 几何参数退化或含非有限浮点数
    #[error("退化或非法几何数据: {0}")]
    DegenerateGeometry(String),

    /// 图纸排版溢出或无法匹配有效图幅/比例
    #[error("图纸自动排版溢出: {0}")]
    LayoutOverflow(String),

    /// 导出选项参数非法
    #[error("无效导出参数: {0}")]
    InvalidParameter(String),

    /// 签发拦截门阻断：正式签发路径存在未闭环 TBD/None 必填项且无结构化豁免
    #[error("签发拦截门阻断: {0}")]
    IssueGateBlocked(String),

    /// 字符编码回退告警（仅在严格模式下升级为错误）
    #[error("字符编码不兼容: {0}")]
    EncodingFallback(String),
}

impl From<std::io::Error> for ExportError {
    fn from(err: std::io::Error) -> Self {
        ExportError::Io(err.to_string())
    }
}
