//! SEC-27：SW6-2011 力学计算数据对齐与互通
//!
//! # 为什么必须做
//!
//! 特检院（SEI）监检会审时**只认可全国化工设备设计技术中心站 SW6 软件**出具的受压元件
//! 力学计算书。自研计算书若无与 SW6 对齐的比对机制，极易被直接否决拒签。
//!
//! # 本模块提供的三段能力
//!
//! 1. [`export_sw6_transfer`] —— 把 `PvDocument` + 自研强度报告导出为 SW6-2011
//!    **结构化 JSON 中转文件**（几何尺寸、设计条件、材料物性）；
//! 2. [`parse_sw6_calc_result`] —— 回读 SW6 计算书输出（JSON），得到可比对的结构化结果；
//! 3. [`build_cross_check_sheet`] —— 逐字段比对「CAD 技术特性表」与「SW6 计算书」，
//!    自动生成一致性核对单（Cross-check Sheet）。
//!
//! # 为什么中转格式选 JSON
//!
//! * SW6-2011 在不同设计院存在补丁版本差异，其私有二进制内存布局不可依赖；
//! * JSON schema 可**版本化**（见 [`SW6_TRANSFER_SCHEMA`），便于逐字段 diff 与回归；
//! * Rust 侧 `serde_json` 已是既有依赖，零新增供应链面；
//! * 天然适配本工作区的并发编辑场景——不引入 `Cargo.toml` / `Cargo.lock` 变动。
//!
//! # 关于"零误差对齐"
//!
//! SEC-27 要求技术特性表六大参数与 SW6 计算书"零笔误对齐（误差为 0）"。
//! 实现上按**工程精度**逐字段设容差（厚度 0.01mm、压力 0.001MPa）——
//! 这正好覆盖 SW6 的输出舍入位宽，可捕获任何转录笔误（如 12.0 ↔ 21.0），
//! 同时不会因二进制浮点末位差异（1e-9 级）误报。容差集中于
//! [`FIELD_TOLERANCES`] 一张表，可被独立审计。

use crate::strength_report::{ComponentStrengthCheck, StrengthCalcReport};
use pv_model::PvDocument;
use serde::{Deserialize, Serialize};

/// SW6 中转文件 schema 标识（语义化版本，破坏性变更时升主版本号）。
pub const SW6_TRANSFER_SCHEMA: &str = "huyang-pv/sw6-transfer@1.0";

/// SW6 计算书回读文件 schema 标识。
pub const SW6_CALC_RESULT_SCHEMA: &str = "huyang-pv/sw6-calc-result@1.0";

/// SEC-27：逐字段比对的工程容差。
///
/// 取值依据：SW6-2011 计算书报表的输出位宽——厚度类到 0.01mm、
/// 压力类到 0.001MPa。容差等于该位宽，故可捕获一切**转录笔误**，
/// 又不会因浮点末位差异误报。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldTolerance {
    /// 字段标识（与 [`CrossCheckRow::field`] 一致）
    pub field: &'static str,
    /// 单位
    pub unit: &'static str,
    /// 允许的最大绝对偏差
    pub tolerance: f64,
}

/// SEC-27：六大核心力学参数的比对容差表（单一事实来源，便于审计）。
pub const FIELD_TOLERANCES: &[FieldTolerance] = &[
    FieldTolerance {
        field: "calculated_thickness_mm",
        unit: "mm",
        tolerance: 0.01,
    },
    FieldTolerance {
        field: "design_thickness_mm",
        unit: "mm",
        tolerance: 0.01,
    },
    FieldTolerance {
        field: "effective_thickness_mm",
        unit: "mm",
        tolerance: 0.01,
    },
    FieldTolerance {
        field: "nominal_thickness_mm",
        unit: "mm",
        tolerance: 0.01,
    },
    FieldTolerance {
        field: "mawp_mpa",
        unit: "MPa",
        tolerance: 0.001,
    },
    FieldTolerance {
        field: "hydro_test_mpa",
        unit: "MPa",
        tolerance: 0.001,
    },
];

