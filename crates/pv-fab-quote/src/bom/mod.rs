//! 标准化 BOM 聚合构建器（带 `WeightSource` 官标溯源标记）
//!
//! 聚合 `PvDocument`、`EvaluatedScene` 与 `pv-standards::StandardsCatalog`：
//! - 管法兰、设备法兰、鞍座优先查询国标/行标官方原表并标记 `WeightSource::StandardTable`
//! - 查无记录时安全回退至 `EvaluatedScene.props_by_id` 几何计算重并标记 `WeightSource::GeometricFallback`
//! - 内衬法兰翻边自动联动 `pv-lining::compute_extended_bolt_length` 核算加长螺栓

mod builder;
mod builder_attachments;
mod helpers;
mod lining_bolt_source;
mod nameplate_ground_bom;
#[cfg(test)]
mod net_length_tests;
#[cfg(test)]
mod procurement_tests;
mod render;
mod saddle_pad;
#[cfg(test)]
mod snapshot_tests;
mod std_attachments_bom;
#[cfg(test)]
mod tests;
mod tube_bundle_gate;

pub use nameplate_ground_bom::is_nameplate_family;

pub mod net_length;
pub mod procurement;
pub mod snapshot;

pub use net_length::NozzleNetLengthResult;
pub use procurement::{ProcurementMergeKey, ProcurementRow, ProcurementSource, ProcurementUnit};
pub use snapshot::{BomExportLine, BomExportSnapshot, BomLineId};

use crate::material::MaterialGroup;
use pv_model::NodeId;
pub use pv_standards::StandardConformance;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 构件重量数据溯源标记
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum WeightSource {
    /// 来自 `pv-standards` 官方标准原表
    StandardTable {
        /// 标准号与规格说明
        standard: String,
    },
    /// 查无官标记录，安全回退至 `pv-kernel` 三维几何解析计算重
    GeometricFallback,
    /// 官标只规定结构 / 型式、未给单重或尺寸表，按经验公式或按图几何估算的重量
    Estimated {
        /// 估算依据说明（含相关标准号与“标准未规定”的表述）
        basis: String,
    },
}

/// BOM 物料分类（驱动 14 列报价第 1 列主材费 vs 第 2 列外购标准件费分流）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum BomCategory {
    /// 主承压钢板（筒体、锥壳、球壳、裙座、平盖）
    MainPlate,
    /// 封头（含投料厚度毛坯重参考）
    Head,
    /// 外购管法兰（HG/T 20592 等）
    StandardFlange,
    /// 外购视镜标准件（HG/T 21619 等），与管法兰分列避免采购分类混淆
    SightGlassStandard,
    /// 容器设备法兰（NB/T 47021~47023）
    VesselFlange,
    /// 密封垫片
    Gasket,
    /// 换热器管板
    Tubesheet,
    /// 换热管束（含折流板与拉杆）
    TubeBundle,
    /// 接管与补强圈
    NozzlePipe,
    /// 卧式鞍座
    Saddle,
    /// 耳座、加强圈、球罐支柱等结构附件
    SupportAndRing,
}

impl BomCategory {
    /// 高惠 BOM 三大结构分组标题
    #[must_use]
    pub const fn gaohui_section(self) -> &'static str {
        match self {
            Self::MainPlate
            | Self::Head
            | Self::VesselFlange
            | Self::Gasket
            | Self::Tubesheet
            | Self::TubeBundle => "一、主体承压构件",
            Self::NozzlePipe | Self::StandardFlange | Self::SightGlassStandard => {
                "二、工艺管口及人孔组件"
            }
            Self::Saddle | Self::SupportAndRing => "三、支座、吊耳及结构附件",
        }
    }

    /// 中文物料分类名称（供采购汇总表）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MainPlate => "主承压钢板",
            Self::Head => "封头",
            Self::StandardFlange => "管法兰标准件",
            Self::SightGlassStandard => "视镜标准件",
            Self::VesselFlange => "设备法兰",
            Self::Gasket => "垫片",
            Self::Tubesheet => "换热器管板",
            Self::TubeBundle => "换热管束",
            Self::NozzlePipe => "接管与补强圈",
            Self::Saddle => "鞍座",
            Self::SupportAndRing => "支座/吊耳/内件与结构附件",
        }
    }
}

