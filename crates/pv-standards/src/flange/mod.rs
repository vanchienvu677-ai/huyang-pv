pub mod db;
pub mod de;
pub mod raw;
pub mod types;

pub use db::{load_all_flanges, load_all_flanges_with_count};
pub use types::{
    FlangeFacingDims, FlangeIndexKey, FlangeRecord, FlangeSpec, FlangeStandard, FlangeStudLengths,
    FlangeType, PressureDesignation, UnifiedFlangeRecord,
};

use crate::catalog::StandardsCatalog;

/// 向后兼容的法兰查询门面结构体
pub struct FlangeCatalog;

impl FlangeCatalog {
    /// 在 HG/T 20592-2009 中查询带颈对焊 (WN) 法兰
    #[inline]
    pub fn find_20592_wn(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::WeldNeck,
            pn_bar,
            dn_mm,
        )
    }

    /// 在 HG/T 20592-2009 中查询法兰盖 (BL)
    #[inline]
    pub fn find_20592_bl(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::Blind,
            pn_bar,
            dn_mm,
        )
    }

    /// 在 HG/T 20592-2009 中查询板式平焊 (PL)
    #[inline]
    pub fn find_20592_pl(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::PlateWeld,
            pn_bar,
            dn_mm,
        )
    }

    /// 在 HG/T 20592-2009 中查询带颈平焊 (SO)
    #[inline]
    pub fn find_20592_so(pn_bar: f64, dn_mm: f64) -> Option<&'static UnifiedFlangeRecord> {
        StandardsCatalog::find_flange(
            FlangeStandard::Hgt20592_2009,
            FlangeType::SlipOn,
            pn_bar,
            dn_mm,
        )
    }
}
