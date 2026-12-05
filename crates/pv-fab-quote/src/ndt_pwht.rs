//! 无损检测（NDT：NB/T 47013 / TSG 21）与焊后热处理（PWHT：GB/T 150.4）判定及费用核算
//!
//! **关键红线**：
//! - 玻璃鳞片胶泥内衬设备免除抽真空负压试验（`requires_vacuum_test == false`，`vacuum_test_fee_cny == 0.0`）
//! - 纯奥氏体不锈钢设备严禁误触发碳钢常规厚度 PWHT

use crate::material::MaterialGroup;
use crate::pressure_test::PressureTestPlan;
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldClass, WeldSeamRecord};
use pv_calc::{Tsg21ClassificationResult, VesselCategory, lining_spec_to_system};
use pv_lining::LiningSystem;
use pv_model::{PvDocument, TechSpecKey};
use pv_standards::{PwhtRule, gb150_pwht_rule};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 无损检测与焊后热处理核算报告
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NdtPwhtReport {
    /// A/B 类焊缝射线/超声检测比例（%）
    pub rt_ratio_pct: f64,
    /// RT 折算拍片张数（按 300mm 有效片长向上取整）
    pub rt_film_count: u32,
    /// PT / MT 表面探伤总长（m，含 C/D/E/管头及复合板复层 100% PT）
    pub pt_mt_length_m: f64,
    /// 是否需要承压耐压试验（A/B 腔任一启用；常压充水试漏为 false）
    pub requires_pressure_test: bool,
    /// 已启用且需要计费的耐压试验腔数（A/B，各腔独立计费）
    #[serde(default)]
    pub pressure_test_chamber_count: u8,
    /// 耐压试验输入或所需费用配置待核定
    #[serde(default)]
    pub pressure_test_requirement_tbd: bool,
    /// 是否需要内衬高压电火花检测
    pub requires_spark_test: bool,
    /// 是否需要内衬全负压抽真空试验（玻璃鳞片强制 false）
    pub requires_vacuum_test: bool,
    /// 负压试验费用（元，玻璃鳞片恒为 0.0）
    pub vacuum_test_fee_cny: f64,
    /// 第 7 列无损检测与检验试验总费（元）
    pub ndt_total_cny: f64,
    /// 是否触发焊后热处理（PWHT）
    pub pwht_triggered: bool,
    /// PWHT 触发原因说明
    pub pwht_reason: Option<String>,
    /// A/B 类焊缝 NDT 比例来源：技术特性表原文或「按规则推导」
    #[serde(default)]
    pub ndt_rule_source: String,
    /// PWHT 判定来源：技术特性表原文或「按规则推导」
    #[serde(default)]
    pub pwht_rule_source: String,
    /// 技术特性表显式 NDT 要求无法解析时为 true，比例与费用保持 TBD
    #[serde(default)]
    pub ndt_requirement_tbd: bool,
    /// 技术特性表显式 PWHT 要求无法解析时为 true，不得默认免除
    #[serde(default)]
    pub pwht_requirement_tbd: bool,
    /// 第 8 列焊后热处理总费（元）
    pub pwht_total_cny: f64,
    /// 审计提示
    pub warnings: Vec<String>,
}

/// NDT 与 PWHT 核算引擎
pub struct NdtPwhtEngine;

