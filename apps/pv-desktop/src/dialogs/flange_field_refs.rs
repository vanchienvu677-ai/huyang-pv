//! 设备法兰弹窗 FieldSpec 骨架共享载荷与播种表（自 `main_parts_flange_cone`
//! 纯搬运拆出，不改任何行为；仅将私有项调为 `pub(super)` 供同模块引用）
//!
//! 拆分原因：main_parts_flange_cone.rs 恰在 1500 行硬上限，锥壳/设备法兰
//! 整改需要落行空间；本文件为新文件（硬上限 1500）。

use super::VesselFlangeDetailDefaults;
use pv_standards::VesselFlangeDetailDerived;

/// 由弹窗层既有细部派生结果构造 pv-standards 细部载荷
pub(super) fn flange_detail_derived(d: &VesselFlangeDetailDefaults) -> VesselFlangeDetailDerived {
    VesselFlangeDetailDerived {
        ring_thickness_mm: d.ring_thickness_mm,
        neck_height_h2_mm: d.neck_height_h2_mm,
        straight_height_h1_mm: d.straight_height_h1_mm,
        fillet_r_mm: d.fillet_r_mm,
        facing_d_mm: d.facing_d_mm,
        facing_f1_mm: d.facing_f1_mm,
        facing_f2_mm: d.facing_f2_mm,
        facing_f3_mm: d.facing_f3_mm,
        stud_length_mm: d.stud_length_mm,
    }
}

/// 设备法兰 13 项联动字段当前真实值载荷（骨架播种与显式同步共用）
pub(super) struct FlangeFieldRefs {
    pub(super) do_mm: f64,
    pub(super) height_mm: f64,
    pub(super) bolt_count: u32,
    pub(super) bolt_dia_mm: f64,
    pub(super) ring_thickness_mm: f64,
    pub(super) neck_height_h2_mm: f64,
    pub(super) straight_height_h1_mm: f64,
    pub(super) fillet_r_mm: f64,
    pub(super) facing_d_mm: f64,
    pub(super) facing_f1_mm: f64,
    pub(super) facing_f2_mm: f64,
    pub(super) facing_f3_mm: f64,
    pub(super) stud_length_mm: f64,
}

/// 载荷 → 骨架播种表（字段编码 → 当前值）
pub(super) fn flange_seed_pairs(r: &FlangeFieldRefs) -> Vec<(&'static str, f64)> {
    vec![
        ("do_mm", r.do_mm),
        ("height_mm", r.height_mm),
        ("bolt_count", f64::from(r.bolt_count)),
        ("bolt_dia_mm", r.bolt_dia_mm),
        ("ring_thickness_mm", r.ring_thickness_mm),
        ("neck_height_h2_mm", r.neck_height_h2_mm),
        ("straight_height_h1_mm", r.straight_height_h1_mm),
        ("fillet_r_mm", r.fillet_r_mm),
        ("facing_d_mm", r.facing_d_mm),
        ("facing_f1_mm", r.facing_f1_mm),
        ("facing_f2_mm", r.facing_f2_mm),
        ("facing_f3_mm", r.facing_f3_mm),
        ("stud_length_mm", r.stud_length_mm),
    ]
}

/// 载荷 → 显式同步时需解除覆盖标记的字段编码表
pub(super) const FLANGE_FIELD_CODES: [&str; 13] = [
    "do_mm",
    "height_mm",
    "bolt_count",
    "bolt_dia_mm",
    "ring_thickness_mm",
    "neck_height_h2_mm",
    "straight_height_h1_mm",
    "fillet_r_mm",
    "facing_d_mm",
    "facing_f1_mm",
    "facing_f2_mm",
    "facing_f3_mm",
    "stud_length_mm",
];
