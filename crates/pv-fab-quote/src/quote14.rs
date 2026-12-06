//! 湖阳工业 14 列报价总引擎与审计汇总校验
//!
//! 严格审计不变量：
//! - `col12_total_cost == sum(col01..col11)`
//! - `tax_excluded_total == col12_total_cost + col13_profit`
//! - `col14_tax_inclusive_total == (col12_total_cost + col13_profit) * (1 + vat_rate)`
//! - 展示层按分（0.01 元）圆整并记录分位差额 `cent_rounding_diff_cny`

use crate::bom::{BomBuilder, BomSummary};
use crate::consumable::{ConsumableCalculator, WeldConsumableSummary};
use crate::error::FabQuoteError;
use crate::material::MaterialGroup;
use crate::ndt_pwht::{NdtPwhtEngine, NdtPwhtReport};
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldExtractionConfig, WeldExtractor, resolved_tubesheet_kind};
use pv_calc::{Tsg21Classifier, evaluate_document_lining_area};
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument, TubeBundleKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 湖阳 14 列报价金额汇总表（单位：元 CNY）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Quote14Columns {
    /// 第 1 列：主材费
    pub col01_main_material: f64,
    /// 第 2 列：外购标准件及附件费
    pub col02_standard_parts: f64,
    /// 第 3 列：湖阳特种防腐内衬费
    pub col03_lining_cost: f64,
    /// 第 4 列：焊材与保护气费
    pub col04_welding_consumables: f64,
    /// 第 5 列：冷作与机加工费
    pub col05_cold_machining: f64,
    /// 第 6 列：焊接人工费
    pub col06_welding_labor: f64,
    /// 第 7 列：无损检测与检验试验费
    pub col07_ndt_inspection: f64,
    /// 第 8 列：焊后热处理（PWHT）费
    pub col08_pwht: f64,
    /// 第 9 列：表面处理与涂装费
    pub col09_surface_coating: f64,
    /// 第 10 列：包装与运输吊装费
    pub col10_packing_transport: f64,
    /// 第 11 列：设计、监检与管理费
    pub col11_design_mgmt: f64,
    /// 第 12 列：制造成本小计（不含税）= sum(col01..col11)
    pub col12_total_cost: f64,
    /// 第 13 列：预期利润
    pub col13_profit: f64,
    /// 第 14 列：含税总报价（含增值税）= (col12 + col13) * (1 + vat_rate)
    pub col14_tax_inclusive_total: f64,

    // --- 审计与衍生指标 ---
    /// 不含税总报价 = col12 + col13
    pub tax_excluded_total: f64,
    /// 增值税额 = tax_excluded_total * vat_rate
    pub vat_amount: f64,
    /// 采用的增值税率
    pub vat_rate: f64,
    /// 单吨制造成本（元/吨）
    pub unit_cost_cny_per_ton: f64,
    /// 分位圆整差额：`round_cent(col12) - sum(round_cent(col01..col11))`
    pub cent_rounding_diff_cny: f64,
}

impl Quote14Columns {
    /// 校验原始浮点精度下 14 列核心会计恒等式
    #[must_use]
    pub fn audit_invariants_ok(&self) -> bool {
        let sum_1_11 = self.col01_main_material
            + self.col02_standard_parts
            + self.col03_lining_cost
            + self.col04_welding_consumables
            + self.col05_cold_machining
            + self.col06_welding_labor
            + self.col07_ndt_inspection
            + self.col08_pwht
            + self.col09_surface_coating
            + self.col10_packing_transport
            + self.col11_design_mgmt;
        let expected_14 = (self.col12_total_cost + self.col13_profit) * (1.0 + self.vat_rate);
        (self.col12_total_cost - sum_1_11).abs() < 1e-6
            && (self.col14_tax_inclusive_total - expected_14).abs() < 1e-6
    }

    /// 返回按分（0.01 元）圆整后的展示版含税总价
    #[must_use]
    pub fn col14_display_cents(&self) -> f64 {
        round_cent(self.col14_tax_inclusive_total)
    }
}

/// 第 5 列冷作与机加工附加专项费率（外部定价注入入口，全部默认 `None`/TBD 严禁硬编码价格）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Col05ExtraRates {
    /// 折流板单孔钻孔加工费（元/孔；TBD）
    pub baffle_drill_cny_per_hole: Option<f64>,
    /// 换热管胀接/管头端口加工单价（元/端口；TBD）
    pub tube_expand_cny_per_end: Option<f64>,
    /// 拉杆及定距管加工装配合价单价（元/根；TBD）
    pub tie_rod_machining_cny_each: Option<f64>,
    /// 浮头组件（浮头小管板/钩圈/外头盖法兰止口）精密车削单套费（元/套；TBD）
    pub floating_head_machining_cny_each: Option<f64>,
    /// 不锈钢/复合板冷作与机加工综合难度系数（`>= 1.0`，增量计为 `(k - 1.0) * 不锈钢及复合板吨位 * 吨冷作价`；TBD）
    pub stainless_clad_cold_work_factor: Option<f64>,
}

/// 第 5 列冷作与机加工工作量与明细拆解
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Col05MachiningBreakdown {
    /// 换热器折流板钻孔总数（真实管束腿数 + 拉杆孔 × 折流板数）
    pub baffle_drill_holes: u32,
    /// 换热管胀接加工端口总数（固定/浮头双端 ×2，U 形管单端 ×1）
    pub tube_expansion_ends: u32,
    /// 拉杆与定距管加工总根数
    pub tie_rod_machining_count: u32,
    /// 浮头精密车削加工组件数
    pub floating_head_machining_count: u32,
    /// 非外购不锈钢与复合板主材冷作总重量（kg）
    pub stainless_clad_cold_work_kg: f64,
    /// 折流板钻孔费小计（仅配齐单价时有值）
    pub baffle_drill_cny: Option<f64>,
    /// 胀管及拉杆加工费小计（仅配齐单价时有值）
    pub tube_expand_and_tie_rod_cny: Option<f64>,
    /// 浮头精密车削加工费小计（仅配齐单价时有值）
    pub floating_head_machining_cny: Option<f64>,
    /// 不锈钢/复合板冷作难度系数增额（仅配齐系数与吨价时有值）
    pub stainless_clad_surcharge_cny: Option<f64>,
}

/// 完整 14 列报价与焊材定额审计报告
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuoteReport {
    pub equipment_tag: String,
    pub equipment_name: String,
    pub profile_name: String,
    pub tsg21_category: String,
    pub requires_gov_inspection: bool,
    pub lining_net_area_m2: f64,
    pub lining_gross_area_m2: f64,
    pub oversize_transport: bool,
    pub bom: BomSummary,
    pub welds: WeldConsumableSummary,
    pub ndt_pwht: NdtPwhtReport,
    pub columns: Quote14Columns,
    /// 第 5 列冷作与机加工明细拆解（含折流板钻孔/胀管拉杆/浮头加工/不锈钢与复合板增量）
    #[serde(default)]
    pub col05_breakdown: Col05MachiningBreakdown,
    pub missing_tbd_fields: Vec<String>,
    /// 因缺失关键厂内单价/费率而处于待核定 (TBD) 状态的 14 列列号（1..=14）
    #[serde(default)]
    pub tbd_columns: Vec<u8>,
    pub warnings: Vec<String>,
}

