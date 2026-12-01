use super::types::{PlatformFileRoot, PlatformStandardItem};

const RAW_PLATFORM_JSON: &str =
    include_str!("../../../../assets/standards/设备平台标准图_D-CV510901C.json");
const RAW_HGT21543_JSON: &str =
    include_str!("../../../../assets/standards/化工设备梯子平台_HGT21543-2009.json");

fn parse_platform_json(raw: &str) -> Vec<PlatformStandardItem> {
    let Ok(root) = serde_json::from_str::<PlatformFileRoot>(raw) else {
        return Vec::new();
    };
    let std_code = root.meta.standard;
    root.standards
        .into_iter()
        .map(|mut item| {
            // 标准图号仅存在于文件根 meta，注入条目以保证数值可溯源（禁止在 UI 硬编码标准号）
            item.standard = std_code.clone();
            item
        })
        .collect()
}

/// 加载全部内置平台标准图条目（SEI D-CV510901C-2024 + HG/T 21543-2009）
#[must_use]
pub fn load_all_platform_standards() -> Vec<PlatformStandardItem> {
    let mut items = parse_platform_json(RAW_PLATFORM_JSON);
    items.extend(parse_platform_json(RAW_HGT21543_JSON));
    items
}

/// 加载默认 SEI 平台标准条目（保持既有接口向后兼容）
#[must_use]
pub fn load_platform_standards() -> PlatformStandardItem {
    parse_platform_json(RAW_PLATFORM_JSON)
        .into_iter()
        .next()
        .unwrap_or_default()
}
