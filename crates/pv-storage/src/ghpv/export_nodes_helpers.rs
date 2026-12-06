//! 高惠 GHPV 节点构造的小型格式化辅助（自 export_nodes.rs 拆出，语义零变更）
//!
//! 通过 `use super::*` 继承父模块的 pv_model / ghpv 顶层导入绑定。

use super::*;

/// 解析导入保留的原 `partType`（不依赖静态名称猜测，支持 `1060/1100/1120/1210/1260/1270/1280/3000/3340/3510` 等精准往返）
pub(super) fn stored_orig_part_type(doc: &PvDocument, id: u64) -> Option<u32> {
    doc.meta
        .extra_params
        .get(&format!("__ghpv_orig_pt.{id}"))
        .and_then(|s| s.trim().parse::<u32>().ok())
}

/// 管口压力等级展示值：优先原生 Class 等级，否则按 MPa 折算 bar 取整展示
pub(super) fn format_ghpv_nozzle_pn(pn_mpa: f64, class_rating: Option<u32>) -> String {
    if let Some(cl) = class_rating {
        return format!("{cl}");
    }
    if pn_mpa >= 0.59 {
        let bar = pn_mpa * 10.0;
        if (bar - bar.round()).abs() < 1e-4 {
            return format!("{:.0}", bar.round());
        }
        return format!("{bar:.2}");
    }
    format!("{pn_mpa}")
}

/// 角度非有限值兜底为整周（360°），保证序列化输出始终为合法数值
pub(super) fn end_ang_clamp(ang: f64) -> f64 {
    if ang.is_finite() { ang } else { 360.0 }
}
