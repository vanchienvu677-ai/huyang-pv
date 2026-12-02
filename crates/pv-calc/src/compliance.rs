//! 法定合规划类（TSG 21-2016 图 A-1/A-2）、GB/T 150.3 初算与耐压试验统一引擎
//!
//! 核准红线：
//! - 气压试验基准系数严格为 `1.10`（GB/T 150.1），绝不回退旧标 `1.15`
//! - 液压试验系数区分规范体系：GB/T 150.1 容器 `1.25`、HG/T 2650 套管式换热器 `1.5`、
//!   GB/T 20801.5 工业管道 `1.5`、高压氢气管道 `2.0`
//! - 支持液柱静压叠加核算（立式/高大容器底部实测试验压力 `P_bottom = P_top + ρ·g·H`）

use crate::document_internal_volume_and_max_di;
use pv_model::{PvDocument, TechSpecMediumPhase};
use pv_standards::tsg21_chart;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// TSG 21-2016 附件 A 介质危害分组
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediumHazardGroup {
    /// 第一组介质：极度危害、高度危害化学介质，易爆介质，液化气体
    Group1ToxicOrExplosive,
    /// 第二组介质：除第一组以外的介质
    Group2General,
}

/// 根据项目介质分组标记、高惠介质特性及介质名称自动推断 TSG 21-2016 介质危害分组（全库唯一真源，未知非空介质按 fail-safe 偏保守归入第一组）
#[must_use]
pub fn infer_medium_hazard_group(doc: &PvDocument) -> MediumHazardGroup {
    let med = doc.meta.medium.trim().to_ascii_lowercase();
    let extra_grp = doc
        .meta
        .extra_params
        .get("介质分组")
        .or_else(|| doc.meta.extra_params.get("TSG21介质分组"))
        .map(|s| s.trim())
        .unwrap_or("");
    if extra_grp.contains("第一组") || extra_grp.contains('1') || med.contains("第一组") {
        return MediumHazardGroup::Group1ToxicOrExplosive;
    }
    if extra_grp.contains("第二组") || extra_grp.contains('2') || med.contains("第二组") {
        return MediumHazardGroup::Group2General;
    }

    let prop = doc
        .meta
        .extra_params
        .get("介质特性")
        .or_else(|| doc.meta.extra_params.get("FLUIDPROPERTYANDTYPEA"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "/");
    if let Some(p) = prop {
        if p.contains("无毒不易爆") || p.contains("无毒非易燃") || p.contains("非易燃无毒")
        {
            return MediumHazardGroup::Group2General;
        }
        // 按 TSG 21-2016 附件 A：第一组为极度危害、高度危害、易爆介质及液化气体（非易爆的中度危害属第二组）
        if p.contains("极度")
            || p.contains("高度")
            || p.contains("剧毒")
            || p.contains("易爆")
            || p.contains("易燃")
            || p.contains("可燃")
        {
            return MediumHazardGroup::Group1ToxicOrExplosive;
        }
    }

    let is_harmless_chloride = med.contains("氯化钠")
        || med.contains("氯化钾")
        || med.contains("氯化钙")
        || med.contains("氯化镁");
    if [
        "氨",
        "硫化氢",
        "h2s",
        "h2",
        "苯",
        "一氧化碳",
        "甲醇",
        "乙醇",
        "甲烷",
        "乙烷",
        "丙烷",
        "丁烷",
        "液化石油气",
        "液化气",
        "煤气",
        "lpg",
        "盐酸",
        "hcl",
        "氰",
        "光气",
        "环氧乙烷",
        "乙烯",
        "丙烯",
        "天然气",
        "可燃",
        "易爆",
        "极度",
        "高度",
        "nh3",
        "cl2",
    ]
    .iter()
    .any(|kw| med.contains(kw))
        || (med.contains('氯') && !is_harmless_chloride)
        || (med.contains('氢') && !med.contains("氢氧化"))
    {
        return MediumHazardGroup::Group1ToxicOrExplosive;
    }

    if [
        "水",
        "蒸汽",
        "氮气",
        "空气",
        "烟气",
        "废气",
        "烧碱",
        "氢氧化钠",
        "盐水",
        "乙二醇",
        "导热油",
        "循环油",
        "润滑油",
        "二氧化碳",
        "co2",
        "n2",
        "air",
        "h2o",
        "脱硫",
        "浆液",
        "粉粒料",
    ]
    .iter()
    .any(|kw| med.contains(kw))
    {
        return MediumHazardGroup::Group2General;
    }

    if med.is_empty() || med == "/" {
        MediumHazardGroup::Group2General
    } else {
        MediumHazardGroup::Group1ToxicOrExplosive
    }
}

/// TSG 21-2016 第 1.3 条介质相态与沸点条件
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediumPhase {
    /// 气体或液化气体
    GasOrLiquefiedGas,
    /// 最高工作温度 >= 标准沸点的液体
    LiquidAtOrAboveBoilingPoint,
    /// 最高工作温度 < 标准沸点的液体（注 1-4：仅当气相空间容积 >= 0.03 m³ 时纳入管辖）
    LiquidBelowBoilingPoint { gas_space_volume_m3: f64 },
}

/// 压力容器法定类别（TSG 21-2016）
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum VesselCategory {
    /// 不属于 TSG 21 管辖范围（常压容器、纯外压真空容器或低温满液气相空间 < 0.03 m³）
    NonSupervised,
    /// 第 I 类：简单压力容器（满足附件 A 简单压力容器条件，免监检）
    SimplePressureVessel,
    /// 第 I 类压力容器
    ClassI,
    /// 第 II 类压力容器
    ClassII,
    /// 第 III 类压力容器
    ClassIII,
    /// 划类关键输入无效（如 NaN/Inf），结论为 TBD，不得作为法定类别使用
    Invalid,
}

impl VesselCategory {
    /// 中文法定名称
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::NonSupervised => "非监检/常压特种容器",
            Self::SimplePressureVessel => "第 I 类压力容器（简单压力容器）",
            Self::ClassI => "第 I 类压力容器",
            Self::ClassII => "第 II 类压力容器",
            Self::ClassIII => "第 III 类压力容器",
            Self::Invalid => "TBD（划类输入无效）",
        }
    }

    /// 是否需要法定监督检验
    #[must_use]
    pub const fn requires_gov_inspection(self) -> bool {
        matches!(self, Self::ClassI | Self::ClassII | Self::ClassIII)
    }

    /// 最低制造许可级别要求
    #[must_use]
    pub const fn min_license_level(self) -> &'static str {
        match self {
            Self::NonSupervised => "无需压力容器制造许可",
            Self::SimplePressureVessel | Self::ClassI | Self::ClassII => "D 级（中低压压力容器）",
            Self::ClassIII => "A2 级（第 III 类低、中压容器）",
            Self::Invalid => "TBD（划类输入无效）",
        }
    }
}

/// 单个独立压力腔的查图分类输入参数
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChamberClassificationInput {
    pub chamber_name: String,
    pub working_pressure_mpa: f64,
    pub design_pressure_mpa: f64,
    pub volume_m3: f64,
    pub inner_diameter_mm: f64,
    pub hazard_group: MediumHazardGroup,
    pub phase: MediumPhase,
    pub is_simple_vessel_eligible: bool,
}

/// 单个压力腔在 TSG 21 附件 A 分类图上的打点定位结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChamberPlotPoint {
    pub chamber_name: String,
    pub chart_id: String,
    pub volume_m3: f64,
    pub design_pressure_mpa: f64,
    pub pv_mpa_m3: f64,
    pub category: VesselCategory,
    /// 距离更高一类分界线的最近裕量百分比（%）
    pub margin_to_next_class_pct: Option<f64>,
    pub near_boundary_warning: bool,
    pub reason: String,
}

/// 整台压力容器 TSG 21-2016 查图分类汇总结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tsg21ClassificationResult {
    pub final_category: VesselCategory,
    pub category_name: String,
    pub requires_gov_inspection: bool,
    pub min_license_level: String,
    pub recommended_ndt_ratio_pct: f64,
    /// 缺少真实工作压力或介质相态等划类输入时为 true；此时类别与推荐值仅供占位，不得签发
    #[serde(default)]
    pub classification_tbd: bool,
    pub chambers: Vec<ChamberPlotPoint>,
    pub warnings: Vec<String>,
}

// TSG 21-2016 附件 A 图 A-1/A-2 分界折线的单一真源在 `pv_standards::tsg21_chart`
// （2026-11-30 官方 PDF 400dpi 数字化定版，折点=相邻分界段精确交点）。
// 本模块只保留判定段名称（展示层溯源用）；禁止 pV 乘积阈值套判定——
// 2026-11-07 中泰高沸塔 0.7 MPa×100 m³ 误判Ⅲ类（pV=70≥50 旧口径）的教训即源于此。

/// 图 A-1 分界段名称（用于判定理由溯源）
fn chart_a1_segment_name(v_m3: f64) -> &'static str {
    if v_m3 < 5.0 {
        "p=10 水平段"
    } else if v_m3 < 31.25 {
        "pV=50 斜段"
    } else if v_m3 < 625.0 {
        "p=1.6 水平段"
    } else if v_m3 < 10_000.0 {
        "pV=10³ 斜段"
    } else {
        "p=0.1 适用范围底线段"
    }
}

/// 图 A-2 Ⅱ/Ⅲ 分界段名称
fn chart_a2_segment_name_iii(v_m3: f64) -> &'static str {
    if v_m3 < 50.0 {
        "p=10 水平段"
    } else if v_m3 < 312.5 {
        "pV=500 斜段"
    } else if v_m3 < 3125.0 {
        "p=1.6 水平段"
    } else if v_m3 < 50_000.0 {
        "pV=5000 斜段"
    } else {
        "p=0.1 适用范围底线段"
    }
}