impl NdtPwhtEngine {
    /// 依据 `PvDocument`、TSG 21 划类、焊缝清单与 `PricingProfile` 核算第 7 列 NDT 与第 8 列 PWHT
    #[must_use]
    pub fn evaluate(
        doc: &PvDocument,
        tsg21: &Tsg21ClassificationResult,
        seams: &[WeldSeamRecord],
        total_dry_weight_kg: f64,
        lining_net_area_m2: f64,
        profile: &PricingProfile,
    ) -> NdtPwhtReport {
        let mut warnings = Vec::new();

        // 1. RT 探伤比例：优先采信技术特性表；未填写时明确按规则推导
        let mut rt_ratio_pct = if doc.meta.weld_joint_efficiency >= 0.99
            || tsg21.final_category == VesselCategory::ClassIII
        {
            100.0
        } else if tsg21.final_category == VesselCategory::NonSupervised {
            0.0
        } else {
            tsg21.recommended_ndt_ratio_pct.max(20.0)
        };
        let ndt_text = explicit_requirement(doc, TechSpecKey::NdtRequirement);
        let mut ndt_rule_source = "按规则推导".to_string();
        let mut ndt_requirement_tbd = false;
        if let Some(text) = ndt_text {
            ndt_rule_source = format!("技术特性表：{text}");
            if let Some(ratio) = parse_ndt_ratio_pct(text) {
                rt_ratio_pct = ratio;
            } else {
                ndt_requirement_tbd = true;
                rt_ratio_pct = 0.0;
                warnings.push(format!(
                    "技术特性表无损检测要求「{text}」无法解析为明确比例，NDT 比例与费用 TBD，不静默套用规则"
                ));
            }
        }
        if tsg21.classification_tbd && ndt_text.is_none() {
            ndt_requirement_tbd = true;
            rt_ratio_pct = 0.0;
            ndt_rule_source = "按规则推导（划类 TBD，比例待定）".to_string();
            warnings.push(
                "TSG 21 划类输入不完整，NDT 规则比例与费用 TBD，不得按 0% 解读为免检".to_string(),
            );
        }

        let mut ab_length_mm = 0.0;
        let mut pt_mt_length_mm = 0.0;
        let mut has_carbon_or_clad = false;

        for seam in seams {
            match seam.weld_class {
                WeldClass::ClassA | WeldClass::ClassB => {
                    ab_length_mm += seam.length_mm;
                    // 复合板复层与不锈钢 A/B 类焊缝需 100% 表面 PT
                    if seam.material_group.is_clad()
                        || seam.material_group == MaterialGroup::StainlessSteel
                    {
                        pt_mt_length_mm += seam.length_mm;
                    }
                }
                WeldClass::ClassC
                | WeldClass::ClassD
                | WeldClass::ClassE
                | WeldClass::TubeToTubesheet => {
                    pt_mt_length_mm += seam.length_mm;
                }
            }

            if matches!(
                seam.material_group,
                MaterialGroup::CarbonSteel | MaterialGroup::CladPlate { .. }
            ) {
                has_carbon_or_clad = true;
            }
        }

        // RT 拍片张数：按 300mm 有效片长折算
        let rt_len_mm = ab_length_mm * (rt_ratio_pct / 100.0);
        let rt_film_count = if rt_len_mm > 0.0 {
            (rt_len_mm / 300.0).ceil() as u32
        } else {
            0
        };
        let pt_mt_length_m = pt_mt_length_mm / 1000.0;

        // 2. 试验项目判定（严格遵守玻璃鳞片免负压试验红线）
        let plan = PressureTestPlan::evaluate(doc);
        let mut pressure_test_chamber_count = 0;
        let mut pressure_test_requirement_tbd = false;
        for (label, chamber) in [("A", Some(&plan.a)), ("B", plan.b.as_ref())] {
            if let Some(chamber) = chamber {
                pressure_test_chamber_count += u8::from(chamber.requires_test());
                if let Some(gap) = chamber.gap() {
                    pressure_test_requirement_tbd = true;
                    warnings.push(format!("{label} 腔耐压试验 TBD：{gap}"));
                }
            }
        }
        let requires_pressure_test = pressure_test_chamber_count > 0;

        let lining_sys = lining_spec_to_system(&doc.lining);
        let requires_spark_test = !matches!(lining_sys, LiningSystem::None);
        let requires_vacuum_test = lining_sys.requires_negative_pressure_test();

        let rt_cost = f64::from(rt_film_count) * profile.rt_film_cny_each.unwrap_or(0.0).max(0.0);
        let pt_cost = pt_mt_length_m * profile.pt_mt_cny_per_m.unwrap_or(0.0).max(0.0);
        let rate = profile
            .pressure_test_base_cny
            .filter(|rate| rate.is_finite() && *rate >= 0.0);
        if requires_pressure_test && rate.is_none() {
            pressure_test_requirement_tbd = true;
            warnings.push(format!(
                "已识别 {pressure_test_chamber_count} 个耐压试验腔，单腔试验费缺失或无效，第 7 列待核定 (TBD)"
            ));
        }
        let hydro_cost = f64::from(pressure_test_chamber_count) * rate.unwrap_or(0.0);
        let spark_cost = if requires_spark_test {
            lining_net_area_m2 * profile.spark_test_cny_per_m2.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
        let vacuum_test_fee_cny = if requires_vacuum_test {
            profile.vacuum_test_cny.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };

        let ndt_total_cny = rt_cost + pt_cost + hydro_cost + spark_cost + vacuum_test_fee_cny;

        // 3. PWHT 触发判定（依据 GB/T 150.4-2024 表 4《钢制压力容器焊后热处理要求》）
        let medium_lower = doc.meta.medium.to_lowercase();
        let scc_medium = medium_lower.contains("h2s")
            || medium_lower.contains("硫化氢")
            || medium_lower.contains("液氨")
            || medium_lower.contains("烧碱")
            || medium_lower.contains("氢氧化钠")
            || medium_lower.contains("苛性钠");

        let mut pwht_triggered = false;
        let mut pwht_reason: Option<String> = None;
        // 审核 P0-2：未收录表 4 的牌号不再静默按默认阈值处理，逐构件登记待人工核定
        let mut unapproved_materials: Vec<String> = Vec::new();

        // 优先依据 GB/T 150.4-2024 表 4 遍历主承压构件与接管材料/壁厚
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let thk = match mc.kind {
                    pv_model::MainComponentKind::Cylinder { thickness_mm, .. }
                    | pv_model::MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | pv_model::MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | pv_model::MainComponentKind::Cone { thickness_mm, .. }
                    | pv_model::MainComponentKind::SphereShell { thickness_mm, .. }
                    | pv_model::MainComponentKind::FlatCover { thickness_mm, .. }
                    | pv_model::MainComponentKind::Tubesheet { thickness_mm, .. } => thickness_mm,
                    _ => 0.0,
                };
                if thk > 0.0 {
                    match gb150_pwht_rule(&mc.material) {
                        PwhtRule::MandatoryAnyThickness => {
                            pwht_triggered = true;
                            pwht_reason = Some(format!(
                                "主受压构件「{}」采用耐热铬钼钢「{}」，依据 GB/T 150.4-2024 表 4 无论厚度均必须进行焊后热处理 (PWHT)",
                                mc.name, mc.material
                            ));
                            break;
                        }
                        PwhtRule::RequiredByThickness(limit) if thk > limit => {
                            pwht_triggered = true;
                            pwht_reason = Some(format!(
                                "主受压构件「{}」（{}）名义壁厚 {:.1}mm 超过 GB/T 150.4-2024 表 4 消除应力热处理限值（{:.0}mm），触发焊后热处理 (PWHT)",
                                mc.name, mc.material, thk, limit
                            ));
                            break;
                        }
                        PwhtRule::Unknown => {
                            unapproved_materials
                                .push(format!("{}（{}，δ={:.0}mm）", mc.name, mc.material, thk));
                        }
                        PwhtRule::RequiredByThickness(_) | PwhtRule::AvoidOrProhibited => {}
                    }
                }
            }
            if pwht_triggered {
                break;
            }
        }