/// 按分（0.01 元）四舍五入
#[must_use]
pub fn round_cent(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn lining_price_key(kind: LiningKind) -> Option<&'static str> {
    // 统一取 pv-model 的 LiningKind::code()，禁止在本层另立牌号映射
    let code = kind.code();
    (code != "NONE").then_some(code)
}

/// 湖阳 14 列报价总计算引擎
pub struct Quote14Engine;

impl Quote14Engine {
    /// 执行整机 BOM 归集、焊缝提取、焊材定额、NDT/PWHT 判定与 14 列报价核算（使用默认全 TBD 专项机加工附加费率）
    pub fn evaluate(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
    ) -> Result<QuoteReport, FabQuoteError> {
        Self::evaluate_with_col05_rates(doc, scene, profile, &Col05ExtraRates::default())
    }

    /// 执行整机 BOM 归集与 14 列报价核算（支持注入第 5 列换热器与难加工材质附加单价表）
    pub fn evaluate_with_col05_rates(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
        col05_rates: &Col05ExtraRates,
    ) -> Result<QuoteReport, FabQuoteError> {
        if !profile.vat_rate.is_finite() || profile.vat_rate < 0.0 {
            return Err(FabQuoteError::InvalidParameter(format!(
                "增值税率非法: {}",
                profile.vat_rate
            )));
        }

        let mut warnings = Vec::new();
        let mut missing_tbd_fields: Vec<String> = profile
            .missing_tbd_fields()
            .into_iter()
            .map(str::to_string)
            .collect();

        // 1. 标准化 BOM 聚合（含 pv-standards 官标溯源与内衬加长螺栓）
        let bom = BomBuilder::build(doc, scene, profile.saddle_use_solid_weight_override)?;
        warnings.extend(bom.warnings.iter().cloned());

        // 2. 自动提取 A/B/C/D/E 类及管头焊缝并计算焊材消耗
        let seams = WeldExtractor::extract(doc, scene, &WeldExtractionConfig::default())?;
        let welds = ConsumableCalculator::calculate(&seams, profile)?;
        warnings.extend(welds.warnings.iter().cloned());

        // 3. TSG 21 划类：只读技术特性表真实工作压力与相态，缺失时显式 TBD
        let tsg21 = Tsg21Classifier::classify_document_from_meta(doc);
        if tsg21.classification_tbd {
            warnings.push(
                "技术特性表缺少真实工作压力或介质相态，TSG 21 划类 TBD；第 11~14 列待核定，不得按非监检设备签发"
                    .to_string(),
            );
            missing_tbd_fields.push("划类：真实工作压力/介质相态".to_string());
        }

        // 4. 湖阳特种内衬面积核算
        let lining_summary = evaluate_document_lining_area(doc);
        let lining_net_area_m2 = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.total_net_area_m2
        };
        let lining_gross_area_m2 = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.total_gross_area_m2
        };

        // 5. NDT 与 PWHT 核算（遵守玻璃鳞片免负压试验红线）
        let ndt_pwht = NdtPwhtEngine::evaluate(
            doc,
            &tsg21,
            &seams,
            bom.total_net_weight_kg,
            lining_net_area_m2,
            profile,
        );
        warnings.extend(ndt_pwht.warnings.iter().cloned());
        if ndt_pwht.pressure_test_requirement_tbd {
            missing_tbd_fields.push("分腔耐压试验：试验参数或单腔费用待核定".to_string());
        }

        // --- 逐列核算湖阳 14 列报价 ---

        // 第 1 列：主材费 = Σ(各材质净重 / 利用率 * 材质单价)
        let util = match profile.material_utilization_ratio {
            Some(u) if u > 0.0 && u <= 1.0 => u,
            Some(u) => {
                return Err(FabQuoteError::InvalidParameter(format!(
                    "材料利用率必须在 (0, 1] 之间: {u}"
                )));
            }
            None => 1.0,
        };
        let col01_main_material = (bom.carbon_steel_weight_kg / util)
            * profile
                .carbon_steel_price_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + (bom.stainless_steel_weight_kg / util)
                * profile
                    .stainless_steel_price_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + (bom.clad_plate_weight_kg / util)
                * profile.clad_plate_price_cny_per_kg.unwrap_or(0.0).max(0.0);

        // 第 2 列：仅符合标准的外购件按标准重量单价计入；非标件保留实重并逐项询价。
        let mut auto_priced_std_wt = 0.0;
        let mut has_nonstandard_purchase = false;
        for item in bom
            .items
            .iter()
            .filter(|it| it.is_standard_purchased && !it.remarks.contains("运输鞍座(临时)"))
        {
            if item.standard_status.is_exact() {
                auto_priced_std_wt += item.total_weight_kg;
                continue;
            }
            has_nonstandard_purchase = true;
            let mut status = item.standard_status.format_standard_column();
            if let Some(detail) = item.standard_status.format_deviation_summary() {
                status.push_str(" | ");
                status.push_str(&detail);
            }
            warnings.push(format!(
                "外购件「{}」（{status}）须单独询价，第 2 列待人工核定 (TBD)",
                item.name
            ));
            missing_tbd_fields.push(format!("非标外购件询价：{}", item.name));
        }

        let col02_standard_parts = auto_priced_std_wt
            * profile
                .standard_part_price_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + f64::from(bom.total_bolts) * profile.bolt_set_price_cny_each.unwrap_or(0.0).max(0.0);

        // 第 3 列：特种防腐内衬费（按 PricingProfile 配置单价表，不硬编码编造）
        let col03_lining_cost = if let Some(key) = lining_price_key(doc.lining.kind) {
            let unit_price = profile
                .lining_price_cny_per_m2
                .get(key)
                .copied()
                .unwrap_or(0.0)
                .max(0.0);
            if !profile.lining_price_cny_per_m2.contains_key(key) {
                warnings.push(format!(
                    "当前设备配置内衬「{key}」，但报价配置尚未录入该体系单价（待补充）"
                ));
            }
            let surcharge = profile
                .lining_nozzle_surcharge_factor
                .unwrap_or(1.0)
                .max(1.0);
            lining_gross_area_m2 * unit_price * surcharge
        } else {
            0.0
        };

        // 第 4 列：焊材与保护气费
        let col04_welding_consumables = welds.carbon_consumable_kg
            * profile
                .carbon_weld_consumable_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + welds.stainless_consumable_kg
                * profile
                    .stainless_weld_consumable_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + welds.transition_consumable_kg
                * profile
                    .transition_weld_consumable_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + welds.saw_flux_kg * profile.saw_flux_cny_per_kg.unwrap_or(0.0).max(0.0)
            + welds.shielding_gas_cylinders
                * profile
                    .shielding_gas_cny_per_cylinder
                    .unwrap_or(0.0)
                    .max(0.0);

        // 第 5 列：冷作与机加工费（基础吨冷作费 + 管板钻孔 + 折流板钻孔 + 胀管/拉杆 + 浮头车削 + 不锈钢/复合板难度系数）
        let total_tons = bom.total_net_weight_kg / 1000.0;
        let mut col05_breakdown = Col05MachiningBreakdown::default();
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                if matches!(mc.kind, MainComponentKind::Tubesheet { .. }) {
                    let extra = doc.get_main_extra_meta(mc.id);
                    if resolved_tubesheet_kind(&extra, &mc.name) == "浮头式" {
                        col05_breakdown.floating_head_machining_count += 1;
                    }
                }
                for att in &mc.attachments {
                    if let AttachmentKind::TubeBundle {
                        bundle_kind,
                        baffle_count,
                        tie_rod_count,
                        ..
                    } = att.kind
                    {
                        let leg_count = scene
                            .instanced_batches
                            .iter()
                            .find(|b| b.node_id == att.id)
                            .map_or(0, |b| b.instances.len())
                            as u32;
                        if baffle_count > 0 && leg_count == 0 {
                            warnings.push(format!(
                                "换热管束「{}」含 {} 块折流板但尚未求值出真实管腿数，折流板钻孔工作量暂按拉杆孔核算 (TBD)",
                                att.name, baffle_count
                            ));
                        }
                        let holes_per_baffle = leg_count + tie_rod_count;
                        col05_breakdown.baffle_drill_holes += baffle_count * holes_per_baffle;
                        let ends_per_leg = match bundle_kind {
                            TubeBundleKind::FixedTubesheet => 2,
                            TubeBundleKind::UTube => 1,
                        };
                        col05_breakdown.tube_expansion_ends += leg_count * ends_per_leg;
                        col05_breakdown.tie_rod_machining_count += tie_rod_count;
                    }
                }
            }
        }
        col05_breakdown.stainless_clad_cold_work_kg = bom
            .items
            .iter()
            .filter(|it| {
                !it.is_standard_purchased
                    && !it.remarks.contains("运输鞍座(临时)")
                    && (it.material_group == MaterialGroup::StainlessSteel
                        || it.material_group == MaterialGroup::DuplexStainless
                        || it.material_group.is_clad())
            })
            .map(|it| it.total_weight_kg)
            .sum();

        let mut col05_missing_extra_rate = false;
        if col05_breakdown.baffle_drill_holes > 0 {
            if let Some(rate) = col05_rates.baffle_drill_cny_per_hole {
                let fee = f64::from(col05_breakdown.baffle_drill_holes) * rate.max(0.0);
                col05_breakdown.baffle_drill_cny = Some(fee);
            } else {
                col05_missing_extra_rate = true;
                let msg = format!(
                    "第 5 列：换热器折流板钻孔({} 孔)单价未配置 (TBD)",
                    col05_breakdown.baffle_drill_holes
                );
                warnings.push(msg.clone());
                missing_tbd_fields.push(msg);
            }
        }
        let mut exp_rod_fee = 0.0_f64;
        let mut exp_rod_ok = true;
        let mut has_exp_or_rod = false;
        if col05_breakdown.tube_expansion_ends > 0 {
            has_exp_or_rod = true;
            if let Some(r_exp) = col05_rates.tube_expand_cny_per_end {
                exp_rod_fee += f64::from(col05_breakdown.tube_expansion_ends) * r_exp.max(0.0);
            } else {
                exp_rod_ok = false;
                col05_missing_extra_rate = true;
                let msg = format!(
                    "第 5 列：换热管胀管({} 端)单价未配置 (TBD)",
                    col05_breakdown.tube_expansion_ends
                );
                warnings.push(msg.clone());
                missing_tbd_fields.push(msg);
            }
        }
        if col05_breakdown.tie_rod_machining_count > 0 {
            has_exp_or_rod = true;
            if let Some(r_rod) = col05_rates.tie_rod_machining_cny_each {
                exp_rod_fee += f64::from(col05_breakdown.tie_rod_machining_count) * r_rod.max(0.0);
            } else {
                exp_rod_ok = false;
                col05_missing_extra_rate = true;
                let msg = format!(
                    "第 5 列：拉杆及定距管({} 根)加工单价未配置 (TBD)",
                    col05_breakdown.tie_rod_machining_count
                );
                warnings.push(msg.clone());
                missing_tbd_fields.push(msg);
            }
        }
        if has_exp_or_rod && exp_rod_ok {
            col05_breakdown.tube_expand_and_tie_rod_cny = Some(exp_rod_fee);
        }
        if col05_breakdown.floating_head_machining_count > 0 {
            if let Some(rate) = col05_rates.floating_head_machining_cny_each {
                let fee = f64::from(col05_breakdown.floating_head_machining_count) * rate.max(0.0);
                col05_breakdown.floating_head_machining_cny = Some(fee);
            } else {
                col05_missing_extra_rate = true;
                let msg = format!(
                    "第 5 列：浮头组件精密车削与密封止口({} 套)加工费未配置 (TBD)",
                    col05_breakdown.floating_head_machining_count
                );
                warnings.push(msg.clone());
                missing_tbd_fields.push(msg);
            }
        }
        if col05_breakdown.stainless_clad_cold_work_kg > 1e-6 {
            if let Some(factor) = col05_rates.stainless_clad_cold_work_factor {
                let extra_k = (factor - 1.0).max(0.0);
                let fee = (col05_breakdown.stainless_clad_cold_work_kg / 1000.0)
                    * profile.cold_work_cny_per_ton.unwrap_or(0.0).max(0.0)
                    * extra_k;
                col05_breakdown.stainless_clad_surcharge_cny = Some(fee);
            } else {
                col05_missing_extra_rate = true;
                let msg = format!(
                    "第 5 列：不锈钢/复合板冷作机加工难度系数({:.1} kg)未配置 (TBD)",
                    col05_breakdown.stainless_clad_cold_work_kg
                );
                warnings.push(msg.clone());
                missing_tbd_fields.push(msg);
            }
        }

        let col05_cold_machining = total_tons
            * profile.cold_work_cny_per_ton.unwrap_or(0.0).max(0.0)
            + f64::from(bom.total_tubesheet_holes)
                * profile.tubesheet_drill_cny_per_hole.unwrap_or(0.0).max(0.0)
            + col05_breakdown.baffle_drill_cny.unwrap_or(0.0)
            + col05_breakdown.tube_expand_and_tie_rod_cny.unwrap_or(0.0)
            + col05_breakdown.floating_head_machining_cny.unwrap_or(0.0)
            + col05_breakdown.stainless_clad_surcharge_cny.unwrap_or(0.0);

        // 第 6 列：焊接人工费（燃弧工时 / 暂载率 × 焊工工时费率）
        let duty = match profile.welding_duty_cycle {
            Some(d) if d > 0.0 && d <= 1.0 => d,
            Some(d) => {
                return Err(FabQuoteError::InvalidParameter(format!(
                    "焊接暂载率必须在 (0, 1] 之间: {d}"
                )));
            }
            None => 1.0,
        };
        let col06_welding_labor = (welds.total_arc_hours / duty)
            * profile.welding_labor_cny_per_hr.unwrap_or(0.0).max(0.0);

        // 第 7 列：无损检测与检验试验费
        let col07_ndt_inspection = ndt_pwht.ndt_total_cny;

        // 第 8 列：焊后热处理（PWHT）费
        let col08_pwht = ndt_pwht.pwht_total_cny;

        // 第 9 列：表面处理与涂装费（碳钢外表面油漆 + 不锈钢酸洗钝化，不与第 3 列内衬内表面重复计费）
        let col09_surface_coating = bom.carbon_outer_area_m2
            * profile.carbon_paint_cny_per_m2.unwrap_or(0.0).max(0.0)
            + bom.stainless_surface_area_m2
                * profile
                    .stainless_pickling_cny_per_m2
                    .unwrap_or(0.0)
                    .max(0.0);

        // 第 10 列：包装与运输吊装费（基于 total_aabb 判定公路超限：宽 > 2550mm 或 高 > 4000mm 或 长 > 18100mm）
        let oversize_transport = if scene.total_aabb.is_valid() {
            let dx = f64::from(scene.total_aabb.max[0] - scene.total_aabb.min[0]);
            let dy = f64::from(scene.total_aabb.max[1] - scene.total_aabb.min[1]);
            let dz = f64::from(scene.total_aabb.max[2] - scene.total_aabb.min[2]);
            let mut dims = [dx, dy, dz];
            dims.sort_by(f64::total_cmp);
            // 最小外廓（宽）> 2550mm 或 中间外廓 > 3500mm 或 最大长 > 18100mm
            dims[0] > 2550.0 || dims[1] > 3500.0 || dims[2] > 18_100.0
        } else {
            false
        };
        let lining_wt_kg = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.lining_weight_kg
        };
        let ship_tons = (bom.total_net_weight_kg + lining_wt_kg) / 1000.0;
        let oversize_factor = if oversize_transport {
            profile.oversize_transport_factor.unwrap_or(1.0).max(1.0)
        } else {
            1.0
        };
        let col10_packing_transport = profile.packing_lifting_base_cny.unwrap_or(0.0).max(0.0)
            + ship_tons
                * profile.transport_distance_km.unwrap_or(0.0).max(0.0)
                * profile.transport_cny_per_ton_km.unwrap_or(0.0).max(0.0)
                * oversize_factor;

        // 第 11 列：设计、监检与管理费
        let direct_cost_1_10 = col01_main_material
            + col02_standard_parts
            + col03_lining_cost
            + col04_welding_consumables
            + col05_cold_machining
            + col06_welding_labor
            + col07_ndt_inspection
            + col08_pwht
            + col09_surface_coating
            + col10_packing_transport;
        let gov_fee = if tsg21.requires_gov_inspection {
            profile.gov_inspection_cny.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
        let col11_design_mgmt = profile.design_engineering_cny.unwrap_or(0.0).max(0.0)
            + gov_fee
            + direct_cost_1_10 * profile.overhead_rate.unwrap_or(0.0).max(0.0);

        // 第 12 列：制造成本小计（不含税）
        let col12_total_cost = direct_cost_1_10 + col11_design_mgmt;

        // 第 13 列：预期利润
        let col13_profit = col12_total_cost * profile.profit_rate.unwrap_or(0.0).max(0.0);

        // 第 14 列：含税总报价
        let tax_excluded_total = col12_total_cost + col13_profit;
        let vat_amount = tax_excluded_total * profile.vat_rate;
        let col14_tax_inclusive_total = tax_excluded_total * (1.0 + profile.vat_rate);

        let unit_cost_cny_per_ton = if total_tons > 1e-6 {
            col12_total_cost / total_tons
        } else {
            0.0
        };

        let sum_rounded_1_11 = round_cent(col01_main_material)
            + round_cent(col02_standard_parts)
            + round_cent(col03_lining_cost)
            + round_cent(col04_welding_consumables)
            + round_cent(col05_cold_machining)
            + round_cent(col06_welding_labor)
            + round_cent(col07_ndt_inspection)
            + round_cent(col08_pwht)
            + round_cent(col09_surface_coating)
            + round_cent(col10_packing_transport)
            + round_cent(col11_design_mgmt);
        let cent_rounding_diff_cny = round_cent(round_cent(col12_total_cost) - sum_rounded_1_11);

        let columns = Quote14Columns {
            col01_main_material,
            col02_standard_parts,
            col03_lining_cost,
            col04_welding_consumables,
            col05_cold_machining,
            col06_welding_labor,
            col07_ndt_inspection,
            col08_pwht,
            col09_surface_coating,
            col10_packing_transport,
            col11_design_mgmt,
            col12_total_cost,
            col13_profit,
            col14_tax_inclusive_total,
            tax_excluded_total,
            vat_amount,
            vat_rate: profile.vat_rate,
            unit_cost_cny_per_ton,
            cent_rounding_diff_cny,
        };

        let has_unknown_material = bom
            .items
            .iter()
            .any(|it| matches!(it.material_group, MaterialGroup::UnknownMaterial(_)))
            || welds
                .seams
                .iter()
                .any(|s| matches!(s.material_group, MaterialGroup::UnknownMaterial(_)));
        let has_special_alloy_main = bom.items.iter().any(|it| {
            matches!(
                it.material_group,
                MaterialGroup::TitaniumAlloy
                    | MaterialGroup::NickelAlloy
                    | MaterialGroup::CrMoSteel
            )
        });
        let mut tbd_columns = Vec::new();
        if (bom.carbon_steel_weight_kg > 0.0 && profile.carbon_steel_price_cny_per_kg.is_none())
            || (bom.stainless_steel_weight_kg > 0.0
                && profile.stainless_steel_price_cny_per_kg.is_none())
            || (bom.clad_plate_weight_kg > 0.0 && profile.clad_plate_price_cny_per_kg.is_none())
            || (bom.total_net_weight_kg > 0.0 && profile.material_utilization_ratio.is_none())
            || has_unknown_material
            || has_special_alloy_main
        {
            tbd_columns.push(1);
        }
        if (auto_priced_std_wt > 0.0 && profile.standard_part_price_cny_per_kg.is_none())
            || (bom.total_bolts > 0 && profile.bolt_set_price_cny_each.is_none())
            || has_nonstandard_purchase
        {
            tbd_columns.push(2);
        }
        if lining_price_key(doc.lining.kind).is_some_and(|key| {
            !profile.lining_price_cny_per_m2.contains_key(key)
                || profile.lining_nozzle_surcharge_factor.is_none()
        }) {
            tbd_columns.push(3);
        }
        if (!welds.seams.is_empty() && (welds.has_tbd_groove || welds.has_tbd_quota))
            || has_unknown_material
            || (welds.carbon_consumable_kg > 0.0
                && profile.carbon_weld_consumable_cny_per_kg.is_none())
            || (welds.stainless_consumable_kg > 0.0
                && profile.stainless_weld_consumable_cny_per_kg.is_none())
            || (welds.transition_consumable_kg > 0.0
                && profile.transition_weld_consumable_cny_per_kg.is_none())
            || (welds.saw_flux_kg > 0.0 && profile.saw_flux_cny_per_kg.is_none())
            || (welds.shielding_gas_cylinders > 0.0
                && profile.shielding_gas_cny_per_cylinder.is_none())
        {
            tbd_columns.push(4);
        }
        if (total_tons > 0.0 && profile.cold_work_cny_per_ton.is_none())
            || (bom.total_tubesheet_holes > 0 && profile.tubesheet_drill_cny_per_hole.is_none())
            || col05_missing_extra_rate
        {
            tbd_columns.push(5);
        }
        if (!welds.seams.is_empty() && (welds.has_tbd_groove || welds.has_tbd_quota))
            || has_unknown_material
            || (welds.total_arc_hours > 0.0
                && (profile.welding_labor_cny_per_hr.is_none()
                    || profile.welding_duty_cycle.is_none()))
        {
            tbd_columns.push(6);
        }
        if ndt_pwht.pressure_test_requirement_tbd
            || profile.rt_film_cny_each.is_none()
            || profile.pt_mt_cny_per_m.is_none()
            || (lining_net_area_m2 > 0.0 && profile.spark_test_cny_per_m2.is_none())
            || (ndt_pwht.requires_vacuum_test && profile.vacuum_test_cny.is_none())
        {
            tbd_columns.push(7);
        }
        if ndt_pwht.pwht_triggered
            && (profile.pwht_cny_per_ton.is_none() || profile.pwht_min_furnace_cny.is_none())
        {
            tbd_columns.push(8);
        }
        if has_unknown_material
            || (bom.carbon_outer_area_m2 > 0.0 && profile.carbon_paint_cny_per_m2.is_none())
            || (bom.stainless_surface_area_m2 > 0.0
                && profile.stainless_pickling_cny_per_m2.is_none())
        {
            tbd_columns.push(9);
        }
        if profile.packing_lifting_base_cny.is_none()
            || profile.transport_distance_km.is_none()
            || profile.transport_cny_per_ton_km.is_none()
            || (oversize_transport && profile.oversize_transport_factor.is_none())
        {
            tbd_columns.push(10);
        }
        if profile.design_engineering_cny.is_none()
            || (tsg21.requires_gov_inspection && profile.gov_inspection_cny.is_none())
            || profile.overhead_rate.is_none()
        {
            tbd_columns.push(11);
        }
        if tsg21.classification_tbd && !tbd_columns.contains(&11) {
            tbd_columns.push(11);
        }
        if ndt_pwht.ndt_requirement_tbd && !tbd_columns.contains(&7) {
            tbd_columns.push(7);
        }
        if ndt_pwht.pwht_requirement_tbd && !tbd_columns.contains(&8) {
            tbd_columns.push(8);
        }
        if !tbd_columns.is_empty() {
            tbd_columns.push(12);
        }
        if profile.profit_rate.is_none() || tbd_columns.contains(&12) {
            tbd_columns.push(13);
        }
        if tbd_columns.contains(&12) || tbd_columns.contains(&13) {
            tbd_columns.push(14);
        }

        Ok(QuoteReport {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            profile_name: profile.profile_name.clone(),
            tsg21_category: tsg21.category_name,
            requires_gov_inspection: tsg21.requires_gov_inspection,
            lining_net_area_m2,
            lining_gross_area_m2,
            oversize_transport,
            bom,
            welds,
            ndt_pwht,
            columns,
            col05_breakdown,
            missing_tbd_fields,
            tbd_columns,
            warnings,
        })
    }
}