/// 图 A-2 Ⅰ/Ⅱ 分界段名称
fn chart_a2_segment_name_ii(v_m3: f64) -> &'static str {
    if v_m3 < 3125.0 {
        "p=1.6 水平段"
    } else if v_m3 < 50_000.0 {
        "pV=5000 斜段"
    } else {
        "p=0.1 适用范围底线段"
    }
}

/// TSG 21-2016 查图分类引擎
pub struct Tsg21Classifier;

impl Tsg21Classifier {
    /// 对单个压力腔执行 TSG 21-2016 第 1.3 条适用性判定与图 A-1/A-2 精确查图分类
    #[must_use]
    pub fn classify_chamber(input: &ChamberClassificationInput) -> ChamberPlotPoint {
        let mut invalid_fields = Vec::new();
        for (name, value) in [
            ("工作压力", input.working_pressure_mpa),
            ("设计压力", input.design_pressure_mpa),
            ("容积", input.volume_m3),
            ("内直径", input.inner_diameter_mm),
        ] {
            if !value.is_finite() || value < 0.0 {
                invalid_fields.push(name);
            }
        }
        if let MediumPhase::LiquidBelowBoilingPoint {
            gas_space_volume_m3,
        } = input.phase
            && (!gas_space_volume_m3.is_finite() || gas_space_volume_m3 < 0.0)
        {
            invalid_fields.push("气相空间容积");
        }
        if !invalid_fields.is_empty() {
            let reason = format!(
                "TBD：划类关键输入无效（{}含 NaN/Inf 或负值），不得输出法定类别",
                invalid_fields.join("、")
            );
            return ChamberPlotPoint {
                chamber_name: input.chamber_name.clone(),
                chart_id: "TBD".to_string(),
                volume_m3: if input.volume_m3.is_finite() && input.volume_m3 >= 0.0 {
                    input.volume_m3
                } else {
                    0.0
                },
                design_pressure_mpa: if input.design_pressure_mpa.is_finite()
                    && input.design_pressure_mpa >= 0.0
                {
                    input.design_pressure_mpa
                } else {
                    0.0
                },
                pv_mpa_m3: 0.0,
                category: VesselCategory::Invalid,
                margin_to_next_class_pct: None,
                near_boundary_warning: false,
                reason,
            };
        }

        let v = input.volume_m3.max(0.0);
        let p_design = input.design_pressure_mpa;
        let pv = p_design.max(0.0) * v;
        if !pv.is_finite() {
            return ChamberPlotPoint {
                chamber_name: input.chamber_name.clone(),
                chart_id: "TBD".to_string(),
                volume_m3: v,
                design_pressure_mpa: p_design,
                pv_mpa_m3: 0.0,
                category: VesselCategory::Invalid,
                margin_to_next_class_pct: None,
                near_boundary_warning: false,
                reason: "TBD：设计压力与容积乘积超出有限数值范围，划类输入无效".to_string(),
            };
        }

        if input.working_pressure_mpa < 0.1 {
            return ChamberPlotPoint {
                chamber_name: input.chamber_name.clone(),
                chart_id: "不适用".to_string(),
                volume_m3: v,
                design_pressure_mpa: p_design,
                pv_mpa_m3: pv,
                category: VesselCategory::NonSupervised,
                margin_to_next_class_pct: None,
                near_boundary_warning: false,
                reason: format!(
                    "真实工作压力 {:.3} MPa < 0.1 MPa（常压或纯外压容器），不属 TSG 21-2016 第 1.3 条管辖范围；设计压力 {:.3} MPa 仅用于查图，不替代工作压力",
                    input.working_pressure_mpa, p_design
                ),
            };
        }

        if v < 0.03 || input.inner_diameter_mm < 150.0 {
            return ChamberPlotPoint {
                chamber_name: input.chamber_name.clone(),
                chart_id: "不适用".to_string(),
                volume_m3: v,
                design_pressure_mpa: p_design,
                pv_mpa_m3: pv,
                category: VesselCategory::NonSupervised,
                margin_to_next_class_pct: None,
                near_boundary_warning: false,
                reason: format!(
                    "几何容积 {:.4} m³ < 0.03 m³ 或内直径 {:.1} mm < 150 mm，不属 TSG 21-2016 管辖范围",
                    v, input.inner_diameter_mm
                ),
            };
        }

        if let MediumPhase::LiquidBelowBoilingPoint {
            gas_space_volume_m3,
        } = input.phase
            && gas_space_volume_m3 < 0.03
        {
            return ChamberPlotPoint {
                chamber_name: input.chamber_name.clone(),
                chart_id: "不适用".to_string(),
                volume_m3: v,
                design_pressure_mpa: p_design,
                pv_mpa_m3: pv,
                category: VesselCategory::NonSupervised,
                margin_to_next_class_pct: None,
                near_boundary_warning: false,
                reason: format!(
                    "介质最高工作温度低于标准沸点且气相空间容积 {gas_space_volume_m3:.4} m³ < 0.03 m³（TSG 21 注 1-4），不纳入监检范围"
                ),
            };
        }

        let (chart_id, category, margin_pct, reason) = match input.hazard_group {
            MediumHazardGroup::Group1ToxicOrExplosive => {
                // 图 A-1 Ⅲ/Ⅱ 分界折线（2026-11-30 官方 PDF 数字化，见 chart_a1_boundary_iii_mpa）
                let boundary = tsg21_chart::chart_a1_boundary_iii_mpa(v);
                let segment = chart_a1_segment_name(v);
                if p_design >= boundary {
                    (
                        "图 A-1（第一组介质）",
                        VesselCategory::ClassIII,
                        None,
                        format!(
                            "第一组介质：p={p_design:.2} MPa ≥ 该容积下图 A-1 Ⅲ/Ⅱ 分界 {boundary:.3} MPa（{segment}），按 A1.3.5(1) 线上就高，划为第 III 类"
                        ),
                    )
                } else {
                    let margin = (boundary - p_design) / boundary * 100.0;
                    (
                        "图 A-1（第一组介质）",
                        VesselCategory::ClassII,
                        Some(margin),
                        format!(
                            "第一组介质：p={p_design:.2} MPa < 该容积下图 A-1 Ⅲ/Ⅱ 分界 {boundary:.3} MPa（{segment}），划为第 II 类（距 III 类裕量 {margin:.1}%，按设计压力相对差计）"
                        ),
                    )
                }
            }
            MediumHazardGroup::Group2General => {
                if input.is_simple_vessel_eligible && p_design <= 1.6 && v <= 1.0 && pv <= 1.0 {
                    (
                        "图 A-2（第二组介质）",
                        VesselCategory::SimplePressureVessel,
                        None,
                        format!(
                            "第二组介质且满足简单压力容器条件（p={p_design:.2}≤1.6 MPa, V={v:.2}≤1.0 m³, p·V={pv:.3}≤1.0），划为简单压力容器（免监检）"
                        ),
                    )
                } else {
                    // 图 A-2 两条分界折线（2026-11-30 官方 PDF 数字化）
                    let b_iii = tsg21_chart::chart_a2_boundary_iii_mpa(v);
                    let b_ii = tsg21_chart::chart_a2_boundary_ii_mpa(v);
                    let seg_iii = chart_a2_segment_name_iii(v);
                    let seg_ii = chart_a2_segment_name_ii(v);
                    if p_design >= b_iii {
                        (
                            "图 A-2（第二组介质）",
                            VesselCategory::ClassIII,
                            None,
                            format!(
                                "第二组介质：p={p_design:.2} MPa ≥ 该容积下图 A-2 Ⅱ/Ⅲ 分界 {b_iii:.3} MPa（{seg_iii}），按 A1.3.5(1) 线上就高，划为第 III 类"
                            ),
                        )
                    } else if p_design >= b_ii {
                        let margin = (b_iii - p_design) / b_iii * 100.0;
                        (
                            "图 A-2（第二组介质）",
                            VesselCategory::ClassII,
                            Some(margin),
                            format!(
                                "第二组介质：p={p_design:.2} MPa，位于图 A-2 第 II 类区（Ⅱ/Ⅲ 分界 {seg_iii} = {b_iii:.3} MPa，Ⅰ/Ⅱ 分界 {seg_ii} = {b_ii:.3} MPa，距 III 类裕量 {margin:.1}%）"
                            ),
                        )
                    } else {
                        let margin = (b_ii - p_design) / b_ii * 100.0;
                        (
                            "图 A-2（第二组介质）",
                            VesselCategory::ClassI,
                            Some(margin),
                            format!(
                                "第二组介质：p={p_design:.2} MPa < 该容积下图 A-2 Ⅰ/Ⅱ 分界 {b_ii:.3} MPa（{seg_ii}），划为第 I 类（距 II 类裕量 {margin:.1}%，按设计压力相对差计）"
                            ),
                        )
                    }
                }
            }
        };

        let near_boundary_warning = margin_pct.is_some_and(|m| m < 5.0);

        ChamberPlotPoint {
            chamber_name: input.chamber_name.clone(),
            chart_id: chart_id.to_string(),
            volume_m3: v,
            design_pressure_mpa: p_design,
            pv_mpa_m3: pv,
            category,
            margin_to_next_class_pct: margin_pct,
            near_boundary_warning,
            reason,
        }
    }

