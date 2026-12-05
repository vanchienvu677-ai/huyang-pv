//! L3 湖阳工业压力容器焊材定额与 14 列报价核算引擎
//!
//! 严格遵循 HuyangPV L0→L5 分层门禁：
//! - 仅依赖 L0~L2（`pv-geom` / `pv-standards` / `pv-model` / `pv-lining` / `pv-kernel` / `pv-calc`）
//! - 严禁依赖同层 L3 crate（`pv-viewport` / `pv-storage` / `pv-export`）与任何 GUI/GPU 库
//! - 全线零 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`

pub mod bom;
pub mod capp;
pub mod consumable;
pub mod error;
pub mod groove;
pub mod material;
pub mod ndt_pwht;
mod pressure_test;
pub mod pricing;
pub mod quote14;
pub mod weld_extractor;

pub use bom::{
    BomBuilder, BomCategory, BomItem, BomSummary, MaterialProcurementRow, NozzleGroupSummary,
    WeightSource,
};
pub use capp::{CappEngine, CappOperationStep, CappProcessCard, QcPointLevel};
pub use consumable::{ConsumableCalculator, SeamConsumableDetail, WeldConsumableSummary};
pub use error::FabQuoteError;
pub use groove::{
    CladThreeLayerSplit, GrooveAreaBreakdown, GrooveParams, GrooveType, LayeredGrooveSplit,
    compute_groove_area, split_clad_three_layers, split_root_and_fill_area,
};
pub use material::{MaterialClassification, MaterialGroup, parse_material};
pub use ndt_pwht::{NdtPwhtEngine, NdtPwhtReport};
pub use pricing::{
    GrooveTemplateProfile, PricingProfile, SingleProcessQuota, WeldProcessQuotaTable,
};
pub use quote14::{Quote14Columns, Quote14Engine, QuoteReport, round_cent};
pub use weld_extractor::{
    WeldClass, WeldExtractionConfig, WeldExtractor, WeldProcess, WeldSeamRecord,
};

use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;

/// 报价与焊材统一公开门面
pub struct QuoteEngine;

impl QuoteEngine {
    /// 一键执行整机 14 列报价与焊材定额核算
    pub fn evaluate(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
    ) -> Result<QuoteReport, FabQuoteError> {
        Quote14Engine::evaluate(doc, scene, profile)
    }
}

/// 焊材定额专项门面
pub struct WeldConsumableEngine;

impl WeldConsumableEngine {
    /// 一键提取整机 A/B/C/D/E 类及管头焊缝并计算焊材与保护气定额
    pub fn evaluate(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
    ) -> Result<WeldConsumableSummary, FabQuoteError> {
        let seams = WeldExtractor::extract(doc, scene, &WeldExtractionConfig::default())?;
        ConsumableCalculator::calculate(&seams, profile)
    }
}