impl QuoteReport {
    /// 判断指定列号（1..=14）是否因缺失厂内单价/费率而处于待核定 (TBD) 状态
    #[must_use]
    pub fn column_is_tbd(&self, col_no: u8) -> bool {
        self.tbd_columns.contains(&col_no)
    }

    /// 格式化单列展示文本：缺失单价且金额为 0 时显式标出 `TBD`，避免静默显示 `¥0.00`
    #[must_use]
    pub fn format_column_amount(&self, col_no: u8, amount: f64) -> String {
        let rounded = round_cent(amount);
        if self.column_is_tbd(col_no) {
            if rounded.abs() < 1e-6 {
                "TBD（待录单价）".to_string()
            } else {
                format!("¥{rounded:.2} (含TBD)")
            }
        } else {
            format!("¥{rounded:.2}")
        }
    }

    /// 导出湖阳工业 14 列正式报价单 CSV（UTF-8 BOM，含 TBD 缺口状态列）
    #[must_use]
    pub fn to_csv(&self) -> String {
        use std::fmt::Write as _;
        let c = &self.columns;
        let rows: [(&str, &str, f64); 14] = [
            (
                "第01列",
                "主材费（碳钢/不锈钢/复合板，含利用率折算）",
                c.col01_main_material,
            ),
            (
                "第02列",
                "外购标准件及附件费（法兰/螺栓/垫片）",
                c.col02_standard_parts,
            ),
            (
                "第03列",
                "特种防腐内衬费（含管口附加系数）",
                c.col03_lining_cost,
            ),
            (
                "第04列",
                "焊材与保护气费（按坡口截面与工艺定额核算）",
                c.col04_welding_consumables,
            ),
            (
                "第05列",
                "冷作与机加工费（含管板数控钻孔）",
                c.col05_cold_machining,
            ),
            (
                "第06列",
                "焊接人工费（按燃弧工时与暂载率折算）",
                c.col06_welding_labor,
            ),
            (
                "第07列",
                "无损检测与检验试验费（RT/PT/水压/电火花）",
                c.col07_ndt_inspection,
            ),
            ("第08列", "焊后热处理（PWHT）费", c.col08_pwht),
            (
                "第09列",
                "表面处理与涂装费（油漆/酸洗钝化）",
                c.col09_surface_coating,
            ),
            (
                "第10列",
                "包装与运输吊装费（含超限运输系数）",
                c.col10_packing_transport,
            ),
            ("第11列", "设计、监检与工厂管理费", c.col11_design_mgmt),
            (
                "第12列",
                "制造成本小计（第01~11列合计）",
                c.col12_total_cost,
            ),
            ("第13列", "预期利润", c.col13_profit),
            (
                "第14列",
                "含税出厂总报价（含增值税）",
                c.col14_tax_inclusive_total,
            ),
        ];
        let mut csv = String::from("\u{feff}列号,费用项目,金额(元),单价状态\n");
        for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
            let col_idx = u8::try_from(idx + 1).unwrap_or(14);
            let is_tbd = self.column_is_tbd(col_idx);
            let val_cell = if is_tbd && round_cent(*val).abs() < 1e-6 {
                "TBD".to_string()
            } else {
                format!("{:.2}", round_cent(*val))
            };
            let status = if is_tbd { "TBD" } else { "已核定" };
            let _ = writeln!(csv, "{col_no},\"{desc}\",{val_cell},{status}");
        }
        csv
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::{GrooveTemplateProfile, SingleProcessQuota, WeldProcessQuotaTable};
    use pv_kernel::evaluate_document;
    use pv_model::{LiningSpec, PvDocument, TechSpecMediumGroup, TechSpecMediumPhase, presets};

