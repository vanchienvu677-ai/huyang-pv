//! `pv-fab-quote` 统一错误类型（基于 `thiserror`，全线零 panic）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 焊材定额与 14 列报价引擎错误枚举
#[derive(Debug, Clone, Error, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum FabQuoteError {
    /// 输入几何或工艺参数非法（非正数、NaN/Inf 等）
    #[error("无效参数: {0}")]
    InvalidParameter(String),

    /// 未识别的材料牌号（不静默误判）
    #[error("无法识别的材料牌号: {0}")]
    UnknownMaterial(String),

    /// 除数为零或极小导致数值不可靠
    #[error("除零或数值退化: {0}")]
    DivisionByZero(String),

    /// 坡口几何参数冲突或不合法
    #[error("坡口参数错误: {0}")]
    GrooveConfigError(String),

    /// 报价配置中缺少必要的厂内单价或定额参数
    #[error("缺少必要报价/定额配置项: {0}")]
    MissingPricingField(String),
}
