//! 向导式设备快速建模与批量管口 CSV 解析

use pv_calc::lookup_gb150_material;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MfgStatus, Orientation, PartVisual, ProjectMeta, PvDocument, TubeBundleKind, TubeLayoutPattern,
    WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 向导式建模设备类型（1:1 对齐高惠说明书 4.6 节）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WizardEquipmentType {
    /// 立式压力容器（下封头 + 筒体 + 上封头 + 耳座）
    #[default]
    VerticalVessel,
    /// 卧式压力容器（左封头 + 筒体 + 右封头 + 双鞍座）
    HorizontalVessel,
    /// 塔式容器（裙座 + 下封头 + 多段筒体 + 上封头）
    Tower,
    /// 固定管板换热器 (BEM)
    FixedHeatExchanger,
    /// U 形管换热器 (BEU)
    UTubeHeatExchanger,
}

impl WizardEquipmentType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VerticalVessel => "立式容器",
            Self::HorizontalVessel => "卧式容器",
            Self::Tower => "塔式容器",
            Self::FixedHeatExchanger => "固定管板换热器 (BEM)",
            Self::UTubeHeatExchanger => "U形管换热器 (BEU)",
        }
    }

    /// 全部类型
    pub const ALL: [Self; 5] = [
        Self::VerticalVessel,
        Self::HorizontalVessel,
        Self::Tower,
        Self::FixedHeatExchanger,
        Self::UTubeHeatExchanger,
    ];
}

/// 向导式快速建模参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EquipmentWizardSpec {
    /// 设备类型
    pub equipment_type: WizardEquipmentType,
    /// 设备位号（如 `V-201`、`E-102`、`T-301`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 主体材料牌号
    pub material: String,
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 直筒总长 L（mm）
    pub shell_length_mm: f64,
    /// 主壳体壁厚 δn（mm）
    pub shell_thickness_mm: f64,
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 是否自动附带支座（鞍座/耳座/裙座）
    pub include_supports: bool,
    /// 壳程/主腔腐蚀裕量 C2（mm，票1 P4）
    #[serde(default = "default_wizard_corr_allow")]
    pub corr_allow_mm: f64,
    /// 焊接接头系数 φ（票1 P4）
    #[serde(default = "default_wizard_weld_phi")]
    pub weld_joint_efficiency: f64,
    /// 介质名称（票1 P4）
    #[serde(default = "default_wizard_medium")]
    pub medium: String,
    /// 介质密度（kg/m³，票1 P4）
    #[serde(default = "default_wizard_fluid_density")]
    pub fluid_density_kg_m3: f64,
    /// 设计寿命（年，票1 P4）
    #[serde(default = "default_wizard_design_life")]
    pub design_life_years: u32,
    /// 保温层厚度（mm，0 = 无保温，票1 P4）
    #[serde(default)]
    pub insulation_thickness_mm: f64,
    /// 特种防腐内衬型式（票1 P4：LiningSpec 简化为型式+厚度，其余细部按默认）
    #[serde(default)]
    pub lining_kind: pv_model::LiningKind,
    /// 特种防腐内衬厚度（mm，型式为「无内衬」时忽略）
    #[serde(default)]
    pub lining_thickness_mm: f64,
    /// 管程/B 腔独立设计压力（MPa，仅换热器型式生效，票1 P4 修复 B 腔误抄 A 腔）
    #[serde(default)]
    pub design_pressure_b_mpa: f64,
    /// 管程/B 腔独立设计温度（℃，仅换热器型式生效，票1 P4 修复 B 腔误抄 A 腔）
    #[serde(default)]
    pub design_temp_b_c: f64,
    /// 管程/B 腔独立腐蚀裕量（mm，仅换热器型式生效）
    #[serde(default)]
    pub corr_allow_b_mm: f64,
    /// 技术特性表扩展字段（票2 T6；缺省不覆盖已有项目参数）
    #[serde(default)]
    pub tech_spec: WizardTechSpec,
}

