use super::types::{PlatformFileRoot, PlatformStandardItem};

const RAW_PLATFORM_JSON: &str =
    include_str!("../../../../assets/standards/设备平台标准图_D-CV510901C.json");

pub fn load_platform_standards() -> PlatformStandardItem {
    let Ok(root) = serde_json::from_str::<PlatformFileRoot>(RAW_PLATFORM_JSON) else {
        return PlatformStandardItem::default();
    };
    let Some(mut item) = root.standards.into_iter().next() else {
        return PlatformStandardItem::default();
    };
    // 标准图号仅存在于文件根 meta，注入条目以保证数值可溯源（禁止在 UI 硬编码标准号）
    item.standard = root.meta.standard;
    item
}
