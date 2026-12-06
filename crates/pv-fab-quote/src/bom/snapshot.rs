//! 稳定 BOM 行 ID 与单一导出快照（第 2A 批“四路件号打架”根治）
//!
//! # 缺陷根因（2026-12-06 UX/树/BOM 专项审核第四节）
//!
//! 分组明细 CSV 按结构分区重排后从 1 重新编号；Excel 与平铺 CSV 按 `bom.items`
//! 原始顺序 `idx+1` 编号；交付包把报价 BOM 重新映射到 `ExportBomTable`（件号重编、
//! 管口位号取名称而非真实位号）；2D 预览/DXF 另从文档重建一份轻量 `ExportBomTable`
//! 且气泡通过构件名称反查件号取首条——重名时气泡指错，改名后映射丢失。
//!
//! # 统一方案
//!
//! - 每条 BOM 行在构建期分配稳定 [`BomLineId`]（1 起连续、与构建原序一致），
//!   行上挂来源 `NodeId`（主构件/附件节点，拆件行共享同一 NodeId 但行 ID 唯一）；
//! - 构建期生成单一排序后的 [`BomExportSnapshot`]：件号仅生成一次（按结构分组 →
//!   构建原序稳定排序），四处出口（分组明细 CSV、平铺 CSV/Excel、交付包、
//!   2D 预览/DXF）消费同一套件号与 `NodeId` 映射；
//! - 旧序列化字段全部保留（`ExportBomRow` 增量字段带 `#[serde(default)]`），
//!   不破旧 `.pvdoc` / 导出 JSON 兼容。

use super::{BomCategory, BomItem, BomSummary, WeightSource};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 稳定 BOM 行 ID（同一工程内构建序稳定，不随展示重排改变）
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct BomLineId(pub u64);

impl BomLineId {
    /// 展示文本（如 `B-007`）
    #[must_use]
    pub fn display(self) -> String {
        format!("B-{:03}", self.0)
    }
}

/// 单一导出快照行（件号已唯一确定，四处出口共用）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomExportLine {
    /// 稳定 BOM 行 ID
    pub line_id: BomLineId,
    /// 图面件号（= 分组明细 CSV/Excel/交付包/2D 预览四路唯一同值）
    pub item_no: u32,
    /// 来源节点 ID（主构件/附件；拆件行共享同一 NodeId）
    pub node_id: u64,
    /// 图号/标准号列（含年号全称；自制件为空串，由出口侧补“自制件(3D解析重)”）
    pub standard_or_drawing: String,
    /// 名称（含拆件后缀，如 `N1 接管` / `N1 管法兰`）
    pub name: String,
    /// 规格描述
    pub spec: String,
    /// 工艺下料尺寸
    pub cutting_size: String,
    /// 材料
    pub material: String,
    /// 数量
    pub quantity: u32,
    /// 备件数
    pub spare_quantity: u32,
    /// 单重（kg）
    pub unit_weight_kg: f64,
    /// 总重（kg）
    pub total_weight_kg: f64,
    /// 内表面积（m²，衬里口径）
    pub inner_area_m2: f64,
    /// 外表面积（m²，油漆口径）
    pub outer_area_m2: f64,
    /// 内容积（m³）
    pub internal_volume_m3: f64,
    /// 螺栓套数（法兰类）
    pub bolt_count: Option<u32>,
    /// 工艺路线
    pub process_route: String,
    /// 备注（含临时工装显式标记）
    pub remarks: String,
    /// 结构分组标题（三大区）
    pub section: String,
    /// 是否管口成套零件
    pub is_nozzle_part: bool,
    /// 管口位号
    pub nozzle_tag: Option<String>,
}

/// 单一排序后的 BOM 导出快照（件号唯一生成一次）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomExportSnapshot {
    /// 快照行（已按结构分组 + 构建原序排序，件号 1 起连续）
    pub lines: Vec<BomExportLine>,
    /// 整机净重（kg，与 BOM 汇总口径一致，已剔除临时工装行）
    pub total_weight_kg: f64,
    /// 临时工装/运输附件净重（kg，表尾守恒校验展示用）
    pub temp_tooling_weight_kg: f64,
}

/// 高惠三大结构分组标题（快照排序与件号分配的唯一次序真源）
pub const GAOHUI_SECTIONS: [&str; 3] = [
    "一、主体承压构件",
    "二、工艺管口及人孔组件",
    "三、支座、吊耳及结构附件",
];