/// 向导与批量建模可录入的技术特性表字段。
///
/// `None` 表示规格未断言该字段，合并时保留文档现值；所有写入统一经
/// [`pv_model::ProjectMeta`] 的 typed accessor，同步中文键与兼容英文键。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WizardTechSpec {
    /// 最高工作压力（MPa）
    pub working_pressure_mpa: Option<f64>,
    /// 最高工作温度（℃）
    pub working_temp_c: Option<f64>,
    /// TSG 21 介质相态
    pub medium_phase: Option<pv_model::TechSpecMediumPhase>,
    /// TSG 21 介质分组
    pub tsg21_medium_group: Option<pv_model::TechSpecMediumGroup>,
    /// 气密性 / 泄漏试验要求
    pub leak_test: Option<String>,
    /// 保温材料
    pub insulation_material: Option<String>,
    /// 设计使用年限备注
    pub design_life_note: Option<String>,
    /// 监检说明
    pub supervision_note: Option<String>,
    /// 填料信息
    pub filler_info: Option<String>,
}

/// 仅写入规格明确断言的字段，避免批量建模抹除弹窗已录入值。
pub(crate) fn apply_wizard_tech_spec(meta: &mut ProjectMeta, tech_spec: &WizardTechSpec) {
    if let Some(value) = tech_spec.working_pressure_mpa {
        meta.set_working_pressure_mpa(Some(value));
    }
    if let Some(value) = tech_spec.working_temp_c {
        meta.set_working_temp_c(Some(value));
    }
    if let Some(value) = tech_spec.medium_phase {
        meta.set_medium_phase(Some(value));
    }
    if let Some(value) = tech_spec.tsg21_medium_group {
        meta.set_tsg21_medium_group(Some(value));
    }
    if let Some(value) = &tech_spec.leak_test {
        meta.set_leak_test(Some(value));
    }
    if let Some(value) = &tech_spec.insulation_material {
        meta.set_insulation_material(Some(value));
    }
    if let Some(value) = &tech_spec.design_life_note {
        meta.set_design_life_note(Some(value));
    }
    if let Some(value) = &tech_spec.supervision_note {
        meta.set_supervision_note(Some(value));
    }
    if let Some(value) = &tech_spec.filler_info {
        meta.set_filler_info(Some(value));
    }
}

fn default_wizard_corr_allow() -> f64 {
    2.0
}
fn default_wizard_weld_phi() -> f64 {
    0.85
}
fn default_wizard_medium() -> String {
    "水/工艺介质".to_string()
}
fn default_wizard_fluid_density() -> f64 {
    1000.0
}
fn default_wizard_design_life() -> u32 {
    20
}

impl Default for EquipmentWizardSpec {
    fn default() -> Self {
        Self {
            equipment_type: WizardEquipmentType::HorizontalVessel,
            equipment_tag: "V-201".to_string(),
            equipment_name: "卧式工艺储罐".to_string(),
            material: "Q345R".to_string(),
            inner_diameter_mm: 1600.0,
            shell_length_mm: 4000.0,
            shell_thickness_mm: 14.0,
            design_pressure_mpa: 1.0,
            design_temp_c: 120.0,
            include_supports: true,
            corr_allow_mm: default_wizard_corr_allow(),
            weld_joint_efficiency: default_wizard_weld_phi(),
            medium: default_wizard_medium(),
            fluid_density_kg_m3: default_wizard_fluid_density(),
            design_life_years: default_wizard_design_life(),
            insulation_thickness_mm: 0.0,
            lining_kind: pv_model::LiningKind::None,
            lining_thickness_mm: 0.0,
            design_pressure_b_mpa: 0.0,
            design_temp_b_c: 0.0,
            corr_allow_b_mm: 0.0,
            tech_spec: WizardTechSpec::default(),
        }
    }
}

