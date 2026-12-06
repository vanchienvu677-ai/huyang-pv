//! Rev 设计变更对比单数据结构定义（第 4D-1 批）

use crate::bom_workbook::{ExcelBomLine, ExcelQuoteColumns};
use crate::dxf::ShellWeldSeamEntry;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 设备主参数摘要条目（如「筒体壁厚 = 10 mm」）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RevParam {
    /// 参数名（如 `筒体壁厚` / `设计压力`）
    #[serde(default)]
    pub label: String,
    /// 参数值（统一字符串口径，便于逐字段对比）
    #[serde(default)]
    pub value: String,
}

/// 方案快照（Rev 版次级设计状态：主参数 + BOM + 焊缝 + 报价摘要）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRevisionSnapshot {
    /// 版次号（如 `Rev 0` / `Rev A` / `Rev B`）
    #[serde(default)]
    pub rev: String,
    /// 快照时间戳（RFC 3339 或任意可读格式）
    #[serde(default)]
    pub timestamp: String,
    /// 设备位号
    #[serde(default)]
    pub equipment_tag: String,
    /// 设备名称
    #[serde(default)]
    pub equipment_name: String,
    /// 设备主参数摘要（有序；按 label 对齐比较）
    #[serde(default)]
    pub params: Vec<RevParam>,
    /// 规范化 BOM 行（以稳定 `BomLineId` / `NodeId` 对齐）
    #[serde(default)]
    pub bom_lines: Vec<ExcelBomLine>,
    /// 筒体环纵焊缝清单（受影响焊缝对比真源，按 `seam_code` 对齐）
    #[serde(default)]
    pub weld_seams: Vec<ShellWeldSeamEntry>,
    /// 报价汇总摘要（14 列口径；无报价数据时为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<ExcelQuoteColumns>,
}

/// 变更类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ChangeKind {
    /// 新增行（目标版有、基准版无）
    Added,
    /// 删除行（基准版有、目标版无）
    Removed,
    /// 修改行（字段级有差异）
    Modified,
    /// 未变化行
    Unchanged,
}

impl ChangeKind {
    /// 中文展示名
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Added => "新增",
            Self::Removed => "删除",
            Self::Modified => "修改",
            Self::Unchanged => "未变",
        }
    }
}

/// 字段级变更（字段名 + 基准值 + 目标值）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FieldChange {
    /// 字段名（如 `材质` / `净重(kg)`）
    pub field: String,
    /// 基准值（删除行为 `—`）
    pub base: String,
    /// 目标值（新增行为 `—`）
    pub target: String,
}

/// 主参数变化条目（值为 `None` 表示该侧无此参数）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ParamChange {
    /// 参数名
    pub label: String,
    /// 基准值
    pub base: Option<String>,
    /// 目标值
    pub target: Option<String>,
}

/// 受影响构件条目（按 `NodeId` 聚合同构件的增删改 BOM 行）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AffectedComponent {
    /// 构件节点 ID
    pub node_id: u64,
    /// 构件代表名称（优先取主/首条变更行名称）
    pub name: String,
    /// 构件级变更类别（全部新增→Added；全部删除→Removed；其余→Modified）
    pub kind: ChangeKind,
    /// 关联发生变更的 BOM 行 ID 列表
    pub changed_line_ids: Vec<u64>,
    /// 构件总净重差（kg，目标 − 基准）
    pub delta_net_weight_kg: f64,
}

/// 单条 BOM 行变更（按 `BomLineId` / `NodeId` 对齐后的结果）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomLineChange {
    /// 稳定 BOM 行 ID
    pub line_id: u64,
    /// 来源节点 ID
    pub node_id: u64,
    /// 变更类别
    pub kind: ChangeKind,
    /// 基准版件号（删除行有值，新增行为 `None`）
    pub item_no_base: Option<u32>,
    /// 目标版件号（新增行有值，删除行为 `None`）
    pub item_no_target: Option<u32>,
    /// 行名称（取存在侧；两侧同名）
    pub name: String,
    /// 字段级变更明细（仅 Modified 非空）
    pub field_changes: Vec<FieldChange>,
    /// 基准行净重（kg）
    pub base_total_weight_kg: Option<f64>,
    /// 目标行净重（kg）
    pub target_total_weight_kg: Option<f64>,
    /// 单行净重差（kg，目标 − 基准；新增为正值、删除为负值）
    pub delta_net_weight_kg: f64,
    /// 基准行投料重（kg）
    pub base_blank_weight_kg: Option<f64>,
    /// 目标行投料重（kg）
    pub target_blank_weight_kg: Option<f64>,
    /// 单行投料重差（kg，目标 − 基准；缺侧按 0 计）
    pub delta_blank_weight_kg: f64,
}