impl BomExportSnapshot {
    /// 从 BOM 汇总构建单一快照（件号唯一分配：结构分区内保持构建原序）
    ///
    /// `BomSummary::items` 的原始构建序（主构件 → 附件 → 拆件）与分组明细 CSV 的
    /// 分区重排、平铺导出的原序编号在此收敛为**同一份件号**。
    #[must_use]
    pub fn from_summary(bom: &BomSummary) -> Self {
        let mut lines = Vec::with_capacity(bom.items.len());
        let mut item_no = 1_u32;
        for section in GAOHUI_SECTIONS {
            for (build_idx, it) in bom.items.iter().enumerate() {
                if it.category.gaohui_section() != section {
                    continue;
                }
                let line_id = BomLineId(
                    bom.bom_line_ids
                        .get(build_idx)
                        .copied()
                        .unwrap_or((build_idx + 1) as u64),
                );
                let standard_or_drawing = match &it.weight_source {
                    WeightSource::StandardTable { standard } => standard.clone(),
                    WeightSource::GeometricFallback => "自制件(3D解析重)".to_string(),
                    WeightSource::Estimated { basis } => basis.clone(),
                };
                let is_nozzle_part = matches!(
                    it.category,
                    BomCategory::NozzlePipe | BomCategory::StandardFlange
                );
                lines.push(BomExportLine {
                    line_id,
                    item_no,
                    node_id: it.node_id,
                    standard_or_drawing,
                    name: it.name.clone(),
                    spec: it.spec.clone(),
                    cutting_size: it.cutting_size.clone(),
                    material: it.material.clone(),
                    quantity: it.quantity,
                    spare_quantity: it.spare_quantity,
                    unit_weight_kg: it.unit_weight_kg,
                    total_weight_kg: it.total_weight_kg,
                    inner_area_m2: it.inner_area_m2,
                    outer_area_m2: it.outer_area_m2,
                    internal_volume_m3: it.internal_volume_m3,
                    bolt_count: it.bolt_count,
                    process_route: it.process_route.clone(),
                    remarks: it.remarks.clone(),
                    section: section.to_string(),
                    is_nozzle_part,
                    nozzle_tag: it.nozzle_group.clone(),
                });
                item_no += 1;
            }
        }
        Self {
            lines,
            total_weight_kg: bom.total_net_weight_kg,
            temp_tooling_weight_kg: bom.temp_tooling_weight_kg(),
        }
    }

    /// 按 BOM 行 ID 查件号（唯一命中；ID 与行一一对应）
    #[must_use]
    pub fn item_no_by_line_id(&self, line_id: BomLineId) -> Option<u32> {
        self.lines
            .iter()
            .find(|l| l.line_id == line_id)
            .map(|l| l.item_no)
    }

    /// 按来源 `NodeId` 精确查找件号列表（拆件行共享 NodeId，按构建序返回）
    ///
    /// 2D 预览/DXF 气泡的唯一合法入口：**按 NodeId 而非名称反查**，重名构件不再串泡。
    #[must_use]
    pub fn item_nos_by_node_id(&self, node_id: u64) -> Vec<u32> {
        self.lines
            .iter()
            .filter(|l| l.node_id == node_id)
            .map(|l| l.item_no)
            .collect()
    }

    /// 按名称查找件号（兼容旧调用；返回全部同名行件号，禁止静默取首条）
    #[must_use]
    pub fn item_nos_by_name(&self, name: &str) -> Vec<u32> {
        let key = name.trim();
        if key.is_empty() {
            return Vec::new();
        }
        self.lines
            .iter()
            .filter(|l| l.name.trim() == key)
            .map(|l| l.item_no)
            .collect()
    }

    /// 构建行索引：`line_id → 快照行下标`（供 O(1) 反查）
    #[must_use]
    pub fn build_index(&self) -> std::collections::BTreeMap<BomLineId, usize> {
        self.lines
            .iter()
            .enumerate()
            .map(|(idx, l)| (l.line_id, idx))
            .collect()
    }
}

impl BomItem {
    /// 是否临时工装/运输附件行
    ///
    /// 判定唯一真源是模型侧 `SaddleDetailSpec.is_transport_saddle` 的显式标记
    /// （构建期写入备注 `运输鞍座(临时)`）；这里读取备注标记以兼容已序列化历史数据。
    #[must_use]
    pub fn is_temporary_tooling(&self) -> bool {
        self.remarks.contains("运输鞍座(临时)")
    }

    /// 图号/标准号列文本（供采购合并键提取）
    #[must_use]
    pub fn standard_text(&self) -> Option<String> {
        match &self.weight_source {
            WeightSource::StandardTable { standard } => Some(standard.trim().to_string()),
            WeightSource::Estimated { basis } => {
                let t = basis.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            }
            WeightSource::GeometricFallback => None,
        }
    }
}