/// 取某字段的容差；未登记字段退化为 1e-6（等价于要求精确相等）。
#[must_use]
pub fn tolerance_for(field: &str) -> f64 {
    FIELD_TOLERANCES
        .iter()
        .find(|t| t.field == field)
        .map_or(1e-6, |t| t.tolerance)
}

// ---------------------------------------------------------------------------
// 1. 导出：模型 → SW6 中转文件
// ---------------------------------------------------------------------------

/// SW6 中转文件：设备头部信息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6EquipmentHeader {
    /// 设备位号
    pub tag: String,
    /// 设备名称
    pub name: String,
    /// TSG 21-2016 划类
    pub tsg21_category: String,
    /// 是否需要特检院法定监检
    pub requires_gov_inspection: bool,
    /// 设计规范（含年号）
    pub design_code: String,
}

/// SW6 中转文件：设计条件。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sw6DesignConditions {
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 技术特性表真实工作压力（MPa）；缺失时保留 None，由划类入口标记 TBD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_pressure_mpa: Option<f64>,
    /// 技术特性表介质相态；缺失时保留 None，不以固定气相代替
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medium_phase: Option<pv_model::TechSpecMediumPhase>,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 腐蚀裕量 C2（mm）
    pub corrosion_allowance_mm: f64,
    /// 焊接接头系数 φ
    pub weld_joint_efficiency: f64,
}

/// SW6 中转文件：单个受压主构件输入。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6ComponentInput {
    /// 构件名称（与自研强度报告一致，作为回读时的匹配键）
    pub name: String,
    /// 构件类型（圆筒 / 封头 / 锥壳 …）
    pub component_type: String,
    /// 材料牌号
    pub material: String,
    /// 材料标准完整引用
    pub material_standard: String,
    /// 计算直径（mm）
    pub calc_diameter_mm: f64,
    /// 模型名义壁厚 δn（mm）
    pub nominal_thickness_mm: f64,
    /// 设计温度下许用应力 [σ]^t（MPa）
    pub allowable_stress_mpa: f64,
    /// 焊接接头系数 φ
    pub joint_efficiency: f64,
}

/// SW6 中转文件：单个开孔补强输入。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6NozzleInput {
    /// 管口位号
    pub tag: String,
    /// 所在母壳体名称
    pub parent_name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 接管名义壁厚（mm）
    pub nozzle_wall_mm: f64,
    /// 是否配置补强圈
    pub has_repad: bool,
}

/// SW6-2011 结构化数据中转文件（JSON）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6TransferDocument {
    /// schema 标识，须等于 [`SW6_TRANSFER_SCHEMA`]
    pub schema: String,
    /// 生成器标识（如 `huyang-pv 2.1.0`）
    pub generator: String,
    /// 设备头部
    pub equipment: Sw6EquipmentHeader,
    /// 设计条件
    pub design_conditions: Sw6DesignConditions,
    /// 受压主构件输入列表
    pub components: Vec<Sw6ComponentInput>,
    /// 开孔补强输入列表
    pub nozzles: Vec<Sw6NozzleInput>,
    /// 可选塔式容器风载/抗震/裙座/基础环校核数据（NB/T 47041-2014）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tower_wind: Option<crate::tower_wind::TowerWindSeismicResult>,
}

