//! 规则驱动压力容器 CAPP（计算机辅助工艺过程设计）制造工艺过程卡引擎
//!
//! 综合 `PvDocument`、`EvaluatedScene`、`WeldConsumableSummary`、`NdtPwhtReport` 与湖阳 8 大特种防腐内衬规范，
//! 自动生成包含工序编号、工序名称、执行车间、质量控制点（H 停工待检 / W 见证 / R 记录）、
//! 工艺依据标准及关键技术要点的完整工艺路线卡，并支持 Markdown 表格导出。

use crate::consumable::ConsumableCalculator;
use crate::error::FabQuoteError;
use crate::material::MaterialGroup;
use crate::ndt_pwht::NdtPwhtEngine;
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldClass, WeldExtractionConfig, WeldExtractor};
use pv_calc::Tsg21Classifier;
use pv_kernel::EvaluatedScene;
use pv_model::{LiningKind, MainComponentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// 质量控制点级别（压力容器监检与质保体系通用）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum QcPointLevel {
    /// H 点：停工待检点（必须经检验员/监检确认签字后方可转入下道工序）
    HoldPoint,
    /// W 点：现场见证点
    WitnessPoint,
    /// R 点：记录审查点
    ReviewPoint,
}

impl QcPointLevel {
    /// 简写代号
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::HoldPoint => "H",
            Self::WitnessPoint => "W",
            Self::ReviewPoint => "R",
        }
    }
}

/// 单道制造工艺步骤
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CappOperationStep {
    /// 工序号（10, 20, 30...）
    pub step_no: u32,
    /// 工序名称
    pub operation_name: String,
    /// 承制车间/班组
    pub workshop: String,
    /// 质控点级别（H/W/R）
    pub qc_point: QcPointLevel,
    /// 依据标准号
    pub standard_ref: String,
    /// 工艺参数与检验要点
    pub key_requirements: String,
}

/// 整台设备 CAPP 制造工艺过程卡
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CappProcessCard {
    /// 设备位号
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 设计规范
    pub design_code: String,
    /// 焊缝总长（m）
    pub total_weld_length_m: f64,
    /// 是否需要焊后热处理（PWHT）；要求为 TBD 时false仅表示尚未触发，不得解读为免除
    pub requires_pwht: bool,
    /// 划类输入不完整，工艺卡仅供草稿复核，不可签发
    #[serde(default)]
    pub classification_tbd: bool,
    /// NDT 要求无法解析，须停工复核
    #[serde(default)]
    pub ndt_requirement_tbd: bool,
    /// RT 射线检测比例（%）
    #[serde(default)]
    pub rt_ratio_pct: f64,
    /// RT 拍片折算张数（张）
    #[serde(default)]
    pub rt_film_count: u32,
    /// PWHT 要求无法解析，须停工复核
    #[serde(default)]
    pub pwht_requirement_tbd: bool,
    /// 是否包含特种防腐内衬
    pub has_special_lining: bool,
    /// 按工艺流向排列的全部工序步骤
    pub steps: Vec<CappOperationStep>,
}

/// 规则驱动 CAPP 工艺卡生成引擎
pub struct CappEngine;

