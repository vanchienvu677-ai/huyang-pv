//! 无损检测（NDT：NB/T 47013 / TSG 21）与焊后热处理（PWHT：GB/T 150.4）判定及费用核算
//!
//! **关键红线**：
//! - 玻璃鳞片胶泥内衬设备免除抽真空负压试验（`requires_vacuum_test == false`，`vacuum_test_fee_cny == 0.0`）
//! - 纯奥氏体不锈钢设备严禁误触发碳钢常规厚度 PWHT

use crate::material::MaterialGroup;
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldClass, WeldSeamRecord};
use pv_calc::{
    PressureTestEngine, Tsg21ClassificationResult, VesselCategory, lining_spec_to_system,
};
use pv_lining::LiningSystem;
use pv_model::PvDocument;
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
    /// 是否需要承压耐压试验（常压充水试漏为 false）
    pub requires_pressure_test: bool,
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

        // 1. RT 探伤比例（焊接接头系数 1.0 或第 III 类容器强制 100%）
        let rt_ratio_pct = if doc.meta.weld_joint_efficiency >= 0.99
            || tsg21.final_category == VesselCategory::ClassIII
        {
            100.0
        } else if tsg21.final_category == VesselCategory::NonSupervised {
            0.0
        } else {
            tsg21.recommended_ndt_ratio_pct.max(20.0)
        };

        let mut ab_length_mm = 0.0;
        let mut pt_mt_length_mm = 0.0;
        let mut max_carbon_thickness_mm = 0.0_f64;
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
                max_carbon_thickness_mm = max_carbon_thickness_mm.max(seam.thickness_mm);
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
        let basis = PressureTestEngine::infer_basis(&doc.meta.equipment_name);
        let ptest = PressureTestEngine::calculate(doc.meta.design_pressure_a_mpa, 0.0, 0.0, basis);
        let requires_pressure_test = !ptest.is_atmospheric;

        let lining_sys = lining_spec_to_system(&doc.lining);
        let requires_spark_test = !matches!(lining_sys, LiningSystem::None);
        let requires_vacuum_test = lining_sys.requires_negative_pressure_test();

        let rt_cost = f64::from(rt_film_count) * profile.rt_film_cny_each.unwrap_or(0.0).max(0.0);
        let pt_cost = pt_mt_length_m * profile.pt_mt_cny_per_m.unwrap_or(0.0).max(0.0);
        let hydro_cost = if requires_pressure_test {
            profile.pressure_test_base_cny.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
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
                if thk > 0.0
                    && let Some(limit) = gb150_pwht_threshold_mm(&mc.material)
                {
                    if limit == 0.0 {
                        pwht_triggered = true;
                        pwht_reason = Some(format!(
                            "主受压构件「{}」采用耐热铬钼钢「{}」，依据 GB/T 150.4-2024 表 4 无论厚度均必须进行焊后热处理 (PWHT)",
                            mc.name, mc.material
                        ));
                        break;
                    } else if thk > limit {
                        pwht_triggered = true;
                        pwht_reason = Some(format!(
                            "主受压构件「{}」（{}）名义壁厚 {:.1}mm 超过 GB/T 150.4-2024 表 4 消除应力热处理限值（{:.0}mm），触发焊后热处理 (PWHT)",
                            mc.name, mc.material, thk, limit
                        ));
                        break;
                    }
                }
            }
            if pwht_triggered {
                break;
            }
        }

        // 若主承压构件未超限，再核验焊接接头实测厚度与介质工况
        if !pwht_triggered && has_carbon_or_clad {
            if max_carbon_thickness_mm > 32.0 {
                pwht_triggered = true;
                pwht_reason = Some(format!(
                    "碳钢/低合金钢焊接接头最大名义厚度 {max_carbon_thickness_mm:.1}mm > 32mm，依据 GB/T 150.4-2024 触发焊后热处理 (PWHT)"
                ));
            } else if scc_medium {
                pwht_triggered = true;
                pwht_reason = Some(format!(
                    "介质「{}」存在应力腐蚀开裂（SCC）风险，依据 GB/T 150.4-2024 第 8 章碳钢/低合金钢设备必须进行焊后热处理 (PWHT)",
                    doc.meta.medium
                ));
            }
        }

        let pwht_total_cny = if pwht_triggered {
            let tons = total_dry_weight_kg.max(0.0) / 1000.0;
            let by_ton = tons * profile.pwht_cny_per_ton.unwrap_or(0.0).max(0.0);
            let min_furnace = profile.pwht_min_furnace_cny.unwrap_or(0.0).max(0.0);
            let cost = by_ton.max(min_furnace);
            if profile.pwht_cny_per_ton.is_none() && profile.pwht_min_furnace_cny.is_none() {
                warnings.push("已触发 PWHT 但单价表未配置 pwht_cny_per_ton / pwht_min_furnace_cny (TBD)".to_string());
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
            requires_spark_test,
            requires_vacuum_test,
            vacuum_test_fee_cny,
            ndt_total_cny,
            pwht_triggered,
            pwht_reason,
            pwht_total_cny,
            warnings,
        }
    }
}

