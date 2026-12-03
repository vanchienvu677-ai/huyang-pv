//! 规则驱动 CAPP 制造工艺过程卡 & GB/T 150 强度校核与设计计算书业务弹窗

use super::{CappWeldsCache, ProjectDialog, ProjectDialogFrameState};
use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    CappEngine, ChamberPlotPoint, IssueSeverity, MediumHazardGroup, QuoteEngine,
    StrengthReportEngine, Tsg21ClassificationResult, VesselCategory, WeldClass,
};
use pv_model::policy::csv_escape;
use pv_ui_kit::theme;
use std::fmt::Write as _;
use std::sync::Arc;

/// 生成强度校核 TSG 21 摘要卡副标题；划类未定（TBD）时严禁按「免监检」渲染
fn strength_tsg21_sub_label(tsg21: &Tsg21ClassificationResult) -> String {
    if tsg21.classification_tbd {
        format!("{} · 待补划类参数后判定", tsg21.min_license_level)
    } else {
        format!(
            "{} · {}",
            tsg21.min_license_level,
            if tsg21.requires_gov_inspection {
                "需法定监检"
            } else {
                "免监检"
            }
        )
    }
}

/// 生成强度校核推荐无损检测比例 KPI 数值文案；划类未定（TBD）时输出 TBD 而非 `0% RT/UT`
fn strength_ndt_value_label(tsg21: &Tsg21ClassificationResult) -> String {
    if tsg21.classification_tbd {
        "TBD".to_string()
    } else {
        format!("{:.0}% RT/UT", tsg21.recommended_ndt_ratio_pct)
    }
}

/// 判断压力腔是否在 TSG 21 图表中跳过打点，并返回对应提示文案
fn tsg21_chart_skip_label(ch: &ChamberPlotPoint) -> Option<String> {
    if ch.category == VesselCategory::Invalid {
        Some(format!(
            "{}: 划类 TBD，不入图 (p={:.2} MPa, V={:.3} m³)",
            ch.chamber_name, ch.design_pressure_mpa, ch.volume_m3
        ))
    } else if ch.design_pressure_mpa < 0.1 || ch.volume_m3 < 0.03 {
        Some(format!(
            "{}: 常压/微容积不入图 (p={:.2} MPa, V={:.3} m³)",
            ch.chamber_name, ch.design_pressure_mpa, ch.volume_m3
        ))
    } else {
        None
    }
}

/// 顶部 KPI 摘要卡片样式与文案
struct KpiCard<'a> {
    title: &'a str,
    value: &'a str,
    sub: &'a str,
    fill: Color32,
    stroke: Color32,
    value_color: Color32,
}

fn render_kpi_card(ui: &mut egui::Ui, card: &KpiCard<'_>) {
    Frame::new()
        .fill(card.fill)
        .stroke(Stroke::new(1.0, card.stroke))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(card.title)
                    .size(10.5)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(card.value)
                    .size(14.5)
                    .strong()
                    .color(card.value_color),
            );
            ui.add_space(1.0);
            ui.label(RichText::new(card.sub).size(10.0).color(theme::TEXT_MUTED));
        });
}

