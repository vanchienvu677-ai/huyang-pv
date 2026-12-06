//! 布管图管束简报与首管束查找（自 part_drawings/mod.rs 迁出，附布管阻断门禁）
//!
//! 门禁口径：`pv_model::tube_bundle_gate_issues` 非空（孔桥为负 / 布管参数非法 /
//! 有效换热管数为 0）时，该文档不绘制制造布管图（制造导出阻断）。

use super::*;

#[derive(Debug, Clone, Copy)]
pub(crate) struct TubeBundleBrief {
    pub(crate) tube_od_mm: f64,
    pub(crate) pitch_mm: f64,
    pub(crate) outer_limit_dia_mm: f64,
    pub(crate) pattern: TubeLayoutPattern,
}

pub(crate) fn find_first_tube_bundle(doc: &PvDocument) -> Option<TubeBundleBrief> {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    outer_limit_dia_mm,
                    layout_pattern: pattern,
                    ..
                } = att.kind
                {
                    // 布管阻断门禁：孔桥为负 / 零有效管孔不得绘制制造布管图
                    if !pv_model::tube_bundle_gate_issues(&att.kind).is_empty() {
                        continue;
                    }
                    return Some(TubeBundleBrief {
                        tube_od_mm: tube_od_mm.max(19.0),
                        pitch_mm: pitch_mm.max(25.0),
                        outer_limit_dia_mm: outer_limit_dia_mm.max(200.0),
                        pattern,
                    });
                }
            }
        }
    }
    None
}