    fn set_classification_inputs(doc: &mut PvDocument) {
        doc.meta
            .set_working_pressure_mpa(Some(doc.meta.design_pressure_a_mpa.max(0.1)));
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
    }

    /// 构造单元测试专用报价夹具（仅用于单元测试验证会计恒等式与分支逻辑，非厂内真实定额）
    fn test_fixture_profile() -> PricingProfile {
        let mut lining_prices = std::collections::BTreeMap::new();
        lining_prices.insert("PTFE".to_string(), 400.0);
        lining_prices.insert("GlassFlake".to_string(), 200.0);

        PricingProfile {
            profile_name: "单元测试夹具表".to_string(),
            carbon_steel_price_cny_per_kg: Some(6.5),
            stainless_steel_price_cny_per_kg: Some(18.0),
            clad_plate_price_cny_per_kg: Some(14.0),
            material_utilization_ratio: Some(0.85),
            standard_part_price_cny_per_kg: Some(15.0),
            bolt_set_price_cny_each: Some(25.0),
            lining_price_cny_per_m2: lining_prices,
            lining_nozzle_surcharge_factor: Some(1.1),
            carbon_weld_consumable_cny_per_kg: Some(12.0),
            stainless_weld_consumable_cny_per_kg: Some(45.0),
            transition_weld_consumable_cny_per_kg: Some(60.0),
            saw_flux_cny_per_kg: Some(8.0),
            shielding_gas_cny_per_cylinder: Some(180.0),
            cold_work_cny_per_ton: Some(4000.0),
            tubesheet_drill_cny_per_hole: Some(18.0),
            welding_labor_cny_per_hr: Some(85.0),
            welding_duty_cycle: Some(0.45),
            rt_film_cny_each: Some(45.0),
            pt_mt_cny_per_m: Some(30.0),
            pressure_test_base_cny: Some(1800.0),
            spark_test_cny_per_m2: Some(15.0),
            vacuum_test_cny: Some(3200.0),
            pwht_cny_per_ton: Some(900.0),
            pwht_min_furnace_cny: Some(4500.0),
            carbon_paint_cny_per_m2: Some(55.0),
            stainless_pickling_cny_per_m2: Some(40.0),
            transport_distance_km: Some(300.0),
            transport_cny_per_ton_km: Some(0.8),
            oversize_transport_factor: Some(1.3),
            packing_lifting_base_cny: Some(1500.0),
            design_engineering_cny: Some(3000.0),
            gov_inspection_cny: Some(2800.0),
            overhead_rate: Some(0.12),
            profit_rate: Some(0.10),
            vat_rate: 0.13,
            saddle_use_solid_weight_override: false,
            weld_quotas: WeldProcessQuotaTable {
                smaw: SingleProcessQuota {
                    deposition_efficiency: Some(0.60),
                    deposition_rate_kg_per_hr: Some(1.4),
                    flux_to_wire_ratio: None,
                    gas_flow_l_per_min: None,
                    gas_extra_factor: None,
                },
                gtaw: SingleProcessQuota {
                    deposition_efficiency: Some(0.92),
                    deposition_rate_kg_per_hr: Some(0.8),
                    flux_to_wire_ratio: None,
                    gas_flow_l_per_min: Some(12.0),
                    gas_extra_factor: Some(1.15),
                },
                gmaw: SingleProcessQuota::default(),
                fcaw: SingleProcessQuota::default(),
                saw: SingleProcessQuota {
                    deposition_efficiency: Some(0.95),
                    deposition_rate_kg_per_hr: Some(4.5),
                    flux_to_wire_ratio: Some(1.2),
                    gas_flow_l_per_min: None,
                    gas_extra_factor: None,
                },
                gtaw_root_height_mm: Some(3.0),
                clad_transition_thickness_mm: Some(2.0),
                back_purge_gas_l_per_m: Some(25.0),
                cylinder_gas_volume_l: Some(6000.0),
            },
            groove_profile: GrooveTemplateProfile {
                root_gap_mm: Some(2.0),
                root_face_mm: Some(2.0),
                v_groove_angle_deg: Some(60.0),
                u_groove_angle_deg: Some(20.0),
                u_root_radius_mm: Some(6.0),
                cap_height_mm: Some(2.0),
                cap_extra_width_per_side_mm: Some(1.5),
                fillet_convexity_factor: Some(1.05),
            },
        }
    }