/// 受影响焊缝条目（按 `seam_code` 对齐；仅收录发生变化的焊缝）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldChange {
    /// 焊缝编号（如 `A1` / `B2`）
    pub seam_code: String,
    /// 变更类别
    pub kind: ChangeKind,
    /// 字段级变更明细
    pub field_changes: Vec<FieldChange>,
}

/// 受影响下料单条目（下料尺寸/投料重/数量/净长/材质发生变化的 BOM 行派生）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CuttingImpact {
    /// 稳定 BOM 行 ID
    pub line_id: u64,
    /// 行名称
    pub name: String,
    /// 变更类别
    pub kind: ChangeKind,
    /// 基准下料尺寸（新增行为 `—`）
    pub base_cutting_size: String,
    /// 目标下料尺寸（删除行为 `—`）
    pub target_cutting_size: String,
    /// 投料重差（kg，目标 − 基准；缺侧按 0 计）
    pub delta_blank_weight_kg: f64,
}

/// 报价分项变化条目（单列金额）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuoteItemChange {
    /// 费用项名称（如 `第 1 列 主材费`）
    pub label: String,
    /// 基准金额（元）
    pub base: f64,
    /// 目标金额（元）
    pub target: f64,
    /// 变化额（元，目标 − 基准）
    pub delta: f64,
}

/// 报价差异汇总（14 列分项 + 总价差与变动率）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuoteChangeReport {
    /// 分项费用变化（第 1~14 列 + 不含税总价 + 税额）
    pub items: Vec<QuoteItemChange>,
    /// 基准含税总报价（元）
    pub base_tax_included: f64,
    /// 目标含税总报价（元）
    pub target_tax_included: f64,
    /// 含税总价差（元，目标 − 基准）
    pub delta_tax_included: f64,
    /// 不含税总价差（元，目标 − 基准）
    pub delta_tax_excluded: f64,
    /// 含税总价变动率（%，基准为 0 时为 `None`）
    pub change_rate_pct: Option<f64>,
}

/// BOM 变更汇总统计
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomChangeSummary {
    /// 新增行数
    pub added_count: usize,
    /// 删除行数
    pub removed_count: usize,
    /// 修改行数
    pub modified_count: usize,
    /// 未变化行数
    pub unchanged_count: usize,
    /// 总净重差（kg，目标 − 基准）
    pub delta_net_weight_kg: f64,
    /// 总投料重差（kg，目标 − 基准）
    pub delta_blank_weight_kg: f64,
    /// 基准全量净重（kg）
    pub base_net_weight_kg: f64,
    /// 目标全量净重（kg）
    pub target_net_weight_kg: f64,
}

/// Rev 设计变更对比报告（`diff_revisions` 输出）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RevisionChangeReport {
    /// 基准版次号
    pub base_rev: String,
    /// 目标版次号
    pub target_rev: String,
    /// 基准快照时间戳
    pub base_timestamp: String,
    /// 目标快照时间戳
    pub target_timestamp: String,
    /// 设备位号
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 主参数变化
    pub param_changes: Vec<ParamChange>,
    /// 受影响构件清单（按 `NodeId` 聚合所有发生增/删/改的构件）
    pub affected_components: Vec<AffectedComponent>,
    /// BOM 行变更（含未变化行；按类别分组有序）
    pub bom_changes: Vec<BomLineChange>,
    /// BOM 变更汇总统计
    pub bom_summary: BomChangeSummary,
    /// 受影响焊缝（仅变化项）
    pub weld_changes: Vec<WeldChange>,
    /// 受影响下料单条目
    pub cutting_changes: Vec<CuttingImpact>,
    /// 报价差异（任一侧缺报价数据时为 `None`）
    pub quote_changes: Option<QuoteChangeReport>,
}
