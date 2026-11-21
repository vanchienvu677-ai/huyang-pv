use super::types::{PlatformFileRoot, PlatformStandardItem};

const RAW_PLATFORM_JSON: &str = include_str!("../../../../assets/standards/设备平台标准图_D-CV510901C.json");

pub fn load_platform_standards() -> PlatformStandardItem {
    serde_json::from_str::<PlatformFileRoot>(RAW_PLATFORM_JSON)
        .ok()
        .and_then(|parsed| parsed.standards.into_iter().next())
        .unwrap_or_default()
}
