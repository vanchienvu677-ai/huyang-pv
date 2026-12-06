//! L3 正交解耦 DTO：由 L4 `pv-engine` 组装并注入 `pv-export`
//!
//! 遵守 `xtask/src/main.rs` L3 同层禁止互相依赖红线：
//! `pv-export` 不依赖 `pv-fab-quote`，而是接收轻量只读 `ExportBomTable` 与 `ExportTechSummary`。

use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 单行零部件明细表（BOM）导出记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExportBomRow {
    /// 件号（对应图纸球标序号，从 1 开始）
    pub item_no: u32,
    /// 标准号或图号（如 `GB/T 25198-2023` / `HG/T 20592-2009`）
    pub standard_or_drawing: String,
    /// 零部件名称
    pub name: String,
    /// 规格/型号（如 `DN1200×12 L=3000` / `WN 200-16RF` / `M30`）
    #[serde(default)]
    pub spec: String,
    /// 数量
    pub quantity: u32,
    /// 材料牌号
    pub material: String,
    /// 单重（kg）
    pub unit_weight_kg: f64,
    /// 总重（kg）
    pub total_weight_kg: f64,
    /// 工艺备注（如 `热镀锌` / `甲供` / `II级锻件`；旧调用方未填 `spec` 时可暂存规格）
    pub remark: String,
    /// 是否属于管口/法兰/人手孔/紧固件等管口成套零件（用于主体与管口明细表分离）
    #[serde(default)]
    pub is_nozzle_part: bool,
    /// 所属管口代号（如 `N1` / `A` / `M1`，用于管口明细表按管口分组展示）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nozzle_tag: Option<String>,
    /// 来源 BOM 行 ID（pv-fab-quote 稳定行 ID；轻量重建行缺省为 `None`）。
    /// 2D 预览/DXF 气泡按 NodeId 与此字段精确反查件号，重名构件不再串泡。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<u64>,
}

impl ExportBomRow {
    /// 获取用于图面「规格」列的有效规格文本（优先 `spec`，为空时回退兼容旧 `remark`）
    #[must_use]
    pub fn effective_spec(&self) -> &str {
        let s = self.spec.trim();
        if !s.is_empty() { s } else { self.remark.trim() }
    }

    /// 获取用于图面「备注」列的有效备注文本（若 `spec` 为空且 `remark` 已被用作规格，则返回空避免重复）
    #[must_use]
    pub fn effective_remark(&self) -> &str {
        if self.spec.trim().is_empty() {
            ""
        } else {
            self.remark.trim()
        }
    }
}

/// 零部件明细表（BOM）只读输入容器
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExportBomTable {
    /// 明细行
    pub rows: Vec<ExportBomRow>,
    /// 整机金属净重（kg）
    pub total_weight_kg: f64,
}

impl ExportBomTable {
    /// 当未传入外部报价 BOM 时，直接从 `PvDocument` 与 `EvaluatedScene` 生成基础 BOM 表
    #[must_use]
    pub fn from_document_and_scene(doc: &PvDocument, scene: &EvaluatedScene) -> Self {
        let mut rows = Vec::new();
        let mut item_no = 1_u32;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let wt = scene
                    .props_by_id
                    .get(&mc.id)
                    .map(|p| p.weight_kg)
                    .unwrap_or(0.0);
                rows.push(ExportBomRow {
                    item_no,
                    standard_or_drawing: PvDocument::default_standard_for_main(&mc.kind),
                    name: mc.name.clone(),
                    spec: doc.main_component_spec_description(mc),
                    quantity: 1,
                    material: mc.material.clone(),
                    unit_weight_kg: wt,
                    total_weight_kg: wt,
                    remark: String::new(),
                    is_nozzle_part: false,
                    nozzle_tag: None,
                    node_id: Some(mc.id),
                });
                item_no += 1;

                for att in &mc.attachments {
                    let awt = scene
                        .props_by_id
                        .get(&att.id)
                        .map(|p| p.weight_kg)
                        .unwrap_or(0.0);
                    let is_nozzle_part = matches!(
                        att.kind,
                        AttachmentKind::Nozzle { .. }
                            | AttachmentKind::Handhole { .. }
                            | AttachmentKind::SightGlass { .. }
                            | AttachmentKind::LevelGauge { .. }
                            | AttachmentKind::DrainAndVentSet { .. }
                            | AttachmentKind::SafetyReliefDevice { .. }
                            | AttachmentKind::BreatherAndArrestor { .. }
                    );
                    rows.push(ExportBomRow {
                        item_no,
                        standard_or_drawing: PvDocument::default_standard_for_attachment(&att.kind),
                        name: att.name.clone(),
                        spec: att.kind.spec_description(),
                        quantity: 1,
                        material: att.material.clone(),
                        unit_weight_kg: awt,
                        total_weight_kg: awt,
                        remark: String::new(),
                        is_nozzle_part,
                        nozzle_tag: is_nozzle_part.then(|| att.name.clone()),
                        node_id: Some(att.id),
                    });
                    item_no += 1;
                }
            }
        }

        let total_weight_kg = rows.iter().map(|r| r.total_weight_kg).sum();
        Self {
            rows,
            total_weight_kg,
        }
    }

    /// 按「主体零件」与「管口成套零件」拆分为两张独立明细表（分别统计小计重量）
    #[must_use]
    pub fn split_main_and_nozzle(&self) -> (Self, Self) {
        let mut main_rows = Vec::new();
        let mut nozzle_rows = Vec::new();
        for row in &self.rows {
            if row.is_nozzle_part {
                nozzle_rows.push(row.clone());
            } else {
                main_rows.push(row.clone());
            }
        }
        let main_wt = main_rows.iter().map(|r| r.total_weight_kg).sum();
        let noz_wt = nozzle_rows.iter().map(|r| r.total_weight_kg).sum();
        (
            Self {
                rows: main_rows,
                total_weight_kg: main_wt,
            },
            Self {
                rows: nozzle_rows,
                total_weight_kg: noz_wt,
            },
        )
    }
}

/// 技术特性与法规摘要（用于 STEP 根节点属性树及 DXF 设计数据表 / 技术要求）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExportTechSummary {
    /// TSG 21 法定划类名称
    pub tsg21_category: String,
    /// 是否需要特检院法定监检
    pub requires_gov_inspection: bool,
    /// 耐压试验说明（如液压/气压试验压力）
    pub pressure_test_desc: String,
    /// 推荐无损检测比例说明（如 `20% RT` / `100% RT`）
    pub ndt_requirement: String,
    /// 附加技术要求条款（含湖阳特种防腐内衬红线条款）
    pub extra_tech_notes: Vec<String>,
}

/// 导出统计摘要
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExportStats {
    /// 导出的字节数
    pub byte_len: usize,
    /// STEP 实体数或 DXF 图元数
    pub entity_count: usize,
    /// STEP 复用的换热管实例数（DXF 时为 0）
    pub instanced_tube_count: usize,
    /// STEP 生成的换热管原型数（AssemblyInstanced 时通常为 1）
    pub tube_prototype_count: usize,
}

/// STEP / DXF 统一导出结果报告
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExportReport {
    /// 导出格式标识（如 `"STEP AP214"` / `"DXF AC1009 (R12)"`）
    pub format: String,
    /// 输出文件路径（仅内存导出时为 `None`）
    pub output_path: Option<String>,
    /// 统计信息
    pub stats: ExportStats,
    /// 非致命告警信息（如超限提醒、编码降级提示）
    pub warnings: Vec<String>,
}
