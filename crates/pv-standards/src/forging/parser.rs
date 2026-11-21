use std::collections::HashMap;
use super::types::{ForgingIndexKey, ForgingNeckSpec};

const RAW_FORGING_04_1484: &str = include_str!("../../../../assets/standards/非标锻件库/通用/04-1484.json");

pub fn load_all_forgings() -> HashMap<ForgingIndexKey, ForgingNeckSpec> {
    let list: Vec<ForgingNeckSpec> =
        serde_json::from_str(RAW_FORGING_04_1484).unwrap_or_default();
    let mut map = HashMap::with_capacity(list.len());
    for item in list {
        let key = ForgingIndexKey {
            dn: item.dn_mm.round() as u32,
            class: item.class.round() as u32,
        };
        map.insert(key, item);
    }
    map
}
