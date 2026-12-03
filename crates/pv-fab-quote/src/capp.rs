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
use crate::weld_extractor::{
    WeldClass, WeldExtractionConfig, WeldExtractor, resolved_tubesheet_kind,
};
use pv_calc::{
    PressureTestBasis, PressureTestEngine, Tsg21Classifier, document_max_level_mm,
    evaluate_document_lining_area, lookup_gb150_material,
};
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument, TubeBundleKind};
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
        let ndt = NdtPwhtEngine::evaluate(
            doc,
            &tsg21,
            &seams,
            scene.summary.dry_weight_kg,
            lining_net_area_m2,
            profile,
        );

        let has_stainless = welds.seams.iter().any(|s| {
            s.material_group == MaterialGroup::StainlessSteel || s.material_group.is_clad()
        });
        let mut has_tubesheet = false;
        let mut has_floating_head = false;
        let mut tubesheet_kind_labels: Vec<&'static str> = Vec::new();
        let mut tube_leg_count = 0_usize;
        let mut u_tube_legs = 0_usize;
        let mut fallback_shell: Option<(&str, f64)> = None;
        let mut chamber_a_shell: Option<(&str, f64)> = None;
        let mut chamber_b_shell: Option<(&str, f64)> = None;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                if let Some(thk) = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::SphereShell { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. } => Some(thickness_mm),
                    _ => None,
                } {
                    let cand = (mc.material.as_str(), thk);
                    if fallback_shell.is_none() {
                        fallback_shell = Some(cand);
                    }
                    let is_b_side = mc.name.contains("壳程") || mc.name.contains("夹套");
                    if is_b_side {
                        if chamber_b_shell.is_none() {
                            chamber_b_shell = Some(cand);
                        }
                    } else if chamber_a_shell.is_none() {
                        chamber_a_shell = Some(cand);
                    }
                }
                if matches!(mc.kind, MainComponentKind::Tubesheet { .. }) {
                    has_tubesheet = true;
                    let extra = doc.get_main_extra_meta(mc.id);
                    let kind_lbl = resolved_tubesheet_kind(&extra, &mc.name);
                    if kind_lbl == "浮头式" {
                        has_floating_head = true;
                    }
                    if !tubesheet_kind_labels.contains(&kind_lbl) {
                        tubesheet_kind_labels.push(kind_lbl);
                    }
                }
                for att in &mc.attachments {
                    if let AttachmentKind::ExternalJacketOrCoil {
                        wall_thickness_mm, ..
                    } = att.kind
                        && chamber_b_shell.is_none()
                    {
                        chamber_b_shell = Some((att.material.as_str(), wall_thickness_mm.max(4.0)));
                    }
                    if let AttachmentKind::TubeBundle { bundle_kind, .. } = att.kind {
                        let batch_legs = scene
                            .instanced_batches
                            .iter()
                            .find(|b| b.node_id == att.id)
                            .map_or(0, |b| b.instances.len());
                        tube_leg_count += batch_legs;
                        if bundle_kind == TubeBundleKind::UTube {
                            u_tube_legs += batch_legs;
                        }
                    }
                }
            }
        }
        let rep_a = chamber_a_shell.or(fallback_shell);
        let rep_b = chamber_b_shell.or(rep_a);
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
            let tube_desc = if tube_leg_count > 0 && u_tube_legs == tube_leg_count {
                format!(
                    "共 {tube_leg_count} 管腿（折算 {} 根 U 形管）",
                    tube_leg_count / 2
                )
            } else if tube_leg_count > 0 {
                format!("共 {tube_leg_count} 根真实直管腿")
            } else {
                "管束真实根数待管束实例求值后确认 (TBD)".to_string()
            };
            let ts_note = if tubesheet_kind_labels.is_empty() {
                "固定管板".to_string()
            } else {
                tubesheet_kind_labels.join("/")
            };
            push_step(
                "管板数控钻孔与管束穿管胀焊",
                "换热器车间",
                QcPointLevel::HoldPoint,
                "GB/T 151-2014 《热交换器》",
                format!(
                    "管板型式[{ts_note}]，钻孔检查孔径/桥宽/垂直度；管束{tube_desc}，按顺序穿管并完成强度焊/贴胀",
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

        // 耐压试验接入 PressureTestEngine（A/B 双腔各自独立核查主材应力比与常压工况，且 B 腔统一由 infer_basis 区分夹套 1.25× 与套管 1.5×）
        let pressure_test_desc = {
            let col_h = document_max_level_mm(doc).max(0.0);
            let qa_opt = rep_a.map(|(m, t)| lookup_gb150_material(m, t, doc.meta.design_temp_a_c));
            let qb_opt = rep_b.map(|(m, t)| lookup_gb150_material(m, t, doc.meta.design_temp_b_c));
            let (sigma_a_20, sigma_a_t, sig_a_ok) =
                qa_opt.as_ref().map_or((0.0, 0.0, false), |qa| {
                    let ok = qa.exact_match && qa.range_violation.is_none() && qa.sigma_t_mpa > 0.0;
                    (qa.sigma_20_mpa, qa.sigma_t_mpa, ok)
                });
            let (sigma_b_20, sigma_b_t, sig_b_ok) =
                qb_opt.as_ref().map_or((0.0, 0.0, false), |qb| {
                    let ok = qb.exact_match && qb.range_violation.is_none() && qb.sigma_t_mpa > 0.0;
                    (qb.sigma_20_mpa, qb.sigma_t_mpa, ok)
                });

            let p_a = doc.meta.design_pressure_a_mpa;
            let a_is_atm = p_a.is_finite() && p_a.abs() <= 1e-6;
            let b_opt = (doc.meta.design_pressure_b_mpa.abs() > 1e-6)
                .then_some(doc.meta.design_pressure_b_mpa);
            let b_basis = PressureTestEngine::infer_basis(&doc.meta.equipment_name);

            let (ra, rb_opt) = PressureTestEngine::evaluate_multichamber_pressure_tests(
                p_a,
                if sig_a_ok { sigma_a_t } else { 1.0 },
                if sig_a_ok { sigma_a_20 } else { 1.0 },
                PressureTestBasis::GbT150Vessel,
                col_h,
                b_opt.filter(|pb| (pb.abs() <= 1e-6) || sig_b_ok),
                if sig_b_ok { sigma_b_t } else { 1.0 },
                if sig_b_ok { sigma_b_20 } else { 1.0 },
                b_basis,
                0.0,
            );

            let a_pt_str = if a_is_atm {
                format!(
                    "0.000 MPa (常压满水静压试验，液柱净重 {:.0} kg)",
                    scene.summary.hydro_test_weight_kg
                )
            } else if !sig_a_ok {
                "TBD（A腔主材温度/牌号未完成许用应力比核定）".to_string()
            } else {
                format!(
                    "{:.3} MPa（含液柱静压 {:.3} MPa）",
                    ra.hydraulic_mpa, ra.liquid_static_head_mpa
                )
            };
            let b_pt_str = match (b_opt, rb_opt) {
                (Some(_), Some(rb)) => {
                    format!("；B 腔(壳程/夹套)水压试验 {:.3} MPa", rb.hydraulic_mpa)
                }
                (Some(pb), None) => format!("；B 腔设计压力 {pb:.3} MPa，试验压力 TBD"),
                (None, _) => String::new(),
            };
            format!(
                "A 腔设计压力 {:.3} MPa → 液压试验压力 {a_pt_str}{b_pt_str}；真实工作压力 {}，充水试压总重 {:.0} kg；双表校验保压 ≥30 min",
                p_a,
                doc.meta
                    .working_pressure_mpa()
                    .map_or_else(|| "TBD".to_string(), |p| format!("{p:.3} MPa")),
                scene.summary.hydro_test_weight_kg
            )
        };

        if has_floating_head {
            push_step(
                "浮头换热器抽芯检验与专用试压环装配试压",
                "换热器车间/试压站",
                QcPointLevel::HoldPoint,
                "GB/T 151-2014 《热交换器》",
                "装配浮头专用试验环压紧小管板后先试压壳程，检漏合格后松开试压环完成管束抽芯全检、清理再复位装配外头盖并试压管程".to_string(),
            );
        }

        push_step(
            "耐压试验（分腔水压/耐压试验）",
            "试压站",
            QcPointLevel::HoldPoint,
            "TSG 21-2016 《固定式压力容器安全技术监察规程》 / GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》",
            pressure_test_desc,
        );

        if let Some(leak_spec) = doc
            .meta
            .leak_test()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("NONE") && *s != "无")
        {
            push_step(
                "致密性及泄漏试验 (气密/检漏)",
                "试压站/检验部",
                QcPointLevel::HoldPoint,
                "TSG 21-2016 《固定式压力容器安全技术监察规程》 / NB/T 47013.8-2012 《承压设备无损检测 第8部分：泄漏检测》",
                format!(
                    "耐压试验合格后执行技术特性表指定泄漏试验：{leak_spec}；检查法兰密封面、管头与焊缝无任何气泡渗漏"
                ),
            );
        }

        if has_lining {
            let lining_req = if is_glass_flake {
                format!(
                    "内壁喷砂至 Sa2.5 级，涂覆 {} {:.1}mm（净面积 {:.2} m² / 备料毛面积 {:.2} m²）；【工艺红线】玻璃鳞片严禁开设通气检漏孔、免负压试验；电火花检测 {:.1}kV 无击穿",
                    doc.lining.kind.label(),
                    doc.lining.thickness_mm,
                    lining_net_area_m2,
                    lining_gross_area_m2,
                    doc.lining.spark_test_kv
                )
            } else {
                let vent_note = if doc.lining.vent_hole {
                    "；按图开设 Φ6 通气/检漏孔并复验畅通"
                } else {
                    ""
                };
                format!(
                    "内壁喷砂除锈至 Sa2.5 级，施工 {} {:.1}mm（与报价同源净面积 {:.2} m² / 工艺毛面积 {:.2} m²，损耗系数 {:.2}）；翻边法兰配置加长螺栓{vent_note}，完成 {:.1}kV 高压电火花全检",
                    doc.lining.kind.label(),
                    doc.lining.thickness_mm,
                    lining_net_area_m2,
                    lining_gross_area_m2,
                    lining_summary.wastage_factor,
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

        let insulation_mat = doc
            .meta
            .insulation_material()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("NONE") && *s != "无");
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
                    "外表面积 {:.2} m²，喷砂至 Sa2.5 级后涂装防锈底漆 + 面漆，测干膜厚度",
                    scene.summary.total_outer_area_m2
                ),
            );
        }

        if let Some(insul) = insulation_mat {
            let thk_str = doc
                .meta
                .insulation_thickness_mm()
                .map_or_else(|| "按图厚度".to_string(), |t| format!("{t:.0} mm"));
            push_step(
                "外保温材料敷设与外护层施工",
                "保温施工班组",
                QcPointLevel::ReviewPoint,
                "GB/T 8175-2008 《设备及管道绝热设计导则》 / HG/T 20679-2014 《化工设备、管道外防腐设计规范》",
                format!(
                    "按外防锈漆验收合格后包敷「{insul}」保温层（厚度 {thk_str}，外表面积 {:.2} m²），外包镀锌铁皮/铝板护壳并严密接缝防潮",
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

    #[test]
    fn capp_jacketed_b_chamber_uses_1_25x_and_stays_independent() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        set_classification_inputs(&mut doc);
        // A 腔常压且未知材料，B 腔(夹套)为 Q345R 0.4 MPa / 20℃，不应被 A 腔吞掉且系数应为 1.25 -> 0.500 MPa
        doc.meta.design_pressure_a_mpa = 0.0;
        doc.meta.design_pressure_b_mpa = 0.4;
        doc.meta.design_temp_b_c = 20.0;
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(mc) = ap
                .main_chain
                .iter_mut()
                .find(|m| !matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
        {
            mc.material = "Q345R".to_string();
        }
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        let test_step = card
            .steps
            .iter()
            .find(|s| s.operation_name.contains("耐压试验"))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺少耐压试验工序".to_string()))?;
        assert!(
            test_step
                .key_requirements
                .contains("0.000 MPa (常压满水静压试验")
        );
        assert!(
            test_step.key_requirements.contains("0.500 MPa"),
            "常规带夹套 B 腔应按 1.25× 得 0.500 MPa 而非 1.5×，实际: {}",
            test_step.key_requirements
        );
        Ok(())
    }
}