pub(super) fn try_show_capp_strength(
    dlg: &mut ProjectDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    frame: &mut ProjectDialogFrameState,
) -> bool {
    let keep_open = &mut frame.keep_open;
    let close_clicked = &mut frame.close_clicked;
    let open_formula_report = &mut frame.open_formula_report;

    match dlg {
        ProjectDialog::CappAndWelds { cache } => {
            #[derive(Clone, Copy)]
            enum CappBtn {
                None,
                Close,
                ExportMd,
                ExportCsv,
            }
            let has_data = std::cell::Cell::new(false);
            let footer_btn = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_capp_str_1",
                "CAPP 制造工艺过程卡与焊缝分类汇总",
                [880.0, 560.0],
                keep_open,
                |ui| {
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.tab_uid != tab.tab_uid || c.scene_revision != tab.scene.revision
                        });
                        if need_rebuild {
                            let data = (|| {
                                let card = CappEngine::generate(
                                    &tab.doc,
                                    &tab.scene,
                                    &tab.pricing_profile,
                                )
                                .ok()?;
                                let rep = tab.quote_cache.clone().or_else(|| {
                                    QuoteEngine::evaluate(
                                        &tab.doc,
                                        &tab.scene,
                                        &tab.pricing_profile,
                                    )
                                    .ok()
                                    .map(Arc::new)
                                })?;
                                Some((Arc::new(card), rep))
                            })();
                            *cache = Some(Box::new(CappWeldsCache {
                                tab_uid: tab.tab_uid,
                                scene_revision: tab.scene.revision,
                                data,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some((card, rep)) = cache.as_ref().and_then(|c| c.data.as_ref()) {
                        has_data.set(true);
                        let (mut a, mut b, mut c, mut d, mut e, mut tube) =
                            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                        for s in &rep.welds.seams {
                            let m = s.length_mm / 1000.0;
                            match s.weld_class {
                                WeldClass::ClassA => a += m,
                                WeldClass::ClassB => b += m,
                                WeldClass::ClassC => c += m,
                                WeldClass::ClassD => d += m,
                                WeldClass::ClassE => e += m,
                                WeldClass::TubeToTubesheet => tube += m,
                            }
                        }
                        let h_cnt = card
                            .steps
                            .iter()
                            .filter(|s| s.qc_point.code() == "H")
                            .count();
                        let w_cnt = card
                            .steps
                            .iter()
                            .filter(|s| s.qc_point.code() == "W")
                            .count();

                        ui.columns(4, |cols| {
                            render_kpi_card(
                                &mut cols[0],
                                &KpiCard {
                                    title: "制造工艺路线",
                                    value: &format!("{} 道工序", card.steps.len()),
                                    sub: &format!(
                                        "{} · {}",
                                        card.equipment_tag, card.equipment_name
                                    ),
                                    fill: Color32::from_rgb(239, 246, 255),
                                    stroke: Color32::from_rgb(147, 197, 253),
                                    value_color: Color32::from_rgb(29, 78, 216),
                                },
                            );
                            render_kpi_card(
                                &mut cols[1],
                                &KpiCard {
                                    title: "整机焊缝总长",
                                    value: &format!("{:.2} m", card.total_weld_length_m),
                                    sub: &format!("A:{a:.1} B:{b:.1} C:{c:.1} D:{d:.1} m"),
                                    fill: theme::SURFACE_TOP,
                                    stroke: theme::BORDER_LIGHT,
                                    value_color: theme::TEXT_PRIMARY,
                                },
                            );
                            render_kpi_card(
                                &mut cols[2],
                                &KpiCard {
                                    title: "质量控制点 (H / W)",
                                    value: &format!("H:{h_cnt} · W:{w_cnt}"),
                                    sub: "H 停工待检点 · W 现场见证点",
                                    fill: if h_cnt > 0 {
                                        Color32::from_rgb(255, 251, 235)
                                    } else {
                                        theme::SURFACE_TOP
                                    },
                                    stroke: if h_cnt > 0 {
                                        Color32::from_rgb(245, 158, 11)
                                    } else {
                                        theme::BORDER_LIGHT
                                    },
                                    value_color: if h_cnt > 0 {
                                        Color32::from_rgb(180, 83, 9)
                                    } else {
                                        theme::TEXT_PRIMARY
                                    },
                                },
                            );
                            render_kpi_card(
                                &mut cols[3],
                                &KpiCard {
                                    title: "焊后热处理 (PWHT)",
                                    value: if card.requires_pwht {
                                        "需要 PWHT"
                                    } else {
                                        "免除 PWHT"
                                    },
                                    sub: &format!("E类:{e:.1}m · 管头:{tube:.1}m"),
                                    fill: if card.requires_pwht {
                                        Color32::from_rgb(254, 242, 242)
                                    } else {
                                        Color32::from_rgb(240, 253, 244)
                                    },
                                    stroke: if card.requires_pwht {
                                        Color32::from_rgb(248, 113, 113)
                                    } else {
                                        Color32::from_rgb(134, 239, 172)
                                    },
                                    value_color: if card.requires_pwht {
                                        Color32::from_rgb(185, 28, 28)
                                    } else {
                                        Color32::from_rgb(21, 128, 61)
                                    },
                                },
                            );
                        });

                        ui.add_space(6.0);
                        ui.separator();
                        // 外层 cad_modal_dialog 已提供纵向滚动，内层仅保留横向滚动，避免双纵向滚动条
                        ScrollArea::horizontal()
                            .id_salt("capp_steps_hscroll")
                            .show(ui, |ui| {
                                Grid::new("capp_steps_grid")
                                    .striped(true)
                                    .num_columns(6)
                                    .spacing([10.0, 5.0])
                                    .show(ui, |ui| {
                                        for h in [
                                            "工序号",
                                            "工序名称",
                                            "承制车间",
                                            "质控点",
                                            "依据标准",
                                            "工艺参数与检验要点",
                                        ] {
                                            ui.label(RichText::new(h).strong());
                                        }
                                        ui.end_row();
                                        for step in &card.steps {
                                            ui.label(format!("{:02}", step.step_no));
                                            ui.label(RichText::new(&step.operation_name).strong());
                                            ui.label(&step.workshop);
                                            let qc_col = match step.qc_point.code() {
                                                "H" => Color32::from_rgb(206, 42, 42),
                                                "W" => Color32::from_rgb(212, 128, 22),
                                                _ => theme::ACCENT_DARK,
                                            };
                                            ui.label(
                                                RichText::new(step.qc_point.code())
                                                    .strong()
                                                    .color(qc_col),
                                            );
                                            ui.label(&step.standard_ref);
                                            ui.label(&step.key_requirements);
                                            ui.end_row();
                                        }
                                    });
                            });
                    }
                },
                |ui| {
                    let mut picked = CappBtn::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("关闭").clicked() {
                            picked = CappBtn::Close;
                        }
                        if has_data.get() {
                            if ui.button("导出 Markdown").clicked() {
                                picked = CappBtn::ExportMd;
                            }
                            if ui.button("导出 CSV").clicked() {
                                picked = CappBtn::ExportCsv;
                            }
                        }
                    });
                    picked
                },
            );
            match footer_btn.unwrap_or(CappBtn::None) {
                CappBtn::Close => *close_clicked = true,
                CappBtn::ExportMd => {
                    if let Some((card, _)) = cache.as_ref().and_then(|c| c.data.as_ref()).cloned() {
                        let path = app.export_file_path(&format!("{}_CAPP.md", card.equipment_tag));
                        let md = CappEngine::to_markdown(card.as_ref());
                        app.request_export_text_file("CAPP 工艺过程卡 (Markdown)", path, md);
                    }
                }
                CappBtn::ExportCsv => {
                    if let Some((card, _)) = cache.as_ref().and_then(|c| c.data.as_ref()).cloned() {
                        let path =
                            app.export_file_path(&format!("{}_CAPP.csv", card.equipment_tag));
                        let mut csv =
                            String::from("工序号,工序名称,承制车间,质控点,依据标准,工艺要点\n");
                        for s in &card.steps {
                            let _ = writeln!(
                                csv,
                                "{},{},{},{},{},{}",
                                s.step_no,
                                csv_escape(&s.operation_name),
                                csv_escape(&s.workshop),
                                csv_escape(s.qc_point.code()),
                                csv_escape(&s.standard_ref),
                                csv_escape(&s.key_requirements)
                            );
                        }
                        app.request_export_text_file("CAPP 工艺过程卡 (CSV)", path, csv);
                    }
                }
                CappBtn::None => {}
            }
        }
        ProjectDialog::StrengthCalc {
            hazard_group,
            check_full_vacuum,
            cache,
        } => {
            #[derive(Clone, Copy)]
            enum StrBtn {
                None,
                Close,
                ExportMd,
                ExportCsv,
                OpenFormula,
            }
            let has_rep = std::cell::Cell::new(false);
            let footer_btn = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_capp_str_2",
                "GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书",
                [920.0, 600.0],
                keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("TSG 21-2016 介质分组:").size(11.5).strong());
                        ui.radio_value(
                            hazard_group,
                            MediumHazardGroup::Group2General,
                            "第二组（一般介质，图 A-2）",
                        );
                        ui.radio_value(
                            hazard_group,
                            MediumHazardGroup::Group1ToxicOrExplosive,
                            "第一组（极度/高度危害或易爆，图 A-1）",
                        );
                        ui.separator();
                        ui.checkbox(check_full_vacuum, "附加全负压 (-0.1 MPa) 外压稳定性校核");
                    });
                    ui.separator();

                    if let Some(tab) = app.engine.current() {
                        let desired_strength_key = (
                            tab.tab_uid,
                            tab.scene.revision,
                            *hazard_group,
                            *check_full_vacuum,
                        );
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.tab_uid != tab.tab_uid
                                || c.scene_revision != tab.scene.revision
                                || c.hazard_group != *hazard_group
                                || c.check_full_vacuum != *check_full_vacuum
                        });
                        if need_rebuild {
                            let is_cancelled =
                                app.io.cancelled_strength_key == Some(desired_strength_key);
                            if is_cancelled {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("已取消当前 GB/T 150 强度校核任务")
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    if ui.small_button("重新校核").clicked() {
                                        app.io.cancelled_strength_key = None;
                                    }
                                });
                            } else {
                                let already_running = app.io.pending_strength_key
                                    == Some(desired_strength_key)
                                    && app.io.bg_pipeline.active_job_revision(
                                        crate::background_tasks::TaskKind::StrengthRecalc,
                                    ) == Some((tab.tab_uid, tab.scene.revision));
                                if !already_running {
                                    app.io.pending_strength_key = Some(desired_strength_key);
                                    let doc_clone = tab.doc.clone();
                                    let uid = tab.tab_uid;
                                    let rev = tab.scene.revision;
                                    let haz = *hazard_group;
                                    let vac = *check_full_vacuum;
                                    app.io.bg_pipeline.spawn_job_with_payload(
                                        crate::background_tasks::TaskKind::StrengthRecalc,
                                        uid,
                                        rev,
                                        "GB/T 150 强度校核".to_string(),
                                        Box::new(move |token, progress| {
                                            if token.is_cancelled() {
                                                return Err("强度重算已取消".to_string());
                                            }
                                            progress.set_pct(25);
                                            let rep = Arc::new(StrengthReportEngine::evaluate(
                                                &doc_clone, haz, vac,
                                            ));
                                            if token.is_cancelled() {
                                                return Err("强度重算已取消".to_string());
                                            }
                                            progress.set_pct(100);
                                            Ok((
                                                "GB/T 150 整机强度校核完成".to_string(),
                                                Box::new(
                                                    crate::background_tasks::AsyncStrengthPayload {
                                                        tab_uid: uid,
                                                        scene_revision: rev,
                                                        hazard_group: haz,
                                                        check_full_vacuum: vac,
                                                        report: rep,
                                                    },
                                                ),
                                            ))
                                        }),
                                    );
                                }
                                if cache.is_none() {
                                    ui.label(
                                        RichText::new(
                                            "⏳ 正在后台线程执行 GB/T 150 逐件强度与稳定性校核…",
                                        )
                                        .size(12.0)
                                        .color(theme::ACCENT_DARK),
                                    );
                                }
                            }
                        } else {
                            app.io.cancelled_strength_key = None;
                        }
                        if let Some(rep) = cache.as_ref().map(|c| &c.report) {
                            has_rep.set(true);
                            let unchecked_n = rep.unchecked_components.len();
                            let passed_comp_n = rep.components.iter().filter(|c| c.passed).count();
                            let total_comp_n = rep.components.len();
                            let noz_pass_n = rep.nozzle_checks.iter().filter(|n| n.passed).count();
                            let noz_total_n = rep.nozzle_checks.len();
                            let (verdict_txt, verdict_fill, verdict_stroke, verdict_col) =
                                if !rep.all_passed {
                                    (
                                        "存在不合格项",
                                        Color32::from_rgb(254, 242, 242),
                                        Color32::from_rgb(248, 113, 113),
                                        Color32::from_rgb(185, 28, 28),
                                    )
                                } else if unchecked_n > 0 {
                                    (
                                        "部分元件未校核",
                                        Color32::from_rgb(255, 251, 235),
                                        Color32::from_rgb(245, 158, 11),
                                        Color32::from_rgb(180, 83, 9),
                                    )
                                } else {
                                    (
                                        "整机全部合格",
                                        Color32::from_rgb(240, 253, 244),
                                        Color32::from_rgb(134, 239, 172),
                                        Color32::from_rgb(21, 128, 61),
                                    )
                                };
                            let verdict_sub = if unchecked_n > 0 {
                                format!(
                                    "已校核 {passed_comp_n}/{total_comp_n} 项 · 未校核 {unchecked_n} 项"
                                )
                            } else {
                                format!("受压元件 {passed_comp_n}/{total_comp_n} 项通过")
                            };
                            let noz_val = if noz_total_n == 0 {
                                "无开孔校核".to_string()
                            } else {
                                format!("{noz_pass_n}/{noz_total_n} 通过")
                            };
                            let noz_ok = noz_pass_n == noz_total_n;

                            ui.columns(4, |cols| {
                                render_kpi_card(
                                    &mut cols[0],
                                    &KpiCard {
                                        title: "整机强度校核结论",
                                        value: verdict_txt,
                                        sub: &verdict_sub,
                                        fill: verdict_fill,
                                        stroke: verdict_stroke,
                                        value_color: verdict_col,
                                    },
                                );
                                render_kpi_card(
                                    &mut cols[1],
                                    &KpiCard {
                                        title: "TSG 21 容器划类",
                                        value: &rep.tsg21.category_name,
                                        sub: &strength_tsg21_sub_label(&rep.tsg21),
                                        fill: Color32::from_rgb(239, 246, 255),
                                        stroke: Color32::from_rgb(147, 197, 253),
                                        value_color: Color32::from_rgb(29, 78, 216),
                                    },
                                );
                                render_kpi_card(
                                    &mut cols[2],
                                    &KpiCard {
                                        title: "推荐无损检测 (NDT)",
                                        value: &strength_ndt_value_label(&rep.tsg21),
                                        sub: &format!(
                                            "{} · {}",
                                            rep.equipment_tag, rep.design_code
                                        ),
                                        fill: theme::SURFACE_TOP,
                                        stroke: theme::BORDER_LIGHT,
                                        value_color: theme::TEXT_PRIMARY,
                                    },
                                );
                                render_kpi_card(
                                    &mut cols[3],
                                    &KpiCard {
                                        title: "开孔补强 / 门禁告警",
                                        value: &noz_val,
                                        sub: &format!(
                                            "门禁告警 {} 项",
                                            rep.validation_issues.len()
                                        ),
                                        fill: if noz_ok && rep.validation_issues.is_empty() {
                                            theme::SURFACE_TOP
                                        } else {
                                            Color32::from_rgb(255, 251, 235)
                                        },
                                        stroke: if noz_ok && rep.validation_issues.is_empty() {
                                            theme::BORDER_LIGHT
                                        } else {
                                            Color32::from_rgb(245, 158, 11)
                                        },
                                        value_color: if !noz_ok {
                                            Color32::from_rgb(185, 28, 28)
                                        } else if !rep.validation_issues.is_empty() {
                                            Color32::from_rgb(180, 83, 9)
                                        } else {
                                            Color32::from_rgb(21, 128, 61)
                                        },
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            if !rep.unchecked_components.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ 未纳入强度校核（须另行按 SW6 校核）：{}",
                                        rep.unchecked_components.join("；")
                                    ))
                                    .size(11.0)
                                    .color(Color32::from_rgb(186, 102, 16)),
                                );
                            }
                            let test_desc = if rep.design_pressure_mpa <= 0.0 {
                                "试验要求 (NB/T 47003.1-2022): 盛水试漏".to_string()
                            } else {
                                format!(
                                    "耐压试验 (GB/T 150.1-2024): {}",
                                    rep.pressure_test.describe()
                                )
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{} ({}) | {test_desc}",
                                    rep.equipment_tag, rep.equipment_name
                                ))
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                            if let Some(vac) = &rep.vacuum_check {
                                // 审核 P0-3：图算法未接入前不用绿色"合格"标示弹性初算通过，以中性橙提示
                                let vcol = match (vac.normative_check, vac.is_stable) {
                                    (Some(true), true) => Color32::from_rgb(16, 132, 58),
                                    (_, false) => Color32::from_rgb(206, 42, 42),
                                    (_, true) => Color32::from_rgb(138, 83, 0),
                                };
                                ui.label(RichText::new(&vac.recommendation).size(11.0).color(vcol));
                            }
                            if let Some(tw) = &rep.tower_wind {
                                // 审核 A4：近似公式阶段判定为 None（未校核）——用中性橙色而非红/绿
                                let (tw_col, tw_txt) = match tw.passed {
                                    Some(true) => (Color32::from_rgb(16, 132, 58), "合格"),
                                    Some(false) => (Color32::from_rgb(206, 42, 42), "超限"),
                                    None => (Color32::from_rgb(138, 83, 0), "未校核（须人工复核）"),
                                };
                                ui.label(
                                RichText::new(format!(
                                    "塔器风震 ({}) | {} | Mw={:.1} / Me={:.1} / Mmax={:.1} kN·m | 裙座压应力 {:.1}/{:.1} MPa | 地脚螺栓 {:.1}/{:.1} MPa | {}",
                                    tw.standard,
                                    tw.governing_case,
                                    tw.wind_base_moment_knm,
                                    tw.seismic_base_moment_knm,
                                    tw.governing_moment_knm,
                                    tw.skirt_compressive_stress_mpa,
                                    tw.skirt_allowable_stress_mpa,
                                    tw.anchor_bolt_stress_mpa,
                                    tw.bolt_allowable_stress_mpa,
                                    tw_txt,
                                ))
                                .size(11.0)
                                .strong()
                                .color(tw_col),
                            );
                            }
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "TSG 21-2016 双对数 p-V 划类曲线与工况落点（{}）",
                                    match hazard_group {
                                        MediumHazardGroup::Group1ToxicOrExplosive =>
                                            "图 A-1 第一组介质",
                                        MediumHazardGroup::Group2General => "图 A-2 第二组介质",
                                    }
                                ))
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                draw_tsg21_pv_chart(ui, *hazard_group, &rep.tsg21.chambers);
                            });
                            ui.separator();

                            // 外层已纵向滚动，强度校核表仅保留横向滚动
                            ScrollArea::horizontal()
                                .id_salt("strength_calc_hscroll")
                                .show(ui, |ui| {
                                    Grid::new("strength_calc_grid")
                                        .striped(true)
                                        .num_columns(10)
                                        .spacing([10.0, 4.0])
                                        .show(ui, |ui| {
                                            for h in [
                                                "构件名称",
                                                "类型",
                                                "材料",
                                                "直径(mm)",
                                                "[σ]^t(MPa)",
                                                "计算δ(mm)",
                                                "名义δn(mm)",
                                                "推荐δn(mm)",
                                                "MAWP(MPa)",
                                                "结论",
                                            ] {
                                                ui.label(RichText::new(h).strong());
                                            }
                                            ui.end_row();
                                            for c in &rep.components {
                                                ui.label(RichText::new(&c.name).strong());
                                                ui.label(&c.component_type);
                                                ui.label(&c.material)
                                                    .on_hover_text(&c.material_standard);
                                                ui.label(format!("{:.0}", c.calc_diameter_mm));
                                                ui.label(format!("{:.1}", c.allowable_stress_mpa));
                                                ui.label(format!(
                                                    "{:.2}",
                                                    c.calculated_thickness_mm
                                                ));
                                                ui.label(format!("{:.1}", c.nominal_thickness_mm));
                                                ui.label(format!(
                                                    "{:.0}",
                                                    c.recommended_nominal_mm
                                                ));
                                                ui.label(format!("{:.3}", c.mawp_mpa));
                                                let (lbl, col) = if c.passed {
                                                    ("合格", Color32::from_rgb(16, 132, 58))
                                                } else if c.formula_note.contains("未命中")
                                                    || c.formula_note.contains("不得外推")
                                                    || c.formula_note.contains("超限")
                                                    || c.formula_note.contains("超出")
                                                    || c.formula_note.contains("适用范围")
                                                    || c.formula_note.contains("无解")
                                                {
                                                    ("超限/未校核", Color32::from_rgb(206, 42, 42))
                                                } else {
                                                    ("壁厚不足", Color32::from_rgb(206, 42, 42))
                                                };
                                                ui.label(RichText::new(lbl).strong().color(col))
                                                    .on_hover_text(format!(
                                                        "{}\n{}",
                                                        c.standard_basis, c.formula_note
                                                    ));
                                                ui.end_row();
                                            }
                                        });
                                });

                            if !rep.nozzle_checks.is_empty() {
                                ui.add_space(4.0);
                                egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章，共 {} 处）",
                                    rep.nozzle_checks.len()
                                ))
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                ScrollArea::horizontal()
                                    .id_salt("nozzle_reinf_hscroll")
                                    .show(ui, |ui| {
                                        Grid::new("nozzle_reinf_grid")
                                            .striped(true)
                                            .num_columns(8)
                                            .spacing([10.0, 3.0])
                                            .show(ui, |ui| {
                                                for h in ["管口", "母壳体", "DN", "补强圈", "需补强A(mm²)", "自身有效(mm²)", "总有效(mm²)", "结论"] {
                                                    ui.label(RichText::new(h).strong());
                                                }
                                                ui.end_row();
                                                for n in &rep.nozzle_checks {
                                                    ui.label(RichText::new(&n.nozzle_tag).strong());
                                                    ui.label(&n.parent_name);
                                                    ui.label(format!("DN{:.0}", n.dn_mm));
                                                    ui.label(if n.has_repad { "有" } else { "无" });
                                                    ui.label(format!("{:.1}", n.required_area_mm2));
                                                    ui.label(format!("{:.1}", n.shell_excess_a1_mm2 + n.nozzle_excess_a2_mm2 + n.weld_area_a3_mm2));
                                                    ui.label(format!("{:.1}", n.available_area_mm2));
                                                    let (lbl, col) = if n.passed {
                                                        ("合格", Color32::from_rgb(16, 132, 58))
                                                    } else {
                                                        ("需补强", Color32::from_rgb(206, 42, 42))
                                                    };
                                                    ui.label(RichText::new(lbl).strong().color(col))
                                                        .on_hover_text(format!("{}\n{}", n.standard_basis, n.note));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            });
                            }

                            if !rep.validation_issues.is_empty() {
                                ui.add_space(4.0);
                                egui::CollapsingHeader::new(
                                    RichText::new(format!(
                                        "工程与内衬制造门禁告警（{} 项）",
                                        rep.validation_issues.len()
                                    ))
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::from_rgb(186, 102, 16)),
                                )
                                .default_open(true)
                                .show(ui, |ui| {
                                    for issue in &rep.validation_issues {
                                        let ic = match issue.severity {
                                            IssueSeverity::Error => Color32::from_rgb(206, 42, 42),
                                            IssueSeverity::Warning => {
                                                Color32::from_rgb(186, 102, 16)
                                            }
                                            IssueSeverity::Info => theme::TEXT_SECONDARY,
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "• [{}] {}：{}",
                                                issue.component_tag, issue.title, issue.message
                                            ))
                                            .size(11.0)
                                            .color(ic),
                                        );
                                    }
                                });
                            }
                        }
                    }
                },
                |ui| {
                    let mut picked = StrBtn::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("关闭").clicked() {
                            picked = StrBtn::Close;
                        }
                        if has_rep.get() {
                            if ui.button("导出 Markdown").clicked() {
                                picked = StrBtn::ExportMd;
                            }
                            if ui.button("导出汇总 CSV").clicked() {
                                picked = StrBtn::ExportCsv;
                            }
                            if ui
                                .button("📐 打开公式计算书")
                                .on_hover_text("打开工程符号公式与带单位代入可视化计算书视图")
                                .clicked()
                            {
                                picked = StrBtn::OpenFormula;
                            }
                        }
                    });
                    picked
                },
            );
            match footer_btn.unwrap_or(StrBtn::None) {
                StrBtn::Close => *close_clicked = true,
                StrBtn::ExportMd => {
                    if let Some(rep) = cache.as_ref().map(|c| Arc::clone(&c.report)) {
                        let path = app
                            .export_file_path(&format!("{}_GB150强度计算书.md", rep.equipment_tag));
                        let md = StrengthReportEngine::to_markdown(rep.as_ref());
                        app.request_export_text_file("GB/T 150 强度计算书 (Markdown)", path, md);
                    }
                }
                StrBtn::ExportCsv => {
                    if let Some(rep) = cache.as_ref().map(|c| Arc::clone(&c.report)) {
                        let path = app
                            .export_file_path(&format!("{}_强度校核汇总.csv", rep.equipment_tag));
                        let csv = StrengthReportEngine::to_csv(rep.as_ref());
                        app.request_export_text_file("强度校核汇总 (CSV)", path, csv);
                    }
                }
                StrBtn::OpenFormula => {
                    if let Some(rep) = cache.as_ref().map(|c| Arc::clone(&c.report)) {
                        *open_formula_report =
                            Some(StrengthReportEngine::to_formula_report(rep.as_ref()));
                    }
                }
                StrBtn::None => {}
            }
        }
        _ => return false,
    }
    true
}

