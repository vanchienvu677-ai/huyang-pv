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
use pv_calc::{MediumPhase, Tsg21Classifier, infer_medium_hazard_group};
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
    /// 是否需要焊后热处理（PWHT）
    pub requires_pwht: bool,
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
        let tsg21 = Tsg21Classifier::classify_document(
            doc,
            doc.meta.design_pressure_a_mpa,
            infer_medium_hazard_group(doc),
            MediumPhase::GasOrLiquefiedGas,
        );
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
            format!(
                "A/B 类焊缝拍片 {} 张（比例 {:.0}%），接管与角焊缝表面检测 {:.2} m",
                ndt.rt_film_count, ndt.rt_ratio_pct, ndt.pt_mt_length_m
            ),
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
                    "{reason}（炉重约 {:.0} kg），严格记录升温/保温/降温曲线并存档",
                    scene.summary.dry_weight_kg
                ),
            );
        }

        push_step(
            "耐压试验（水压/气密性试验）",
            "试压站",
            QcPointLevel::HoldPoint,
            "TSG 21-2016 《固定式压力容器安全技术监察规程》 / GB/T 150.4-2024 《压力容器 第4部分：制造、检验和验收》",
            format!(
                "设计压力 {:.3} MPa，充水试压总重 {:.0} kg；双表校验保压 ≥30 min 无渗漏无异常变形",
                doc.meta.design_pressure_a_mpa, scene.summary.hydro_test_weight_kg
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
            if card.requires_pwht {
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

    /// 渲染为 A4 横向可打印工程交付 HTML（浏览器直接 `Cmd+P` / `Ctrl+P` → 另存为 PDF，零外部依赖）
    ///
    /// 含厂内质控点（H 停工待检 / W 现场见证 / R 记录审查）彩色徽章、车间检验员签字/日期栏与四级工艺签审栏。
    #[must_use]
    pub fn to_printable_html(card: &CappProcessCard, company_name: &str) -> String {
        let company = if company_name.trim().is_empty() {
            "PVStudio"
        } else {
            company_name.trim()
        };
        let hold_count = card
            .steps
            .iter()
            .filter(|s| s.qc_point == QcPointLevel::HoldPoint)
            .count();
        let witness_count = card
            .steps
            .iter()
            .filter(|s| s.qc_point == QcPointLevel::WitnessPoint)
            .count();
        let review_count = card
            .steps
            .iter()
            .filter(|s| s.qc_point == QcPointLevel::ReviewPoint)
            .count();

        let mut out = String::with_capacity(8192);
        let _ = writeln!(
            out,
            "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"UTF-8\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'\">\n\
             <title>CAPP制造工艺过程卡 - {}</title>\n<style>",
            html_escape(&card.equipment_tag)
        );
        out.push_str(
            "@page { size: A4 landscape; margin: 12mm 11mm; }\n\
             body { font-family: \"PingFang SC\",\"Microsoft YaHei\",\"SimSun\",sans-serif; color: #1a222d; font-size: 9pt; line-height: 1.45; margin: 0; padding: 14px 18px; background: #fff; }\n\
             .no-print { display: flex; justify-content: space-between; align-items: center; background: #f0f5fb; border: 1px solid #c9d8eb; border-radius: 5px; padding: 8px 12px; margin-bottom: 12px; }\n\
             .no-print button { background: #1e62b5; color: #fff; border: none; border-radius: 4px; padding: 6px 14px; font-size: 12px; cursor: pointer; font-weight: 600; }\n\
             .no-print button:hover { background: #174e92; }\n\
             .doc-header { border-bottom: 2px solid #1e4b85; padding-bottom: 6px; margin-bottom: 8px; display: flex; justify-content: space-between; align-items: flex-end; }\n\
             .doc-company { font-size: 11pt; font-weight: 700; color: #1e4b85; }\n\
             .doc-title { font-size: 15pt; font-weight: 700; letter-spacing: 1px; color: #122136; margin-top: 2px; }\n\
             .doc-meta { text-align: right; font-size: 8.5pt; color: #3a4a5e; }\n\
             .summary-strip { display: flex; flex-wrap: wrap; gap: 14px; background: #f7f9fc; border: 1px solid #d5dfec; border-radius: 4px; padding: 6px 10px; margin-bottom: 8px; font-size: 8.5pt; }\n\
             .summary-strip b { color: #163d6e; }\n\
             table { width: 100%; border-collapse: collapse; margin-bottom: 10px; }\n\
             th, td { border: 1px solid #8fa3bc; padding: 4px 6px; vertical-align: middle; }\n\
             thead th { background: #e8f0fa; color: #13345c; font-weight: 700; text-align: center; font-size: 8.5pt; }\n\
             tbody tr:nth-child(even) { background: #fafcff; }\n\
             .col-seq { width: 42px; text-align: center; font-weight: 700; }\n\
             .col-op { width: 138px; font-weight: 600; color: #152b46; }\n\
             .col-ws { width: 96px; text-align: center; }\n\
             .col-qc { width: 52px; text-align: center; }\n\
             .col-std { width: 225px; font-size: 8pt; color: #2b3e54; }\n\
             .col-req { font-size: 8.5pt; }\n\
             .col-sign { width: 112px; text-align: center; color: #8c99a8; font-size: 8pt; }\n\
             .qc-badge { display: inline-block; min-width: 22px; padding: 1px 6px; border-radius: 3px; font-weight: 700; font-size: 8.5pt; color: #fff; }\n\
             .qc-h { background: #c82828; }\n\
             .qc-w { background: #c46d0a; }\n\
             .qc-r { background: #126b8c; }\n\
             .legend-note { font-size: 8pt; color: #4a5a6e; margin-bottom: 8px; }\n\
             .sign-table td { height: 24px; text-align: center; font-size: 8.5pt; }\n\
             .sign-label { background: #f2f6fb; font-weight: 700; color: #1c3d66; width: 10%; }\n\
             .sign-val { width: 15%; }\n\
             @media print { .no-print { display: none; } body { padding: 0; } thead { display: table-header-group; } tr { page-break-inside: avoid; } }\n",
        );
        out.push_str("</style>\n</head>\n<body>\n");
        out.push_str(
            "<div class=\"no-print\">\n  <span>A4 横向工程交付打印视图 · 请使用浏览器打印并选择「另存为 PDF」（勾选背景图形以保留质控点色标）</span>\n  <button onclick=\"window.print()\">打印 / 另存为 PDF</button>\n</div>\n",
        );
        let _ = writeln!(
            out,
            "<div class=\"doc-header\">\n  <div>\n    <div class=\"doc-company\">{}</div>\n    <div class=\"doc-title\">压力容器制造工艺过程卡（CAPP）</div>\n  </div>\n  <div class=\"doc-meta\">\n    <div><b>设备位号：</b>{} &nbsp;|&nbsp; <b>设备名称：</b>{}</div>\n    <div><b>设计规范：</b>{}</div>\n  </div>\n</div>",
            html_escape(company),
            html_escape(&card.equipment_tag),
            html_escape(&card.equipment_name),
            html_escape(&card.design_code),
        );
        let _ = writeln!(
            out,
            "<div class=\"summary-strip\">\n  <span><b>工序总数：</b>{} 道</span>\n  <span><b>整机焊缝总长：</b>{:.2} m</span>\n  <span><b>焊后热处理 (PWHT)：</b>{}</span>\n  <span><b>特种防腐内衬：</b>{}</span>\n  <span><b>质控点统计：</b><span class=\"qc-badge qc-h\">H</span> {} 项 &nbsp;<span class=\"qc-badge qc-w\">W</span> {} 项 &nbsp;<span class=\"qc-badge qc-r\">R</span> {} 项</span>\n</div>",
            card.steps.len(),
            card.total_weld_length_m,
            if card.requires_pwht {
                "需要（整机炉内消应力）"
            } else {
                "免除"
            },
            if card.has_special_lining {
                "有（执行特种防腐内衬规范）"
            } else {
                "无"
            },
            hold_count,
            witness_count,
            review_count,
        );

        out.push_str(
            "<table>\n<thead>\n<tr>\n  <th class=\"col-seq\">工序号</th>\n  <th class=\"col-op\">工序名称</th>\n  <th class=\"col-ws\">承制车间</th>\n  <th class=\"col-qc\">质控点</th>\n  <th class=\"col-std\">依据标准（含年号全称）</th>\n  <th class=\"col-req\">工艺参数与检验要点</th>\n  <th class=\"col-sign\">检验员签字 / 日期</th>\n</tr>\n</thead>\n<tbody>\n",
        );
        for s in &card.steps {
            let qc_cls = match s.qc_point {
                QcPointLevel::HoldPoint => "qc-h",
                QcPointLevel::WitnessPoint => "qc-w",
                QcPointLevel::ReviewPoint => "qc-r",
            };
            let _ = writeln!(
                out,
                "<tr>\n  <td class=\"col-seq\">{:02}</td>\n  <td class=\"col-op\">{}</td>\n  <td class=\"col-ws\">{}</td>\n  <td class=\"col-qc\"><span class=\"qc-badge {}\">{}</span></td>\n  <td class=\"col-std\">{}</td>\n  <td class=\"col-req\">{}</td>\n  <td class=\"col-sign\"></td>\n</tr>",
                s.step_no,
                html_escape(&s.operation_name),
                html_escape(&s.workshop),
                qc_cls,
                s.qc_point.code(),
                html_escape(&s.standard_ref),
                html_escape(&s.key_requirements),
            );
        }
        out.push_str("</tbody>\n</table>\n");
        out.push_str(
            "<div class=\"legend-note\">注：质控点说明 — <b>H（停工待检点）</b>必须经检验员及监检代表确认签字后方可转入下道工序；<b>W（现场见证点）</b>须提前通知质检人员现场见证；<b>R（记录审查点）</b>查验工序流转记录与报告。</div>\n",
        );
        out.push_str(
            "<table class=\"sign-table\">\n<tr>\n  <td class=\"sign-label\">工艺编制</td><td class=\"sign-val\"></td>\n  <td class=\"sign-label\">工艺校核</td><td class=\"sign-val\"></td>\n  <td class=\"sign-label\">质保审核</td><td class=\"sign-val\"></td>\n  <td class=\"sign-label\">批准</td><td class=\"sign-val\"></td>\n</tr>\n</table>\n</body>\n</html>\n",
        );
        out
    }
}

fn html_escape(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::{LiningKind, presets};

    #[test]
    fn capp_includes_lining_step_and_glass_flake_redline() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.lining.kind = LiningKind::GlassFlake;
        doc.lining.vent_hole = false;
        let scene = evaluate_document(&doc);
        let card = CappEngine::generate(&doc, &scene, &PricingProfile::default())?;
        assert!(card.has_special_lining);
        assert!(card.steps.len() >= 9);
        let md = CappEngine::to_markdown(&card);
        assert!(md.contains("玻璃鳞片严禁开设通气检漏孔"));
        let html = CappEngine::to_printable_html(&card, "示例制造单位");
        assert!(html.contains("@page"));
        assert!(html.contains("工艺编制"));
        assert!(html.contains("玻璃鳞片严禁开设通气检漏孔"));
        // P1-S5：CAPP 打印 HTML 必须携带 CSP meta（禁外链资源，仅放行内联脚本/样式）
        assert!(
            html.contains(r#"<meta http-equiv="Content-Security-Policy""#),
            "CAPP HTML 缺少 CSP meta"
        );
        Ok(())
    }

    #[test]
    fn capp_includes_tubesheet_step_for_3e128() -> Result<(), FabQuoteError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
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
}
