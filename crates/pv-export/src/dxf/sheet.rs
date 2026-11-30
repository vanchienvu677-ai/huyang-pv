//! 2D 矢量工程图纸中间表示（`DrawingSheet` IR）—— 转发层
//!
//! 架构解耦 Phase 1-1：类型本体已下沉 L0 `pv_geom::drafting`，本模块仅保留
//! `pub use` 转发以维持 `pv_export::dxf::sheet::*` 对外路径不变（调用方零迁移）。

pub use pv_geom::drafting::{
    BoundingBox2D, BuiltinLayer, CadLayer, DrawingSheet, Entity2D, LayerId, LayerMask, LayerTable,
    TextAlign,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::layers::STANDARD_LAYERS;

    /// L0 内建图层目录与本模块 DXF 图层表（STANDARD_LAYERS）逐项对齐锁死，
    /// 防止两处 14 层定义漂移（BuiltinLayer 位序 = DXF 图层表顺序 = LayerMask 位序）。
    #[test]
    fn builtin_layer_catalog_aligns_with_standard_layers_table() {
        assert_eq!(STANDARD_LAYERS.len(), BuiltinLayer::ALL.len());
        for (def, builtin) in STANDARD_LAYERS.iter().zip(BuiltinLayer::ALL) {
            assert_eq!(def.name, builtin.name(), "图层表与内建图层名漂移");
            assert_eq!(BuiltinLayer::from_name(def.name), Some(builtin));
        }
        // 转发层抽查：下沉后的类型路径与本模块导出一致，驻留表入口可用
        let mut sheet = DrawingSheet::new(841.0, 594.0, 20.0);
        sheet.add_line("PV_OUTLINE", 0.0, 0.0, 100.0, 0.0);
        assert_eq!(sheet.entity_count(), 1);
        assert_eq!(
            sheet.intern_layer("客户非标图层"),
            CadLayer::Custom(LayerId(0))
        );
        assert_eq!(
            sheet.resolve_layer(CadLayer::Custom(LayerId(0))),
            Some("客户非标图层")
        );
    }
}