        let mut pwht_requirement_tbd = false;
        // 审核 P0-2：未收录表 4 牌号不得默认按碳钢 32mm 处理或默认免除，置为 TBD 待人工核定
        if !unapproved_materials.is_empty() {
            pwht_requirement_tbd = true;
            warnings.push(format!(
                "构件 {} 的材料未收录 GB/T 150.4-2024 表 4，PWHT 判定须人工核定（本报告未自动计入 PWHT 费用）",
                unapproved_materials.join("、")
            ));
        }

        // 若主承压构件未超限，再核验介质 SCC 工况（已删除硬编码 >32mm 绕过兜底）
        if !pwht_triggered && has_carbon_or_clad && scc_medium {
            pwht_triggered = true;
            pwht_reason = Some(format!(
                "介质「{}」存在应力腐蚀开裂（SCC）风险，依据 GB/T 150.4-2024 第 8 章碳钢/低合金钢设备必须进行焊后热处理 (PWHT)",
                doc.meta.medium
            ));
        }

        let pwht_text = explicit_requirement(doc, TechSpecKey::Pwht);
        let mut pwht_rule_source = "按规则推导".to_string();
        if let Some(text) = pwht_text {
            pwht_rule_source = format!("技术特性表：{text}");
            match parse_pwht_requirement(text) {
                Some(required) => {
                    pwht_requirement_tbd = false;
                    pwht_triggered = required;
                    pwht_reason = Some(if required {
                        format!("技术特性表明确要求焊后热处理：{text}")
                    } else {
                        format!("技术特性表明确免除焊后热处理：{text}")
                    });
                }
                None => {
                    pwht_requirement_tbd = true;
                    pwht_triggered = false;
                    pwht_reason = Some(format!(
                        "TBD：技术特性表焊后热处理要求「{text}」无法解析，不默认免除或触发"
                    ));
                    warnings.push(pwht_reason.clone().unwrap_or_default());
                }
            }
        }

