//! 复合板焊材推导辅助（自 weld_extractor.rs 拆出，签名与语义零变更）
//!
//! 通过 `use super::*` 继承父模块的 pv_model / crate::material 导入绑定。

use super::*;

/// 根据复层不锈钢牌号推导过渡层与复层盖面推荐焊材
pub(super) fn clad_consumable_tags(clad_grade: &str) -> (String, String) {
    let up = clad_grade.to_ascii_uppercase();
    if up.contains("316") || up.contains("022CR17") || up.contains("S316") {
        (
            "E309MoL-16 / ER309MoL".to_string(),
            "E316L-16 / ER316L".to_string(),
        )
    } else if up.contains("304") || up.contains("06CR19") || up.contains("S304") {
        (
            "E309L-16 / ER309L".to_string(),
            "E308L-16 / ER308L".to_string(),
        )
    } else {
        (
            "高合金过渡层焊材 (NB/T 47015)".to_string(),
            format!("{clad_grade} 匹配耐蚀复层焊材"),
        )
    }
}

/// 解析主构件有效焊接材料与复合板扩展属性（消费 `doc.get_clad(mc.id)`）
pub(super) fn resolve_component_weld_material(
    doc: &PvDocument,
    mc: &pv_model::MainComponent,
    base_cls: &MaterialClassification,
) -> (String, MaterialGroup, Option<String>, Option<String>, bool) {
    let clad = doc.get_clad(mc.id);
    if clad.is_active() {
        let (trans_tag, over_tag) = clad_consumable_tags(&clad.clad_material);
        (
            clad.combined_material(&base_cls.normalized_grade),
            MaterialGroup::CladPlate {
                base_grade: base_cls.normalized_grade.clone(),
                clad_grade: clad.clad_material,
                clad_thickness_mm: clad.clad_thickness_mm,
            },
            Some(trans_tag),
            Some(over_tag),
            true,
        )
    } else {
        (
            base_cls.normalized_grade.clone(),
            base_cls.group.clone(),
            None,
            None,
            false,
        )
    }
}