/// 依据 GB/T 150.4-2024 表 4《钢制压力容器焊后热处理要求》
/// 返回各材料牌号在非应力腐蚀工况下的焊后消除应力热处理（PWHT）名义厚度门槛（单位 mm）。
///
/// - `Some(0.0)`：珠光体耐热铬钼钢（如 15CrMoR / 14Cr1MoR），依据标准无论厚度均必须进行焊后热处理；
/// - `Some(25.0)`：高屈服强度板（Q370R / Q420R）或低温容器钢（09MnNiDR / 08Ni3DR）；
/// - `Some(32.0)`：常规碳素钢（Q235B / 20#）与普通低合金高强钢（Q345R / 16MnDR）；
/// - `None`：纯奥氏体不锈钢（S30408 / S31603 等）或双相不锈钢（S22053 等），严格免除常规消除应力热处理，严禁误触发。
#[must_use]
pub fn gb150_pwht_threshold_mm(material: &str) -> Option<f64> {
    let m = material.trim().to_uppercase();
    // 复合板（如 Q345R+S30408）：先取基层材料进行判断
    if let Some((base, _)) = m.split_once('+') {
        return gb150_pwht_threshold_mm(base);
    }

    // 纯奥氏体不锈钢与双相钢：免除常规 PWHT（避免相脆化或敏化腐蚀）
    if m.contains("304")
        || m.contains("316")
        || m.contains("321")
        || m.contains("310")
        || m.contains("S304")
        || m.contains("S316")
        || m.contains("06CR19NI10")
        || m.contains("022CR17NI12MO2")
        || m.contains("2205")
        || m.contains("S22053")
        || m.contains("S25073")
        || m.contains("904L")
        || m.contains("C276")
    {
        return None;
    }

    // 珠光体耐热铬钼钢（15CrMoR, 14Cr1MoR, 12Cr2Mo1R 等）：无论厚度必须 PWHT
    if m.contains("CRMO") || m.contains("15CR") || m.contains("14CR") || m.contains("12CR") {
        return Some(0.0);
    }

    // 高强低合金钢（Q370R, Q420R）与低温钢（09MnNiDR, 08Ni3DR）：厚度 > 25mm 必须 PWHT
    if m.contains("Q370")
        || m.contains("Q420")
        || m.contains("09MNNIDR")
        || m.contains("08NI3DR")
    {
        return Some(25.0);
    }

    // 普通碳钢（Q235B, 20#）与普低合金（Q345R, 16MnDR, 20G, 20R）：厚度 > 32mm 必须 PWHT
    Some(32.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gb150_pwht_threshold_distinction() {
        // 奥氏体与双相钢严格免除 PWHT
        assert_eq!(gb150_pwht_threshold_mm("S30408"), None);
        assert_eq!(gb150_pwht_threshold_mm("06Cr19Ni10"), None);
        assert_eq!(gb150_pwht_threshold_mm("S31603"), None);
        assert_eq!(gb150_pwht_threshold_mm("S22053"), None);

        // 铬钼钢无论厚度均必须 PWHT
        assert_eq!(gb150_pwht_threshold_mm("15CrMoR"), Some(0.0));
        assert_eq!(gb150_pwht_threshold_mm("14Cr1MoR"), Some(0.0));

        // 高强/低温钢 25mm 阈值
        assert_eq!(gb150_pwht_threshold_mm("Q370R"), Some(25.0));
        assert_eq!(gb150_pwht_threshold_mm("09MnNiDR"), Some(25.0));

        // 常规低合金与碳钢 32mm 阈值
        assert_eq!(gb150_pwht_threshold_mm("Q345R"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("16MnDR"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("Q235B"), Some(32.0));

        // 复合板按基层
        assert_eq!(gb150_pwht_threshold_mm("Q345R+S30408"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("15CrMoR+S31603"), Some(0.0));
    }
}