    /// 对多腔压力容器逐腔查图分类，按 A1.3.5 取最高类别
    #[must_use]
    pub fn classify_multi_chamber(
        chambers: &[ChamberClassificationInput],
    ) -> Tsg21ClassificationResult {
        let mut points = Vec::with_capacity(chambers.len());
        let mut warnings = Vec::new();
        let mut final_cat = VesselCategory::NonSupervised;
        let mut has_invalid_chamber = false;

        for ch in chambers {
            let pt = Self::classify_chamber(ch);
            if pt.category == VesselCategory::Invalid {
                has_invalid_chamber = true;
                warnings.push(format!(
                    "【划类 TBD】腔体 '{}'：{}",
                    pt.chamber_name, pt.reason
                ));
            }
            if pt.category != VesselCategory::Invalid && pt.category > final_cat {
                final_cat = pt.category;
            }
            if pt.near_boundary_warning {
                warnings.push(format!(
                    "【跨类临界预警】腔体 '{}' 距更高一类分界线裕量不足 5%（当前 {}），建议复核设计压力或容积避免跨类增加监检与探伤成本",
                    pt.chamber_name,
                    pt.category.display_name()
                ));
            }
            points.push(pt);
        }

        let recommended_ndt_ratio_pct = match final_cat {
            VesselCategory::ClassIII => 100.0,
            VesselCategory::ClassII | VesselCategory::ClassI => 20.0,
            VesselCategory::SimplePressureVessel
            | VesselCategory::NonSupervised
            | VesselCategory::Invalid => 0.0,
        };
        if has_invalid_chamber {
            final_cat = VesselCategory::Invalid;
        }

        Tsg21ClassificationResult {
            final_category: final_cat,
            category_name: final_cat.display_name().to_string(),
            requires_gov_inspection: final_cat.requires_gov_inspection(),
            min_license_level: final_cat.min_license_level().to_string(),
            recommended_ndt_ratio_pct,
            classification_tbd: has_invalid_chamber,
            chambers: points,
            warnings,
        }
    }

    /// 从技术特性表真实工作压力与介质相态执行文档划类。
    ///
    /// 关键输入缺失时返回显式 TBD 占位结果，绝不以设计压力顶替工作压力、
    /// 绝不以固定气相代替未知相态。低温液体未录入气相空间容积时按全容积
    /// 保守判定，避免把本应纳入监管的设备误排除。
    #[must_use]
    pub fn classify_document_from_meta(doc: &PvDocument) -> Tsg21ClassificationResult {
        let (vol_m3, _) = document_internal_volume_and_max_di(doc);
        let working_pressure = doc
            .meta
            .working_pressure_mpa()
            .filter(|p| p.is_finite() && *p >= 0.0);
        let phase = doc.meta.medium_phase();
        if working_pressure.is_none() || phase.is_none() {
            let mut missing = Vec::new();
            if working_pressure.is_none() {
                missing.push("真实工作压力（缺失、非法或为负）".to_string());
            }
            if phase.is_none() {
                missing.push("介质相态（缺失或不可解析）".to_string());
            }
            let reason = format!(
                "TBD：{}；不以设计压力顶替工作压力，不以固定相态降档，划类不可签发",
                missing.join("、")
            );
            let tbd_pv = doc.meta.design_pressure_a_mpa.max(0.0) * vol_m3;
            return Tsg21ClassificationResult {
                final_category: VesselCategory::Invalid,
                category_name: "TBD（划类输入不完整）".to_string(),
                requires_gov_inspection: false,
                min_license_level: "TBD（待补真实工作压力与介质相态）".to_string(),
                recommended_ndt_ratio_pct: 0.0,
                classification_tbd: true,
                chambers: vec![ChamberPlotPoint {
                    chamber_name: "壳程主腔".to_string(),
                    chart_id: "TBD".to_string(),
                    volume_m3: if vol_m3.is_finite() && vol_m3 >= 0.0 {
                        vol_m3
                    } else {
                        0.0
                    },
                    design_pressure_mpa: if doc.meta.design_pressure_a_mpa.is_finite()
                        && doc.meta.design_pressure_a_mpa >= 0.0
                    {
                        doc.meta.design_pressure_a_mpa
                    } else {
                        0.0
                    },
                    pv_mpa_m3: if tbd_pv.is_finite() { tbd_pv } else { 0.0 },
                    category: VesselCategory::Invalid,
                    margin_to_next_class_pct: None,
                    near_boundary_warning: false,
                    reason: reason.clone(),
                }],
                warnings: vec![reason],
            };
        }
        let phase = match phase {
            Some(TechSpecMediumPhase::GasOrLiquefiedGas) => MediumPhase::GasOrLiquefiedGas,
            Some(TechSpecMediumPhase::LiquidAtOrAboveBoilingPoint) => {
                MediumPhase::LiquidAtOrAboveBoilingPoint
            }
            Some(TechSpecMediumPhase::LiquidBelowBoilingPoint) => {
                MediumPhase::LiquidBelowBoilingPoint {
                    gas_space_volume_m3: vol_m3,
                }
            }
            None => MediumPhase::GasOrLiquefiedGas,
        };
        let hazard_group = doc.meta.tsg21_medium_group().map_or_else(
            || infer_medium_hazard_group(doc),
            |group| match group {
                pv_model::TechSpecMediumGroup::Group1ToxicOrExplosive => {
                    MediumHazardGroup::Group1ToxicOrExplosive
                }
                pv_model::TechSpecMediumGroup::Group2General => MediumHazardGroup::Group2General,
            },
        );
        Self::classify_document(doc, working_pressure.unwrap_or(0.0), hazard_group, phase)
    }

    /// 对 `PvDocument` 快捷执行 TSG 21-2016 划类（显式参数入口，供已有调用方使用）
    #[must_use]
    pub fn classify_document(
        doc: &PvDocument,
        working_pressure_mpa: f64,
        hazard_group: MediumHazardGroup,
        phase: MediumPhase,
    ) -> Tsg21ClassificationResult {
        let (vol_m3, max_di_mm) = document_internal_volume_and_max_di(doc);
        let chamber = ChamberClassificationInput {
            chamber_name: "壳程主腔".to_string(),
            working_pressure_mpa,
            design_pressure_mpa: doc.meta.design_pressure_a_mpa,
            volume_m3: vol_m3,
            inner_diameter_mm: max_di_mm,
            hazard_group,
            phase,
            is_simple_vessel_eligible: false,
        };
        Self::classify_multi_chamber(&[chamber])
    }
}

/// GB/T 150.3 壁厚初算结果
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThicknessEstimationResult {
    /// 计算厚度 δ（mm）
    pub calculated_thickness_mm: f64,
    /// 设计厚度 δd = δ + C2（mm）
    pub design_thickness_mm: f64,
    /// 圆整后推荐名义厚度 δn（mm）
    pub recommended_nominal_mm: f64,
    /// 公式适用范围说明：`Some` 表示输入超出本公式适用条件，计算厚度仅供参考、不得据此判合格（审核 P0-4）
    #[serde(default)]
    pub applicability_note: Option<String>,
}

/// 全负压 / 外压失稳初算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VacuumStabilityResult {
    pub critical_pressure_mpa: f64,
    pub allowable_external_pressure_mpa: f64,
    pub is_stable: bool,
    pub max_unsupported_length_mm: f64,
    pub recommendation: String,
    /// 审核 P0-3：规范级校核结论——`None` 表示未按 GB/T 150.3-2024 A→B 图算法校核
    /// （弹性简易式在弹塑性失稳区偏危险，严禁签发"合规通过"）；
    /// `Some(bool)` 为已按图算法校核的结论。旧版工程文件经 `#[serde(default)]` 兼容为 None。
    #[serde(default)]
    pub normative_check: Option<bool>,
}

/// GB/T 150.3 壁厚与外压稳定性初算引擎
pub struct StrengthEstimator;

impl StrengthEstimator {
    /// 向上圆整至国标常用钢板公称厚度系列（mm）
    #[must_use]
    pub fn round_up_plate_thickness(raw_mm: f64) -> f64 {
        const STD_PLATES: [f64; 24] = [
            4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0,
            32.0, 36.0, 40.0, 45.0, 50.0, 55.0, 60.0, 70.0, 80.0,
        ];
        for &t in &STD_PLATES {
            if t >= raw_mm {
                return t;
            }
        }
        raw_mm.ceil()
    }

    /// GB/T 150.3 内压圆柱筒体壁厚初算：`δ = p·Di / (2·[σ]^t·φ - p)`
    #[must_use]
    pub fn estimate_cylinder_thickness(
        design_pressure_mpa: f64,
        inner_diameter_mm: f64,
        allowable_stress_mpa: f64,
        joint_efficiency: f64,
        corrosion_allowance_mm: f64,
        mill_tolerance_mm: f64,
    ) -> ThicknessEstimationResult {
        let inputs_valid = design_pressure_mpa.is_finite()
            && inner_diameter_mm.is_finite()
            && allowable_stress_mpa.is_finite()
            && joint_efficiency.is_finite()
            && corrosion_allowance_mm.is_finite()
            && mill_tolerance_mm.is_finite()
            && design_pressure_mpa >= 0.0
            && inner_diameter_mm > 0.0
            && allowable_stress_mpa > 0.0
            && joint_efficiency > 0.0;
        if !inputs_valid {
            return ThicknessEstimationResult {
                calculated_thickness_mm: 0.0,
                design_thickness_mm: 0.0,
                recommended_nominal_mm: Self::round_up_plate_thickness(6.0),
                applicability_note: Some(
                    "输入设计参数无效（非有限值或非正参数），无法应用壁厚公式".to_string(),
                ),
            };
        }
        let raw_denom = 2.0 * allowable_stress_mpa * joint_efficiency - design_pressure_mpa;
        // 审核 P0-4：GB/T 150.3 内压圆筒公式适用于 pc ≤ 0.4[σ]^tφ；超出时须按厚壁圆筒另行计算，
        // 原 `.max(1.0)` 兜底会把超限工况算成一个"看似正常"的厚度，现保留数值但显式标注不适用
        let limit = 0.4 * allowable_stress_mpa * joint_efficiency;
        let applicability_note = if raw_denom <= 0.0 {
            Some(format!(
                "pc={design_pressure_mpa:.3} MPa ≥ 2[σ]^tφ={:.3} MPa，内压圆筒公式无解，须另行设计",
                2.0 * allowable_stress_mpa * joint_efficiency
            ))
        } else if design_pressure_mpa > limit + 1e-9 {
            Some(format!(
                "pc={design_pressure_mpa:.3} MPa > 0.4[σ]^tφ={limit:.3} MPa，超出 GB/T 150.3 内压圆筒公式适用范围，须按厚壁圆筒另行计算"
            ))
        } else {
            None
        };
        let denom = raw_denom.max(1.0);
        let calc = (design_pressure_mpa.max(0.0) * inner_diameter_mm.max(0.0)) / denom;
        let design = calc + corrosion_allowance_mm.max(0.0);
        let nominal =
            Self::round_up_plate_thickness((design + mill_tolerance_mm.max(0.0)).max(6.0));
        ThicknessEstimationResult {
            calculated_thickness_mm: calc,
            design_thickness_mm: design,
            recommended_nominal_mm: nominal,
            applicability_note,
        }
    }