        let pwht_total_cny = if pwht_requirement_tbd {
            0.0
        } else if pwht_triggered {
            let tons = total_dry_weight_kg.max(0.0) / 1000.0;
            let by_ton = tons * profile.pwht_cny_per_ton.unwrap_or(0.0).max(0.0);
            let min_furnace = profile.pwht_min_furnace_cny.unwrap_or(0.0).max(0.0);
            let cost = by_ton.max(min_furnace);
            if profile.pwht_cny_per_ton.is_none() && profile.pwht_min_furnace_cny.is_none() {
                warnings.push(
                    "已触发 PWHT 但单价表未配置 pwht_cny_per_ton / pwht_min_furnace_cny (TBD)"
                        .to_string(),
                );
            }
            cost
        } else {
            0.0
        };

        NdtPwhtReport {
            rt_ratio_pct,
            rt_film_count,
            pt_mt_length_m,
            requires_pressure_test,
            pressure_test_chamber_count,
            pressure_test_requirement_tbd,
            requires_spark_test,
            requires_vacuum_test,
            vacuum_test_fee_cny,
            ndt_total_cny,
            pwht_triggered,
            pwht_reason,
            ndt_rule_source,
            pwht_rule_source,
            ndt_requirement_tbd,
            pwht_requirement_tbd,
            pwht_total_cny,
            warnings,
        }
    }
}

fn explicit_requirement(doc: &PvDocument, key: TechSpecKey) -> Option<&str> {
    doc.meta.tech_spec_text(key).map(str::trim).filter(|text| {
        !text.is_empty() && *text != "/" && !text.contains("按规则") && !text.contains("规则推导")
    })
}

fn parse_ndt_ratio_pct(text: &str) -> Option<f64> {
    let normalized = text.replace('％', "%");
    if normalized.matches('%').count() > 1 {
        return None;
    }
    if normalized.contains("免检")
        || normalized.contains("不检")
        || normalized.contains("无需检测")
        || normalized.contains("不需检测")
    {
        return Some(0.0);
    }
    if normalized.contains("全部") || normalized.contains("100%") {
        return Some(100.0);
    }
    let mut number = String::new();
    let mut saw_space_after_num = false;
    for ch in normalized.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if saw_space_after_num {
                number.clear();
                saw_space_after_num = false;
            }
            number.push(ch);
        } else if ch == '%' {
            if !number.is_empty() {
                return number
                    .parse::<f64>()
                    .ok()
                    .filter(|v| (0.0..=100.0).contains(v));
            }
            number.clear();
            saw_space_after_num = false;
        } else if ch.is_whitespace() {
            if !number.is_empty() {
                saw_space_after_num = true;
            }
        } else {
            number.clear();
            saw_space_after_num = false;
        }
    }
    None
}