/// 绘制 TSG 21-2016 附件 A 图 A-1 / 图 A-2 双对数 p-V 划类曲线与当前工况红十字落点
fn draw_tsg21_pv_chart(
    ui: &mut egui::Ui,
    hazard_group: MediumHazardGroup,
    chambers: &[ChamberPlotPoint],
) {
    let desired = egui::vec2(ui.available_width().clamp(420.0, 860.0), 175.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(
        rect,
        CornerRadius::same(2),
        Color32::from_rgb(249, 252, 255),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    let pad_l = 52.0;
    let pad_r = 18.0;
    let pad_t = 16.0;
    let pad_b = 28.0;
    let plot = egui::Rect::from_min_max(
        egui::pos2(rect.left() + pad_l, rect.top() + pad_t),
        egui::pos2(rect.right() - pad_r, rect.bottom() - pad_b),
    );
    if plot.width() <= 20.0 || plot.height() <= 20.0 {
        return;
    }

    let log_v_min = 0.03_f64.log10();
    let log_v_max = 1000.0_f64.log10();
    let log_p_min = 0.1_f64.log10();
    let log_p_max = 100.0_f64.log10();
    let to_pos = |v: f64, p: f64| -> egui::Pos2 {
        let lv = v.clamp(0.03, 1000.0).log10();
        let lp = p.clamp(0.1, 100.0).log10();
        let tx = ((lv - log_v_min) / (log_v_max - log_v_min)) as f32;
        let ty = ((lp - log_p_min) / (log_p_max - log_p_min)) as f32;
        egui::pos2(
            plot.left() + tx * plot.width(),
            plot.bottom() - ty * plot.height(),
        )
    };

    let grid_stroke = Stroke::new(0.7, Color32::from_rgb(218, 228, 238));
    for &(v, lbl) in &[
        (0.03, "0.03"),
        (0.1, "0.1"),
        (1.0, "1"),
        (10.0, "10"),
        (100.0, "100"),
        (1000.0, "1000"),
    ] {
        let x = to_pos(v, 0.1).x;
        painter.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            grid_stroke,
        );
        painter.text(
            egui::pos2(x, plot.bottom() + 4.0),
            egui::Align2::CENTER_TOP,
            lbl,
            egui::FontId::proportional(9.5),
            theme::TEXT_SECONDARY,
        );
    }
    for &(p, lbl) in &[
        (0.1, "0.1"),
        (1.0, "1.0"),
        (1.6, "1.6"),
        (10.0, "10"),
        (100.0, "100"),
    ] {
        let y = to_pos(0.03, p).y;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            grid_stroke,
        );
        painter.text(
            egui::pos2(plot.left() - 5.0, y),
            egui::Align2::RIGHT_CENTER,
            lbl,
            egui::FontId::proportional(9.5),
            theme::TEXT_SECONDARY,
        );
    }
    painter.rect_stroke(
        plot,
        CornerRadius::ZERO,
        Stroke::new(1.0, theme::TEXT_SECONDARY),
        egui::StrokeKind::Inside,
    );

    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 2.0),
        egui::Align2::CENTER_BOTTOM,
        "几何容积 V (m³，对数坐标)",
        egui::FontId::proportional(10.0),
        theme::TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        "p (MPa)",
        egui::FontId::proportional(10.0),
        theme::TEXT_SECONDARY,
    );

    let bound_stroke = Stroke::new(1.8, theme::ACCENT_BLUE);
    let bound_stroke_hi = Stroke::new(1.8, Color32::from_rgb(196, 86, 22));
    match hazard_group {
        MediumHazardGroup::Group1ToxicOrExplosive => {
            let pts = vec![to_pos(0.03, 1.6), to_pos(0.125, 1.6), to_pos(2.0, 0.1)];
            painter.add(egui::Shape::line(pts, bound_stroke_hi));
            painter.text(
                to_pos(0.22, 0.28),
                egui::Align2::CENTER_CENTER,
                "第 II 类",
                egui::FontId::proportional(11.5),
                theme::ACCENT_DARK,
            );
            painter.text(
                to_pos(18.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "第 III 类 (p≥1.6 或 p·V≥0.2)",
                egui::FontId::proportional(11.5),
                Color32::from_rgb(180, 60, 24),
            );
        }
        MediumHazardGroup::Group2General => {
            let pts_12 = vec![to_pos(0.03, 1.6), to_pos(0.625, 1.6), to_pos(10.0, 0.1)];
            painter.add(egui::Shape::line(pts_12, bound_stroke));
            let pts_23 = vec![
                to_pos(0.03, 10.0),
                to_pos(0.1, 10.0),
                to_pos(0.625, 1.6),
                to_pos(1000.0, 1.6),
            ];
            painter.add(egui::Shape::line(pts_23, bound_stroke_hi));
            painter.text(
                to_pos(0.35, 0.35),
                egui::Align2::CENTER_CENTER,
                "第 I 类",
                egui::FontId::proportional(11.0),
                Color32::from_rgb(16, 132, 58),
            );
            painter.text(
                to_pos(60.0, 0.45),
                egui::Align2::CENTER_CENTER,
                "第 II 类",
                egui::FontId::proportional(11.0),
                theme::ACCENT_DARK,
            );
            painter.text(
                to_pos(30.0, 12.0),
                egui::Align2::CENTER_CENTER,
                "第 III 类",
                egui::FontId::proportional(11.5),
                Color32::from_rgb(180, 60, 24),
            );
        }
    }

    let dot_col = Color32::from_rgb(216, 38, 38);
    let cross_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(216, 38, 38, 135));
    for ch in chambers {
        if let Some(msg) = tsg21_chart_skip_label(ch) {
            painter.text(
                egui::pos2(plot.right() - 6.0, plot.bottom() - 6.0),
                egui::Align2::RIGHT_BOTTOM,
                msg,
                egui::FontId::proportional(10.0),
                theme::TEXT_MUTED,
            );
            continue;
        }
        let pt = to_pos(ch.volume_m3, ch.design_pressure_mpa);
        painter.line_segment(
            [
                egui::pos2(plot.left(), pt.y),
                egui::pos2(plot.right(), pt.y),
            ],
            cross_stroke,
        );
        painter.line_segment(
            [
                egui::pos2(pt.x, plot.top()),
                egui::pos2(pt.x, plot.bottom()),
            ],
            cross_stroke,
        );
        painter.circle_filled(pt, 4.5, dot_col);
        painter.circle_stroke(pt, 6.5, Stroke::new(1.2, dot_col));
        let lbl = format!(
            "{} ({:.2}m³, {:.2}MPa)",
            ch.chamber_name, ch.volume_m3, ch.design_pressure_mpa
        );
        let align = if pt.x > plot.center().x {
            egui::Align2::RIGHT_BOTTOM
        } else {
            egui::Align2::LEFT_BOTTOM
        };
        let dx = if pt.x > plot.center().x { -8.0 } else { 8.0 };
        painter.text(
            egui::pos2(pt.x + dx, (pt.y - 6.0).max(plot.top() + 12.0)),
            align,
            lbl,
            egui::FontId::proportional(10.2),
            dot_col,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_chamber(category: VesselCategory, p_mpa: f64, vol_m3: f64) -> ChamberPlotPoint {
        ChamberPlotPoint {
            chamber_name: "壳程主腔".to_string(),
            chart_id: if category == VesselCategory::Invalid {
                "TBD".to_string()
            } else {
                "图A-2".to_string()
            },
            volume_m3: vol_m3,
            design_pressure_mpa: p_mpa,
            pv_mpa_m3: p_mpa * vol_m3,
            category,
            margin_to_next_class_pct: None,
            near_boundary_warning: false,
            reason: "测试用腔体".to_string(),
        }
    }

    #[test]
    fn tbd_kpi_labels_do_not_show_non_supervised_or_zero_ndt() {
        let tbd = Tsg21ClassificationResult {
            final_category: VesselCategory::Invalid,
            category_name: "TBD（划类输入不完整）".to_string(),
            requires_gov_inspection: false,
            min_license_level: "TBD（待补真实工作压力与介质相态）".to_string(),
            recommended_ndt_ratio_pct: 0.0,
            classification_tbd: true,
            chambers: vec![make_chamber(VesselCategory::Invalid, 0.0, 0.0)],
            warnings: vec!["缺少输入".to_string()],
        };
        let sub = strength_tsg21_sub_label(&tbd);
        let ndt = strength_ndt_value_label(&tbd);
        assert!(sub.contains("TBD"));
        assert!(!sub.contains("免监检"));
        assert!(ndt.contains("TBD"));
        assert!(!ndt.contains("0% RT/UT"));

        let normal = Tsg21ClassificationResult {
            final_category: VesselCategory::NonSupervised,
            category_name: "非监检压力容器".to_string(),
            requires_gov_inspection: false,
            min_license_level: "无需压力容器制造许可".to_string(),
            recommended_ndt_ratio_pct: 0.0,
            classification_tbd: false,
            chambers: vec![make_chamber(VesselCategory::NonSupervised, 0.05, 1.0)],
            warnings: Vec::new(),
        };
        assert!(strength_tsg21_sub_label(&normal).contains("免监检"));
        assert_eq!(strength_ndt_value_label(&normal), "0% RT/UT");
    }

    #[test]
    fn tsg21_chart_skip_label_separates_invalid_from_non_supervised() {
        let invalid = make_chamber(VesselCategory::Invalid, 0.0, 0.0);
        let invalid_msg = tsg21_chart_skip_label(&invalid);
        assert!(
            invalid_msg
                .as_deref()
                .is_some_and(|s| s.contains("划类 TBD"))
        );
        assert!(
            !invalid_msg
                .as_deref()
                .is_some_and(|s| s.contains("常压/微容积"))
        );

        let non_sup = make_chamber(VesselCategory::NonSupervised, 0.05, 1.0);
        let non_sup_msg = tsg21_chart_skip_label(&non_sup);
        assert!(
            non_sup_msg
                .as_deref()
                .is_some_and(|s| s.contains("常压/微容积"))
        );

        let in_chart = make_chamber(VesselCategory::ClassII, 0.8, 10.0);
        assert!(tsg21_chart_skip_label(&in_chart).is_none());
    }
}