    /// GB/T 150.3 2:1 标准椭圆封头内压壁厚初算（K = 1.0）：`δ = p·Di / (2·[σ]^t·φ - 0.5·p)`
    #[must_use]
    pub fn estimate_elliptical_head_thickness(
        design_pressure_mpa: f64,
        inner_diameter_mm: f64,
        allowable_stress_mpa: f64,
        joint_efficiency: f64,
        corrosion_allowance_mm: f64,
        mill_tolerance_mm: f64,
    ) -> ThicknessEstimationResult {
        let inputs_valid = design_pressure_mpa.is_finite()
            && inner_diameter_mm.is_finite()
            && allowable_stress_mpa.is_finite()
            && joint_efficiency.is_finite()
            && corrosion_allowance_mm.is_finite()
            && mill_tolerance_mm.is_finite()
            && design_pressure_mpa >= 0.0
            && inner_diameter_mm > 0.0
            && allowable_stress_mpa > 0.0
            && joint_efficiency > 0.0;
        if !inputs_valid {
            return ThicknessEstimationResult {
                calculated_thickness_mm: 0.0,
                design_thickness_mm: 0.0,
                recommended_nominal_mm: Self::round_up_plate_thickness(6.0),
                applicability_note: Some(
                    "输入设计参数无效（非有限值或非正参数），无法应用壁厚公式".to_string(),
                ),
            };
        }
        let raw_denom = 2.0 * allowable_stress_mpa * joint_efficiency - 0.5 * design_pressure_mpa;
        // 审核 P0-4：分母 ≤ 0 时公式无解，不再以 `.max(1.0)` 兜底掩盖
        // （封头另有适用条件以标准原文为准，未核实前不在此臆造限值）
        let applicability_note = (raw_denom <= 0.0).then(|| {
            format!(
                "pc={design_pressure_mpa:.3} MPa 使 2[σ]^tφ-0.5pc ≤ 0，椭圆封头公式无解，须另行设计"
            )
        });
        let denom = raw_denom.max(1.0);
        let calc = (design_pressure_mpa.max(0.0) * inner_diameter_mm.max(0.0)) / denom;
        let design = calc + corrosion_allowance_mm.max(0.0);
        let nominal =
            Self::round_up_plate_thickness((design + mill_tolerance_mm.max(0.0)).max(6.0));
        ThicknessEstimationResult {
            calculated_thickness_mm: calc,
            design_thickness_mm: design,
            recommended_nominal_mm: nominal,
            applicability_note,
        }
    }

    /// 负压 / 外压圆筒弹性失稳简易初算（用于钢衬四氟/PO 全真空 -0.098 MPa 防亏本预警）
    ///
    /// 审核 P0-3：本式 p_cr=2.6E(t/D)^2.5/(L/D−0.45√(t/D))、安全系数 3 为**纯弹性失稳
    /// 工程近似**，在中小径厚比（弹塑性失稳区）会系统性高估许用外压（偏危险）。
    /// 在正式接入 GB/T 150.3-2024 A→B 图算法前，`normative_check` 恒为 `None`
    /// （未校核），调用方必须据此阻断"合规通过"类签发；本式仅作失稳预警初算。
    #[must_use]
    pub fn check_vacuum_external_pressure(
        outer_diameter_mm: f64,
        effective_thickness_mm: f64,
        unsupported_length_mm: f64,
        external_pressure_mpa: f64,
        elastic_modulus_mpa: f64,
    ) -> VacuumStabilityResult {
        if !outer_diameter_mm.is_finite()
            || !effective_thickness_mm.is_finite()
            || !unsupported_length_mm.is_finite()
            || !external_pressure_mpa.is_finite()
            || !elastic_modulus_mpa.is_finite()
            || outer_diameter_mm <= 0.0
            || effective_thickness_mm <= 0.0
            || unsupported_length_mm <= 0.0
            || external_pressure_mpa < 0.0
            || elastic_modulus_mpa <= 0.0
        {
            return VacuumStabilityResult {
                critical_pressure_mpa: 0.0,
                allowable_external_pressure_mpa: 0.0,
                is_stable: false,
                max_unsupported_length_mm: 0.0,
                recommendation: "输入几何或材料参数无效（非有限值或非正参数），无法校核外压稳定性"
                    .to_string(),
                normative_check: None,
            };
        }

        let t_over_d = effective_thickness_mm / outer_diameter_mm;
        let l_over_d = unsupported_length_mm / outer_diameter_mm;
        let denom = (l_over_d - 0.45 * t_over_d.sqrt()).max(0.05);
        let p_cr = (2.6 * elastic_modulus_mpa * t_over_d.powf(2.5)) / denom;
        let p_allow = p_cr / 3.0;
        let is_stable = p_allow >= external_pressure_mpa;

        let req_p_cr = (external_pressure_mpa * 3.0).max(1e-4);
        let max_l_over_d =
            (2.6 * elastic_modulus_mpa * t_over_d.powf(2.5)) / req_p_cr + 0.45 * t_over_d.sqrt();
        let max_l = max_l_over_d * outer_diameter_mm;

        let recommendation = if is_stable {
            format!(
                "仅弹性失稳预警（非 GB/T 150.3-2024 图算法校核）：外压初算通过，许用外压 {p_allow:.3} MPa ≥ 设计外压 {external_pressure_mpa:.3} MPa（最大允许无支撑长度 {max_l:.0} mm）；严禁作为规范校核签发依据"
            )
        } else {
            format!(
                "【负压失稳预警】（仅弹性初算，非 GB/T 150.3-2024 图算法校核）许用外压 {p_allow:.3} MPa < 设计外压 {external_pressure_mpa:.3} MPa！建议增厚筒体或增设外加强圈（加强圈间距需 ≤ {max_l:.0} mm）"
            )
        };

        VacuumStabilityResult {
            critical_pressure_mpa: p_cr,
            allowable_external_pressure_mpa: p_allow,
            is_stable,
            max_unsupported_length_mm: max_l,
            recommendation,
            // 审核 P0-3：图算法未接入前恒为 None（未校核）
            normative_check: None,
        }
    }

    /// GB/T 150.3 外压 A→B 图双对数坐标查表插值框架（对给定已数字化材料曲线在 `(A_strain, B_mpa)` 点阵上执行 `log10` 双对数线性插值）
    ///
    /// TODO(溯源): 全套 GB/T 150.3 图 6-1~6-12 材料 B 曲线族待对照官方原版 PDF 逐点数字化录入；
    /// 在仅输入纯弹性阶段斜线或部分校验控制点前，超出曲线有效区间、非有限值或点列非严格递增时一律返回 `None`。
    #[must_use]
    pub fn log_log_interp_b_curve(points: &[(f64, f64)], strain_a: f64) -> Option<f64> {
        if points.len() < 2 || !strain_a.is_finite() || strain_a <= 0.0 {
            return None;
        }
        // 全点阵有限性、严格正数与严格单调递增前置校验，避免未排序或异常点跳过区间
        if points
            .iter()
            .any(|&(a, b)| !a.is_finite() || !b.is_finite() || a <= 0.0 || b <= 0.0)
        {
            return None;
        }
        if points.windows(2).any(|w| w[0].0 >= w[1].0) {
            return None;
        }
        let first = points.first()?;
        let last = points.last()?;
        if strain_a < first.0 || strain_a > last.0 {
            return None;
        }
        for w in points.windows(2) {
            let (a0, b0) = w[0];
            let (a1, b1) = w[1];
            if strain_a <= a1 {
                let lx0 = a0.log10();
                let lx1 = a1.log10();
                let ly0 = b0.log10();
                let ly1 = b1.log10();
                let ratio = ((strain_a.log10() - lx0) / (lx1 - lx0)).clamp(0.0, 1.0);
                let log_b = ly0 + (ly1 - ly0) * ratio;
                return Some(10.0_f64.powf(log_b));
            }
        }
        None
    }
}

/// 耐压试验适用的规范体系
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PressureTestBasis {
    /// GB/T 150.1 容器本体：液压 1.25 × p × [σ]/[σ]ᵗ
    GbT150Vessel,
    /// HG/T 2650 套管式换热器：液压 1.5 × p × [σ]/[σ]ᵗ
    HgT2650JacketedHeatExchanger,
    /// GB/T 20801.5 工业管道：液压 1.5 × p × [σ]/[σ]ᵗ
    GbT20801Piping,
    /// GB/T 20801.5 附录 A 高压氢气管道（41 MPa < p < 100 MPa）：2.0 × p
    GbT20801HighPressureHydrogen,
}