    #[test]
    fn quote14_audit_invariants_hold_on_3e_128_with_instanced_tubes() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        set_classification_inputs(&mut doc);
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(report.columns.audit_invariants_ok());
        assert!(report.columns.col01_main_material > 0.0);
        assert!(report.columns.col04_welding_consumables > 0.0);
        assert!(report.columns.col14_tax_inclusive_total > report.columns.col12_total_cost);
        // 管头焊缝必须成功读取 InstancedTubeBatch.instances.len()
        assert!(
            report
                .welds
                .seams
                .iter()
                .any(|s| s.weld_class == crate::weld_extractor::WeldClass::TubeToTubesheet)
        );
        Ok(())
    }

    #[test]
    fn glass_flake_vessel_exempts_vacuum_test_fee_and_keeps_vent_hole_false()
    -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        doc.lining = LiningSpec {
            kind: LiningKind::GlassFlake,
            thickness_mm: 2.5,
            spark_test_kv: 10.0,
            vent_hole: false,
            extend_bolts: false,
        };
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(!doc.lining.vent_hole);
        assert!(!report.ndt_pwht.requires_vacuum_test);
        assert_eq!(report.ndt_pwht.vacuum_test_fee_cny, 0.0);
        assert!(report.ndt_pwht.requires_spark_test);
        assert!(report.columns.audit_invariants_ok());
        Ok(())
    }

    #[test]
    fn quote14_uses_real_working_pressure_near_scope_threshold() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta
            .set_tsg21_medium_group(Some(TechSpecMediumGroup::Group1ToxicOrExplosive));
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        doc.meta.set_working_pressure_mpa(Some(0.099));
        let below = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(!below.requires_gov_inspection);
        assert!(!below.tsg21_category.contains("TBD"));

        doc.meta.set_working_pressure_mpa(Some(0.1));
        let at_boundary = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(at_boundary.requires_gov_inspection);
        assert_eq!(at_boundary.tsg21_category, "第 II 类压力容器");
        assert!(at_boundary.columns.audit_invariants_ok());
        Ok(())
    }

    #[test]
    fn quote14_marks_missing_classification_and_requirements_tbd() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let report = Quote14Engine::evaluate(&doc, &scene, &test_fixture_profile())?;
        assert!(report.tsg21_category.contains("TBD"));
        for col in [7, 11, 12, 13, 14] {
            assert!(report.column_is_tbd(col), "第 {col} 列必须为 TBD");
        }

        set_classification_inputs(&mut doc);
        doc.meta.set_ndt_requirement(Some("按工艺卡执行"));
        doc.meta.set_pwht(Some("另行确认"));
        let report = Quote14Engine::evaluate(&doc, &scene, &test_fixture_profile())?;
        assert!(report.ndt_pwht.ndt_requirement_tbd);
        assert!(report.ndt_pwht.pwht_requirement_tbd);
        assert!(report.column_is_tbd(7));
        assert!(report.column_is_tbd(8));
        assert_eq!(report.ndt_pwht.pwht_total_cny, 0.0);
        Ok(())
    }

    #[test]
    fn test_quote14_missing_groove_propagates_tbd() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        let scene = evaluate_document(&doc);
        let mut profile = test_fixture_profile();
        // 置空坡口余高模板，触发 has_tbd_groove
        profile.groove_profile.cap_height_mm = None;

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(report.welds.has_tbd_groove);
        for col in [4, 6, 12, 13, 14] {
            assert!(
                report.column_is_tbd(col),
                "缺失坡口参数时第 {col} 列必须为 TBD"
            );
        }
        Ok(())
    }

    #[test]
    fn test_titanium_never_falls_back_to_carbon_steel() -> Result<(), FabQuoteError> {
        let ti = crate::material::parse_material("TA2", None)?;
        assert_eq!(ti.group, MaterialGroup::TitaniumAlloy);
        assert!((ti.weld_metal_density_kg_m3 - 4510.0).abs() < 1e-6);

        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                mc.material = "TA2".to_string();
                mc.density_kg_m3 = 4510.0;
                mc.attachments.clear();
            }
        }
        let scene = evaluate_document(&doc);
        let report = Quote14Engine::evaluate(&doc, &scene, &test_fixture_profile())?;
        assert_eq!(report.bom.carbon_steel_weight_kg, 0.0);
        assert!(
            report
                .bom
                .items
                .iter()
                .any(|it| it.material_group == MaterialGroup::TitaniumAlloy)
        );
        assert!(report.column_is_tbd(1));

        // 未知牌号必须标记 UnknownMaterial 且强制第 1/4/6/9/12/13/14 列 TBD
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                mc.material = "MYSTERY_SUPERALLOY_X".to_string();
                mc.density_kg_m3 = 0.0;
            }
        }
        let scene2 = evaluate_document(&doc);
        let report2 = Quote14Engine::evaluate(&doc, &scene2, &test_fixture_profile())?;
        for col in [1, 4, 6, 9, 12, 13, 14] {
            assert!(
                report2.column_is_tbd(col),
                "未知材料不得回退碳钢，第 {col} 列必须为 TBD"
            );
        }

        // 附属件（及独立法兰）未知牌号同样禁止静默回退碳钢或沿用接管材质分组
        let mut doc3 = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc3);
        if let Some(ap) = doc3.assemblies.first_mut()
            && let Some(mc) = ap.main_chain.first_mut()
        {
            mc.material = "Q345R".to_string();
            for att in &mut mc.attachments {
                if let AttachmentKind::Nozzle { flange_spec, .. } = &mut att.kind {
                    flange_spec.flange_material = "UNKNOWN_FORGE_ALLOY".to_string();
                }
            }
            if let Some(first_att) = mc.attachments.first_mut() {
                first_att.material = "UNKNOWN_ATT_ALLOY".to_string();
                first_att.density_kg_m3 = 0.0;
            }
        }
        let scene3 = evaluate_document(&doc3);
        let report3 = Quote14Engine::evaluate(&doc3, &scene3, &test_fixture_profile())?;
        assert!(
            report3.bom.items.iter().any(|it| matches!(
                it.material_group,
                MaterialGroup::UnknownMaterial(ref g)
                    if g == "UNKNOWN_ATT_ALLOY" || g == "UNKNOWN_FORGE_ALLOY"
            )),
            "未知附属件与独立法兰材料必须保留 UnknownMaterial 而非回退碳钢/接管材料"
        );
        for col in [1, 4, 6, 9, 12, 13, 14] {
            assert!(
                report3.column_is_tbd(col),
                "未知附属件/法兰材料时第 {col} 列必须为 TBD"
            );
        }
        Ok(())
    }

    #[test]
    fn test_modified_flange_triggers_quote14_tbd() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        let mut nozzle_id_opt = None;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle {
                        is_manhole: false,
                        flange_spec,
                        ..
                    } = &mut att.kind
                        && nozzle_id_opt.is_none()
                    {
                        flange_spec.has_blind_flange = true;
                        flange_spec.has_mating_fasteners = true;
                        nozzle_id_opt = Some(att.id);
                    }
                }
            }
        }
        let nozzle_id = nozzle_id_opt
            .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要接管".to_string()))?;
        for mc in doc.assemblies.iter_mut().flat_map(|ap| &mut ap.main_chain) {
            mc.attachments.retain(|att| att.id == nozzle_id);
        }

        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();
        let baseline = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(
            !baseline.column_is_tbd(2),
            "标准法兰未改尺寸时第 2 列应已核定"
        );

        doc.set_standard_override(
            nozzle_id,
            Some(&pv_model::StandardDimOverride {
                outer_diameter_mm: Some(250.0),
                ..Default::default()
            }),
        );
        let modified = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(
            modified.column_is_tbd(2),
            "外购管法兰外径修改偏离标准后，第 2 列必须强制为 TBD"
        );
        for col in [12, 13, 14] {
            assert!(modified.column_is_tbd(col), "第 {col} 列必须级联 TBD");
        }
        assert!(
            modified.columns.col02_standard_parts < baseline.columns.col02_standard_parts,
            "ModifiedFromStandard 外购法兰应取消自动套标准外购价"
        );
        assert!(
            modified
                .warnings
                .iter()
                .filter(|w| w.contains("非标(改自"))
                .count()
                == 1,
            "仅修改主法兰时不应误伤配对垫片与盲板 BL 触发重复警告：{:?}",
            modified.warnings
        );
        Ok(())
    }

    #[test]
    fn purchased_custom_part_keeps_bom_weight_but_requires_supplier_quote()
    -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        let part_id = doc.alloc_id();
        for mc in doc.assemblies.iter_mut().flat_map(|ap| &mut ap.main_chain) {
            mc.attachments.clear();
        }
        let profile = test_fixture_profile();
        let baseline = Quote14Engine::evaluate(&doc, &evaluate_document(&doc), &profile)?;
        assert!(!baseline.column_is_tbd(2));
        let parent = doc
            .assemblies
            .iter_mut()
            .flat_map(|ap| &mut ap.main_chain)
            .find(|mc| matches!(mc.kind, MainComponentKind::Cylinder { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("夹具缺少筒体".to_string()))?;
        parent.attachments.push(pv_model::Attachment {
            id: part_id,
            name: "非标外购件回归夹具".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::CustomPart {
                part_no: "CUSTOM-01".to_string(),
                shape: pv_model::CustomPartShape::Box {
                    length_mm: 100.0,
                    width_mm: 100.0,
                    height_mm: 100.0,
                },
                axial_offset_mm: 500.0,
                angle_deg: 0.0,
                radial_offset_mm: 0.0,
                rot_deg: [0.0; 3],
                override_weight_kg: Some(12.0),
                is_purchased: true,
                remark: String::new(),
            },
            visual: parent.visual,
            mfg: Default::default(),
        });
        let report = Quote14Engine::evaluate(&doc, &evaluate_document(&doc), &profile)?;
        assert!(report.bom.items.iter().any(|item| {
            item.node_id == part_id && item.is_standard_purchased && item.total_weight_kg == 12.0
        }));
        assert_eq!(
            report.columns.col02_standard_parts,
            baseline.columns.col02_standard_parts
        );
        for col in [2, 12, 13, 14] {
            assert!(report.column_is_tbd(col), "第 {col} 列须待核定");
        }
        assert!(
            report
                .missing_tbd_fields
                .iter()
                .any(|field| field.contains("非标外购件回归夹具"))
        );
        Ok(())
    }

    #[test]
    fn pressure_test_fee_follows_capp_chambers_and_exposes_gaps() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        doc.meta.set_ndt_requirement(Some("20% RT"));
        doc.meta.design_temp_b_c = 20.0;
        let scene = evaluate_document(&doc);
        let mut profile = test_fixture_profile();
        let single = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert_eq!(single.ndt_pwht.pressure_test_chamber_count, 1);
        assert!(!single.column_is_tbd(7));

        doc.meta.design_pressure_b_mpa = 0.4;
        let dual = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert_eq!(dual.ndt_pwht.pressure_test_chamber_count, 2);
        assert!(!dual.column_is_tbd(7));
        assert!(
            (dual.columns.col07_ndt_inspection - single.columns.col07_ndt_inspection - 1800.0)
                .abs()
                < 1e-6
        );

        doc.meta.design_pressure_a_mpa = 0.0;
        let b_only = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert_eq!(b_only.ndt_pwht.pressure_test_chamber_count, 1);
        assert!(b_only.ndt_pwht.requires_pressure_test);
        assert!(
            (b_only.columns.col07_ndt_inspection - single.columns.col07_ndt_inspection).abs()
                < 1e-6
        );
        let capp = crate::CappEngine::generate(&doc, &scene, &profile)?;
        assert!(capp.steps.iter().any(|step| {
            step.key_requirements
                .contains("B 腔(壳程/夹套)水压试验 0.500 MPa")
        }));

        profile.pressure_test_base_cny = None;
        let missing_fee = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        for col in [7, 12, 13, 14] {
            assert!(missing_fee.column_is_tbd(col), "第 {col} 列须待核定");
        }
        assert!(
            missing_fee
                .warnings
                .iter()
                .any(|warning| warning.contains("单腔试验费缺失"))
        );
        doc.meta.design_pressure_b_mpa = 0.0;
        let atmospheric = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(!atmospheric.ndt_pwht.requires_pressure_test);
        assert!(!atmospheric.column_is_tbd(7));

        profile.pressure_test_base_cny = Some(1800.0);
        doc.meta.design_pressure_b_mpa = 0.4;
        doc.meta.design_temp_b_c = 1000.0;
        let missing_stress = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert_eq!(missing_stress.ndt_pwht.pressure_test_chamber_count, 1);
        assert_eq!(
            missing_stress.columns.col07_ndt_inspection,
            b_only.columns.col07_ndt_inspection
        );
        assert!(missing_stress.column_is_tbd(7));
        assert!(
            missing_stress
                .warnings
                .iter()
                .any(|warning| warning.contains("B 腔耐压试验 TBD"))
        );
        let capp = crate::CappEngine::generate(&doc, &scene, &profile)?;
        assert!(
            capp.steps
                .iter()
                .any(|step| step.key_requirements.contains("B 腔试验压力 TBD"))
        );

        doc.meta.design_pressure_b_mpa = f64::NAN;
        let invalid_pressure = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert_eq!(invalid_pressure.ndt_pwht.pressure_test_chamber_count, 0);
        assert!(invalid_pressure.column_is_tbd(7));
        assert_eq!(
            invalid_pressure.columns.col07_ndt_inspection,
            atmospheric.columns.col07_ndt_inspection
        );
        Ok(())
    }

    #[test]
    fn test_floating_head_and_clad_weld_capp_quote_e2e() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_aes_floating_head_exchanger();
        set_classification_inputs(&mut doc);
        doc.meta.design_pressure_b_mpa = 2.5;
        doc.meta.set_leak_test(Some("氦质谱检漏 1e-6 Pa·m³/s"));
        doc.meta.set_insulation_material(Some("硅酸铝针刺毯"));
        doc.meta.set_insulation_thickness_mm(Some(60.0));

        // 为壳程主筒体配置复合板，为固定管板标记浮头式并配置壳程焊颈
        let mut shell_id = None;
        let mut tubesheet_id = None;
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                if shell_id.is_none()
                    && matches!(mc.kind, MainComponentKind::Cylinder { .. })
                    && mc.name.contains("壳程")
                {
                    shell_id = Some(mc.id);
                }
                if tubesheet_id.is_none() && matches!(mc.kind, MainComponentKind::Tubesheet { .. })
                {
                    tubesheet_id = Some(mc.id);
                }
            }
        }
        let sh_id =
            shell_id.ok_or_else(|| FabQuoteError::InvalidParameter("缺少壳程筒体".to_string()))?;
        let ts_id =
            tubesheet_id.ok_or_else(|| FabQuoteError::InvalidParameter("缺少管板".to_string()))?;

        doc.set_clad(
            sh_id,
            &pv_model::CladSpec {
                enabled: true,
                clad_material: "S31603".to_string(),
                clad_thickness_mm: 3.0,
                ..Default::default()
            },
        );
        let mut ts_meta = doc.get_main_extra_meta(ts_id);
        ts_meta.tubesheet_kind = "浮头式".to_string();
        ts_meta.tubesheet_grade = "I".to_string();
        ts_meta.tubesheet_shell_hub_height_mm = 45.0;
        doc.set_main_extra_meta(ts_id, &ts_meta);

        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        // 1. WeldExtractor 复合板过渡层焊材 + 100%复层PT
        let seams = WeldExtractor::extract(&doc, &scene, &WeldExtractionConfig::default())?;
        assert!(
            seams.iter().any(|s| {
                s.material_group.is_clad()
                    && s.clad_transition_consumable_tag
                        .as_deref()
                        .is_some_and(|t| t.contains("E309MoL"))
                    && s.requires_100pct_clad_pt
            }),
            "复合板焊缝必须携带过渡层焊材牌号并触发 100% 复层 PT"
        );

        // 2. CAPP 工艺卡：浮头耐压试验 + PressureTestEngine 双腔水压 + 泄漏试验 + 外保温
        let card = crate::capp::CappEngine::generate(&doc, &scene, &profile)?;
        let md = crate::capp::CappEngine::to_markdown(&card);
        assert!(md.contains("浮头换热器管头、管程与壳程试压"));
        assert!(md.contains(pv_standards::GB151_CURRENT_STANDARD));
        assert!(md.contains("B 腔"));
        assert!(md.contains("致密性及泄漏试验"));
        assert!(md.contains("氦质谱检漏"));
        assert!(md.contains("硅酸铝针刺毯"));

        // 3. 14 列报价：第 5 列工作量完整提取，缺专项单价严格传播第 5/12/13/14 列 TBD；传入单价后解除 TBD
        let report_tbd = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(report_tbd.columns.audit_invariants_ok());
        assert!(report_tbd.welds.transition_consumable_kg > 0.0);
        assert!(report_tbd.col05_breakdown.baffle_drill_holes > 0);
        assert!(report_tbd.col05_breakdown.tube_expansion_ends > 0);
        assert!(report_tbd.col05_breakdown.tie_rod_machining_count > 0);
        assert!(report_tbd.col05_breakdown.floating_head_machining_count >= 1);
        assert!(report_tbd.col05_breakdown.stainless_clad_cold_work_kg > 0.0);
        for col in [5, 12, 13, 14] {
            assert!(
                report_tbd.column_is_tbd(col),
                "缺第5列专项单价时第 {col} 列必须为 TBD"
            );
        }

        let paid_rates = Col05ExtraRates {
            baffle_drill_cny_per_hole: Some(3.5),
            tube_expand_cny_per_end: Some(12.0),
            tie_rod_machining_cny_each: Some(85.0),
            floating_head_machining_cny_each: Some(4200.0),
            stainless_clad_cold_work_factor: Some(1.25),
        };
        let report_paid =
            Quote14Engine::evaluate_with_col05_rates(&doc, &scene, &profile, &paid_rates)?;
        assert!(report_paid.columns.audit_invariants_ok());
        assert!(
            report_paid.columns.col05_cold_machining
                > report_tbd.columns.col05_cold_machining + 5000.0
        );
        assert!(!report_paid.column_is_tbd(5));
        Ok(())
    }
}
