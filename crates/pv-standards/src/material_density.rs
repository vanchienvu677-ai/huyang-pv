//! 通用工程密度常数（kg/m³）
//!
//! 用于材料牌号未明确到 GB/T 150.2 具体条目时的焊材、型钢与构件通用密度。
//! 具体牌号密度一律走 `pv_calc::lookup_gb150_material`，不得用本模块常量替代查表。

/// 碳钢 / 低合金钢通用密度（GB/T 150.2 工程近似值）
pub const CARBON_STEEL_DENSITY_KG_M3: f64 = 7850.0;

/// 奥氏体不锈钢通用密度（GB/T 150.2 工程近似值；具体牌号如 S31603 应查表取 7980）
pub const AUSTENITIC_STAINLESS_DENSITY_KG_M3: f64 = 7930.0;