impl PressureTestBasis {
    /// 液压试验基准系数
    #[must_use]
    pub const fn hydraulic_factor(self) -> f64 {
        match self {
            Self::GbT150Vessel => 1.25,
            Self::HgT2650JacketedHeatExchanger | Self::GbT20801Piping => 1.5,
            Self::GbT20801HighPressureHydrogen => 2.0,
        }
    }

    /// 气压试验基准系数（GB/T 150.1 红线：严格为 1.10，绝不回退旧标 1.15）
    #[must_use]
    pub const fn pneumatic_factor(self) -> Option<f64> {
        match self {
            Self::GbT20801HighPressureHydrogen => None,
            _ => Some(1.10),
        }
    }

    /// 中文规范标签（含年号与完整标准名称）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GbT150Vessel => "GB/T 150.1-2024 《压力容器 第1部分：通用要求》",
            Self::HgT2650JacketedHeatExchanger => "HG/T 2650-2016 《套管式换热器》",
            Self::GbT20801Piping => {
                "GB/T 20801.5-2020 《压力管道规范 工业管道 第5部分：检验与试验》"
            }
            Self::GbT20801HighPressureHydrogen => {
                "GB/T 20801.5-2020 《压力管道规范 工业管道 第5部分：检验与试验》（附录A 高压氢气管道）"
            }
        }
    }
}

/// 耐压试验压力计算结果（含液柱静压叠加）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PressureTestResult {
    pub basis: PressureTestBasis,
    /// 采用的应力比 `[σ]/[σ]ᵗ`，恒 ≥ 1.0
    pub stress_ratio: f64,
    /// 顶部表压液压试验压力（MPa）
    pub hydraulic_mpa: f64,
    /// 液柱静压增量（MPa，`ρ·g·H / 1e6`）
    pub liquid_static_head_mpa: f64,
    /// 底部实测液压试验压力（MPa，= 顶部试验压力 + 液柱静压）
    pub hydraulic_bottom_mpa: f64,
    /// 气压试验压力（MPa，该体系不允许时为 None）
    pub pneumatic_mpa: Option<f64>,
    /// 是否为常压设备（p_design == 0，做充水试漏）
    pub is_atmospheric: bool,
    /// 是否为外压/真空容器以内压试验（GB 150.1 4.7.1.6/4.7.2.3，p<0）
    #[serde(default)]
    pub is_external: bool,
}

impl PressureTestResult {
    /// 生成可写入技术特性表的说明文字
    #[must_use]
    pub fn describe(&self) -> String {
        if self.is_atmospheric {
            return "常压设备，充水试漏，不做耐压试验".to_string();
        }
        // 外压/真空容器以内压试验（4.7.1.6/4.7.2.3）
        if self.is_external {
            let mut base = format!(
                "{}：外压容器以内压试验（GB 150.1 4.7.1.6/4.7.2.3），液压 {:.2} MPa（{:.2}×|p|）",
                self.basis.label(),
                self.hydraulic_mpa,
                self.basis.hydraulic_factor()
            );
            if let (Some(p), Some(pf)) = (self.pneumatic_mpa, self.basis.pneumatic_factor()) {
                base.push_str(&format!("，气压 {p:.2} MPa（{pf:.2}×|p|）"));
            }
            if self.liquid_static_head_mpa > 0.001 {
                base.push_str(&format!(
                    "，叠加液柱静压 {:.3} MPa → 底部 {:.2} MPa",
                    self.liquid_static_head_mpa, self.hydraulic_bottom_mpa
                ));
            }
            return base;
        }
        let base = if self.liquid_static_head_mpa > 0.001 {
            format!(
                "{}：顶部液压 {:.2} MPa（{:.2}×p×{:.3}），叠加液柱静压 {:.3} MPa → 底部 {:.2} MPa",
                self.basis.label(),
                self.hydraulic_mpa,
                self.basis.hydraulic_factor(),
                self.stress_ratio,
                self.liquid_static_head_mpa,
                self.hydraulic_bottom_mpa
            )
        } else {
            format!(
                "{}：液压 {:.2} MPa（{:.2}×p×{:.3}）",
                self.basis.label(),
                self.hydraulic_mpa,
                self.basis.hydraulic_factor(),
                self.stress_ratio
            )
        };
        match self.pneumatic_mpa {
            Some(p) => format!("{base}；气压 {p:.2} MPa"),
            None => format!("{base}；该体系不做气压试验"),
        }
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// 耐压试验薄膜应力校核结果（σT ≤ 0.9·Rel·φ，GB/T 150.1 液压试验）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HydraulicMembraneStressCheck {
    /// 试验压力下圆筒薄膜应力 σT = pT·(Di+δe)/(2·δe)（MPa，GB/T 150.1 式 4-3；审核 C：分母不再含 φ）
    pub sigma_t_mpa: f64,
    /// 限值 0.9·Rel·φ（MPa，Rel 为试验温度下材料规定塑性延伸强度）
    pub limit_mpa: f64,
    /// 是否通过
    pub passed: bool,
}

/// 耐压试验压力统一引擎
pub struct PressureTestEngine;

impl PressureTestEngine {
    /// 液压试验薄膜应力校核（GB/T 150.1：σT = pT·(Di+δe)/(2·δe) ≤ 0.9·Rel·φ）
    ///
    /// 审核 C：计算应力按 GB/T 150.1 式(4-3) 不带 φ；φ 仅出现在判据
    /// 0.9·Rel·φ 中（式右端）。原实现分母多乘 φ（把判据系数误入应力式），
    /// φ=0.85 时计算应力被放大 1.176 倍 → 试验压力被误抬（超压试验风险方向）。
    ///
    /// `rel_mpa` 为试验温度下材料规定塑性延伸强度（Rp0.2），须由 GB/T 150.2 标准表查得，
    /// 禁止以许用应力推算代替（本表未收录前调用方须以 TBD 呈现，不得静默跳过）。
    #[must_use]
    pub fn check_hydraulic_membrane_stress(
        p_test_mpa: f64,
        inner_diameter_mm: f64,
        effective_thickness_mm: f64,
        joint_efficiency: f64,
        rel_mpa: f64,
    ) -> HydraulicMembraneStressCheck {
        Self::check_membrane_stress_internal(
            p_test_mpa,
            inner_diameter_mm,
            effective_thickness_mm,
            joint_efficiency,
            rel_mpa,
            false,
            0.9,
        )
    }

    /// 球壳液压试验薄膜应力校核（GB/T 150.1：σT = pT·(Di+δe)/(4·δe) ≤ 0.9·Rel·φ）
    #[must_use]
    pub fn check_sphere_hydraulic_membrane_stress(
        p_test_mpa: f64,
        inner_diameter_mm: f64,
        effective_thickness_mm: f64,
        joint_efficiency: f64,
        rel_mpa: f64,
    ) -> HydraulicMembraneStressCheck {
        Self::check_membrane_stress_internal(
            p_test_mpa,
            inner_diameter_mm,
            effective_thickness_mm,
            joint_efficiency,
            rel_mpa,
            true,
            0.9,
        )
    }

    /// 气压试验薄膜应力校核（GB/T 150.1：圆筒分母 `2·δe`，球壳分母 `4·δe`，限值统一严格为 `0.8·Rel·φ`）
    #[must_use]
    pub fn check_pneumatic_membrane_stress(
        p_test_mpa: f64,
        inner_diameter_mm: f64,
        effective_thickness_mm: f64,
        joint_efficiency: f64,
        rel_mpa: f64,
        is_sphere: bool,
    ) -> HydraulicMembraneStressCheck {
        Self::check_membrane_stress_internal(
            p_test_mpa,
            inner_diameter_mm,
            effective_thickness_mm,
            joint_efficiency,
            rel_mpa,
            is_sphere,
            0.8,
        )
    }

    fn check_membrane_stress_internal(
        p_test_mpa: f64,
        inner_diameter_mm: f64,
        effective_thickness_mm: f64,
        joint_efficiency: f64,
        rel_mpa: f64,
        is_sphere: bool,
        yield_coeff: f64,
    ) -> HydraulicMembraneStressCheck {
        if !p_test_mpa.is_finite()
            || !inner_diameter_mm.is_finite()
            || !effective_thickness_mm.is_finite()
            || !joint_efficiency.is_finite()
            || !rel_mpa.is_finite()
            || p_test_mpa < 0.0
            || inner_diameter_mm <= 0.0
            || effective_thickness_mm <= 0.0
            || joint_efficiency <= 0.0
            || rel_mpa <= 0.0
        {
            return HydraulicMembraneStressCheck {
                sigma_t_mpa: 0.0,
                limit_mpa: 0.0,
                passed: false,
            };
        }
        let geom_factor = if is_sphere { 4.0 } else { 2.0 };
        let denom = (geom_factor * effective_thickness_mm).max(1e-6);
        let sigma_t = p_test_mpa * (inner_diameter_mm + effective_thickness_mm) / denom;
        let limit = yield_coeff * rel_mpa * joint_efficiency;
        HydraulicMembraneStressCheck {
            sigma_t_mpa: sigma_t,
            limit_mpa: limit,
            passed: sigma_t <= limit,
        }
    }