/// 从 `PvDocument` + 自研强度报告导出 SW6 中转文件。
///
/// 构件事先已由 `StrengthReportEngine::evaluate` 逐件校核，此处按**同名匹配**
/// 取其材料/许用应力等物性，避免二次查表造成口径漂移。
#[must_use]
pub fn export_sw6_transfer(doc: &PvDocument, report: &StrengthCalcReport) -> Sw6TransferDocument {
    let components = report
        .components
        .iter()
        .map(|c| Sw6ComponentInput {
            name: c.name.clone(),
            component_type: c.component_type.clone(),
            material: c.material.clone(),
            material_standard: c.material_standard.clone(),
            calc_diameter_mm: c.calc_diameter_mm,
            nominal_thickness_mm: c.nominal_thickness_mm,
            allowable_stress_mpa: c.allowable_stress_mpa,
            joint_efficiency: c.joint_efficiency,
        })
        .collect();

    let nozzles = report
        .nozzle_checks
        .iter()
        .map(|n| Sw6NozzleInput {
            tag: n.nozzle_tag.clone(),
            parent_name: n.parent_name.clone(),
            dn_mm: n.dn_mm,
            nozzle_wall_mm: n.nozzle_wall_mm,
            has_repad: n.has_repad,
        })
        .collect();

    Sw6TransferDocument {
        schema: SW6_TRANSFER_SCHEMA.to_string(),
        generator: format!("huyang-pv {}", env!("CARGO_PKG_VERSION")),
        equipment: Sw6EquipmentHeader {
            tag: report.equipment_tag.clone(),
            name: report.equipment_name.clone(),
            tsg21_category: report.tsg21.category_name.clone(),
            requires_gov_inspection: report.tsg21.requires_gov_inspection,
            design_code: report.design_code.clone(),
        },
        design_conditions: Sw6DesignConditions {
            design_pressure_mpa: report.design_pressure_mpa,
            working_pressure_mpa: doc.meta.working_pressure_mpa(),
            medium_phase: doc.meta.medium_phase(),
            design_temp_c: report.design_temp_c,
            corrosion_allowance_mm: report.corrosion_allowance_mm,
            weld_joint_efficiency: report.weld_joint_efficiency,
        },
        components,
        nozzles,
        tower_wind: report.tower_wind.clone(),
    }
    .with_document_tag(doc)
}

impl Sw6TransferDocument {
    /// 用文档标题补齐设备名称（强度报告未填时回退到文档标题）。
    fn with_document_tag(mut self, doc: &PvDocument) -> Self {
        if self.equipment.name.trim().is_empty() {
            self.equipment.name = doc.title.clone();
        }
        if self.equipment.tag.trim().is_empty() {
            self.equipment.tag = doc.meta.equipment_tag.clone();
        }
        self
    }

