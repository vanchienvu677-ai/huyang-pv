//! 工程规范速查工具箱：湖阳企标防腐衬里、管件与法兰重量原表速查（14 张内部台账）

use super::CodeHandbookState;
use egui::{Color32, Grid, RichText, ScrollArea};
use pv_standards::{
    HUYANG_CONFIRMED_PIPE_LINER_SPECS, HUYANG_DRAIN_RING_SPECS, HUYANG_LIFTING_BLIND_SPECS,
    HUYANG_LINED_FITTING_SPECS, HUYANG_LINING_THICKNESS_SPECS, HUYANG_LOOSE_FLANGE_RING_SPECS,
    HUYANG_PL_FLANGE_WEIGHT_SPECS, HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS,
    HUYANG_PTFE_ELBOW_TEE_CROSS_UNAPPROVED_NOTE, HUYANG_PTFE_FLARE_MOLD_ASME_SPECS,
    HUYANG_PTFE_FLARE_MOLD_GB_SPECS, HUYANG_PTFE_GASKET_SPECS,
    HUYANG_PTFE_LINED_PIPE_SPECS, HUYANG_PTFE_REDUCER_SPECS, HUYANG_PTFE_SIGHT_GLASS_SPECS,
};
use pv_ui_kit::theme;

fn fmt_opt_mm(val: Option<f64>) -> String {
    match val {
        Some(v) => format!("{v:.1}"),
        None => "—".to_string(),
    }
}

fn matches_dn_filter(filter: &str, dn_mm: u32) -> bool {
    if filter.is_empty() {
        return true;
    }
    let dn_str = dn_mm.to_string();
    let dn_tag = format!("dn{dn_mm}");
    dn_str.contains(filter) || dn_tag.contains(filter)
}

fn matches_drain_filter(filter: &str, lining: &str, main_dn: u32, branch_dn: u32) -> bool {
    if filter.is_empty() {
        return true;
    }
    let main_str = format!("dn{main_dn}");
    let branch_str = format!("dn{branch_dn}");
    let combo = format!("{main_dn}x{branch_dn}");
    let combo_mul = format!("{main_dn}×{branch_dn}");
    lining.to_ascii_lowercase().contains(filter)
        || main_str.contains(filter)
        || branch_str.contains(filter)
        || combo.contains(filter)
        || combo_mul.contains(filter)
}