impl CappEngine {
    /// 基于文档、场景与报价配置表自动推导完整 CAPP 工艺路线
    pub fn generate(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
    ) -> Result<CappProcessCard, FabQuoteError> {
        let seams = WeldExtractor::extract(doc, scene, &WeldExtractionConfig::default())?;
        let welds = ConsumableCalculator::calculate(&seams, profile)?;
        let tsg21 = Tsg21Classifier::classify_document_from_meta(doc);
        let ndt = NdtPwhtEngine::evaluate(
            doc,
            &tsg21,
            &seams,
            scene.summary.dry_weight_kg,
            scene.summary.total_inner_area_m2,
            profile,
        );

        let has_stainless = welds.seams.iter().any(|s| {
            s.material_group == MaterialGroup::StainlessSteel || s.material_group.is_clad()
        });
        let has_tubesheet = doc.assemblies.iter().any(|ap| {
            ap.main_chain
                .iter()
                .any(|m| matches!(m.kind, MainComponentKind::Tubesheet { .. }))
        });
        let has_lining = doc.lining.kind != LiningKind::None;
        let is_glass_flake = doc.lining.kind == LiningKind::GlassFlake;

        let mut steps = Vec::with_capacity(14);
        let mut seq = 10_u32;
        let mut push_step =
            |name: &str, workshop: &str, qc: QcPointLevel, std_ref: &str, req: String| {
                steps.push(CappOperationStep {
                    step_no: seq,
                    operation_name: name.to_string(),
                    workshop: workshop.to_string(),
                    qc_point: qc,
                    standard_ref: std_ref.to_string(),
                    key_requirements: req,
                });
                seq += 10;
            };

        if tsg21.classification_tbd {
            push_step(
                "技术特性表划类输入复核（TBD）",
                "技术部/质检部",
                QcPointLevel::HoldPoint,
                "TSG 21-2016 《固定式压力容器安全技术监察规程》",
                format!(
                    "{}；未完成前本工艺卡仅供草稿复核，不得按非监检设备签发",
                    tsg21.warnings.join("；")
                ),
            );
        }
        if ndt.pwht_requirement_tbd {
            push_step(
                "焊后热处理要求复核（TBD）",
                "技术部/热处理车间",
                QcPointLevel::HoldPoint,
                "GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》",
                ndt.pwht_reason.clone().unwrap_or_default(),
            );
        }

        push_step(
            "材料入厂复验与标识移植",
            "理化检验室/材料库",
            QcPointLevel::HoldPoint,
            "TSG 21-2016 《固定式压力容器安全技术监察规程》 / GB/T 713-2023 《承压设备用钢板和钢带》",
            format!(
                "核对质量证明书、炉批号与化学力学复验；净重约 {:.0} kg，切割前完成低应力钢印移植",
                scene.summary.dry_weight_kg
            ),
        );

        push_step(
            "数控下料与坡口加工",
            "下料车间",
            QcPointLevel::ReviewPoint,
            "GB/T 985.1-2008 《气焊、焊条电弧焊、气体保护焊和高能束焊的推荐坡口》 / NB/T 47015-2023 《压力容器焊接规程》",
            if has_stainless {
                "不锈钢件严禁碳弧气刨与铁离子污染，采用等离子/激光切割并打磨坡口至金属光泽"
                    .to_string()
            } else {
                "按排版展开尺寸数控切割，坡口角度与钝边公差符合焊接工艺规程(WPS)要求".to_string()
            },
        );

        push_step(
            "筒节卷圆矫圆与封头复验",
            "成型车间",
            QcPointLevel::WitnessPoint,
            "GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》 / GB/T 25198-2023 《压力容器封头》",
            "三辊卷板机冷卷成型，校核棱角度 E≤0.1δ+2mm 且 ≤5mm；外协封头复验最小成形厚度与椭圆度"
                .to_string(),
        );

        if has_tubesheet {
            push_step(
                "管板数控钻孔与管束穿管胀焊",
                "换热器车间",
                QcPointLevel::HoldPoint,
                "GB/T 151-2014 《热交换器》",
                format!(
                    "管板钻孔检查孔径/桥宽/垂直度；管束共 {} 根换热管腿，按顺序穿管并完成强度焊/贴胀",
                    scene.summary.instance_count
                ),
            );
        }

        let ab_len_m: f64 = welds
            .seams
            .iter()
            .filter(|s| matches!(s.weld_class, WeldClass::ClassA | WeldClass::ClassB))
            .map(|s| s.length_mm / 1000.0)
            .sum();
        push_step(
            "壳体组对及主体焊缝施焊",
            "铆焊车间",
            QcPointLevel::WitnessPoint,
            "NB/T 47015-2023 《压力容器焊接规程》 / NB/T 47014-2023 《承压设备焊接工艺评定》",
            format!(
                "整机共 {} 条焊缝（总长 {:.2} m，其中 A/B 类 {:.2} m）；持证焊工按评定合格 WPS 施焊并打焊工钢印",
                welds.seams.len(),
                welds.total_weld_length_m,
                ab_len_m
            ),
        );

        push_step(
            "焊缝无损检测 (RT/UT/PT/MT)",
            "无损检测室",
            QcPointLevel::HoldPoint,
            "NB/T 47013.2~5-2015 《承压设备无损检测》",
            if ndt.ndt_requirement_tbd {
                format!(
                    "A/B 类焊缝 NDT 比例与拍片数 TBD（{}），接管与角焊缝表面检测 {:.2} m",
                    ndt.ndt_rule_source, ndt.pt_mt_length_m
                )
            } else {
                format!(
                    "A/B 类焊缝拍片 {} 张（比例 {:.0}%），接管与角焊缝表面检测 {:.2} m；比例来源：{}",
                    ndt.rt_film_count, ndt.rt_ratio_pct, ndt.pt_mt_length_m, ndt.ndt_rule_source
                )
            },
        );

        if ndt.pwht_triggered {
            let reason = ndt
                .pwht_reason
                .as_deref()
                .unwrap_or("按 GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》 触发整机炉内消除应力热处理");
            push_step(
                "焊后整体热处理 (PWHT)",
                "热处理车间",
                QcPointLevel::HoldPoint,
                "GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》 / NB/T 47015-2023 《压力容器焊接规程》",
                format!(
                    "{reason}（炉重约 {:.0} kg）；判定来源：{}；严格记录升温/保温/降温曲线并存档",
                    scene.summary.dry_weight_kg, ndt.pwht_rule_source
                ),
            );
        }

        push_step(
            "耐压试验（水压/气密性试验）",
            "试压站",
            QcPointLevel::HoldPoint,
            "TSG 21-2016 《固定式压力容器安全技术监察规程》 / GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》",
            format!(
                "设计压力 {:.3} MPa，真实工作压力 {}，充水试压总重 {:.0} kg；双表校验保压 ≥30 min 无渗漏无异常变形",
                doc.meta.design_pressure_a_mpa,
                doc.meta
                    .working_pressure_mpa()
                    .map_or_else(|| "TBD".to_string(), |p| format!("{p:.3} MPa")),
                scene.summary.hydro_test_weight_kg
            ),
        );

        if has_lining {
            let lining_req = if is_glass_flake {
                format!(
                    "内壁喷砂至 Sa2.5 级，涂覆 {} {:.1}mm；【工艺红线】玻璃鳞片严禁开设通气检漏孔、免负压试验；电火花检测 {:.1}kV 无击穿",
                    doc.lining.kind.label(),
                    doc.lining.thickness_mm,
                    doc.lining.spark_test_kv
                )
            } else {
                let vent_note = if doc.lining.vent_hole {
                    "；按图开设 Φ6 通气/检漏孔并复验畅通"
                } else {
                    ""
                };
                format!(
                    "内壁喷砂除锈至 Sa2.5 级，施工 {} {:.1}mm（内表面积 {:.2} m²）；翻边法兰配置加长螺栓{vent_note}，完成 {:.1}kV 高压电火花全检",
                    doc.lining.kind.label(),
                    doc.lining.thickness_mm,
                    scene.summary.total_inner_area_m2,
                    doc.lining.spark_test_kv
                )
            };
            push_step(
                "特种防腐内衬施工与电火花检漏",
                "特种防腐车间",
                QcPointLevel::HoldPoint,
                "HG/T 20678-2000 《衬里钢壳设计技术规定》",
                lining_req,
            );
        }

        if has_stainless {
            push_step(
                "不锈钢酸洗钝化与蓝点检验",
                "表面处理车间",
                QcPointLevel::WitnessPoint,
                "NB/T 47015-2023 《压力容器焊接规程》 / HG/T 20584-2020 《钢制化工容器制造技术规范》",
                "全表面酸洗钝化并纯水冲洗至中性，蓝点法抽检无游离铁离子污染".to_string(),
            );
        } else {
            push_step(
                "外表面喷砂除锈与防腐涂装",
                "涂装车间",
                QcPointLevel::ReviewPoint,
                "GB/T 8923.1-2011 《涂覆涂料前钢材表面处理 表面清洁度的目视评定 第1部分》 / HG/T 20679-2014 《化工设备、管道外防腐设计规范》",
                format!(
                    "外表面积 {:.2} m²，喷砂至 Sa2.5 级后涂装环氧富锌底漆 + 中间漆 + 面漆，测干膜厚度",
                    scene.summary.total_outer_area_m2
                ),
            );
        }

        push_step(
            "竣工终检、铭牌铆接与资料交付",
            "质检部/包装发运",
            QcPointLevel::HoldPoint,
            "TSG 21-2016 《固定式压力容器安全技术监察规程》",
            "核查竣工图、产品质量证明书与监检证书，管口加装防尘盲盖并铆接产品铭牌".to_string(),
        );

        Ok(CappProcessCard {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            design_code: doc.meta.design_code.clone(),
            total_weld_length_m: welds.total_weld_length_m,
            requires_pwht: ndt.pwht_triggered,
            classification_tbd: tsg21.classification_tbd,
            ndt_requirement_tbd: ndt.ndt_requirement_tbd,
            rt_ratio_pct: ndt.rt_ratio_pct,
            rt_film_count: ndt.rt_film_count,
            pwht_requirement_tbd: ndt.pwht_requirement_tbd,
            has_special_lining: has_lining,
            steps,
        })
    }