    /// 序列化为 JSON 文本（紧凑格式，便于入库与 diff）。
    ///
    /// # 错误
    ///
    /// 仅在结构无法序列化时返回错误（正常不会发生）。
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("SW6 中转文件序列化失败: {e}"))
    }

    /// 从 JSON 文本解析，并校验 schema 版本。
    ///
    /// # 错误
    ///
    /// * JSON 语法错误；
    /// * `schema` 字段与 [`SW6_TRANSFER_SCHEMA`] 不一致（版本不匹配）。
    pub fn from_json(text: &str) -> Result<Self, String> {
        let doc: Self =
            serde_json::from_str(text).map_err(|e| format!("SW6 中转文件解析失败: {e}"))?;
        doc.validate_schema()?;
        Ok(doc)
    }

    /// 校验 schema 版本，防止用错版本的文件做比对。
    pub fn validate_schema(&self) -> Result<(), String> {
        if self.schema != SW6_TRANSFER_SCHEMA {
            return Err(format!(
                "SW6 中转文件 schema 不匹配：期望 {SW6_TRANSFER_SCHEMA}，实际 {}",
                self.schema
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 2. 回读：SW6 计算书输出
// ---------------------------------------------------------------------------

/// SW6 计算书输出：单个构件的力学结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6ComponentResult {
    /// 构件名称（匹配键，须与中转文件一致）
    pub name: String,
    /// 计算厚度 δ（mm）
    pub calculated_thickness_mm: f64,
    /// 设计厚度 δd = δ + C2（mm）
    pub design_thickness_mm: f64,
    /// 有效厚度 δe = δn − C1 − C2（mm）
    pub effective_thickness_mm: f64,
    /// 名义厚度 δn（mm）
    pub nominal_thickness_mm: f64,
    /// 最大允许工作压力 MAWP（MPa）
    pub mawp_mpa: f64,
    /// 液压试验压力（MPa）
    pub hydro_test_mpa: f64,
}

/// SW6-2011 计算书回读结果（JSON）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sw6CalcResult {
    /// schema 标识，须等于 [`SW6_CALC_RESULT_SCHEMA`]
    pub schema: String,
    /// 设备位号
    pub equipment_tag: String,
    /// SW6 软件版本标识
    pub sw6_version: String,
    /// 逐构件力学结果
    pub components: Vec<Sw6ComponentResult>,
}

impl Sw6CalcResult {
    /// 从 JSON 文本解析 SW6 计算书输出，并校验 schema 版本。
    ///
    /// # 错误
    ///
    /// * JSON 语法错误；
    /// * `schema` 不匹配；
    /// * `components` 为空（空计算书无可比对内容）。
    pub fn from_json(text: &str) -> Result<Self, String> {
        let res: Self =
            serde_json::from_str(text).map_err(|e| format!("SW6 计算书解析失败: {e}"))?;
        if res.schema != SW6_CALC_RESULT_SCHEMA {
            return Err(format!(
                "SW6 计算书 schema 不匹配：期望 {SW6_CALC_RESULT_SCHEMA}，实际 {}",
                res.schema
            ));
        }
        if res.components.is_empty() {
            return Err("SW6 计算书未包含任何构件结果，无可比对内容".to_string());
        }
        Ok(res)
    }

    /// 按构件名查找结果。
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Sw6ComponentResult> {
        self.components
            .iter()
            .find(|c| c.name.trim().eq_ignore_ascii_case(name.trim()))
    }
}

// ---------------------------------------------------------------------------
// 3. 核对单
// ---------------------------------------------------------------------------

/// SEC-27：核对单单行（一个构件的某一个字段）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossCheckRow {
    /// 构件名称
    pub component: String,
    /// 字段标识（与 [`FIELD_TOLERANCES`] 的 `field` 一致）
    ///
    /// 用 `String` 而非 `&'static str`：后者与 `Deserialize` 的 `'de` 生命周期冲突，
    /// 会使 `CrossCheckSheet` 无法派生反序列化（失去"从 JSON 读回核对单"的能力）。
    pub field: String,
    /// 单位
    pub unit: String,
    /// CAD 技术特性表 / 自研计算书取值
    pub cad_value: f64,
    /// SW6 计算书取值
    pub sw6_value: f64,
    /// 绝对偏差 `|cad − sw6|`
    pub delta: f64,
    /// 采用的容差
    pub tolerance: f64,
    /// 是否对齐（`delta <= tolerance`）
    pub aligned: bool,
}

/// SEC-27：CAD ↔ SW6 一致性核对单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossCheckSheet {
    /// 设备位号
    pub equipment_tag: String,
    /// 逐字段比对行
    pub rows: Vec<CrossCheckRow>,
    /// SW6 计算书中存在、但自研报告缺失的构件（需人工确认）
    pub missing_in_cad: Vec<String>,
    /// 自研报告中存在、但 SW6 计算书缺失的构件（需人工确认）
    pub missing_in_sw6: Vec<String>,
    /// 是否全部对齐（无偏差超限、无缺失构件）
    pub all_aligned: bool,
}

impl CrossCheckSheet {
    /// 生成可直接写入图样/计算书附件的人类可读核对单文本。
    #[must_use]
    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        let _ = writeln!(s, "SW6-2011 计算书与 CAD 技术特性表一致性核对单");
        let _ = writeln!(s, "设备位号：{}", self.equipment_tag);
        let _ = writeln!(
            s,
            "结论：{}",
            if self.all_aligned {
                "全部对齐，可通过特检院图审"
            } else {
                "存在不一致项，禁止签发图纸"
            }
        );
        let _ = writeln!(s, "{:-<78}", "");
        let _ = writeln!(
            s,
            "{:<16} {:<24} {:>12} {:>12} {:>10} {:>8}",
            "构件", "字段", "CAD", "SW6", "偏差", "判定"
        );
        for r in &self.rows {
            let _ = writeln!(
                s,
                "{:<16} {:<24} {:>12.4} {:>12.4} {:>10.4} {:>8}",
                r.component,
                r.field,
                r.cad_value,
                r.sw6_value,
                r.delta,
                if r.aligned { "OK" } else { "不一致" }
            );
        }
        if !self.missing_in_cad.is_empty() {
            let _ = writeln!(
                s,
                "\nSW6 有而 CAD 缺失的构件：{}",
                self.missing_in_cad.join("、")
            );
        }
        if !self.missing_in_sw6.is_empty() {
            let _ = writeln!(
                s,
                "CAD 有而 SW6 缺失的构件：{}",
                self.missing_in_sw6.join("、")
            );
        }
        s
    }
}