pub(super) fn render_huyang_enterprise_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.label(
        RichText::new("企业内部防腐衬里与配套管件标准原表（精确逐格转译，表外规格留白不做插值）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (idx, lbl) in [
            (0, "1. 衬里尺寸要求 (21档)"),
            (1, "2. 法兰活套环 (17档)"),
            (2, "3. 衬氟垫片 (16档)"),
            (3, "4. 吊装盲板 (18档)"),
            (4, "5. 钢管与内衬四氟管 (21档)"),
            (5, "6. PN16 放净环 (15档)"),
            (6, "7. 衬里管件尺寸 (21档)"),
            (7, "8. 国标翻边模具 (16档)"),
            (8, "9. 美标翻边模具 (16档)"),
            (9, "10. 板式法兰重量库 (162档)"),
            (10, "11. 衬氟视镜 (14档)"),
            (11, "12. 衬氟直管 (14档)"),
            (12, "13. 衬氟异径短管 (13档)"),
            (13, "14. 衬氟弯头/三通/四通 (14档)"),
        ] {
            ui.selectable_value(&mut state.huyang_table_idx, idx, lbl);
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label("DN / 压力 / 工艺筛选:");
        ui.add(
            egui::TextEdit::singleline(&mut state.huyang_dn_filter)
                .hint_text("如 100、DN200、PN16、PTFE ...")
                .desired_width(210.0),
        );
        if !state.huyang_dn_filter.is_empty() && ui.small_button("清空").clicked() {
            state.huyang_dn_filter.clear();
        }
        let source_hint = match state.huyang_table_idx {
            0 => "来源：衬里尺寸要求一览表.xlsx（DN25~DN1000）",
            1 => "来源：法兰活套尺寸标准.xlsx（Sheet1 PN1.0/PN1.6）",
            2 => "来源：衬氟垫片.xlsx（Sheet1 PN1.0/PN1.6）",
            3 => "来源：吊装盲板.xlsx（Sheet1 PN1.0/PN1.6，DN25~DN700）",
            4 => "来源：钢管标准(胡总确认)03.02.xlsx（DN25~DN1000）",
            5 => "来源：放净环尺寸表.xlsx（Sheet1 PN16；DN500 D3 按修订值 622）",
            6 => "来源：技术_衬里管件尺寸表.xlsx（90°/45°弯头、三通/四通、异径管）",
            7 => "来源：技术_四氟管、模具数据.xlsx（Sheet2 国标翻边模具，DN25~DN500）",
            8 => "来源：技术_四氟管、模具数据.xlsx（Sheet3 美标翻边模具，DN25~DN500）",
            9 => "来源：法兰重量库.xlsx（GB/T 9119-2010 PL PN6~PN100 尺寸与理论重量）",
            10 => "来源：衬氟管道及管件尺寸数据.xlsx（Sheet5 PN1.6 衬氟视镜，DN15~DN300）",
            11 => "来源：衬氟管道及管件尺寸数据.xlsx（Sheet1 PN1.6 衬氟直管，单根最长4m）",
            12 => "来源：衬氟管道及管件尺寸数据.xlsx（Sheet6 PN1.6 衬氟异径短管，DN20~DN300）",
            _ => "来源：衬氟管道及管件尺寸数据.xlsx（Sheet2~4 PN1.6 弯头/三通/四通，DN15~DN300）",
        };
        ui.label(
            RichText::new(source_hint)
                .size(10.8)
                .color(theme::TEXT_SECONDARY),
        );
    });
    ui.add_space(6.0);

    let filter = state.huyang_dn_filter.trim().to_ascii_lowercase();
    let mut matched = 0_usize;

    ScrollArea::both()
        .id_salt("hb_huyang_enterprise_scroll")
        .max_height(335.0)
        .show(ui, |ui| match state.huyang_table_idx {
            0 => {
                Grid::new("hb_hy_lining_thk_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "衬PO管壁(mm)",
                            "衬PO法兰面(mm)",
                            "模压PTFE管壁(mm)",
                            "模压PTFE法兰面(mm)",
                            "自动焊余量(mm)",
                            "手工水平焊余量(mm)",
                            "手工焊余量(mm)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_LINING_THICKNESS_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.po_pipe_mm));
                            ui.label(format!("{:.1}", r.po_face_mm));
                            ui.label(format!("{:.1}", r.ptfe_mold_pipe_mm));
                            ui.label(
                                RichText::new(format!("{:.1}", r.ptfe_mold_face_mm))
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(fmt_opt_mm(r.cut_auto_weld_mm));
                            ui.label(format!("{:.1}", r.cut_manual_horiz_mm));
                            ui.label(format!("{:.1}", r.cut_manual_weld_mm));
                            ui.end_row();
                        }
                    });
            }
            1 => {
                Grid::new("hb_hy_loose_flange_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "等静压活套外径(mm)",
                            "直管活套外径(mm)",
                            "活套内径(mm)",
                            "活套环厚(mm)",
                            "无凸台法兰厚参考(mm)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_LOOSE_FLANGE_RING_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.od_isostatic_mm));
                            ui.label(format!("{:.1}", r.od_straight_mm));
                            ui.label(format!("{:.1}", r.id_mm));
                            ui.label(RichText::new(format!("{:.1}", r.thickness_mm)).strong());
                            ui.label(format!("{:.1}", r.flange_no_boss_note_mm));
                            ui.end_row();
                        }
                    });
            }
            2 => {
                Grid::new("hb_hy_ptfe_gasket_grid")
                    .striped(true)
                    .num_columns(4)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["DN", "适用压力", "垫片内径 d (mm)", "垫片外径 D (mm)"]
                        {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PTFE_GASKET_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label("PN1.0 / PN1.6");
                            ui.label(format!("{:.1}", r.id_mm));
                            ui.label(RichText::new(format!("{:.1}", r.od_mm)).strong());
                            ui.end_row();
                        }
                    });
            }
            3 => {
                Grid::new("hb_hy_lifting_blind_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "中心圆 K (mm)",
                            "孔径 L (mm)",
                            "孔数 n",
                            "盲板外径 D (mm)",
                            "盲板厚度 δ (mm)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_LIFTING_BLIND_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.bcd_mm));
                            ui.label(format!("{:.1}", r.bolt_hole_mm));
                            ui.label(format!("{}", r.bolt_count));
                            ui.label(format!("{:.1}", r.od_mm));
                            ui.label(RichText::new(format!("{:.1}", r.thickness_mm)).strong());
                            ui.end_row();
                        }
                    });
            }
            4 => {
                Grid::new("hb_hy_pipe_liner_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "美标管外径",
                            "美标壁厚",
                            "国标管外径",
                            "国标壁厚",
                            "四氟管美标外径",
                            "四氟管国标外径",
                            "四氟管壁厚",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_CONFIRMED_PIPE_LINER_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.asme_steel_od_mm));
                            ui.label(format!("{:.1}", r.asme_steel_thk_mm));
                            ui.label(format!("{:.1}", r.gb_steel_od_mm));
                            ui.label(format!("{:.1}", r.gb_steel_thk_mm));
                            ui.label(fmt_opt_mm(r.ptfe_asme_od_mm));
                            ui.label(fmt_opt_mm(r.ptfe_gb_od_mm));
                            ui.label(
                                RichText::new(fmt_opt_mm(r.ptfe_thk_mm))
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.end_row();
                        }
                    });
            }
            5 => {
                Grid::new("hb_hy_drain_ring_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "工艺",
                            "主管×支管",
                            "D1",
                            "D2",
                            "D3",
                            "H4",
                            "总长 L",
                            "翻边厚",
                            "钢管外径",
                            "钢管壁厚",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_DRAIN_RING_SPECS {
                            if !matches_drain_filter(
                                &filter,
                                r.lining,
                                r.main_dn_mm,
                                r.branch_dn_mm,
                            ) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(r.lining)
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(
                                RichText::new(format!("DN{}×DN{}", r.main_dn_mm, r.branch_dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.d1_mm));
                            ui.label(format!("{:.1}", r.d2_mm));
                            ui.label(format!("{:.1}", r.d3_mm));
                            ui.label(format!("{:.1}", r.h4_mm));
                            ui.label(format!("{:.1}", r.length_l_mm));
                            ui.label(format!("{:.1}", r.face_thk_mm));
                            ui.label(format!("{:.1}", r.steel_od_mm));
                            ui.label(format!("{:.1}", r.steel_thk_mm));
                            ui.end_row();
                        }
                    });
            }
            6 => {
                Grid::new("hb_hy_lined_fitting_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "90°弯头 A",
                            "45°弯头 B",
                            "三/四通 C",
                            "异径管 H",
                            "衬PO厚",
                            "衬氟直管端面",
                            "衬氟弯头端面",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_LINED_FITTING_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.elbow90_center_to_face_a_mm));
                            ui.label(format!("{:.1}", r.elbow45_center_to_face_b_mm));
                            ui.label(format!("{:.1}", r.tee_cross_center_to_face_c_mm));
                            ui.label(format!("{:.1}", r.reducer_face_to_face_h_mm));
                            ui.label(format!("{:.1}", r.po_lining_thk_mm));
                            ui.label(format!("{:.1}", r.ptfe_straight_face_thk_mm));
                            ui.label(fmt_opt_mm(r.ptfe_elbow_face_thk_mm));
                            ui.end_row();
                        }
                    });
            }
            7 | 8 => {
                let is_asme = state.huyang_table_idx == 8;
                let rows = if is_asme {
                    HUYANG_PTFE_FLARE_MOLD_ASME_SPECS
                } else {
                    HUYANG_PTFE_FLARE_MOLD_GB_SPECS
                };
                let grid_id = if is_asme {
                    "hb_hy_flare_mold_asme_grid"
                } else {
                    "hb_hy_flare_mold_gb_grid"
                };
                Grid::new(grid_id)
                    .striped(true)
                    .num_columns(11)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "密封面",
                            "法兰内径",
                            "四氟内径",
                            "L1",
                            "H1",
                            "L3",
                            "H2",
                            "H3",
                            "精压L4",
                            "精压H5",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in rows {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", r.seal_od_mm));
                            ui.label(format!("{:.1}", r.flange_id_mm));
                            ui.label(format!("{:.1}", r.ptfe_pipe_id_mm));
                            ui.label(format!("{:.1}", r.l1_mm));
                            ui.label(format!("{:.0}", r.h1_mm));
                            ui.label(format!("{:.1}", r.l3_mm));
                            ui.label(fmt_opt_mm(r.h2_mm));
                            ui.label(format!("{:.0}", r.h3_mm));
                            ui.label(
                                RichText::new(format!("{:.1}", r.flat_l4_mm))
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(format!("{:.0}", r.flat_h5_mm));
                            ui.end_row();
                        }
                    });
            }
            9 => {
                Grid::new("hb_hy_pl_flange_wt_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "PN",
                            "DN",
                            "外径D",
                            "节圆K",
                            "孔数×规格",
                            "厚C",
                            "RF系列I(kg)",
                            "RF系列II(kg)",
                            "FF系列I(kg)",
                            "盲板RF(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PL_FLANGE_WEIGHT_SPECS {
                            let pn_tag = format!("pn{}", r.pn_bar);
                            if !filter.is_empty()
                                && !matches_dn_filter(&filter, r.dn_mm)
                                && !pn_tag.contains(&filter)
                            {
                                continue;
                            }
                            matched += 1;
                            ui.label(RichText::new(format!("PN{}", r.pn_bar)).strong());
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.0}", r.flange_od_mm));
                            ui.label(format!("{:.0}", r.bcd_mm));
                            ui.label(format!("{}×{}", r.bolt_count, r.bolt_spec));
                            ui.label(format!("{:.0}", r.thickness_mm));
                            ui.label(
                                RichText::new(format!("{:.2}", r.weight_rf_series1_kg))
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(fmt_opt_mm(r.weight_rf_series2_kg));
                            ui.label(fmt_opt_mm(r.weight_ff_series1_kg));
                            ui.label(fmt_opt_mm(r.blind_weight_rf_kg));
                            ui.end_row();
                        }
                    });
            }
            10 => {
                Grid::new("hb_hy_ptfe_sight_glass_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "铁胚T",
                            "视镜铁胚T1",
                            "密封面A",
                            "通径D1",
                            "总长C1",
                            "视镜长C2",
                            "镜片F",
                            "法兰D/K",
                            "法兰厚C",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PTFE_SIGHT_GLASS_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(r.body_pipe_spec);
                            ui.label(r.sight_pipe_spec);
                            ui.label(format!("{:.0}", r.seal_od_mm));
                            ui.label(format!("{:.0}", r.bore_id_mm));
                            ui.label(RichText::new(format!("{:.0}", r.length_c1_mm)).strong());
                            ui.label(format!("{:.0}", r.sight_len_c2_mm));
                            ui.label(
                                RichText::new(r.glass_spec).color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(format!("{:.0}/{:.0}", r.flange_od_mm, r.bcd_mm));
                            ui.label(format!("{:.0}", r.flange_thk_mm));
                            ui.end_row();
                        }
                    });
            }
            11 => {
                Grid::new("hb_hy_ptfe_lined_pipe_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "钢管T",
                            "密封面A",
                            "通径D1",
                            "翻边厚t",
                            "四氟管B",
                            "衬厚",
                            "法兰D",
                            "中心距K",
                            "法兰厚C",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PTFE_LINED_PIPE_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(r.steel_pipe_spec);
                            ui.label(format!("{:.0}", r.seal_od_mm));
                            ui.label(format!("{:.0}", r.bore_id_mm));
                            ui.label(format!("{:.1}", r.seal_thk_mm));
                            ui.label(format!("{:.0}", r.ptfe_od_mm));
                            ui.label(
                                RichText::new(format!("{:.1}", r.lining_thk_mm))
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(format!("{:.0}", r.flange_od_mm));
                            ui.label(format!("{:.0}", r.bcd_mm));
                            ui.label(format!("{:.0}", r.flange_thk_mm));
                            ui.end_row();
                        }
                    });
            }
            12 => {
                Grid::new("hb_hy_ptfe_reducer_grid")
                    .striped(true)
                    .num_columns(9)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "铁胚T",
                            "密封面A",
                            "通径D1",
                            "翻边厚t",
                            "高度H",
                            "小头法兰D",
                            "小头中心距K",
                            "小头厚C",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PTFE_REDUCER_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(r.body_pipe_spec);
                            ui.label(format!("{:.0}", r.seal_od_mm));
                            ui.label(format!("{:.0}", r.bore_id_mm));
                            ui.label(format!("{:.0}", r.seal_thk_mm));
                            ui.label(
                                RichText::new(format!("{:.0}", r.height_h_mm))
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(format!("{:.0}", r.small_flange_od_mm));
                            ui.label(format!("{:.0}", r.small_bcd_mm));
                            ui.label(format!("{:.0}", r.small_flange_thk_mm));
                            ui.end_row();
                        }
                    });
            }
            _ => {
                // 审核 P0-1：该表存在几何矛盾未核准，速查表展示处必须强提示
                ui.label(
                    RichText::new(HUYANG_PTFE_ELBOW_TEE_CROSS_UNAPPROVED_NOTE)
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(217, 119, 6)),
                );
                ui.add_space(4.0);
                Grid::new("hb_hy_ptfe_elbow_tee_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "铁胚T",
                            "密封面A",
                            "通径D1",
                            "翻边厚t",
                            "中心高C1",
                            "三/四通长",
                            "衬里厚",
                            "法兰D/K",
                            "法兰厚C",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS {
                            if !matches_dn_filter(&filter, r.dn_mm) {
                                continue;
                            }
                            matched += 1;
                            ui.label(
                                RichText::new(format!("DN{}", r.dn_mm))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(r.body_pipe_spec);
                            ui.label(format!("{:.0}", r.seal_od_mm));
                            ui.label(format!("{:.0}", r.bore_id_mm));
                            ui.label(format!("{:.0}", r.seal_thk_mm));
                            ui.label(
                                RichText::new(format!("{:.0}", r.center_height_c1_mm)).strong(),
                            );
                            ui.label(format!("{:.0}", r.tee_cross_span_mm));
                            ui.label(
                                RichText::new(format!("{:.1}", r.lining_thk_mm))
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(format!("{:.0}/{:.0}", r.flange_od_mm, r.bcd_mm));
                            ui.label(format!("{:.0}", r.flange_thk_mm));
                            ui.end_row();
                        }
                    });
            }
        });

    if matched == 0 {
        ui.add_space(4.0);
        ui.label(
            RichText::new("当前筛选条件未命中记录，可清空关键词查看全部规格。")
                .size(11.0)
                .color(theme::TEXT_MUTED),
        );
    }
}