/// 向导建模关键字段的上下限单一真源（票1 P4：引擎 clamp 与桌面弹窗输入范围同源）
///
/// 元素含义：`[下限, 上限]`；桌面弹窗的 DragValue `.range()` 直接引用本表，
/// 引擎侧 `build_wizard_document` 的 clamp 也引用本表——两处上下限永不漂移。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WizardFieldLimits {
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: [f64; 2],
    /// 直筒段长度 L（mm）
    pub shell_length_mm: [f64; 2],
    /// 壳体名义壁厚 δn（mm）
    pub shell_thickness_mm: [f64; 2],
}

/// 向导建模字段上下限（GB/T 150 常规设备适用范围）
pub const WIZARD_FIELD_LIMITS: WizardFieldLimits = WizardFieldLimits {
    inner_diameter_mm: [300.0, 12_000.0],
    shell_length_mm: [500.0, 40_000.0],
    shell_thickness_mm: [4.0, 150.0],
};

/// 计算向导参数收敛后的实际生成尺寸（票1 P4：完成提示按实际生成值而非原始输入）
#[must_use]
pub fn effective_wizard_dimensions(spec: &EquipmentWizardSpec) -> (f64, f64, f64) {
    (
        spec.inner_diameter_mm.clamp(
            WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
            WIZARD_FIELD_LIMITS.inner_diameter_mm[1],
        ),
        spec.shell_length_mm.clamp(
            WIZARD_FIELD_LIMITS.shell_length_mm[0],
            WIZARD_FIELD_LIMITS.shell_length_mm[1],
        ),
        spec.shell_thickness_mm.clamp(
            WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
            WIZARD_FIELD_LIMITS.shell_thickness_mm[1],
        ),
    )
}

/// 票1 P4：超限参数显式收敛提示（不再静默 clamp）——返回空切片表示全部在限内
#[must_use]
pub fn wizard_clamp_warnings(spec: &EquipmentWizardSpec) -> Vec<String> {
    let mut out = Vec::new();
    let (di, len, thk) = effective_wizard_dimensions(spec);
    if (di - spec.inner_diameter_mm).abs() > 1e-9 {
        out.push(format!(
            "主壳体内径 Di {:.0}→{di:.0} mm（限 {:.0}~{:.0}）",
            spec.inner_diameter_mm,
            WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
            WIZARD_FIELD_LIMITS.inner_diameter_mm[1]
        ));
    }
    if (len - spec.shell_length_mm).abs() > 1e-9 {
        out.push(format!(
            "直筒段长度 {:.0}→{len:.0} mm（限 {:.0}~{:.0}）",
            spec.shell_length_mm,
            WIZARD_FIELD_LIMITS.shell_length_mm[0],
            WIZARD_FIELD_LIMITS.shell_length_mm[1]
        ));
    }
    if (thk - spec.shell_thickness_mm).abs() > 1e-9 {
        out.push(format!(
            "壳体壁厚 δn {:.1}→{thk:.1} mm（限 {:.0}~{:.0}）",
            spec.shell_thickness_mm,
            WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
            WIZARD_FIELD_LIMITS.shell_thickness_mm[1]
        ));
    }
    out
}

/// 批量管口导入单行标注（票4 X2）：标记哪些单元格为默认值/推断值，供导入预览逐格提示
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatchNozzleRowAnnotations {
    /// CSV 原始行号（1 起始，按文本行计，含表头与注释行）
    pub line_no: usize,
    /// 外伸 H 缺列或无法解析，按默认外伸补齐
    pub projection_mm_is_default: bool,
    /// 壁厚缺列或无法解析，按 DN 分档推断
    pub wall_thickness_mm_is_inferred: bool,
    /// 轴向距缺列或无法解析，按默认 500 mm 补齐
    pub axial_offset_mm_is_default: bool,
    /// 方位角缺列或无法解析，按默认 0° 补齐
    pub angle_deg_is_default: bool,
    /// PN 缺列或无法解析，按默认 1.6 MPa 补齐
    pub pn_mpa_is_default: bool,
    /// 材料缺列或为空，回退默认材料
    pub material_is_default: bool,
    /// 人孔判定为自动推断（非 CSV 显式给出）
    pub manhole_is_inferred: bool,
    /// 人孔推断依据（`DN≥450` / `位号以 M 开头` / `位号含「人孔」`）
    pub manhole_reason: &'static str,
    /// 补强圈因人孔推断被强制置真（逐行取消人孔时应一并回退）
    pub repad_forced_by_manhole: bool,
}

