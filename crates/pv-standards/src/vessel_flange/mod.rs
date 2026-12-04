pub mod tables;
pub mod types;

/// 容器法兰三表（甲型 NB/T 47021 / 乙型 NB/T 47022 / 长颈 NB/T 47023）录入核验旗。
///
/// `false` = 现有行尚未对照官方原文逐格核对——2026-12-04 审计证实甲型/乙型的 D/K/螺栓体系
/// 与官方原表系统性不符、榫槽面尺寸为公式编造（详见 `docs/standards/审计报告_2026-12-04.md`
/// P0-1~P0-4），本旗为 `false` 期间查表结果**不得用于正式出图、报价与下料**。
/// 待用户提供 NB/T 47020~47023 原文重录、逐格核对后，与数据修正同一提交翻旗（同 davit/rigid_ring 模式）。
pub const VESSEL_FLANGE_TRANSCRIPTION_REVIEWED: bool = false;

pub use tables::VESSEL_FLANGE_STANDARDS;
pub use types::{VesselFlangeIndexKey, VesselFlangeRecord, VesselFlangeType};