    /// 渲染为标准 Markdown 工艺过程卡表格
    #[must_use]
    pub fn to_markdown(card: &CappProcessCard) -> String {
        let mut out = String::with_capacity(2048);
        let _ = writeln!(
            out,
            "# 压力容器制造工艺过程卡 (CAPP) — {} ({})\n",
            card.equipment_tag, card.equipment_name
        );
        let _ = writeln!(
            out,
            "- 设计规范：{} | 焊缝总长：{:.2} m | PWHT：{} | 特种内衬：{}\n",
            card.design_code,
            card.total_weld_length_m,
            if card.pwht_requirement_tbd {
                "TBD（须复核）"
            } else if card.requires_pwht {
                "需要"
            } else {
                "免除"
            },
            if card.has_special_lining {
                "有"
            } else {
                "无"
            }
        );
        out.push_str("| 序号 | 工序名称 | 承制车间 | 质控点 | 依据标准 | 工艺要点 |\n");
        out.push_str("|---|---|---|---|---|---|\n");
        for s in &card.steps {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} |",
                s.step_no,
                s.operation_name,
                s.workshop,
                s.qc_point.code(),
                s.standard_ref,
                s.key_requirements
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::{LiningKind, PvDocument, TechSpecKey, TechSpecMediumPhase, presets};

    fn set_classification_inputs(doc: &mut PvDocument) {
        doc.meta
            .set_working_pressure_mpa(Some(doc.meta.design_pressure_a_mpa.max(0.1)));
        doc.meta
            .set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
    }

    #[test]
    fn capp_includes_lining_step_and_glass_flake_redline() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        doc.lining.kind = LiningKind::GlassFlake;
        doc.lining.vent_hole = false;
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(card.has_special_lining);
        assert!(card.steps.len() >= 9);
        let md = CappEngine::to_markdown(&card);
        assert!(md.contains("玻璃鳞片严禁开设通气检漏孔"));
        Ok(())
    }