/// 单条标准化 BOM 明细行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomItem {
    pub node_id: NodeId,
    pub name: String,
    pub category: BomCategory,
    pub material: String,
    pub material_group: MaterialGroup,
    pub spec: String,
    /// 工艺下料尺寸（对齐高惠手册第 14/23 页，如 `3204×3000×10`、`Φ1520×14`）
    #[serde(default)]
    pub cutting_size: String,
    /// 单件净长（mm，第 2A 批预审纠偏新增）：钢管/管束切管净尺寸强类型字段，
    /// 采购净长与支数只读此处，禁止从下料文本猜 `L=`；无净长口径的行为 `None`
    #[serde(default)]
    pub net_length_mm: Option<f64>,
    /// 钢管/管束截面口径（OD mm, 壁厚 mm，第 2A 批预审纠偏新增）：采购合并键
    /// 规格串由此生成（如 `Φ108×6.0`），不携带单件长度；无截面口径为 `None`
    #[serde(default)]
    pub pipe_section_mm: Option<(f64, f64)>,
    pub quantity: u32,
    /// 备件数量（默认 0，便于采购清单区分单台用量与备件）
    #[serde(default)]
    pub spare_quantity: u32,
    pub unit_weight_kg: f64,
    pub total_weight_kg: f64,
    pub weight_source: WeightSource,
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    /// 构件内容积（m³，用于设备总容积汇总与水压试验注水核算）
    #[serde(default)]
    pub internal_volume_m3: f64,
    /// 制造工艺路线简码（如 `下料→卷圆→纵缝焊→校圆`、`外购入库→复验`）
    #[serde(default)]
    pub process_route: String,
    /// 管口分组位号（对齐高惠手册第 14 页 N1/N2/N3 按管口分组，非管口件为 None）
    #[serde(default)]
    pub nozzle_group: Option<String>,
    /// 是否归入第 2 列外购标准件及附件费（否则归入第 1 列主材费）
    pub is_standard_purchased: bool,
    /// 关联螺栓数量（法兰类）
    pub bolt_count: Option<u32>,
    /// 内衬翻边加长后推荐螺栓长度（mm，若启用内衬加长）
    pub extended_bolt_length_mm: Option<f64>,
    /// 备注列（对齐高惠 BOM：`S.S=25.921` 覆层净重、`运输鞍座(临时)` 等）
    #[serde(default)]
    pub remarks: String,
    /// 标准件尺寸符合性状态（区分完全按标 / 改自标准 / 非标按图，驱动 BOM 与报价核定）
    #[serde(default)]
    pub standard_status: StandardConformance,
}

/// 整机 BOM 汇总结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomSummary {
    pub items: Vec<BomItem>,
    pub total_net_weight_kg: f64,
    pub carbon_steel_weight_kg: f64,
    pub stainless_steel_weight_kg: f64,
    pub clad_plate_weight_kg: f64,
    pub standard_parts_weight_kg: f64,
    pub carbon_outer_area_m2: f64,
    pub stainless_surface_area_m2: f64,
    /// 设备内表面积总计（m²，用于衬里/酸洗核算，对齐高惠手册第 14 页）
    #[serde(default)]
    pub total_lining_inner_area_m2: f64,
    /// 设备外表面积总计（m²，仅含壳体/封头/外附件油漆保温面积，不含换热管束及塔内件）
    #[serde(default)]
    pub total_paint_outer_area_m2: f64,
    /// 换热管束理论换热面积总计（m²，与设备外表面油漆面积独立分列）
    #[serde(default)]
    pub total_heat_transfer_area_m2: f64,
    /// 设备内容积总计（m³，用于 TSG 21 划类与水压试验核算）
    #[serde(default)]
    pub total_internal_volume_m3: f64,
    pub total_tubesheet_holes: u32,
    pub total_bolts: u32,
    pub warnings: Vec<String>,
    /// 企业基础数据与图纸/BOM 表头模板（$公司名称/$项目名称/$装置或单元名称/$合同号/$图纸编号/$版本）
    #[serde(default)]
    pub enterprise_header: Option<pv_model::EnterpriseProfile>,
    /// 与 `items` 一一对应的稳定 BOM 行 ID（第 2A 批新增；旧序列化缺省时按行序补齐）
    #[serde(default)]
    pub bom_line_ids: Vec<u64>,
}

