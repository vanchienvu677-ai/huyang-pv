//! 双轨 2D 单一矢量 IR 解析快照抽取器（自 `dual_track.rs` 拆出）
//!
//! 一次性从唯一解析快照（[`PvDocument`] + [`EvaluatedScene`]）抽取全部主构件、管口净长 `Lnet`、
//! 唯一件号 BOM、基础偏心反力、焊缝 A/B/C/D、管板同源全孔阵与湖阳内衬分条/翻边数据。

use crate::dxf::fabrication::{
    FabricationDxfOptions, analyze_shell_weld_seams, sheet_metal_unfold::unfold_right_cone,
};
use crate::dxf::foundation::{FoundationLoadSummary, extract_foundation_load_summary};
use crate::layout_ir::dual_track::DualTrackBuildOptions;
use pv_calc::build_document_lining_card;
use pv_geom::formulas::elliptical_head_blank_diameter_mm;
use pv_kernel::EvaluatedScene;
use pv_kernel::heat_exchanger::{TubeBundleSpec, solve_tube_layout};
use pv_lining::layout::{
    LiningJointParams, LiningLayoutEngine, LiningSheetWidth, NozzleLiningInput,
    ShellCourseLiningInput,
};
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, Orientation, PvDocument};
use pv_standards::{PipeSeries, StandardsCatalog};
use std::f64::consts::PI;

/// 内部只读解析快照：一次抽取整机真源，杜绝各图册各自重算
pub(crate) struct ResolvedModelSnapshot {
    pub equipment_tag: String,
    pub equipment_name: String,
    pub design_code: String,
    pub medium: String,
    pub design_pressure_mpa: f64,
    pub design_temp_c: f64,
    pub dry_weight_kg: f64,
    pub operating_weight_kg: f64,
    pub hydro_weight_kg: f64,
    pub internal_vol_m3: f64,
    pub is_horizontal: bool,
    pub total_length_mm: f64,
    pub max_diameter_mm: f64,
    pub main_segments: Vec<MainSegmentInfo>,
    pub bom_rows: Vec<BomItemInfo>,
    pub nozzles: Vec<NozzleInfo>,
    pub unfold_plates: Vec<UnfoldPlateInfo>,
    pub welds: Vec<WeldInfo>,
    pub foundation: FoundationLoadSummary,
    pub saddle_reactions_kn: Vec<(String, f64, f64)>,
    pub tubesheet_layout: Option<TubesheetSnapshot>,
    pub lining_summary: String,
    pub lining_strips: Vec<LiningStripInfo>,
    pub lining_flares: Vec<LiningFlareInfo>,
}

pub(crate) struct MainSegmentInfo {
    pub axial_start_mm: f64,
    pub axial_end_mm: f64,
    pub outer_diameter_mm: f64,
    pub is_head: bool,
}

pub(crate) struct BomItemInfo {
    pub item_no: String,
    pub name: String,
    pub spec: String,
    pub material: String,
    pub qty: u32,
    pub weight_kg: f64,
}

pub(crate) struct NozzleInfo {
    pub tag: String,
    pub dn_mm: f64,
    pub pipe_od_mm: f64,
    pub wall_mm: f64,
    pub projection_mm: f64,
    pub net_length_mm: f64,
    pub angle_deg: f64,
    pub global_el_mm: f64,
    pub arc_s_mm: f64,
    pub eccentricity_mm: f64,
    pub flange_spec: String,
    pub facing: String,
    pub purpose: String,
    pub has_repad: bool,
    pub repad_od_mm: f64,
    pub repad_thk_mm: f64,
}

pub(crate) struct UnfoldPlateInfo {
    pub name: String,
    pub material: String,
    pub thickness_mm: f64,
    pub net_width_mm: f64,
    pub net_length_mm: f64,
    pub unfold_theory_mm: f64,
    pub cut_width_mm: f64,
    pub cut_length_mm: f64,
    pub note: String,
}

pub(crate) struct WeldInfo {
    pub code: String,
    pub weld_class: String,
    pub part_name: String,
    pub material: String,
    pub thickness_mm: f64,
    pub length_mm: f64,
    pub position: String,
    pub ndt_spec: String,
}

pub(crate) struct TubesheetSnapshot {
    pub name: String,
    pub material: String,
    pub outer_dia_mm: f64,
    pub thickness_mm: f64,
    pub tube_od_mm: f64,
    pub pitch_mm: f64,
    pub limit_dia_mm: f64,
    pub all_holes_xy_mm: Vec<(f64, f64)>,
    pub baffle_od_mm: f64,
    pub baffle_thickness_mm: f64,
    pub baffle_cut_ratio: f64,
    pub baffle_holes_xy_mm: Vec<(f64, f64)>,
}