/// SEC-27：逐字段比对自研强度报告与 SW6 计算书，生成核对单。
///
/// # 比对范围
///
/// 六大核心力学参数（见 [`FIELD_TOLERANCES`]）：
/// 计算厚度、设计厚度、有效厚度、名义厚度、MAWP、液压试验压力。
/// 其中液压试验压力为**整机级**参数，取自报告的 `pressure_test.hydraulic_bottom_mpa`，
/// 按同一值参与每个构件的行比对（SW6 计算书通常逐构件复列该值）。
///
/// # 匹配规则
///
/// 按构件名大小写不敏感匹配。任一侧独有的构件分别记入
/// `missing_in_sw6` / `missing_in_cad`，并**直接判为未对齐**——
/// 构件集不一致本身就是图审致命不符合项。
#[must_use]
pub fn build_cross_check_sheet(
    report: &StrengthCalcReport,
    sw6: &Sw6CalcResult,
) -> CrossCheckSheet {
    let mut rows = Vec::new();
    let mut missing_in_sw6 = Vec::new();
    let mut missing_in_cad = Vec::new();

    let hydro_bottom = report.pressure_test.hydraulic_bottom_mpa;

    for cad in &report.components {
        let Some(sw) = sw6.find(&cad.name) else {
            missing_in_sw6.push(cad.name.clone());
            continue;
        };
        let pairs: [(&'static str, f64, f64); 6] = [
            (
                "calculated_thickness_mm",
                cad.calculated_thickness_mm,
                sw.calculated_thickness_mm,
            ),
            (
                "design_thickness_mm",
                cad.design_thickness_mm,
                sw.design_thickness_mm,
            ),
            (
                "effective_thickness_mm",
                cad.effective_thickness_mm,
                sw.effective_thickness_mm,
            ),
            (
                "nominal_thickness_mm",
                cad.nominal_thickness_mm,
                sw.nominal_thickness_mm,
            ),
            ("mawp_mpa", cad.mawp_mpa, sw.mawp_mpa),
            ("hydro_test_mpa", hydro_bottom, sw.hydro_test_mpa),
        ];
        for (field, cad_v, sw6_v) in pairs {
            let tol = tolerance_for(field);
            let delta = (cad_v - sw6_v).abs();
            rows.push(CrossCheckRow {
                component: cad.name.clone(),
                field: field.to_string(),
                unit: FIELD_TOLERANCES
                    .iter()
                    .find(|t| t.field == field)
                    .map_or_else(String::new, |t| t.unit.to_string()),
                cad_value: cad_v,
                sw6_value: sw6_v,
                delta,
                tolerance: tol,
                aligned: delta <= tol,
            });
        }
    }

    for sw in &sw6.components {
        if !report
            .components
            .iter()
            .any(|c| c.name.trim().eq_ignore_ascii_case(sw.name.trim()))
        {
            missing_in_cad.push(sw.name.clone());
        }
    }

    let all_aligned =
        rows.iter().all(|r| r.aligned) && missing_in_cad.is_empty() && missing_in_sw6.is_empty();

    CrossCheckSheet {
        equipment_tag: report.equipment_tag.clone(),
        rows,
        missing_in_cad,
        missing_in_sw6,
        all_aligned,
    }
}

/// SEC-27：便捷入口——从 JSON 文本构造 SW6 计算书并生成核对单。
///
/// # 错误
///
/// 解析失败时原样返回错误信息（含 schema 不匹配等原因）。
pub fn cross_check_from_json(
    report: &StrengthCalcReport,
    sw6_json: &str,
) -> Result<CrossCheckSheet, String> {
    let sw6 = Sw6CalcResult::from_json(sw6_json)?;
    Ok(build_cross_check_sheet(report, &sw6))
}

/// 供测试与上层复用：把单个自研构件结果映射为 SW6 侧结果（同值）。
///
/// 用于构造"完全对齐"的对照样例，避免测试手抄数值。
#[must_use]
pub fn mirror_as_sw6(c: &ComponentStrengthCheck, hydro_test_mpa: f64) -> Sw6ComponentResult {
    Sw6ComponentResult {
        name: c.name.clone(),
        calculated_thickness_mm: c.calculated_thickness_mm,
        design_thickness_mm: c.design_thickness_mm,
        effective_thickness_mm: c.effective_thickness_mm,
        nominal_thickness_mm: c.nominal_thickness_mm,
        mawp_mpa: c.mawp_mpa,
        hydro_test_mpa,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compliance::MediumHazardGroup;
    use crate::strength_report::StrengthReportEngine;
    use pv_model::presets;

    fn sample_report() -> StrengthCalcReport {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false)
    }

    /// 往返一致性：导出 → JSON → 解析 → 结构完全相同。
    #[test]
    fn sw6_transfer_json_round_trips() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let report = sample_report();
        let transfer = export_sw6_transfer(&doc, &report);
        assert_eq!(transfer.schema, SW6_TRANSFER_SCHEMA);
        assert!(!transfer.components.is_empty(), "V1101 应有受压构件");

        let json = transfer.to_json();
        assert!(json.is_ok(), "应可序列化");
        let json = json.unwrap_or_default();
        let back = Sw6TransferDocument::from_json(&json);
        assert!(back.is_ok(), "应可解析");
        if let Ok(back) = back {
            assert_eq!(transfer, back, "JSON 往返必须无损");
        }
    }

    /// schema 版本不匹配必须拒绝（防止用错版本文件做比对）。
    #[test]
    fn sw6_transfer_rejects_schema_mismatch() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let report = sample_report();
        let mut transfer = export_sw6_transfer(&doc, &report);
        transfer.schema = "huyang-pv/sw6-transfer@0.9".to_string();
        let json = transfer.to_json();
        assert!(json.is_ok(), "序列化");
        let json = json.unwrap_or_default();
        let parsed = Sw6TransferDocument::from_json(&json);
        assert!(parsed.is_err(), "应拒绝旧版本 schema");
        let err = parsed.err().unwrap_or_default();
        assert!(err.contains("schema 不匹配"), "错误信息应说明原因：{err}");
    }

    /// 非法 JSON 必须给出可读错误而非 panic。
    #[test]
    fn sw6_calc_result_rejects_malformed_json() {
        let parsed = Sw6CalcResult::from_json("{ not json");
        assert!(parsed.is_err(), "应拒绝");
        let err = parsed.err().unwrap_or_default();
        assert!(err.contains("解析失败"), "错误信息应可读：{err}");
    }

    /// 空构件列表的 SW6 计算书必须拒绝（无可比对内容）。
    #[test]
    fn sw6_calc_result_rejects_empty_components() {
        let json = format!(
            r#"{{"schema":"{SW6_CALC_RESULT_SCHEMA}","equipment_tag":"V-1101","sw6_version":"2011","components":[]}}"#
        );
        let parsed = Sw6CalcResult::from_json(&json);
        assert!(parsed.is_err(), "应拒绝空计算书");
        let err = parsed.err().unwrap_or_default();
        assert!(err.contains("未包含任何构件"), "错误信息应说明原因：{err}");
    }

    /// 完全对齐：同值镜像应全部 OK。
    #[test]
    fn cross_check_identical_values_all_aligned() {
        let report = sample_report();
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };
        let sheet = build_cross_check_sheet(&report, &sw6);
        assert!(sheet.all_aligned, "同值镜像应全部对齐：{}", sheet.to_text());
        assert_eq!(
            sheet.rows.len(),
            report.components.len() * 6,
            "每构件 6 个字段"
        );
        assert!(sheet.missing_in_cad.is_empty() && sheet.missing_in_sw6.is_empty());
        assert!(sheet.to_text().contains("全部对齐"));
    }

    /// 浮点末位差异（1e-9 级）不得误报——容差按工程精度而非精确相等。
    #[test]
    fn cross_check_tolerates_floating_point_tail_noise() {
        let report = sample_report();
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let mut sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };
        // 给每个构件的计算厚度加 1e-9（二进制浮点末位噪声）
        for c in &mut sw6.components {
            c.calculated_thickness_mm += 1e-9;
        }
        let sheet = build_cross_check_sheet(&report, &sw6);
        assert!(sheet.all_aligned, "1e-9 级噪声不应判为不一致");
    }

    /// 转录笔误必须被捕获（12.0 ↔ 21.0 量级）。
    #[test]
    fn cross_check_catches_transcription_typo() {
        let report = sample_report();
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let mut sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };
        // 把第一个构件的名义厚度改掉 3mm（典型的手工转录笔误）
        sw6.components[0].nominal_thickness_mm += 3.0;
        let sheet = build_cross_check_sheet(&report, &sw6);
        assert!(!sheet.all_aligned, "3mm 笔误必须判为不一致");
        let bad = sheet.rows.iter().find(|r| !r.aligned);
        assert!(bad.is_some(), "应有一行不一致");
        if let Some(bad) = bad {
            assert_eq!(bad.field, "nominal_thickness_mm");
            assert!((bad.delta - 3.0).abs() < 1e-9);
        }
        assert!(sheet.to_text().contains("禁止签发图纸"));
    }

    /// 构件集不一致必须判为未对齐（图审致命项）。
    #[test]
    fn cross_check_flags_component_set_mismatch() {
        let report = sample_report();
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let mut sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };
        // SW6 多算了一个 CAD 里没有的构件
        sw6.components.push(Sw6ComponentResult {
            name: "幽灵筒节".to_string(),
            calculated_thickness_mm: 10.0,
            design_thickness_mm: 12.0,
            effective_thickness_mm: 10.0,
            nominal_thickness_mm: 12.0,
            mawp_mpa: 1.0,
            hydro_test_mpa: hydro,
        });
        let sheet = build_cross_check_sheet(&report, &sw6);
        assert!(!sheet.all_aligned);
        assert_eq!(sheet.missing_in_cad, vec!["幽灵筒节".to_string()]);
        assert!(sheet.to_text().contains("幽灵筒节"));
    }

    /// 便捷入口：从 JSON 文本直接生成核对单。
    #[test]
    fn cross_check_from_json_convenience_entry() {
        let report = sample_report();
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };
        let json = serde_json::to_string(&sw6);
        assert!(json.is_ok(), "序列化");
        let json = json.unwrap_or_default();
        let sheet = cross_check_from_json(&report, &json);
        assert!(sheet.is_ok(), "应生成核对单");
        if let Ok(sheet) = sheet {
            assert!(sheet.all_aligned);
        }

        // 错误 schema 应原样报错
        let bad = json.replace(SW6_CALC_RESULT_SCHEMA, "wrong/schema@9");
        let bad_sheet = cross_check_from_json(&report, &bad);
        assert!(bad_sheet.is_err(), "应拒绝");
        let err = bad_sheet.err().unwrap_or_default();
        assert!(err.contains("schema 不匹配"));
    }

    /// 容差表必须覆盖全部六大字段，且容差为正有限数。
    #[test]
    fn field_tolerance_table_is_complete_and_sane() {
        let fields = [
            "calculated_thickness_mm",
            "design_thickness_mm",
            "effective_thickness_mm",
            "nominal_thickness_mm",
            "mawp_mpa",
            "hydro_test_mpa",
        ];
        for f in fields {
            let tol = tolerance_for(f);
            assert!(
                tol > 0.0 && tol.is_finite(),
                "字段 {f} 容差应正有限，实际 {tol}"
            );
        }
        // 厚度容差应大于压力容差（SW6 输出位宽不同）
        assert!(tolerance_for("nominal_thickness_mm") > tolerance_for("mawp_mpa"));
        // 未登记字段退化为近似精确相等
        assert!(tolerance_for("不存在的字段") < 1e-5);
    }

    /// 中转文件必须携带设计条件与物性，缺一项即失去互通意义。
    #[test]
    fn transfer_document_carries_conditions_and_material_props() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.set_working_pressure_mpa(Some(0.05));
        doc.meta
            .set_medium_phase(Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas));
        let report = sample_report();
        let t = export_sw6_transfer(&doc, &report);
        assert_eq!(t.design_conditions.working_pressure_mpa, Some(0.05));
        assert_eq!(
            t.design_conditions.medium_phase,
            Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas)
        );
        assert!(t.design_conditions.design_pressure_mpa >= 0.0);
        assert!(t.design_conditions.weld_joint_efficiency > 0.0);
        assert!(
            t.components.iter().all(|c| c.allowable_stress_mpa > 0.0),
            "每个构件都应带设计温度下许用应力"
        );
        assert!(
            t.components.iter().all(|c| !c.material.trim().is_empty()),
            "每个构件都应带材料牌号"
        );
        // 设备名称回退到文档标题
        assert!(!t.equipment.name.trim().is_empty(), "设备名称不得为空");
    }

    /// 塔式容器（Y-101）导出 SW6 中转文件应携带风震/裙座/基础环校核数据并可无损 JSON 往返。
    #[test]
    fn sw6_transfer_exports_y101_tower_wind_and_base_ring() {
        let doc = presets::preset_y101_spray_tower();
        let report = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        let transfer = export_sw6_transfer(&doc, &report);
        assert!(
            transfer.tower_wind.is_some(),
            "Y-101 应携带风震与裙座基础环数据"
        );
        if let Some(tw) = &transfer.tower_wind {
            assert!(tw.skirt_top_moment_knm > 0.0);
            assert!(tw.foundation_bearing_stress_mpa > 0.0);
            assert!(tw.base_ring_min_thickness_mm > 0.0);
        }
        let json = transfer.to_json();
        assert!(json.is_ok());
        if let Ok(text) = json {
            let back = Sw6TransferDocument::from_json(&text);
            assert!(back.is_ok());
            if let Ok(parsed) = back {
                assert_eq!(transfer.schema, parsed.schema);
                assert_eq!(transfer.generator, parsed.generator);
                assert_eq!(transfer.equipment, parsed.equipment);
                assert_eq!(transfer.design_conditions, parsed.design_conditions);
                assert_eq!(transfer.components, parsed.components);
                assert_eq!(transfer.nozzles, parsed.nozzles);
                assert!(transfer.tower_wind.is_some() && parsed.tower_wind.is_some());
                if let (Some(t_tw), Some(p_tw)) = (&transfer.tower_wind, &parsed.tower_wind) {
                    assert_eq!(t_tw.standard, p_tw.standard);
                    assert_eq!(t_tw.governing_case, p_tw.governing_case);
                    assert!((t_tw.governing_moment_knm - p_tw.governing_moment_knm).abs() < 1e-4);
                    assert!(
                        (t_tw.skirt_compressive_stress_mpa - p_tw.skirt_compressive_stress_mpa)
                            .abs()
                            < 1e-4
                    );
                    assert!((t_tw.skirt_top_moment_knm - p_tw.skirt_top_moment_knm).abs() < 1e-4);
                    assert!(
                        (t_tw.foundation_bearing_stress_mpa - p_tw.foundation_bearing_stress_mpa)
                            .abs()
                            < 1e-4
                    );
                    assert!(
                        (t_tw.base_ring_min_thickness_mm - p_tw.base_ring_min_thickness_mm).abs()
                            < 1e-4
                    );
                    assert_eq!(t_tw.passed, p_tw.passed);
                    assert_eq!(t_tw.note, p_tw.note);
                }
            }
        }
    }
}