    /// A/B 双腔独立耐压试验核算（换热器管程/壳程或夹套容器，各自按独立工作/设计参数与材料应力比计算）
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn evaluate_multichamber_pressure_tests(
        p_design_a_mpa: f64,
        sigma_a_t_mpa: f64,
        sigma_a_20_mpa: f64,
        basis_a: PressureTestBasis,
        col_height_a_mm: f64,
        p_design_b_mpa: Option<f64>,
        sigma_b_t_mpa: f64,
        sigma_b_20_mpa: f64,
        basis_b: PressureTestBasis,
        col_height_b_mm: f64,
    ) -> (PressureTestResult, Option<PressureTestResult>) {
        let res_a = Self::calculate_with_static_head(
            p_design_a_mpa,
            sigma_a_t_mpa,
            sigma_a_20_mpa,
            basis_a,
            col_height_a_mm,
            1000.0,
        );
        let res_b = p_design_b_mpa.map(|pb| {
            Self::calculate_with_static_head(
                pb,
                sigma_b_t_mpa,
                sigma_b_20_mpa,
                basis_b,
                col_height_b_mm,
                1000.0,
            )
        });
        (res_a, res_b)
    }
    /// 计算耐压试验压力（不含液柱静压，等效于 `liquid_column_height_mm = 0.0`）
    #[must_use]
    pub fn calculate(
        p_design: f64,
        allowed_stress_mpa: f64,
        base_stress_mpa: f64,
        basis: PressureTestBasis,
    ) -> PressureTestResult {
        Self::calculate_with_static_head(
            p_design,
            allowed_stress_mpa,
            base_stress_mpa,
            basis,
            0.0,
            1000.0,
        )
    }

    /// 计算耐压试验压力并叠加立式/卧式水压试验液柱静压（`ρ * g * H`）
    #[must_use]
    pub fn calculate_with_static_head(
        p_design: f64,
        allowed_stress_mpa: f64,
        base_stress_mpa: f64,
        basis: PressureTestBasis,
        liquid_column_height_mm: f64,
        test_fluid_density_kg_m3: f64,
    ) -> PressureTestResult {
        let h_m = if liquid_column_height_mm.is_finite() {
            liquid_column_height_mm.max(0.0) / 1000.0
        } else {
            0.0
        };
        let rho = if test_fluid_density_kg_m3.is_finite() {
            test_fluid_density_kg_m3.max(0.0)
        } else {
            0.0
        };
        // g = 9.80665 m/s²，换算为 MPa（÷ 1e6）
        let static_head_mpa = (rho * 9.806_65 * h_m) / 1_000_000.0;

        if !p_design.is_finite() {
            return PressureTestResult {
                basis,
                stress_ratio: 1.0,
                hydraulic_mpa: 0.0,
                liquid_static_head_mpa: static_head_mpa,
                hydraulic_bottom_mpa: round2(static_head_mpa),
                pneumatic_mpa: None,
                is_atmospheric: true,
                is_external: false,
            };
        }
        if p_design < 0.0 {
            // GB 150.1—2011 4.7.1.6 / 4.7.2.3：外压容器和真空容器以内压进行压力试验，
            // pT = 1.25p（液压，式 4-5）/ 1.10p（气压，式 4-6），p 取设计外压绝对值，不乘应力比
            let p_mag = -p_design;
            return PressureTestResult {
                basis,
                stress_ratio: 1.0,
                hydraulic_mpa: round2(basis.hydraulic_factor() * p_mag),
                liquid_static_head_mpa: static_head_mpa,
                hydraulic_bottom_mpa: round2(basis.hydraulic_factor() * p_mag + static_head_mpa),
                pneumatic_mpa: basis.pneumatic_factor().map(|f| round2(f * p_mag)),
                is_atmospheric: false,
                is_external: true,
            };
        }
        if p_design == 0.0 {
            // p=0：NB/T 47003.1 常压容器体系，充水试漏不做耐压试验，顶部表压为 0（底部仅含液柱静压）
            return PressureTestResult {
                basis,
                stress_ratio: 1.0,
                hydraulic_mpa: 0.0,
                liquid_static_head_mpa: static_head_mpa,
                hydraulic_bottom_mpa: round2(static_head_mpa),
                pneumatic_mpa: None,
                is_atmospheric: true,
                is_external: false,
            };
        }

        let stress_ratio = if allowed_stress_mpa > 0.0 && base_stress_mpa > 0.0 {
            (base_stress_mpa / allowed_stress_mpa).max(1.0)
        } else {
            1.0
        };

        let hydraulic = round2(basis.hydraulic_factor() * p_design * stress_ratio);
        let hydraulic_bottom = round2(hydraulic + static_head_mpa);
        let pneumatic = basis
            .pneumatic_factor()
            .map(|f| round2(f * p_design * stress_ratio));

        PressureTestResult {
            basis,
            stress_ratio,
            hydraulic_mpa: hydraulic,
            liquid_static_head_mpa: static_head_mpa,
            hydraulic_bottom_mpa: hydraulic_bottom,
            pneumatic_mpa: pneumatic,
            is_atmospheric: false,
            is_external: false,
        }
    }

    /// 从设备名称保守推断规范体系
    #[must_use]
    pub fn infer_basis(equipment_name: &str) -> PressureTestBasis {
        let n = equipment_name.to_lowercase();
        if n.contains("套管") || n.contains("double pipe") || n.contains("double-pipe") {
            PressureTestBasis::HgT2650JacketedHeatExchanger
        } else {
            PressureTestBasis::GbT150Vessel
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsg21_chart_boundary_segments_and_anchors() {
        // 自检锚点（2026-11-07 用户查图定案，2026-11-30 官方 PDF 数字化复核）
        let g1 = |p: f64, v: f64| {
            Tsg21Classifier::classify_chamber(&ChamberClassificationInput {
                chamber_name: "腔体".to_string(),
                working_pressure_mpa: p,
                design_pressure_mpa: p,
                volume_m3: v,
                inner_diameter_mm: 2000.0,
                hazard_group: MediumHazardGroup::Group1ToxicOrExplosive,
                phase: MediumPhase::GasOrLiquefiedGas,
                is_simple_vessel_eligible: false,
            })
        };
        let g2 = |p: f64, v: f64| {
            Tsg21Classifier::classify_chamber(&ChamberClassificationInput {
                chamber_name: "腔体".to_string(),
                working_pressure_mpa: p,
                design_pressure_mpa: p,
                volume_m3: v,
                inner_diameter_mm: 2000.0,
                hazard_group: MediumHazardGroup::Group2General,
                phase: MediumPhase::GasOrLiquefiedGas,
                is_simple_vessel_eligible: false,
            })
        };

        // ① 第一组 0.7 MPa×100 m³（中泰高沸塔教训用例）→ Ⅱ，分界取 p=1.6 水平段
        let tower = g1(0.7, 100.0);
        assert_eq!(tower.category, VesselCategory::ClassII);
        assert!(tower.reason.contains("p=1.6 水平段"));
        // ② LPG 球罐 1.77 MPa×100 m³ → Ⅲ（中压段 p≥1.6）
        assert_eq!(g1(1.77, 100.0).category, VesselCategory::ClassIII);
        // ③ 液氨储罐 2.16 MPa×120 m³ → Ⅲ
        assert_eq!(g1(2.16, 120.0).category, VesselCategory::ClassIII);
        // ④ 天然气缓冲罐 0.8 MPa×10 m³ → Ⅱ（pV=50 斜段，pV=8<50）
        let gas = g1(0.8, 10.0);
        assert_eq!(gas.category, VesselCategory::ClassII);
        assert!(gas.reason.contains("pV=50 斜段"));

        // 图 A-1 分段边界（A1.3.5(1) 线上就高）
        assert_eq!(g1(10.0, 4.0).category, VesselCategory::ClassIII);
        assert_eq!(g1(9.99, 4.0).category, VesselCategory::ClassII);
        assert_eq!(g1(1.6, 31.25).category, VesselCategory::ClassIII);
        assert_eq!(g1(0.2, 5000.0).category, VesselCategory::ClassIII);
        assert_eq!(g1(0.15, 20_000.0).category, VesselCategory::ClassIII);
        assert_eq!(g1(0.05, 20_000.0).category, VesselCategory::NonSupervised);

        // 图 A-2 分段边界
        assert_eq!(g2(10.0, 50.0).category, VesselCategory::ClassIII);
        assert_eq!(g2(9.99, 50.0).category, VesselCategory::ClassII);
        assert_eq!(g2(5.0, 100.0).category, VesselCategory::ClassIII);
        assert_eq!(g2(1.6, 100.0).category, VesselCategory::ClassII);
        assert_eq!(g2(1.6, 312.5).category, VesselCategory::ClassIII);
        // Ⅱ 类区在 V≥312.5 收口：p=1.5 落回Ⅰ、p=0.51 在 pV=5000 线上为Ⅲ
        assert_eq!(g2(1.5, 312.5).category, VesselCategory::ClassI);
        assert_eq!(g2(0.51, 10_000.0).category, VesselCategory::ClassIII);
        assert_eq!(g2(0.49, 10_000.0).category, VesselCategory::ClassI);
        assert_eq!(g2(0.11, 60_000.0).category, VesselCategory::ClassIII);

        // 简单压力容器统一划Ⅰ类路径（A1.3.5(2)）保持
        let simple = Tsg21Classifier::classify_chamber(&ChamberClassificationInput {
            chamber_name: "储气罐".to_string(),
            working_pressure_mpa: 0.8,
            design_pressure_mpa: 0.8,
            volume_m3: 0.5,
            inner_diameter_mm: 800.0,
            hazard_group: MediumHazardGroup::Group2General,
            phase: MediumPhase::GasOrLiquefiedGas,
            is_simple_vessel_eligible: true,
        });
        assert_eq!(simple.category, VesselCategory::SimplePressureVessel);

        // 低于标准沸点且气相空间 < 0.03 m³ => 非监检容器（原有回归保留）
        let full_liquid = Tsg21Classifier::classify_chamber(&ChamberClassificationInput {
            chamber_name: "满液酸罐".to_string(),
            working_pressure_mpa: 0.3,
            design_pressure_mpa: 0.4,
            volume_m3: 5.0,
            inner_diameter_mm: 1400.0,
            hazard_group: MediumHazardGroup::Group1ToxicOrExplosive,
            phase: MediumPhase::LiquidBelowBoilingPoint {
                gas_space_volume_m3: 0.01,
            },
            is_simple_vessel_eligible: false,
        });
        assert_eq!(full_liquid.category, VesselCategory::NonSupervised);
    }

    #[test]
    fn tsg21_invalid_numeric_inputs_fail_closed_across_chambers() {
        let make_chamber = |name: &str| ChamberClassificationInput {
            chamber_name: name.to_string(),
            working_pressure_mpa: 0.8,
            design_pressure_mpa: 0.8,
            volume_m3: 10.0,
            inner_diameter_mm: 1000.0,
            hazard_group: MediumHazardGroup::Group2General,
            phase: MediumPhase::GasOrLiquefiedGas,
            is_simple_vessel_eligible: false,
        };

        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for field in ["working_pressure", "design_pressure", "volume", "diameter"] {
                let mut chamber = make_chamber("无效腔");
                match field {
                    "working_pressure" => chamber.working_pressure_mpa = invalid,
                    "design_pressure" => chamber.design_pressure_mpa = invalid,
                    "volume" => chamber.volume_m3 = invalid,
                    "diameter" => chamber.inner_diameter_mm = invalid,
                    _ => {}
                }
                let point = Tsg21Classifier::classify_chamber(&chamber);
                assert_eq!(point.category, VesselCategory::Invalid, "{field}={invalid}");
                assert_eq!(point.chart_id, "TBD", "{field}={invalid}");
                assert!(serde_json::to_string(&point).is_ok(), "{field}={invalid}");
            }

            let mut chamber = make_chamber("无效低温液体腔");
            chamber.phase = MediumPhase::LiquidBelowBoilingPoint {
                gas_space_volume_m3: invalid,
            };
            assert_eq!(
                Tsg21Classifier::classify_chamber(&chamber).category,
                VesselCategory::Invalid
            );
            assert!(serde_json::to_string(&Tsg21Classifier::classify_chamber(&chamber)).is_ok());
        }

        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut invalid_chamber = make_chamber("异常腔");
            invalid_chamber.working_pressure_mpa = invalid;
            let result =
                Tsg21Classifier::classify_multi_chamber(&[make_chamber("正常腔"), invalid_chamber]);
            assert_eq!(result.final_category, VesselCategory::Invalid);
            assert!(result.classification_tbd);
            assert!(!result.requires_gov_inspection);
            assert!(
                result
                    .warnings
                    .iter()
                    .any(|warning| warning.contains("异常腔"))
            );
        }

        let mut overflow = make_chamber("乘积溢出腔");
        overflow.design_pressure_mpa = f64::MAX;
        overflow.volume_m3 = f64::MAX;
        assert_eq!(
            Tsg21Classifier::classify_chamber(&overflow).category,
            VesselCategory::Invalid
        );
    }