    #[test]
    fn capp_includes_tubesheet_step_for_3e128() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        set_classification_inputs(&mut doc);
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(
            card.steps
                .iter()
                .any(|s| s.operation_name.contains("管板数控钻孔"))
        );
        for step in &card.steps {
            assert!(
                step.standard_ref.contains('《') && step.standard_ref.contains('》'),
                "CAPP 工序 {} 的依据标准缺少完整中文标准名称: {}",
                step.operation_name,
                step.standard_ref
            );
            assert!(
                step.standard_ref.contains("-20") || step.standard_ref.contains("-19"),
                "CAPP 工序 {} 的依据标准缺少标准年号: {}",
                step.operation_name,
                step.standard_ref
            );
        }
        Ok(())
    }

    #[test]
    fn capp_trusts_dialog_ndt_and_pwht_or_marks_rule_source() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        doc.meta.set_ndt_requirement(Some("A/B 类焊缝 RT 50% II级"));
        doc.meta.set_pwht(Some("不需要焊后热处理"));
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(!card.requires_pwht);
        assert!(!card.steps.iter().any(|s| s.operation_name.contains("PWHT")));
        let ndt = card
            .steps
            .iter()
            .find(|s| s.operation_name.contains("无损检测"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("应包含 NDT 工序".to_string()))?;
        assert!(ndt.key_requirements.contains("50%"));
        assert!(ndt.key_requirements.contains("技术特性表"));
        assert!(
            !card.ndt_requirement_tbd
                && (card.rt_ratio_pct - 50.0).abs() < 1e-6
                && card.rt_film_count > 0,
            "50% RT 应精确解析而非 TBD 且拍片数 > 0，实际: tbd={}, pct={}, films={}",
            card.ndt_requirement_tbd,
            card.rt_ratio_pct,
            card.rt_film_count
        );

        doc.meta.set_ndt_requirement(None);
        doc.meta.set_pwht(Some("按规则推导"));
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        let ndt = card
            .steps
            .iter()
            .find(|s| s.operation_name.contains("无损检测"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("应包含 NDT 工序".to_string()))?;
        assert!(ndt.key_requirements.contains("按规则推导"));
        Ok(())
    }

    #[test]
    fn capp_marks_incomplete_or_unparseable_inputs_as_hold_points() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(card.classification_tbd);
        assert!(card.steps.iter().any(|s| {
            s.operation_name.contains("划类输入复核")
                && s.qc_point == QcPointLevel::HoldPoint
                && s.key_requirements.contains("不得按非监检设备签发")
        }));
        assert!(
            !card
                .steps
                .iter()
                .any(|s| s.operation_name.contains("PWHT)"))
        );

        set_classification_inputs(&mut doc);
        doc.meta
            .set_tech_spec_text(TechSpecKey::Pwht, Some("按工艺另行确定"));
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(card.pwht_requirement_tbd);
        assert!(!card.requires_pwht);
        assert!(card.steps.iter().any(|s| {
            s.operation_name.contains("焊后热处理要求复核") && s.qc_point == QcPointLevel::HoldPoint
        }));
        assert!(CappEngine::to_markdown(&card).contains("TBD（须复核）"));
        Ok(())
    }
}