/// 高惠风格：按材料牌号与物料类别聚合的采购汇总行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MaterialProcurementRow {
    pub category_label: String,
    pub material: String,
    pub sample_spec: String,
    pub total_quantity: u32,
    pub total_weight_kg: f64,
    pub weight_ratio_pct: f64,
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    pub is_standard_purchased: bool,
}

/// 高惠风格：按管口位号（N1/N2/M1...）聚合的管口成套明细组
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleGroupSummary {
    pub nozzle_tag: String,
    pub items: Vec<BomItem>,
    pub subtotal_weight_kg: f64,
    pub total_bolts: u32,
    pub extended_bolt_length_mm: Option<f64>,
}

impl BomSummary {
    /// 生成高惠风格「按材料汇总采购表」（按材料牌号 + 物料类别 + 采购属性聚合）
    ///
    /// 第 2A 批修复：临时工装/运输附件行不再混入分组统计；占比分母与整机净重
    /// 口径一致（剔除临时工装）。
    #[must_use]
    pub fn material_procurement_summary(&self) -> Vec<MaterialProcurementRow> {
        let mut map: std::collections::BTreeMap<(String, String, bool), MaterialProcurementRow> =
            std::collections::BTreeMap::new();
        for item in &self.items {
            if item.is_temporary_tooling() {
                continue;
            }
            let key = (
                item.material.clone(),
                item.category.label().to_string(),
                item.is_standard_purchased,
            );
            let entry = map.entry(key).or_insert_with(|| MaterialProcurementRow {
                category_label: item.category.label().to_string(),
                material: item.material.clone(),
                sample_spec: item.cutting_size.clone(),
                total_quantity: 0,
                total_weight_kg: 0.0,
                weight_ratio_pct: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                is_standard_purchased: item.is_standard_purchased,
            });
            entry.total_quantity = entry.total_quantity.saturating_add(item.quantity);
            entry.total_weight_kg += item.total_weight_kg;
            entry.outer_area_m2 += item.outer_area_m2;
            entry.inner_area_m2 += item.inner_area_m2;
        }
        let denom = self.net_weight_excluding_temp_tooling_kg().max(1e-6);
        let mut rows: Vec<MaterialProcurementRow> = map.into_values().collect();
        for r in &mut rows {
            r.weight_ratio_pct = (r.total_weight_kg / denom) * 100.0;
        }
        rows.sort_by(|a, b| b.total_weight_kg.total_cmp(&a.total_weight_kg));
        rows
    }

    /// 生成高惠风格「按管口位号分组明细表」（N1/N2/M1 接管 + 法兰 + 螺栓成套小计）
    #[must_use]
    pub fn nozzle_group_summary(&self) -> Vec<NozzleGroupSummary> {
        let mut order: Vec<String> = Vec::new();
        let mut groups: std::collections::HashMap<String, Vec<BomItem>> =
            std::collections::HashMap::new();
        for item in &self.items {
            if let Some(tag) = &item.nozzle_group {
                if !groups.contains_key(tag) {
                    order.push(tag.clone());
                }
                groups.entry(tag.clone()).or_default().push(item.clone());
            }
        }
        order
            .into_iter()
            .filter_map(|tag| {
                let list = groups.remove(&tag)?;
                let subtotal_weight_kg: f64 = list.iter().map(|i| i.total_weight_kg).sum();
                let total_bolts: u32 = list.iter().filter_map(|i| i.bolt_count).sum();
                let extended_bolt_length_mm = list
                    .iter()
                    .filter_map(|i| i.extended_bolt_length_mm)
                    .fold(None, |acc: Option<f64>, v| {
                        Some(acc.map_or(v, |a| a.max(v)))
                    });
                Some(NozzleGroupSummary {
                    nozzle_tag: tag,
                    items: list,
                    subtotal_weight_kg,
                    total_bolts,
                    extended_bolt_length_mm,
                })
            })
            .collect()
    }
}

/// 标准化 BOM 构建器
pub struct BomBuilder;
