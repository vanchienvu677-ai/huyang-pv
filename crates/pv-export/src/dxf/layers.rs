//! AutoCAD R12 (AC1009) 标准工程图层、ACI 颜色与线型定义（GB/T 14665 / HG/T 20580）

/// DXF 线型定义元数据
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DxfLineTypeDef {
    /// 线型名称（如 `CONTINUOUS` / `DASHED` / `CENTER` / `PHANTOM`）
    pub name: &'static str,
    /// 说明文字
    pub description: &'static str,
    /// 图案总长度（mm）
    pub pattern_length: f64,
    /// 组码 49 虚实段数组（正数画线、负数空隙、0 为点）
    pub dashes: &'static [f64],
}

/// 4 种标准工程线型定义
pub const STANDARD_LINETYPES: &[DxfLineTypeDef] = &[
    DxfLineTypeDef {
        name: "CONTINUOUS",
        description: "Solid line",
        pattern_length: 0.0,
        dashes: &[],
    },
    DxfLineTypeDef {
        name: "DASHED",
        description: "Dashed __ __ __ __",
        pattern_length: 9.0,
        dashes: &[6.0, -3.0],
    },
    DxfLineTypeDef {
        name: "CENTER",
        description: "Center ____ _ ____ _",
        pattern_length: 21.0,
        dashes: &[12.0, -3.0, 3.0, -3.0],
    },
    DxfLineTypeDef {
        name: "PHANTOM",
        description: "Phantom _____ _ _ _____",
        pattern_length: 27.0,
        dashes: &[12.0, -3.0, 3.0, -3.0, 3.0, -3.0],
    },
];

/// DXF 图层定义元数据（AC1009 通过 ACI 颜色号映射打印 CTB 笔宽）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DxfLayerDef {
    /// 图层名称
    pub name: &'static str,
    /// AutoCAD ACI 颜色号
    pub aci_color: u8,
    /// 关联线型名
    pub linetype: &'static str,
}

/// 13 个压力容器标准工程图层 + 1 个 SEC-28 防伪水印层（严格对齐设计文档 2.2.3）
pub const STANDARD_LAYERS: &[DxfLayerDef] = &[
    DxfLayerDef {
        name: "0",
        aci_color: 7,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_OUTLINE",
        aci_color: 7,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_HIDDEN",
        aci_color: 8,
        linetype: "DASHED",
    },
    DxfLayerDef {
        name: "PV_CENTER",
        aci_color: 1,
        linetype: "CENTER",
    },
    DxfLayerDef {
        name: "PV_DIM",
        aci_color: 3,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_HATCH",
        aci_color: 9,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_WELD",
        aci_color: 6,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_LINING",
        aci_color: 4,
        linetype: "PHANTOM",
    },
    DxfLayerDef {
        name: "PV_TEXT",
        aci_color: 2,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_NOZZLE_TAG",
        aci_color: 5,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_FRAME",
        aci_color: 7,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_TABLE",
        aci_color: 7,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_DEFPOINTS",
        aci_color: 8,
        linetype: "CONTINUOUS",
    },
    DxfLayerDef {
        name: "PV_WATERMARK",
        aci_color: 8,
        linetype: "CONTINUOUS",
    },
];

/// 按模型空间出图比例计算 `$LTSCALE`（`0.5 * scale`，避免点画线退化为实线）
#[must_use]
pub fn compute_ltscale(scale: f64) -> f64 {
    (0.5 * scale.max(1.0)).max(1.0)
}