    #[test]
    fn document_classification_uses_real_working_pressure_at_scope_boundary() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta.set_working_pressure_mpa(Some(0.099));
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        doc.meta
            .set_tsg21_medium_group(Some(pv_model::TechSpecMediumGroup::Group1ToxicOrExplosive));
        let below = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(!below.classification_tbd);
        assert_eq!(below.final_category, VesselCategory::NonSupervised);
        assert!(below.chambers[0].reason.contains("真实工作压力 0.099 MPa"));

        doc.meta.set_working_pressure_mpa(Some(0.1));
        let at_boundary = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(!at_boundary.classification_tbd);
        assert_eq!(at_boundary.final_category, VesselCategory::ClassII);
        assert!(at_boundary.requires_gov_inspection);
    }

    #[test]
    fn document_classification_missing_inputs_are_explicit_tbd() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta.set_working_pressure_mpa(None);
        doc.meta.set_medium_phase(None);
        let result = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(result.classification_tbd);
        assert!(result.category_name.contains("TBD"));
        assert!(result.warnings[0].contains("真实工作压力"));
        assert!(result.warnings[0].contains("介质相态"));
        assert!(!result.requires_gov_inspection);

        for invalid_pressure in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            doc.meta.set_working_pressure_mpa(Some(invalid_pressure));
            let invalid = Tsg21Classifier::classify_document_from_meta(&doc);
            assert!(invalid.classification_tbd);
            assert_eq!(invalid.final_category, VesselCategory::Invalid);
            assert!(!invalid.requires_gov_inspection);
            assert!(serde_json::to_string(&invalid).is_ok());
        }

        doc.meta.set_working_pressure_mpa(Some(0.3));
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        doc.meta.design_pressure_a_mpa = f64::NAN;
        let invalid_design_pressure = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(invalid_design_pressure.classification_tbd);
        assert_eq!(
            invalid_design_pressure.final_category,
            VesselCategory::Invalid
        );
        assert!(serde_json::to_string(&invalid_design_pressure).is_ok());

        doc.meta.set_working_pressure_mpa(Some(0.3));
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::LiquidBelowBoilingPoint));
        let liquid = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(!liquid.classification_tbd);
        assert!(liquid.requires_gov_inspection);
    }

    #[test]
    fn pressure_test_redlines_and_static_head() -> Result<(), String> {
        // 气压试验必须为 1.10，绝不可回退 1.15
        let r = PressureTestEngine::calculate(1.0, 150.0, 150.0, PressureTestBasis::GbT150Vessel);
        let pneu = r.pneumatic_mpa.ok_or("容器体系应允许气压试验")?;
        assert!((pneu - 1.10).abs() < 0.005);

        // 套管式换热器 1.5 倍
        let hx = PressureTestEngine::calculate(
            1.75,
            150.0,
            165.0,
            PressureTestBasis::HgT2650JacketedHeatExchanger,
        );
        assert!((hx.hydraulic_mpa - 2.89).abs() < 0.005);

        // 立式 10m 水柱静压叠加：1000 * 9.80665 * 10 / 1e6 = 0.098 MPa
        let tall = PressureTestEngine::calculate_with_static_head(
            1.0,
            150.0,
            150.0,
            PressureTestBasis::GbT150Vessel,
            10_000.0,
            1000.0,
        );
        assert!((tall.liquid_static_head_mpa - 0.098_066_5).abs() < 1e-6);
        assert!((tall.hydraulic_bottom_mpa - 1.35).abs() < 0.005);
        Ok(())
    }

    #[test]
    fn test_multichamber_and_sphere_hydro_test() -> Result<(), String> {
        // 1) 修正 p=0 常压容器不应显示误导性的 0.10 MPa 试验压力
        let atm = PressureTestEngine::calculate_with_static_head(
            0.0,
            170.0,
            170.0,
            PressureTestBasis::GbT150Vessel,
            5_000.0,
            1000.0,
        );
        assert!(atm.is_atmospheric);
        assert_eq!(atm.hydraulic_mpa, 0.0);

        // 2) 球壳液压薄膜应力 σT = pT*(Di+δe)/(4δe) ≤ 0.9·Rel·φ，是同参数圆筒的 1/2
        let sph = PressureTestEngine::check_sphere_hydraulic_membrane_stress(
            2.5, 4000.0, 20.0, 1.0, 345.0,
        );
        assert!((sph.sigma_t_mpa - 125.625).abs() < 0.1);
        assert!((sph.limit_mpa - 310.5).abs() < 0.1);
        assert!(sph.passed);

        // 3) 气压试验限值严格按 0.8·Rel·φ
        let pneu = PressureTestEngine::check_pneumatic_membrane_stress(
            2.2, 1600.0, 10.0, 0.85, 300.0, false,
        );
        // 限值 = 0.8 * 300 * 0.85 = 204 MPa；应力 = 2.2 * 1610 / 20 = 177.1 MPa
        assert!((pneu.limit_mpa - 204.0).abs() < 1e-6);
        assert!(pneu.passed);

        // 4) A/B 双腔独立试压核算（不同介质应力比）
        let (ra, rb_opt) = PressureTestEngine::evaluate_multichamber_pressure_tests(
            1.0,
            150.0,
            180.0,
            PressureTestBasis::GbT150Vessel,
            0.0,
            Some(2.0),
            120.0,
            120.0,
            PressureTestBasis::HgT2650JacketedHeatExchanger,
            0.0,
        );
        let rb = rb_opt.ok_or("启用 B 腔后应输出独立 B 腔试压结果")?;
        assert!((ra.hydraulic_mpa - 1.50).abs() < 0.01);
        assert!((rb.hydraulic_mpa - 3.00).abs() < 0.01);

        // 5) 双对数外压 B 曲线线性插值与非单调/非法输入拦截
        let curve = [(1e-4, 10.0), (1e-3, 100.0)];
        let mid = StrengthEstimator::log_log_interp_b_curve(&curve, 10.0_f64.powf(-3.5))
            .ok_or("区间内双对数插值应命中")?;
        assert!((mid - 10.0_f64.powf(1.5)).abs() < 1e-4);
        assert!(StrengthEstimator::log_log_interp_b_curve(&curve, 5e-3).is_none());
        let non_monotonic = [(1e-3, 100.0), (1e-4, 10.0)];
        assert!(StrengthEstimator::log_log_interp_b_curve(&non_monotonic, 5e-4).is_none());
        let with_nan = [(1e-4, 10.0), (5e-4, f64::NAN), (1e-3, 100.0)];
        assert!(StrengthEstimator::log_log_interp_b_curve(&with_nan, 2e-4).is_none());

        // 6) B 腔传 Some(0.0) 对称返回常压夹套试验对象（而非丢弃成 None）
        let (_, rb_atm_opt) = PressureTestEngine::evaluate_multichamber_pressure_tests(
            1.0,
            150.0,
            180.0,
            PressureTestBasis::GbT150Vessel,
            0.0,
            Some(0.0),
            120.0,
            120.0,
            PressureTestBasis::HgT2650JacketedHeatExchanger,
            0.0,
        );
        let rb_atm = rb_atm_opt.ok_or("常压 B 腔传 Some(0.0) 应返回常压结果")?;
        assert!(rb_atm.is_atmospheric);
        assert_eq!(rb_atm.hydraulic_mpa, 0.0);
        Ok(())
    }

    #[test]
    fn vacuum_stability_and_thickness_estimation() {
        let thk =
            StrengthEstimator::estimate_cylinder_thickness(1.6, 1400.0, 170.0, 0.85, 2.0, 0.3);
        assert!(thk.calculated_thickness_mm > 7.5 && thk.calculated_thickness_mm < 8.5);
        assert_eq!(thk.recommended_nominal_mm, 12.0);
        assert!(
            thk.applicability_note.is_none(),
            "常规工况应在公式适用范围内"
        );

        let vac =
            StrengthEstimator::check_vacuum_external_pressure(1420.0, 9.2, 2650.0, 0.1, 190_000.0);
        assert!(vac.is_stable);
    }

    /// 审核 P0-4 回归：内压圆筒 pc > 0.4[σ]^tφ 时必须标注超出适用范围；分母 ≤ 0 时标注无解
    #[test]
    fn cylinder_formula_flags_out_of_applicability() {
        // 0.4 × 170 × 0.85 = 57.8 MPa
        let ok =
            StrengthEstimator::estimate_cylinder_thickness(57.0, 1000.0, 170.0, 0.85, 0.0, 0.0);
        assert!(ok.applicability_note.is_none());
        let thick_wall =
            StrengthEstimator::estimate_cylinder_thickness(60.0, 1000.0, 170.0, 0.85, 0.0, 0.0);
        assert!(
            thick_wall
                .applicability_note
                .as_deref()
                .is_some_and(|n| n.contains("0.4"))
        );
        // 2 × 170 × 0.85 = 289 MPa → 300 MPa 无解
        let no_solution =
            StrengthEstimator::estimate_cylinder_thickness(300.0, 1000.0, 170.0, 0.85, 0.0, 0.0);
        assert!(
            no_solution
                .applicability_note
                .as_deref()
                .is_some_and(|n| n.contains("无解"))
        );
    }

    /// 审核 P0-4 回归：椭圆封头分母 ≤ 0 时标注无解，常规工况不标注
    #[test]
    fn elliptical_head_formula_flags_no_solution() {
        let ok = StrengthEstimator::estimate_elliptical_head_thickness(
            1.6, 1400.0, 170.0, 0.85, 2.0, 0.3,
        );
        assert!(ok.applicability_note.is_none());
        let bad = StrengthEstimator::estimate_elliptical_head_thickness(
            600.0, 1400.0, 170.0, 0.85, 2.0, 0.3,
        );
        assert!(bad.applicability_note.is_some());
    }

    /// 审核回归：NaN 压力、零许用应力、零焊缝系数均必须标注无效输入且不得产出 NaN；常压 0 MPa 正常放行
    #[test]
    fn thickness_formulas_reject_nan_and_non_positive_strength_inputs() {
        let atm_cyl =
            StrengthEstimator::estimate_cylinder_thickness(0.0, 1000.0, 170.0, 0.85, 0.0, 0.0);
        assert!(atm_cyl.applicability_note.is_none());
        let atm_head = StrengthEstimator::estimate_elliptical_head_thickness(
            0.0, 1000.0, 170.0, 0.85, 0.0, 0.0,
        );
        assert!(atm_head.applicability_note.is_none());

        for res in [
            StrengthEstimator::estimate_cylinder_thickness(f64::NAN, 1000.0, 170.0, 0.85, 0.0, 0.0),
            StrengthEstimator::estimate_cylinder_thickness(1.0, 1000.0, 0.0, 0.85, 0.0, 0.0),
            StrengthEstimator::estimate_cylinder_thickness(1.0, 1000.0, 170.0, 0.0, 0.0, 0.0),
            StrengthEstimator::estimate_elliptical_head_thickness(
                f64::NAN,
                1000.0,
                170.0,
                0.85,
                0.0,
                0.0,
            ),
            StrengthEstimator::estimate_elliptical_head_thickness(1.0, 1000.0, 0.0, 0.85, 0.0, 0.0),
            StrengthEstimator::estimate_elliptical_head_thickness(
                1.0, 1000.0, 170.0, 0.0, 0.0, 0.0,
            ),
        ] {
            assert!(
                res.applicability_note.is_some(),
                "无效参数必须标注适用性说明"
            );
            assert!(res.calculated_thickness_mm.is_finite());
            assert!(res.design_thickness_mm.is_finite());
            assert!(res.recommended_nominal_mm.is_finite());
        }
    }

    #[test]
    fn infer_medium_hazard_group_respects_ghpv_property_and_medium_name() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        // 1. 显式分组优先于介质名
        doc.meta
            .extra_params
            .insert("介质分组".to_string(), "第一组".to_string());
        doc.meta.medium = "工业水".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group1ToxicOrExplosive
        );

        doc.meta.extra_params.clear();
        doc.meta.medium = "特种液体 (第二组)".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );

        // 2. 高惠介质特性优先级
        doc.meta.extra_params.clear();
        doc.meta.medium = "未知混合液".to_string();
        doc.meta
            .extra_params
            .insert("介质特性".to_string(), "无毒不易爆".to_string());
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );

        doc.meta
            .extra_params
            .insert("介质特性".to_string(), "轻度危害，易爆".to_string());
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group1ToxicOrExplosive
        );

        doc.meta.extra_params.clear();
        doc.meta
            .extra_params
            .insert("FLUIDPROPERTYANDTYPEA".to_string(), "极度危害".to_string());
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group1ToxicOrExplosive
        );

        // 3. 介质名第一组黑名单与第二组白名单（含氢氧化钠不被 "氢" 误伤）
        doc.meta.extra_params.clear();
        doc.meta.medium = "液氨 (NH3)".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group1ToxicOrExplosive
        );

        doc.meta.medium = "工业水".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );

        doc.meta.medium = "30% 氢氧化钠".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );

        // 无毒氯化物盐水与非易爆中度危害不得误判为第一组
        doc.meta.medium = "氯化钠盐水".to_string();
        doc.meta
            .extra_params
            .insert("介质特性".to_string(), "中度危害".to_string());
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );
        doc.meta.extra_params.clear();

        // 4. 兜底：空或 "/" → Group2；未知非空介质 fail-safe → Group1
        doc.meta.medium = "/".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group2General
        );

        doc.meta.medium = "某专有有机中间体 X-99".to_string();
        assert_eq!(
            infer_medium_hazard_group(&doc),
            MediumHazardGroup::Group1ToxicOrExplosive
        );
    }

    #[test]
    fn tsg21_negative_inputs_fail_closed_across_chambers_and_meta() {
        let make_chamber = |name: &str| ChamberClassificationInput {
            chamber_name: name.to_string(),
            working_pressure_mpa: 0.8,
            design_pressure_mpa: 0.8,
            volume_m3: 10.0,
            inner_diameter_mm: 1000.0,
            hazard_group: MediumHazardGroup::Group2General,
            phase: MediumPhase::GasOrLiquefiedGas,
            is_simple_vessel_eligible: false,
        };

        for field in ["working_pressure", "design_pressure", "volume", "diameter"] {
            let mut chamber = make_chamber("负值腔");
            match field {
                "working_pressure" => chamber.working_pressure_mpa = -0.05,
                "design_pressure" => chamber.design_pressure_mpa = -0.1,
                "volume" => chamber.volume_m3 = -1.5,
                "diameter" => chamber.inner_diameter_mm = -200.0,
                _ => {}
            }
            let point = Tsg21Classifier::classify_chamber(&chamber);
            assert_eq!(point.category, VesselCategory::Invalid, "{field}");
            assert_eq!(point.chart_id, "TBD", "{field}");
            assert!(point.volume_m3 >= 0.0, "{field}");
            assert!(point.design_pressure_mpa >= 0.0, "{field}");
            assert!(point.reason.contains("负值"), "{field}: {}", point.reason);
        }

        let mut negative_gas_space = make_chamber("负气相容积腔");
        negative_gas_space.phase = MediumPhase::LiquidBelowBoilingPoint {
            gas_space_volume_m3: -0.01,
        };
        let gas_point = Tsg21Classifier::classify_chamber(&negative_gas_space);
        assert_eq!(gas_point.category, VesselCategory::Invalid);
        assert!(gas_point.reason.contains("气相空间容积"));

        let multi =
            Tsg21Classifier::classify_multi_chamber(&[make_chamber("正常腔"), negative_gas_space]);
        assert_eq!(multi.final_category, VesselCategory::Invalid);
        assert!(multi.classification_tbd);
        assert!(!multi.requires_gov_inspection);

        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        doc.meta.set_working_pressure_mpa(Some(-0.2));
        let neg_wp = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(neg_wp.classification_tbd);
        assert_eq!(neg_wp.final_category, VesselCategory::Invalid);
        assert!(!neg_wp.requires_gov_inspection);

        doc.meta.set_working_pressure_mpa(Some(0.3));
        doc.meta.design_pressure_a_mpa = -0.5;
        let neg_dp = Tsg21Classifier::classify_document_from_meta(&doc);
        assert!(neg_dp.classification_tbd);
        assert_eq!(neg_dp.final_category, VesselCategory::Invalid);
        assert_eq!(neg_dp.chambers[0].design_pressure_mpa, 0.0);
    }
}
