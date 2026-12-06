//! 桌面端标准件表查询兼容入口，标准数据由 `pv-standards` 统一提供。

/// 按支座官方型式和设备公称直径查询腿式支座细部记录。
#[must_use]
pub fn find_vcad_leg_detail(
    series: &str,
    dn_mm: u32,
) -> Option<&'static pv_standards::LegSupportDetailRecord> {
    pv_standards::StandardsCatalog::find_leg_support_detail(series, dn_mm)
}