pub(crate) struct LiningStripInfo {
    pub strip_id: String,
    pub layer: u32,
    pub net_width_mm: f64,
    pub gross_width_mm: f64,
    pub gross_length_mm: f64,
    pub start_angle_deg: f64,
    pub note: String,
}

pub(crate) struct LiningFlareInfo {
    pub nozzle_tag: String,
    pub axial_len_mm: f64,
    pub lip_od_mm: f64,
    pub thinning_pct: f64,
    pub ok: bool,
}

/// 一次性从唯一解析快照抽取全设备几何、工艺与校核真源
#[must_use]
pub(crate) fn resolve_model_snapshot(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &DualTrackBuildOptions,
) -> ResolvedModelSnapshot {
    let foundation = extract_foundation_load_summary(doc, scene);
    let saddle_reactions_kn = compute_eccentric_saddle_reactions(&foundation);
    let is_horizontal = doc
        .assemblies
        .first()
        .is_some_and(|a| matches!(a.orientation, Orientation::Horizontal));

    let mut main_segments = Vec::new();
    let mut bom_rows = Vec::new();
    let mut nozzles = Vec::new();
    let mut unfold_plates = Vec::new();
    let mut welds = Vec::new();
    let mut max_dia = 0.0_f64;
    let mut total_len = 0.0_f64;
    let mut bom_seq = 0_usize;
    let mut c_weld_seq = 0_usize;
    let mut d_weld_seq = 0_usize;
    let mut tubesheet_rec: Option<(String, String, f64, f64, f64, f64)> = None;
    let mut tube_bundle_spec: Option<(TubeBundleSpec, f64)> = None;
    let mut course_lining_inputs = Vec::new();
    let mut nozzle_lining_inputs = Vec::new();
    let mut course_no = 0_u32;

    let fab_opts = FabricationDxfOptions {
        plate_width_mm: options.plate_width_mm,
        min_long_seam_stagger_mm: options.min_long_seam_stagger_mm,
        ..FabricationDxfOptions::default()
    };
    let seam_report = analyze_shell_weld_seams(doc, scene, &fab_opts);
    for entry in &seam_report.entries {
        let ndt = if entry.near_opening_rt100 {
            "100% RT (邻孔必检)"
        } else {
            "20% RT + 100% MT/PT"
        };
        welds.push(WeldInfo {
            code: entry.seam_code.clone(),
            weld_class: entry.seam_class.clone(),
            part_name: entry.course_name.clone(),
            material: entry.material.clone(),
            thickness_mm: entry.thickness_mm,
            length_mm: entry.length_mm,
            position: entry.position_label.clone(),
            ndt_spec: ndt.to_string(),
        });
    }

    for ap in &doc.assemblies {
        let mut cursor = 0.0_f64;
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm().max(10.0);
            let start_z = if nested {
                (cursor - adv).max(0.0)
            } else {
                cursor
            };
            let end_z = start_z + adv;
            let parent_di = mc.kind.end_diameter_mm().max(100.0);
            let parent_thk = mc.kind.nominal_thickness_mm().unwrap_or(6.0).max(6.0);
            let od = parent_di + 2.0 * parent_thk;
            max_dia = max_dia.max(od);
            total_len = total_len.max(end_z);

            main_segments.push(MainSegmentInfo {
                axial_start_mm: start_z,
                axial_end_mm: end_z,
                outer_diameter_mm: od,
                is_head: matches!(
                    mc.kind,
                    MainComponentKind::EllipticalHead { .. } | MainComponentKind::FlatCover { .. }
                ),
            });

            bom_seq += 1;
            let part_weight = scene.props_by_id.get(&mc.id).map_or(0.0, |p| p.weight_kg);
            bom_rows.push(BomItemInfo {
                item_no: format!("ITEM-{bom_seq:02}"),
                name: mc.name.clone(),
                spec: format!("Φ{parent_di:.0}×{parent_thk:.0} L={adv:.0}"),
                material: mc.material.clone(),
                qty: 1,
                weight_kg: part_weight,
            });

            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    course_no += 1;
                    let mid_unfold = PI * (inner_diameter_mm + thickness_mm);
                    unfold_plates.push(UnfoldPlateInfo {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        net_width_mm: mid_unfold,
                        net_length_mm: *length_mm,
                        unfold_theory_mm: mid_unfold,
                        cut_width_mm: mid_unfold + options.cutting_allowance_mm,
                        cut_length_mm: length_mm + options.cutting_allowance_mm,
                        note: format!("中径展开，余量 +{:.0} mm", options.cutting_allowance_mm),
                    });
                    course_lining_inputs.push(ShellCourseLiningInput {
                        course_no,
                        inner_diameter_mm: *inner_diameter_mm,
                        length_mm: *length_mm,
                        z_bottom_mm: start_z,
                        metal_seam_angle_deg: 0.0,
                    });
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let blank_d = elliptical_head_blank_diameter_mm(
                        *inner_diameter_mm,
                        *thickness_mm,
                        *straight_flange_mm,
                    );
                    let cut_d = blank_d + options.cutting_allowance_mm;
                    unfold_plates.push(UnfoldPlateInfo {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        net_width_mm: *inner_diameter_mm,
                        net_length_mm: *straight_flange_mm,
                        unfold_theory_mm: blank_d,
                        cut_width_mm: cut_d,
                        cut_length_mm: cut_d,
                        note: format!("封头毛坯圆 Φ{cut_d:.0}，直边 h={straight_flange_mm:.0}"),
                    });
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let (r_big, r_small) = if d1_mm >= d2_mm {
                        ((d1_mm + thickness_mm) * 0.5, (d2_mm + thickness_mm) * 0.5)
                    } else {
                        ((d2_mm + thickness_mm) * 0.5, (d1_mm + thickness_mm) * 0.5)
                    };
                    let (slant, angle_note) = match unfold_right_cone(r_big, r_small, *length_mm) {
                        Some(cu) => (
                            cu.slant_mm,
                            format!(
                                "扇心角 {:.1}° R={:.0}/{:.0}",
                                cu.sector_angle_deg, cu.outer_radius_mm, cu.inner_radius_mm
                            ),
                        ),
                        None => (*length_mm, "近柱锥台直展开".to_string()),
                    };
                    let arc_big = 2.0 * PI * r_big;
                    unfold_plates.push(UnfoldPlateInfo {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        net_width_mm: arc_big,
                        net_length_mm: slant,
                        unfold_theory_mm: arc_big,
                        cut_width_mm: arc_big + options.cutting_allowance_mm,
                        cut_length_mm: slant + options.cutting_allowance_mm,
                        note: angle_note,
                    });
                }
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    tube_od_mm,
                    tube_pitch_mm,
                    ..
                } => {
                    tubesheet_rec = Some((
                        mc.name.clone(),
                        mc.material.clone(),
                        *outer_diameter_mm,
                        *thickness_mm,
                        *tube_od_mm,
                        *tube_pitch_mm,
                    ));
                    c_weld_seq += 1;
                    welds.push(WeldInfo {
                        code: format!("C{c_weld_seq}"),
                        weld_class: "C类管板环缝".to_string(),
                        part_name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        length_mm: PI * outer_diameter_mm,
                        position: format!("EL {start_z:.0}"),
                        ndt_spec: "100% UT + 100% MT".to_string(),
                    });
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm,
                    height_mm,
                    ..
                } => {
                    c_weld_seq += 1;
                    welds.push(WeldInfo {
                        code: format!("C{c_weld_seq}"),
                        weld_class: "C类法兰对接".to_string(),
                        part_name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: parent_thk,
                        length_mm: PI * inner_diameter_mm,
                        position: format!("EL {start_z:.0} (H={height_mm:.0})"),
                        ndt_spec: "100% RT/UT + 100% PT".to_string(),
                    });
                }
                _ => {}
            }

            for att in &mc.attachments {
                bom_seq += 1;
                let att_weight = scene.props_by_id.get(&att.id).map_or(0.0, |p| p.weight_kg);
                match &att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        projection_mm,
                        wall_thickness_mm,
                        axial_offset_mm,
                        angle_deg,
                        has_repad,
                        pn_mpa,
                        flange_spec,
                        ..
                    } => {
                        let dn_u32 = dn_mm.round().max(10.0) as u32;
                        let pipe_od =
                            StandardsCatalog::find_steel_pipe(dn_u32, PipeSeries::SeriesB)
                                .map_or(*dn_mm + 2.0 * wall_thickness_mm, |r| r.od_mm);
                        let shell_r_in = parent_di * 0.5;
                        let ecc = flange_spec.eccentricity_mm.abs().min(shell_r_in * 0.85);
                        let s_i = (shell_r_in * shell_r_in - ecc * ecc).max(0.0).sqrt();
                        let pn_bar = (pn_mpa * 10.0).max(2.5);
                        let flg_h = StandardsCatalog::find_flange_20592_wn(pn_bar, *dn_mm)
                            .and_then(|r| r.total_height)
                            .unwrap_or(45.0)
                            .max(20.0);
                        let l_net = (projection_mm - s_i - flg_h
                            + flange_spec.internal_projection_mm)
                            .max(40.0);
                        let global_el = start_z + axial_offset_mm;
                        let arc_s =
                            PI * (parent_di + parent_thk) * (angle_deg.rem_euclid(360.0) / 360.0);
                        let repad_od = StandardsCatalog::find_reinforcing_pad(dn_u32)
                            .map_or(pipe_od + 120.0, |r| r.pad_od_mm);
                        let purpose = if flange_spec.service_purpose.trim().is_empty() {
                            att.name.clone()
                        } else {
                            flange_spec.service_purpose.clone()
                        };
                        nozzles.push(NozzleInfo {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pipe_od_mm: pipe_od,
                            wall_mm: *wall_thickness_mm,
                            projection_mm: *projection_mm,
                            net_length_mm: l_net,
                            angle_deg: angle_deg.rem_euclid(360.0),
                            global_el_mm: global_el,
                            arc_s_mm: arc_s,
                            eccentricity_mm: flange_spec.eccentricity_mm,
                            flange_spec: format!(
                                "{} {} PN{:.1}",
                                flange_spec.standard, flange_spec.flange_type, pn_mpa
                            ),
                            facing: flange_spec.facing.clone(),
                            purpose,
                            has_repad: *has_repad,
                            repad_od_mm: repad_od,
                            repad_thk_mm: parent_thk,
                        });
                        nozzle_lining_inputs.push(NozzleLiningInput {
                            tag: att.name.clone(),
                            pipe_od_mm: pipe_od,
                            pipe_thickness_mm: *wall_thickness_mm,
                            projection_len_mm: l_net,
                            internal_projection_mm: flange_spec.internal_projection_mm,
                            clock_angle_deg: angle_deg.rem_euclid(360.0),
                            flange_lining_lip_od_mm: pipe_od + 40.0,
                            internal_corner_radius_r_mm: 8.0,
                        });
                        d_weld_seq += 1;
                        welds.push(WeldInfo {
                            code: format!("D{d_weld_seq}"),
                            weld_class: "D类接管角焊".to_string(),
                            part_name: att.name.clone(),
                            material: att.material.clone(),
                            thickness_mm: *wall_thickness_mm,
                            length_mm: PI * pipe_od,
                            position: format!(
                                "EL {global_el:.0} / {:.0}°",
                                angle_deg.rem_euclid(360.0)
                            ),
                            ndt_spec: "100% MT/PT (D类全熔透)".to_string(),
                        });
                        bom_rows.push(BomItemInfo {
                            item_no: format!("ITEM-{bom_seq:02}"),
                            name: format!("接管 {}", att.name),
                            spec: format!("Φ{pipe_od:.1}×{wall_thickness_mm:.1} Lnet={l_net:.0}"),
                            material: att.material.clone(),
                            qty: 1,
                            weight_kg: att_weight,
                        });
                    }
                    AttachmentKind::TubeBundle {
                        bundle_kind,
                        layout_pattern,
                        tube_od_mm,
                        tube_wall_thickness_mm,
                        pitch_mm,
                        length_mm,
                        outer_limit_dia_mm,
                        baffle_count,
                        baffle_cut_ratio,
                        tie_rod_count,
                        tie_rod_dia_mm,
                        pass_partition_lanes,
                        u_bend_min_radius_mm,
                        axial_start_mm,
                        ..
                    } => {
                        tube_bundle_spec = Some((
                            TubeBundleSpec {
                                bundle_kind: *bundle_kind,
                                layout_pattern: *layout_pattern,
                                tube_od_mm: *tube_od_mm,
                                tube_wall_thickness_mm: *tube_wall_thickness_mm,
                                pitch_mm: *pitch_mm,
                                length_mm: *length_mm,
                                outer_limit_dia_mm: *outer_limit_dia_mm,
                                baffle_count: *baffle_count,
                                baffle_cut_ratio: *baffle_cut_ratio,
                                tie_rod_count: *tie_rod_count,
                                tie_rod_dia_mm: *tie_rod_dia_mm,
                                pass_partition_lanes: *pass_partition_lanes,
                                u_bend_min_radius_mm: *u_bend_min_radius_mm,
                                axial_start_mm: *axial_start_mm,
                            },
                            parent_di,
                        ));
                        bom_rows.push(BomItemInfo {
                            item_no: format!("ITEM-{bom_seq:02}"),
                            name: att.name.clone(),
                            spec: format!(
                                "Φ{tube_od_mm:.0}×{tube_wall_thickness_mm:.1} P={pitch_mm:.0} L={length_mm:.0}"
                            ),
                            material: att.material.clone(),
                            qty: 1,
                            weight_kg: att_weight,
                        });
                    }
                    AttachmentKind::Saddle { spec, width_mm, .. } => {
                        let role = if spec.is_sliding {
                            "滑动端S"
                        } else {
                            "固定端F"
                        };
                        bom_rows.push(BomItemInfo {
                            item_no: format!("ITEM-{bom_seq:02}"),
                            name: format!("{} ({role})", att.name),
                            spec: format!("{} 宽{width_mm:.0}", spec.saddle_type),
                            material: att.material.clone(),
                            qty: 1,
                            weight_kg: att_weight,
                        });
                    }
                    _ => {
                        bom_rows.push(BomItemInfo {
                            item_no: format!("ITEM-{bom_seq:02}"),
                            name: att.name.clone(),
                            spec: "标准附件".to_string(),
                            material: att.material.clone(),
                            qty: 1,
                            weight_kg: att_weight,
                        });
                    }
                }
            }
            if !nested {
                cursor = end_z;
            }
        }
    }

    let tubesheet_layout = tube_bundle_spec.map(|(spec, shell_di)| {
        let solved = solve_tube_layout(&spec);
        let all_holes: Vec<(f64, f64)> = solved
            .straight_tubes
            .iter()
            .map(|c| (f64::from(c.x_mm), f64::from(c.y_mm)))
            .collect();
        let (ts_name, ts_mat, ts_od, ts_thk) = match tubesheet_rec {
            Some((n, m, od, thk, _, _)) => (n, m, od, thk),
            None => (
                "固定管板".to_string(),
                "16MnIII".to_string(),
                shell_di + 80.0,
                48.0,
            ),
        };
        let baffle_od = (shell_di - 4.0).max(100.0);
        let baffle_thk = if shell_di >= 900.0 { 10.0 } else { 8.0 };
        let cut_y = (baffle_od * 0.5) * (1.0 - 2.0 * spec.baffle_cut_ratio.clamp(0.15, 0.45));
        let baffle_holes: Vec<(f64, f64)> = all_holes
            .iter()
            .copied()
            .filter(|&(_, y)| y <= cut_y - spec.tube_od_mm * 0.5)
            .collect();
        TubesheetSnapshot {
            name: ts_name,
            material: ts_mat,
            outer_dia_mm: ts_od,
            thickness_mm: ts_thk,
            tube_od_mm: spec.tube_od_mm,
            pitch_mm: spec.pitch_mm,
            limit_dia_mm: spec.outer_limit_dia_mm,
            all_holes_xy_mm: all_holes,
            baffle_od_mm: baffle_od,
            baffle_thickness_mm: baffle_thk,
            baffle_cut_ratio: spec.baffle_cut_ratio,
            baffle_holes_xy_mm: baffle_holes,
        }
    });

    let (lining_summary, lining_strips, lining_flares) =
        resolve_lining_snapshot(doc, &course_lining_inputs, &nozzle_lining_inputs);

    ResolvedModelSnapshot {
        equipment_tag: doc.meta.equipment_tag.clone(),
        equipment_name: doc.meta.equipment_name.clone(),
        design_code: doc.meta.design_code.clone(),
        medium: doc.meta.medium.clone(),
        design_pressure_mpa: doc.meta.design_pressure_a_mpa,
        design_temp_c: doc.meta.design_temp_a_c,
        dry_weight_kg: scene.summary.dry_weight_kg,
        operating_weight_kg: scene.summary.operating_weight_kg,
        hydro_weight_kg: scene.summary.hydro_test_weight_kg,
        internal_vol_m3: scene.summary.total_internal_vol_m3,
        is_horizontal,
        total_length_mm: total_len.max(500.0),
        max_diameter_mm: max_dia.max(200.0),
        main_segments,
        bom_rows,
        nozzles,
        unfold_plates,
        welds,
        foundation,
        saddle_reactions_kn,
        tubesheet_layout,
        lining_summary,
        lining_strips,
        lining_flares,
    }
}