/// 批量管口导入解析结果行：规格 + 标注（票4 X2）
#[derive(Debug, Clone, PartialEq)]
pub struct BatchNozzleRowParsed {
    /// 管口规格（与旧接口字段一致）
    pub spec: BatchNozzleSpec,
    /// 本行默认值/推断值标注
    pub annotations: BatchNozzleRowAnnotations,
}

impl BatchNozzleRowParsed {
    /// CSV 原始行号（1 起始）
    #[must_use]
    pub const fn line_no(&self) -> usize {
        self.annotations.line_no
    }
}

/// 批量管口导入被跳过的文本行及原因（票4 X2：不再静默丢弃）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchNozzleSkippedLine {
    /// CSV 原始行号（1 起始）
    pub line_no: usize,
    /// 跳过原因（如「DN 列无法解析为数字」「位号为空」）
    pub reason: String,
}

/// 批量管口导入预检结果：成功行 + 跳过行（票4 X2）
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BatchNozzleParseOutcome {
    /// 解析成功的行（含默认值/推断值标注）
    pub rows: Vec<BatchNozzleRowParsed>,
    /// 被跳过的行（带行号与原因）
    pub skipped: Vec<BatchNozzleSkippedLine>,
}

/// 壁厚按 DN 分档推断（与高惠 4.6 节惯例一致：DN≥450 → 12，DN≥200 → 10，其余 → 6）
#[must_use]
pub fn infer_nozzle_wall_thickness_mm(dn_mm: f64) -> f64 {
    if dn_mm >= 450.0 {
        12.0
    } else if dn_mm >= 200.0 {
        10.0
    } else {
        6.0
    }
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本（自动跳过表头、支持中英文列、兼容 6~13 列）
///
/// 列顺序：`位号, DN, 外伸H, 壁厚, 轴向距, 方位角[, 补强1/0[, PN[, 材料[, 法兰标准[, 型式[, 密封面[, Class]]]]]]]`
///
/// 票4 X2：本函数为兼容旧调用方的薄包装；需要默认值/推断值标注与跳过行原因时，
/// 请使用 [`parse_nozzle_csv_text_outcome`]。
#[must_use]
pub fn parse_nozzle_csv_text(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> Vec<BatchNozzleSpec> {
    parse_nozzle_csv_text_outcome(text, default_material, default_proj_mm)
        .rows
        .into_iter()
        .map(|row| row.spec)
        .collect()
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本，并返回逐行默认值/推断值标注与跳过行原因（票4 X2 导入预检）
///
/// 缺列单元格仍按原有规则补默认值（外伸按调用方默认、壁厚按 DN 分档、轴向 500、
/// 方位 0、PN 1.6、材料回退），但每个补值单元格都会在返回标注中显式标出；
/// 位号以 M 开头或 DN≥450 自动判人孔同样标注为「推断」，供预览界面逐行取消。
#[must_use]
pub fn parse_nozzle_csv_text_outcome(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> BatchNozzleParseOutcome {
    let mut out = BatchNozzleParseOutcome::default();
    let fallback_mat = if default_material.trim().is_empty() {
        "20#"
    } else {
        default_material.trim()
    };
    for (line_idx, raw_line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split([',', '\t', ';']).map(str::trim).collect();
        if parts.len() < 2 {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: "列数不足（至少需要 位号, DN 两列）".to_string(),
            });
            continue;
        }
        if parts[0].is_empty() {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: "位号为空".to_string(),
            });
            continue;
        }
        // 自动跳过表头行（第 2 列无法解析为数字，如 "DN" / "公称直径"）
        let dn_raw = parts[1];
        let dn_clean = if dn_raw
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("dn"))
        {
            dn_raw[2..].trim()
        } else {
            dn_raw
        };
        let Ok(dn) = dn_clean.parse::<f64>() else {
            out.skipped.push(BatchNozzleSkippedLine {
                line_no,
                reason: format!("DN 列「{dn_raw}」无法解析为数字（可能为表头行）"),
            });
            continue;
        };
        let mut ann = BatchNozzleRowAnnotations {
            line_no,
            ..BatchNozzleRowAnnotations::default()
        };
        let proj = match parts.get(2).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.projection_mm_is_default = true;
                default_proj_mm
            }
        };
        let wt = match parts.get(3).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.wall_thickness_mm_is_inferred = true;
                infer_nozzle_wall_thickness_mm(dn)
            }
        };
        let ax = match parts.get(4).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.axial_offset_mm_is_default = true;
                500.0
            }
        };
        let ang = match parts.get(5).and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => v,
            None => {
                ann.angle_deg_is_default = true;
                0.0
            }
        };
        let repad = parts.get(6).is_some_and(|v| {
            *v == "1" || *v == "是" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("y")
        });
        let pn = match parts.get(7).and_then(|v| {
            let cleaned = if v.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("pn")) {
                v[2..].trim()
            } else {
                *v
            };
            cleaned.parse::<f64>().ok()
        }) {
            Some(v) => v,
            None => {
                ann.pn_mpa_is_default = true;
                1.6
            }
        };
        let mat = match parts.get(8).filter(|s| !s.is_empty()) {
            Some(s) => (*s).to_string(),
            None => {
                ann.material_is_default = true;
                fallback_mat.to_string()
            }
        };
        let mut flange_spec = pv_model::NozzleFlangeSpec::default();
        if let Some(std) = parts.get(9).filter(|s| !s.is_empty()) {
            flange_spec.standard = (*std).to_string();
        }
        if let Some(ft) = parts.get(10).filter(|s| !s.is_empty()) {
            flange_spec.flange_type = (*ft).to_string();
        }
        if let Some(fc) = parts.get(11).filter(|s| !s.is_empty()) {
            flange_spec.facing = (*fc).to_string();
        }
        if let Some(cl_raw) = parts.get(12).filter(|s| !s.is_empty()) {
            let cl_clean = cl_raw
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .trim();
            flange_spec.class_rating = cl_clean.parse::<u32>().ok();
        }
        let tag = parts[0].to_string();
        let (is_mh, mh_reason) = if dn >= 450.0 {
            (true, "DN≥450")
        } else if tag.starts_with('M') || tag.starts_with('m') {
            (true, "位号以 M 开头")
        } else if tag.contains("人孔") {
            (true, "位号含「人孔」")
        } else {
            (false, "")
        };
        if is_mh {
            ann.manhole_is_inferred = true;
            ann.manhole_reason = mh_reason;
        }
        if is_mh && !repad {
            ann.repad_forced_by_manhole = true;
        }
        out.rows.push(BatchNozzleRowParsed {
            spec: BatchNozzleSpec {
                name: tag,
                dn_mm: dn,
                projection_mm: proj,
                wall_thickness_mm: wt,
                axial_offset_mm: ax,
                angle_deg: ang,
                has_repad: repad || is_mh,
                pn_mpa: pn,
                is_manhole: is_mh,
                material: mat,
                flange_spec,
            },
            annotations: ann,
        });
    }
    out
}

