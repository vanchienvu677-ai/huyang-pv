pub mod tables;
pub mod types;
pub mod zick_nbt47042;

/// 鞍座表（NB/T 47065.1）录入核验旗。
///
/// `false` = DN2100~4000 段疑为推算而非逐格录入（δ1/δ2/δ3 恒等三元组形态异常、
/// 与外部表格在 δ2/δ3/b4/δ4 上冲突、质量比 JB/T 高 20~25%，审计 P0-5），
/// 且允许载荷为单列、Q235B/Q345R 档位归属未标注（审计 P0-6）。
/// 该段数值在对照 NB/T 47065.1-2018 原文复核并翻旗前**不得用于报价支座质量与地脚螺栓**；
/// DN300~2000 段经外部对照逐格吻合，风险主要集中在大直径段。
pub const SADDLE_TRANSCRIPTION_REVIEWED: bool = false;

pub use tables::SADDLE_STANDARDS;
pub use types::{SaddleIndexKey, SaddleStandardRecord, SaddleType};