/// 按真实重心力矩平衡计算双鞍座偏心支座反力
fn compute_eccentric_saddle_reactions(fnd: &FoundationLoadSummary) -> Vec<(String, f64, f64)> {
    if fnd.saddles.len() == 2 {
        let (x1, x2) = (fnd.saddles[0].axial_x_mm, fnd.saddles[1].axial_x_mm);
        let span = (x2 - x1).abs();
        if span > 1.0 {
            let x_cg = fnd.center_of_gravity_mm[0].clamp(x1.min(x2), x1.max(x2));
            let r2_ratio = ((x_cg - x1).abs() / span).clamp(0.1, 0.9);
            let r1_ratio = 1.0 - r2_ratio;
            return vec![
                (
                    fnd.saddles[0].name.clone(),
                    fnd.operating_load_kn * r1_ratio,
                    fnd.hydro_test_load_kn * r1_ratio,
                ),
                (
                    fnd.saddles[1].name.clone(),
                    fnd.operating_load_kn * r2_ratio,
                    fnd.hydro_test_load_kn * r2_ratio,
                ),
            ];
        }
    }
    fnd.saddles
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                fnd.per_support_operating_kn,
                fnd.per_support_hydro_kn,
            )
        })
        .collect()
}

/// 求解湖阳内衬分条/错缝与接管翻边毛坯
fn resolve_lining_snapshot(
    doc: &PvDocument,
    courses: &[ShellCourseLiningInput],
    nozzles: &[NozzleLiningInput],
) -> (String, Vec<LiningStripInfo>, Vec<LiningFlareInfo>) {
    if matches!(doc.lining.kind, LiningKind::None) {
        return ("无内衬".to_string(), Vec::new(), Vec::new());
    }
    let card = build_document_lining_card(doc);
    let summary = card.map_or_else(
        || format!("{:?} δ={:.1}mm", doc.lining.kind, doc.lining.thickness_mm),
        |c| {
            format!(
                "{} (δ={:.1}mm)",
                c.lining_material_name, c.nominal_lining_thickness_mm
            )
        },
    );
    let is_rubber = matches!(
        doc.lining.kind,
        LiningKind::Rubber | LiningKind::ButylRubber
    );
    let mut strips = Vec::new();
    for course in courses {
        if is_rubber {
            let two = LiningLayoutEngine::layout_two_layer_rubber(
                course,
                nozzles,
                LiningSheetWidth::W1200,
            );
            for s in two
                .base_layer
                .strips
                .into_iter()
                .chain(two.top_layer.strips)
            {
                strips.push(LiningStripInfo {
                    strip_id: s.strip_id,
                    layer: s.layer,
                    net_width_mm: s.net_width_mm,
                    gross_width_mm: s.gross_width_mm,
                    gross_length_mm: s.gross_length_mm,
                    start_angle_deg: s.start_angle_deg,
                    note: format!("双层错缝 ≥ {:.0} mm", two.min_interlayer_stagger_mm),
                });
            }
        } else {
            let joint = LiningJointParams::default_ptfe();
            let layout = LiningLayoutEngine::layout_shell_course(
                course,
                nozzles,
                LiningSheetWidth::W1200,
                &joint,
                1,
                None,
            );
            for s in layout.strips {
                strips.push(LiningStripInfo {
                    strip_id: s.strip_id,
                    layer: s.layer,
                    net_width_mm: s.net_width_mm,
                    gross_width_mm: s.gross_width_mm,
                    gross_length_mm: s.gross_length_mm,
                    start_angle_deg: s.start_angle_deg,
                    note: format!(
                        "PTFE 60°V对接 | 利用率 {:.0}%",
                        layout.material_utilization_ratio * 100.0
                    ),
                });
            }
        }
    }
    let lining_t = doc.lining.thickness_mm.max(3.0);
    let mut flares = Vec::new();
    for noz in nozzles {
        if let Some(f) = LiningLayoutEngine::compute_nozzle_flaring_blank(noz, lining_t) {
            flares.push(LiningFlareInfo {
                nozzle_tag: f.nozzle_tag,
                axial_len_mm: f.pipe_lining_axial_len_mm,
                lip_od_mm: f.flaring_lip_od_mm,
                thinning_pct: f.thinning_ratio_pct,
                ok: f.is_thinning_acceptable,
            });
        }
    }
    (summary, strips, flares)
}
