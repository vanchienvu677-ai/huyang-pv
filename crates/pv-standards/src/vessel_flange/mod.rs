mod height_corrections;
pub mod types;
mod verified;

/// 已核录行可用于精确查表。表外 DN/PN 与未确认的尺寸组合返回未命中。
pub const VESSEL_FLANGE_TRANSCRIPTION_REVIEWED: bool = true;

pub use types::{
    VesselFlangeIndexKey, VesselFlangeNeck, VesselFlangeRecord, VesselFlangeType,
    vessel_flange_pressure_key,
};
pub use verified::VESSEL_FLANGE_STANDARDS;