/// 批量管口导入单行规格（对齐高惠说明书 4.6 节表格一次生成多个管口）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BatchNozzleSpec {
    /// 管口位号（如 `N1` / `M1`）
    pub name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 外伸高度（mm，从壳体中心轴算起）
    pub projection_mm: f64,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: f64,
    /// 轴向偏移（mm，距父主构件起点）
    pub axial_offset_mm: f64,
    /// 方位角（度）
    pub angle_deg: f64,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 公称压力（MPa）
    pub pn_mpa: f64,
    /// 是否为人孔
    pub is_manhole: bool,
    /// 材料牌号
    pub material: String,
    /// 管法兰选型规格（标准/型式/密封面/Class等级）
    #[serde(default)]
    pub flange_spec: pv_model::NozzleFlangeSpec,
}

/// 根据向导参数构建完整参数化设备文档（支持立/卧容器、塔器、固定管板/U形管换热器）
pub(crate) fn build_wizard_document(spec: &EquipmentWizardSpec) -> PvDocument {
    // 票1 P4：clamp 上下限单一真源（WIZARD_FIELD_LIMITS），桌面弹窗同源引用
    let di = spec.inner_diameter_mm.clamp(
        WIZARD_FIELD_LIMITS.inner_diameter_mm[0],
        WIZARD_FIELD_LIMITS.inner_diameter_mm[1],
    );
    let len = spec.shell_length_mm.clamp(
        WIZARD_FIELD_LIMITS.shell_length_mm[0],
        WIZARD_FIELD_LIMITS.shell_length_mm[1],
    );
    let thk = spec.shell_thickness_mm.clamp(
        WIZARD_FIELD_LIMITS.shell_thickness_mm[0],
        WIZARD_FIELD_LIMITS.shell_thickness_mm[1],
    );
    let wizard_density =
        lookup_gb150_material(&spec.material, thk, spec.design_temp_c).density_kg_m3;
    let support_density = lookup_gb150_material("Q235B", 12.0, 20.0).density_kg_m3;
    let tubesheet_density =
        lookup_gb150_material("16MnIII", (thk * 4.5).clamp(45.0, 120.0), 20.0).density_kg_m3;
    let orientation = match spec.equipment_type {
        WizardEquipmentType::VerticalVessel | WizardEquipmentType::Tower => Orientation::Vertical,
        WizardEquipmentType::HorizontalVessel
        | WizardEquipmentType::FixedHeatExchanger
        | WizardEquipmentType::UTubeHeatExchanger => Orientation::Horizontal,
    };
    let is_hx = matches!(
        spec.equipment_type,
        WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!(
            "{}_{}.pvdoc",
            spec.equipment_tag,
            spec.equipment_type.label()
        ),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: spec.equipment_tag.clone(),
            equipment_name: spec.equipment_name.clone(),
            equipment_type: spec.equipment_type.label().to_string(),
            design_code: if is_hx {
                "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string()
            } else {
                "GB/T 150.1~150.4-2024 《压力容器》".to_string()
            },
            design_pressure_a_mpa: spec.design_pressure_mpa,
            // 票1 P4 修复：B 腔（管程/夹套）独立输入，仅换热器型式生效，不再误抄 A 腔
            design_pressure_b_mpa: if is_hx {
                spec.design_pressure_b_mpa
            } else {
                0.0
            },
            design_temp_a_c: spec.design_temp_c,
            design_temp_b_c: if is_hx { spec.design_temp_b_c } else { 0.0 },
            corr_allow_a_mm: spec.corr_allow_mm,
            corr_allow_b_mm: if is_hx { spec.corr_allow_b_mm } else { 0.0 },
            weld_joint_efficiency: spec.weld_joint_efficiency,
            medium: spec.medium.clone(),
            fluid_density_kg_m3: spec.fluid_density_kg_m3,
            design_life_years: spec.design_life_years,
            extra_params: ProjectMeta::default_engineering_extra_params(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec {
            kind: spec.lining_kind,
            thickness_mm: if spec.lining_kind == pv_model::LiningKind::None {
                0.0
            } else {
                spec.lining_thickness_mm
            },
            ..LiningSpec::default()
        },
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 100,
    };
    doc.meta
        .set_insulation_thickness_mm(Some(spec.insulation_thickness_mm));
    apply_wizard_tech_spec(&mut doc.meta, &spec.tech_spec);

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    if spec.equipment_type == WizardEquipmentType::Tower && spec.include_supports {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "塔器裙座".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Skirt {
                top_diameter_mm: di,
                bottom_diameter_mm: di + 160.0,
                thickness_mm: (thk + 2.0).max(12.0),
                height_mm: 2400.0,
                overlap_bottom_head: true,
                base_ring_od_mm: di + 320.0,
                base_ring_thickness_mm: 24.0,
                anchor_bolt_count: 16,
                anchor_bolt_size: "M36".to_string(),
                anchor_bolt_circle_mm: di + 200.0,
                chair_spec: Default::default(),
            },
            visual: PartVisual::rgb(112, 134, 158),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "下椭圆封头".to_string()
        } else {
            "左椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    if is_hx {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "前管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(86, 178, 218, 190),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板1".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(214, 58, 98),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    let mut shell_atts = Vec::new();
    if spec.include_supports {
        match spec.equipment_type {
            WizardEquipmentType::HorizontalVessel
            | WizardEquipmentType::FixedHeatExchanger
            | WizardEquipmentType::UTubeHeatExchanger => {
                let h_center = di * 0.65 + 220.0;
                for (lbl, pos) in [("鞍座1(固定)", len * 0.2), ("鞍座2(滑动)", len * 0.8)] {
                    shell_atts.push(Attachment {
                        id: doc.alloc_id(),
                        name: lbl.to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: support_density,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: pos,
                            center_height_mm: h_center,
                            wrap_angle_deg: 120.0,
                            width_mm: 240.0,
                            spec: Default::default(),
                        },
                        visual: PartVisual::rgb(138, 184, 52),
                        mfg: MfgStatus::default(),
                    });
                }
            }
            WizardEquipmentType::VerticalVessel => {
                shell_atts.push(Attachment {
                    id: doc.alloc_id(),
                    name: "耳座×4".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: support_density,
                    kind: AttachmentKind::SupportLug {
                        axial_offset_mm: len * 0.55,
                        count: 4,
                        start_angle_deg: 45.0,
                        slotted_hole: true,
                    },
                    visual: PartVisual::rgb(166, 186, 56),
                    mfg: MfgStatus::default(),
                });
            }
            WizardEquipmentType::Tower => {}
        }
    }

    if is_hx {
        let is_u = spec.equipment_type == WizardEquipmentType::UTubeHeatExchanger;
        shell_atts.push(Attachment {
            id: doc.alloc_id(),
            name: if is_u {
                "U形管束".to_string()
            } else {
                "固定管板管束".to_string()
            },
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::TubeBundle {
                bundle_kind: if is_u {
                    TubeBundleKind::UTube
                } else {
                    TubeBundleKind::FixedTubesheet
                },
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm: 25.0,
                tube_wall_thickness_mm: 2.0,
                pitch_mm: 34.0,
                length_mm: if is_u { len * 0.86 } else { len },
                outer_limit_dia_mm: (di - 80.0).max(200.0),
                baffle_count: ((len / 550.0).round() as u32).clamp(3, 18),
                baffle_cut_ratio: 0.25,
                tie_rod_count: 6,
                tie_rod_dia_mm: 12.0,
                pass_partition_lanes: if is_u { 1 } else { 0 },
                u_bend_min_radius_mm: if is_u { 50.0 } else { 0.0 },
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            },
            visual: PartVisual::rgb(208, 148, 86),
            mfg: MfgStatus::default(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "主壳体筒体".to_string(),
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: if is_hx {
            PartVisual::rgba(222, 84, 152, 118)
        } else {
            PartVisual::rgba(82, 178, 224, 215)
        },
        mfg: MfgStatus::default(),
        attachments: shell_atts,
    });

    if spec.equipment_type == WizardEquipmentType::FixedHeatExchanger {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板2".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(44, 188, 128),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "后管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(142, 196, 86, 185),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "上椭圆封头".to_string()
        } else {
            "右椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation,
        custom_frame: None,
        main_chain: chain,
    });
    doc
}

#[cfg(test)]
mod tech_spec_tests {
    use super::*;
    use pv_model::{TechSpecKey, TechSpecMediumGroup, TechSpecMediumPhase};

    fn populated_spec() -> EquipmentWizardSpec {
        EquipmentWizardSpec {
            equipment_type: WizardEquipmentType::FixedHeatExchanger,
            design_pressure_b_mpa: 1.6,
            design_temp_b_c: 180.0,
            corr_allow_b_mm: 3.0,
            tech_spec: WizardTechSpec {
                working_pressure_mpa: Some(0.8),
                working_temp_c: Some(110.0),
                medium_phase: Some(TechSpecMediumPhase::LiquidBelowBoilingPoint),
                tsg21_medium_group: Some(TechSpecMediumGroup::Group2General),
                leak_test: Some("气密性试验 0.9 MPa".to_string()),
                insulation_material: Some("岩棉".to_string()),
                design_life_note: Some("不含衬里".to_string()),
                supervision_note: Some("按压力容器设计制造但不属于压力容器".to_string()),
                filler_info: Some("陶瓷规整填料 250Y".to_string()),
            },
            ..EquipmentWizardSpec::default()
        }
    }

    #[test]
    fn wizard_tech_spec_writes_typed_fields_and_aliases() {
        let doc = build_wizard_document(&populated_spec());
        let meta = &doc.meta;
        assert_eq!(meta.working_pressure_mpa(), Some(0.8));
        assert_eq!(meta.working_temp_c(), Some(110.0));
        assert_eq!(
            meta.medium_phase(),
            Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
        );
        assert_eq!(
            meta.tsg21_medium_group(),
            Some(TechSpecMediumGroup::Group2General)
        );
        assert_eq!(meta.leak_test(), Some("气密性试验 0.9 MPa"));
        assert_eq!(meta.insulation_material(), Some("岩棉"));
        assert_eq!(meta.design_life_note(), Some("不含衬里"));
        assert_eq!(
            meta.supervision_note(),
            Some("按压力容器设计制造但不属于压力容器")
        );
        assert_eq!(meta.filler_info(), Some("陶瓷规整填料 250Y"));
        for key in TechSpecKey::ALL {
            assert!(
                meta.tech_spec_text(*key).is_some(),
                "键 {} 应同步别名",
                key.name()
            );
        }
    }

    #[test]
    fn heat_exchanger_b_chamber_remains_independent() {
        let spec = populated_spec();
        let doc = build_wizard_document(&spec);
        assert!((doc.meta.design_pressure_a_mpa - spec.design_pressure_mpa).abs() < 1e-9);
        assert!((doc.meta.design_pressure_b_mpa - spec.design_pressure_b_mpa).abs() < 1e-9);
        assert!((doc.meta.design_temp_a_c - spec.design_temp_c).abs() < 1e-9);
        assert!((doc.meta.design_temp_b_c - spec.design_temp_b_c).abs() < 1e-9);
        assert_eq!(doc.meta.corr_allow_b_mm, 3.0);

        let mut vessel = spec;
        vessel.equipment_type = WizardEquipmentType::HorizontalVessel;
        let doc = build_wizard_document(&vessel);
        assert_eq!(doc.meta.design_pressure_b_mpa, 0.0);
        assert_eq!(doc.meta.design_temp_b_c, 0.0);
        assert_eq!(doc.meta.corr_allow_b_mm, 0.0);
    }

    #[test]
    fn legacy_wizard_json_defaults_new_tech_spec_fields() -> Result<(), String> {
        let raw = r#"{
            "equipment_type":"HorizontalVessel",
            "equipment_tag":"V-1",
            "equipment_name":"旧向导",
            "material":"Q345R",
            "inner_diameter_mm":1600.0,
            "shell_length_mm":4000.0,
            "shell_thickness_mm":14.0,
            "design_pressure_mpa":1.0,
            "design_temp_c":120.0,
            "include_supports":true
        }"#;
        let spec: EquipmentWizardSpec = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        assert_eq!(spec.tech_spec, WizardTechSpec::default());
        assert_eq!(spec.corr_allow_b_mm, 0.0);
        Ok(())
    }
}