fn parse_pwht_requirement(text: &str) -> Option<bool> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let mentions_heat_treatment =
        t.contains("热处理") || t.contains("退火") || lower.contains("pwht");

    // 明确否定短语：否定词必须与「热处理/PWHT」这个对象同句出现。
    // 不能用裸子串「无」——那会把「无损检测」误判为免除（P0 回归缺陷）。
    let negative_phrase = mentions_heat_treatment
        && [
            "免除",
            "不需",
            "无需",
            "不必",
            "不做",
            "不进行",
            "不予",
            "免做",
        ]
        .iter()
        .any(|word| t.contains(word));
    // 明确肯定短语：出现热处理具体做法或强制措辞
    let positive_phrase = mentions_heat_treatment
        && (t.contains("必须") || t.contains("需要") || t.contains("要求") || t.contains("应"));

    if negative_phrase && positive_phrase {
        // 同句同时出现「必须/需要」与「不做/免除」→ 语义冲突，转 TBD 而非替用户判定
        return None;
    }
    if negative_phrase {
        return Some(false);
    }
    if mentions_heat_treatment {
        return Some(true);
    }

    // 整句就是一个否定值（trim 后完全相等）才算免除，避免子串误伤
    let bare_negatives = [
        "无",
        "否",
        "不",
        "免除",
        "无需",
        "不需",
        "不必",
        "不做",
        "不进行",
        "免做",
    ];
    if bare_negatives
        .iter()
        .any(|word| t.eq_ignore_ascii_case(word))
    {
        return Some(false);
    }

    // 兜底模糊肯定措辞
    if ["必须", "需要", "要求", "进行"]
        .iter()
        .any(|word| t.contains(word))
    {
        return Some(true);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ndt_ratio_20_and_50_pct_non_tbd() {
        assert_eq!(parse_ndt_ratio_pct("20% RT"), Some(20.0));
        assert_eq!(parse_ndt_ratio_pct("50% UT"), Some(50.0));
        assert_eq!(parse_ndt_ratio_pct("A/B 类焊缝 RT 50% II级"), Some(50.0));
        assert_eq!(parse_ndt_ratio_pct("20 % RT"), Some(20.0));
        assert!(parse_ndt_ratio_pct("20% RT + 50% UT").is_none());
        assert_eq!(parse_pwht_requirement("无"), Some(false));
        assert_eq!(parse_pwht_requirement("去应力退火"), Some(true));
        assert_eq!(parse_pwht_requirement("整体热处理"), Some(true));
        assert_eq!(parse_pwht_requirement("局部热处理"), Some(true));
    }

    /// P0 回归：复合文本里出现「无损检测」不得被裸「无」字误判为免除热处理。
    #[test]
    fn pwht_composite_text_is_not_misread_as_exemption() {
        // 含「无损检测」，实际要求整体热处理 → 必须判为需要
        assert_eq!(
            parse_pwht_requirement("无损检测合格后做整体热处理"),
            Some(true)
        );
        assert_eq!(
            parse_pwht_requirement("焊后无损检测及局部热处理"),
            Some(true)
        );
        // 明确否定热处理对象 → 免除
        assert_eq!(parse_pwht_requirement("不做焊后热处理"), Some(false));
        assert_eq!(parse_pwht_requirement("无需整体热处理"), Some(false));
        // 同句「必须」与「免除」冲突 → TBD，不替用户拍板
        assert_eq!(parse_pwht_requirement("必须热处理，不允许免除"), None);
        // 无法解析 → TBD
        assert_eq!(parse_pwht_requirement("另行确认"), None);
    }
}
