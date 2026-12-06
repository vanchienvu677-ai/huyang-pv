//! L2 压力容器工程计算、法定合规划类与制造门禁引擎
//!
//! 从 `vesselcad-rs` 精选清洗移植并适配 HuyangPV 多装配点 `PvDocument` 模型：
//! - `compliance`：TSG 21-2016 图 A-1/A-2 精确查图划类、GB/T 150.3 内压/外压初算、耐压试验压力与液柱静压叠加
//! - `liquid`：立/卧容器椭球缺/球缺/圆筒/锥壳解析液位体积与 Antoine 水饱和蒸气压
//! - `validation`：GB/T 150 / NB/T 47023 TG 勘误 / 湖阳特种内衬工程门禁自检
//! - `nozzle_drc`：SEC-13 焊缝避让分层判定 与 SEC-15 动态扳手/螺柱行程包络模型
//! - `sw6_bridge`：SEC-27 SW6-2011 力学计算数据 JSON 中转、计算书回读与一致性核对单
//! - `seam_layout`：GB/T 150.4 筒节纵焊缝错开校核与自动排版推荐
//! - 同时作为 L2 桥接层，把 `pv-model::PvDocument` 映射至 `pv-lining` 核算整机衬里面积与工艺卡。

pub mod compliance;
pub mod handbook;
pub mod ladder_platform;
pub mod lifting_lug;
pub mod lining_tubesheet;
pub mod liquid;
pub mod mfg_accessibility;
pub mod nozzle_drc;
pub mod saddle_zick;
pub mod seam_layout;
pub mod silo;
pub mod spherical_tank;
pub mod storage_tank;
pub mod strength_report;
pub mod sw6_bridge;
pub mod tech_req;
pub mod tower_wind;
pub mod validation;
pub mod wound_tube;

use pv_geom::formulas::{cone_props, cylinder_internal_volume_m3, elliptical_head_2to1_volume_m3};
use pv_lining::{
    DishedHeadLiningInput, LiningFabricationCard, LiningLayoutEngine, LiningProcessEngine,
    LiningSystem, NozzleLiningInput, PolyolefinGrade, VesselLiningAreaInput,
    VesselLiningAreaSummary,
};
use pv_model::{AttachmentKind, LiningKind, LiningSpec, MainComponentKind, PvDocument};
use std::f64::consts::PI;

pub use compliance::{
    ChamberClassificationInput, ChamberPlotPoint, MediumHazardGroup, MediumPhase,
    PressureTestBasis, PressureTestEngine, PressureTestResult, StrengthEstimator,
    ThicknessEstimationResult, Tsg21ClassificationResult, Tsg21Classifier, VacuumStabilityResult,
    VesselCategory, infer_medium_hazard_group,
};
pub use handbook::{
    BoltTorqueEstimate, FlangeMatGroup, FlangeMawpAuditItem, InsulationPaintEstimate,
    MaterialPropertyQueryResult, PIPE_SCHEDULE_TABLE, PipeScheduleRecord,
    audit_document_flange_mawp, calc_flange_bolt_torque_nm, estimate_document_insulation_paint,
    list_gb150_materials, lookup_flange_mawp_20592, lookup_flange_mawp_asme_class,
    lookup_gb150_material, lookup_pipe_schedule, recommend_nozzle_projection_mm,
};
pub use ladder_platform::{
    LadderPlatformPlanner, PlannedLadder, PlannedPlatform, TowerPlatformBatchConfig,
    TowerPlatformBatchPlan, default_ladder_width_for_standard, guardrail_height_for_standard,
};
pub use lifting_lug::{
    LiftingLugCalcInput, LiftingLugCalcResult, LiftingLugEngine, LiftingLugGeometry, LugHeadKind,
    MAX_SLING_ANGLE_DEG,
};
pub use lining_tubesheet::{
    TubesheetLiningAreaInput, compute_tubesheet_lining_area_m2, tubesheet_effective_diameter_mm,
};
pub use liquid::{
    LiquidLevelResult, document_max_level_mm, liquid_level_for_document, sat_vapor_pressure_mpa,
};
pub use mfg_accessibility::{
    AccessibilityCategory, AccessibilityFinding, AccessibilitySeverity, MfgAccessibilityEngine,
    MfgAccessibilityReport,
};
pub use nozzle_drc::{CoilNozzleConflict, check_coil_nozzle_avoidance};
pub use saddle_zick::{
    SaddleStressCheckItem, SaddleZickCheckItem, SaddleZickCompressionInput, SaddleZickEngine,
    SaddleZickHeadKind, SaddleZickInput, SaddleZickResult, SaddleZickRingInput,
    SaddleZickRingLocation, SaddleZickRingSide,
};
pub use silo::{
    FormulaReport, FormulaSection, FormulaStep, SiloCalcResult, SiloDesignInput, SiloDetailedInput,
    SiloDetailedResult, SiloEngine,
};
pub use spherical_tank::{
    SpherePetalBandSpec, SphericalTankCalcResult, SphericalTankEngine, SphericalTankInput,
};
pub use storage_tank::{
    StorageTankCalcResult, StorageTankDesignInput, StorageTankEngine, StorageTankRoofType,
    TankBottomLayoutCalc, TankRoofCalc, TankShellCourseCalc,
};
pub use strength_report::{
    ComponentStrengthCheck, NozzleReinforcementCheck, StrengthCalcReport, StrengthReportEngine,
};
pub use tech_req::{
    TechReqCategory, TechReqClause, TechReqOptions, assemble_document_tech_reqs,
    format_tech_reqs_numbered,
};
pub use tower_wind::{TowerWindSeismicEngine, TowerWindSeismicInput, TowerWindSeismicResult};
pub use validation::{DocumentValidator, IssueSeverity, ValidationIssue};
pub use wound_tube::{WoundLayerSpec, WoundTubeCalcResult, WoundTubeEngine, WoundTubeInput};

/// PTFE 内衬工艺区分选项（板衬热风焊 vs 模压/等静压紧衬）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PtfeLiningMode {
    /// 钠化 PTFE 板材贴衬 + PFA 热风焊（备料损耗系数 1.15）
    #[default]
    SheetBonded,
    /// PTFE 模压 / 等静压推挤紧衬（备料损耗系数 1.10，耐负压工况首选）
    MoldedTight,
}

/// 根据文档参数自动推断 PTFE 工艺型式：显式配置 `__lining_ptfe_mode` > 负压/全真空工况自动紧衬 > 默认板贴衬
#[must_use]
pub fn infer_document_ptfe_mode(doc: &PvDocument) -> PtfeLiningMode {
    if let Some(raw) = doc.meta.extra_params.get("__lining_ptfe_mode") {
        let up = raw.trim().to_ascii_lowercase();
        if up.contains("tight")
            || up.contains("mold")
            || raw.contains("紧衬")
            || raw.contains("模压")
        {
            return PtfeLiningMode::MoldedTight;
        }
        if up.contains("sheet")
            || up.contains("bond")
            || raw.contains("贴衬")
            || raw.contains("板衬")
        {
            return PtfeLiningMode::SheetBonded;
        }
    }
    if doc.meta.design_pressure_a_mpa < -1e-6 {
        return PtfeLiningMode::MoldedTight;
    }
    PtfeLiningMode::SheetBonded
}

/// 将 `pv-model::LiningSpec` 按指定 PTFE 工艺模式映射为 `pv-lining::LiningSystem`
#[must_use]
pub fn lining_spec_to_system_with_mode(
    spec: &LiningSpec,
    ptfe_mode: Option<PtfeLiningMode>,
) -> LiningSystem {
    let thk = spec.thickness_mm.max(0.0);
    let kv = spec.spark_test_kv.max(0.0);
    match spec.kind {
        LiningKind::None => LiningSystem::None,
        LiningKind::Ptfe => match ptfe_mode.unwrap_or(PtfeLiningMode::SheetBonded) {
            PtfeLiningMode::SheetBonded => LiningSystem::PtfeSheetBonded {
                thickness_mm: if thk > 0.0 { thk } else { 4.0 },
                adhesive_type: "高温改性环氧胶泥".to_string(),
                spark_voltage_kv: if kv > 0.0 { kv } else { 15.0 },
            },
            PtfeLiningMode::MoldedTight => LiningSystem::PtfeMoldedTight {
                thickness_mm: if thk > 0.0 { thk } else { 4.0 },
                max_vacuum_mpa: -0.095,
                spark_voltage_kv: if kv > 0.0 { kv } else { 15.0 },
            },
        },
        LiningKind::Pfa => LiningSystem::PfaMolded {
            thickness_mm: if thk > 0.0 { thk } else { 4.5 },
            is_electronic_grade: true,
            spark_voltage_kv: if kv > 0.0 { kv } else { 15.0 },
        },
        LiningKind::Fep => LiningSystem::FepLined {
            thickness_mm: if thk > 0.0 { thk } else { 3.0 },
            is_welded_sheet: false,
            adhesive_type: "高温环氧底胶".to_string(),
            spark_voltage_kv: if kv > 0.0 { kv } else { 12.0 },
        },
        LiningKind::Po => LiningSystem::RotomoldedPolyolefin {
            grade: PolyolefinGrade::Po,
            thickness_mm: if thk > 0.0 { thk } else { 5.0 },
            spark_voltage_kv: if kv > 0.0 { kv } else { 15.0 },
        },
        LiningKind::PpPe => LiningSystem::RotomoldedPolyolefin {
            grade: PolyolefinGrade::Pp,
            thickness_mm: if thk > 0.0 { thk } else { 4.5 },
            spark_voltage_kv: if kv > 0.0 { kv } else { 12.0 },
        },
        LiningKind::Rubber => {
            if thk >= 5.5 {
                let half = thk * 0.5;
                LiningSystem::DualLayerCompositeRubber {
                    soft_layer_mm: half,
                    hard_layer_mm: half,
                    spark_voltage_kv: if kv > 0.0 { kv } else { 15.0 },
                }
            } else {
                LiningSystem::SingleLayerAcidRubber {
                    rubber_type: "耐酸天然软胶".to_string(),
                    thickness_mm: if thk > 0.0 { thk } else { 4.0 },
                    spark_voltage_kv: if kv > 0.0 { kv } else { 10.0 },
                }
            }
        }
        LiningKind::ButylRubber => LiningSystem::ButylRubberIir {
            thickness_mm: if thk > 0.0 { thk } else { 4.0 },
            spark_voltage_kv: if kv > 0.0 { kv } else { 12.0 },
        },
        LiningKind::GlassFlake => LiningSystem::GlassFlakeVinylEster {
            thickness_mm: if thk > 0.0 { thk } else { 2.5 },
            resin_base: "酚醛乙烯基酯树脂".to_string(),
            flake_content_percent: 25.0,
            spark_voltage_kv: if kv > 0.0 { kv } else { 10.0 },
        },
    }
}

/// 将 `pv-model::LiningSpec` 映射为 `pv-lining::LiningSystem`（默认 PTFE 走钠化板贴衬口径）
#[must_use]
pub fn lining_spec_to_system(spec: &LiningSpec) -> LiningSystem {
    lining_spec_to_system_with_mode(spec, None)
}

/// 计算单个球面/碟形/球冠封头内表面积（m²，严格区分半球 / 球冠 / 碟形，复用 pv-lining 单一旋转曲面积分公式）
fn dished_head_inner_area_m2(
    head_kind: pv_model::SphericalHeadKind,
    inner_diameter_mm: f64,
    crown_radius_mm: f64,
    knuckle_radius_mm: f64,
    straight_flange_mm: f64,
) -> f64 {
    match head_kind {
        pv_model::SphericalHeadKind::Hemispherical => DishedHeadLiningInput::exact_inner_area_m2(
            inner_diameter_mm,
            crown_radius_mm,
            0.0,
            straight_flange_mm,
            true,
        ),
        pv_model::SphericalHeadKind::SphericalCap => DishedHeadLiningInput::exact_inner_area_m2(
            inner_diameter_mm,
            crown_radius_mm,
            0.0,
            straight_flange_mm,
            false,
        ),
        pv_model::SphericalHeadKind::Torispherical => {
            let eff_kr = if knuckle_radius_mm > 1e-3 {
                knuckle_radius_mm
            } else {
                inner_diameter_mm * 0.1
            };
            DishedHeadLiningInput::exact_inner_area_m2(
                inner_diameter_mm,
                crown_radius_mm,
                eff_kr,
                straight_flange_mm,
                false,
            )
        }
    }
}

/// 从 `PvDocument` 提取全部内表面几何并核算整机衬胶/衬氟面积与衬层重量（支持显式传入 PTFE 贴衬/紧衬模式）
#[must_use]
pub fn evaluate_document_lining_area_with_mode(
    doc: &PvDocument,
    ptfe_mode: Option<PtfeLiningMode>,
) -> VesselLiningAreaSummary {
    let mut input = VesselLiningAreaInput::default();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    length_mm,
                    ..
                } => {
                    input.cylinders.push((inner_diameter_mm, length_mm));
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    straight_flange_mm,
                    ..
                } => {
                    input
                        .elliptical_heads
                        .push((inner_diameter_mm, straight_flange_mm));
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let area_m2 = dished_head_inner_area_m2(
                        head_kind,
                        inner_diameter_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        straight_flange_mm,
                    );
                    input.dished_heads.push(DishedHeadLiningInput {
                        inner_diameter_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        straight_flange_mm,
                        surface_area_m2: area_m2,
                    });
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm, ..
                } => {
                    input.sphere_shells_di_mm.push(inner_diameter_mm);
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    input.cones.push((d1_mm, d2_mm, thickness_mm, length_mm));
                }
                MainComponentKind::FlatCover {
                    outer_diameter_mm, ..
                } => {
                    input.flat_covers_dia_mm.push(outer_diameter_mm);
                }
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    tube_od_mm,
                    hole_count,
                    ..
                } => {
                    // 管板内衬/耐蚀覆层：按外径保守扣两侧垫片占位宽(8mm)估算有效覆层径，
                    // 默认仅管程侧单面覆层（浮头/U型管式管板常规做法），扣有效穿管孔面积。
                    let ts_input = TubesheetLiningAreaInput {
                        effective_diameter_mm: tubesheet_effective_diameter_mm(
                            outer_diameter_mm,
                            8.0,
                        ),
                        lining_sides: 1,
                        tube_od_mm,
                        tube_pitch_mm: 0.0,
                        hole_count,
                    };
                    let area = compute_tubesheet_lining_area_m2(&ts_input);
                    if area > 0.0 {
                        input.tubesheet_areas_m2.push(area);
                    }
                }
                _ => {}
            }

            for att in &mc.attachments {
                if let AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    angle_deg,
                    is_manhole,
                    ref flange_spec,
                    ..
                } = att.kind
                {
                    let (ri_mm, ro_mm) =
                        flange_spec.effective_pipe_radii_mm(dn_mm, wall_thickness_mm, is_manhole);
                    let pipe_od = ro_mm * 2.0;
                    let pipe_thk = (ro_mm - ri_mm).max(1.0);
                    let dn_u = dn_mm.round().max(0.0) as u32;
                    let flare_od = pv_standards::find_lining_flange_spec(dn_u)
                        .map_or(0.0, |spec| spec.flare_od_mm);
                    input.nozzles.push(NozzleLiningInput {
                        tag: att.name.clone(),
                        pipe_od_mm: pipe_od,
                        pipe_thickness_mm: pipe_thk,
                        projection_len_mm: projection_mm,
                        internal_projection_mm: flange_spec.internal_projection_mm.max(0.0),
                        clock_angle_deg: angle_deg,
                        flange_lining_lip_od_mm: flare_od,
                        internal_corner_radius_r_mm: 8.0,
                    });
                }
            }
        }
    }

    let eff_mode = ptfe_mode.unwrap_or_else(|| infer_document_ptfe_mode(doc));
    let system = lining_spec_to_system_with_mode(&doc.lining, Some(eff_mode));
    LiningLayoutEngine::compute_vessel_lining_area(&input, &system)
}

/// 从 `PvDocument` 提取全部内表面几何并核算整机衬胶/衬氟面积与衬层重量
#[must_use]
pub fn evaluate_document_lining_area(doc: &PvDocument) -> VesselLiningAreaSummary {
    evaluate_document_lining_area_with_mode(doc, None)
}

/// 为 `PvDocument` 生成标准化湖阳内衬制造工艺卡
#[must_use]
pub fn build_document_lining_card(doc: &PvDocument) -> Option<LiningFabricationCard> {
    let eff_mode = infer_document_ptfe_mode(doc);
    let system = lining_spec_to_system_with_mode(&doc.lining, Some(eff_mode));
    LiningProcessEngine::generate_fabrication_card(&doc.meta.equipment_tag, &system)
}

/// 计算半球形 / 碟形 / 球冠形封头的内部有效容积（m³，含直边段）
#[must_use]
pub fn spherical_dished_head_volume_m3(
    head_kind: pv_model::SphericalHeadKind,
    inner_diameter_mm: f64,
    crown_radius_mm: f64,
    knuckle_radius_mm: f64,
    straight_flange_mm: f64,
) -> f64 {
    if !inner_diameter_mm.is_finite() || inner_diameter_mm <= 0.0 {
        return 0.0;
    }
    let r_m = (inner_diameter_mm * 0.5) / 1000.0;
    let sf_m = if straight_flange_mm.is_finite() {
        straight_flange_mm.max(0.0) / 1000.0
    } else {
        0.0
    };
    let sf_vol = PI * r_m * r_m * sf_m;
    let dome_h_mm = pv_model::spherical_head_dome_height_mm(
        head_kind,
        inner_diameter_mm,
        crown_radius_mm,
        knuckle_radius_mm,
    );
    let h_m = dome_h_mm.max(0.0) / 1000.0;
    let dish_vol = match head_kind {
        pv_model::SphericalHeadKind::Hemispherical => (2.0 / 3.0) * PI * r_m * r_m * r_m,
        pv_model::SphericalHeadKind::SphericalCap => PI * h_m * (3.0 * r_m * r_m + h_m * h_m) / 6.0,
        pv_model::SphericalHeadKind::Torispherical => (2.0 / 3.0) * PI * r_m * r_m * h_m,
    };
    dish_vol + sf_vol
}

/// 解析计算 `PvDocument` 的总几何内容积（m³）与最大主壳体内径（mm）
///
/// 优先消费 `pv-kernel` 写入 `doc` 的构件计算快照（`ComponentComputedSnapshot.internal_volume_m3`）
/// 以确保下游工程计算与三维模型单一真源一致；未求值文档自动回退至解析公式。
#[must_use]
pub fn document_internal_volume_and_max_di(doc: &PvDocument) -> (f64, f64) {
    let mut vol = 0.0;
    let mut max_di = 0.0_f64;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let snap_vol = doc
                .get_computed_snapshot(mc.id)
                .map(|s| s.internal_volume_m3)
                .filter(|v| v.is_finite() && *v >= 0.0);
            match mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    length_mm,
                    ..
                } => {
                    vol += snap_vol.unwrap_or_else(|| {
                        cylinder_internal_volume_m3(inner_diameter_mm, length_mm)
                    });
                    max_di = max_di.max(inner_diameter_mm);
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    straight_flange_mm,
                    ..
                } => {
                    vol += snap_vol.unwrap_or_else(|| {
                        elliptical_head_2to1_volume_m3(inner_diameter_mm, straight_flange_mm)
                    });
                    max_di = max_di.max(inner_diameter_mm);
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    vol += snap_vol.unwrap_or_else(|| {
                        spherical_dished_head_volume_m3(
                            head_kind,
                            inner_diameter_mm,
                            crown_radius_mm,
                            knuckle_radius_mm,
                            straight_flange_mm,
                        )
                    });
                    max_di = max_di.max(inner_diameter_mm);
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    vol += snap_vol.unwrap_or_else(|| {
                        let (_, inner_vol, _, _) =
                            cone_props(d1_mm, d2_mm, thickness_mm, length_mm);
                        inner_vol
                    });
                    max_di = max_di.max(d1_mm.max(d2_mm));
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm, ..
                } => {
                    vol += snap_vol.unwrap_or_else(|| {
                        let r_m = (inner_diameter_mm * 0.5) / 1000.0;
                        (4.0 / 3.0) * PI * r_m * r_m * r_m
                    });
                    max_di = max_di.max(inner_diameter_mm);
                }
                _ => {}
            }
        }
    }
    (vol, max_di)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P0 回归：内衬密度必须只有 pv-standards 一个真值源，
    /// pv-model 侧（GUI/风载）与 pv-lining 侧（报价）不得出现双口径。
    #[test]
    fn lining_density_has_single_source_across_model_and_lining() {
        for kind in LiningKind::ALL {
            let spec = LiningSpec {
                kind,
                thickness_mm: 4.0,
                spark_test_kv: 10.0,
                vent_hole: false,
                extend_bolts: false,
            };
            let model_density = kind.density_kg_m3();
            let lining_density = lining_spec_to_system(&spec).density_kg_m3();
            assert_eq!(
                model_density, lining_density,
                "内衬 {:?} 出现密度双口径: model={}, lining={}",
                kind, model_density, lining_density
            );
        }
    }

    /// P1 回归：护栏高度必须随标准/标高取值，批量规划不能 20 层恒 1050
    #[test]
    fn batch_platform_guardrail_follows_standard_and_elevation() {
        let cfg = TowerPlatformBatchConfig {
            levels: 20,
            start_elevation_mm: 3200.0,
            level_spacing_mm: 4000.0,
            ..Default::default()
        };
        let plan = LadderPlatformPlanner::batch_generate_tower_platforms(&cfg);
        assert!(!plan.platforms.is_empty(), "批量规划应含平台");
        let top = &plan.platforms[plan.platforms.len() - 1];
        assert!(
            (top.elevation_mm - 79_200.0).abs() < 1e-6,
            "第 20 层标高应为 79200mm"
        );
        assert_eq!(
            top.guardrail_height_mm,
            guardrail_height_for_standard(&cfg.standard_code, top.elevation_mm),
            "顶层护栏高度必须与弹窗/标准口径一致（≥20m 取 1200）"
        );
        assert_eq!(top.guardrail_height_mm, 1200.0);
        assert_eq!(
            guardrail_height_for_standard("D-CV510901C-2024", 3200.0),
            1200.0
        );
    }

    #[test]
    fn document_internal_volume_prefers_computed_snapshot_ssot() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let target_ids: Vec<pv_model::NodeId> = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter().map(|mc| mc.id))
            .collect();
        for id in &target_ids {
            doc.set_computed_snapshot(
                *id,
                &pv_model::ComponentComputedSnapshot {
                    internal_volume_m3: 1.0,
                    ..Default::default()
                },
            );
        }
        let chamber_count = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .filter(|mc| {
                matches!(
                    mc.kind,
                    MainComponentKind::Cylinder { .. }
                        | MainComponentKind::EllipticalHead { .. }
                        | MainComponentKind::SphericalDishedHead { .. }
                        | MainComponentKind::Cone { .. }
                        | MainComponentKind::SphereShell { .. }
                )
            })
            .count();
        let (vol, max_di) = document_internal_volume_and_max_di(&doc);
        assert!(max_di > 0.0);
        assert!(
            (vol - chamber_count as f64).abs() < 1e-9,
            "内容积应优先消费模型计算快照（期望 {chamber_count}，实际 {vol}）"
        );
    }

    #[test]
    fn test_lining_area_covers_sphere_and_dished_head() {
        let mut doc = pv_model::presets::preset_spherical_tank();
        doc.lining = LiningSpec {
            kind: LiningKind::Ptfe,
            thickness_mm: 4.0,
            spark_test_kv: 15.0,
            vent_hole: true,
            extend_bolts: true,
        };
        let sphere_sum = evaluate_document_lining_area(&doc);
        assert!(
            sphere_sum.sphere_shell_area_m2 > 200.0,
            "球罐球壳衬里面积应覆盖 π·Di²，实际 {}",
            sphere_sum.sphere_shell_area_m2
        );

        let mut dished_doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        dished_doc.lining = doc.lining.clone();
        let head_id = dished_doc.alloc_id();
        if let Some(ap) = dished_doc.assemblies.first_mut() {
            ap.main_chain.push(pv_model::MainComponent {
                id: head_id,
                name: "半球封头".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::SphericalDishedHead {
                    head_kind: pv_model::SphericalHeadKind::Hemispherical,
                    inner_diameter_mm: 1600.0,
                    crown_radius_mm: 800.0,
                    knuckle_radius_mm: 0.0,
                    thickness_mm: 14.0,
                    straight_flange_mm: 25.0,
                    flipped: false,
                    standard: "GB/T 25198-2023".to_string(),
                },
                visual: pv_model::PartVisual::default(),
                mfg: pv_model::MfgStatus::default(),
                attachments: Vec::new(),
            });
            // 设置某接管具有内伸长 L2=120mm 及显式 A 配管系列，应显著大于无内伸场景
            if let Some(mc) = ap.main_chain.iter_mut().find(|m| !m.attachments.is_empty())
                && let Some(att) = mc.attachments.iter_mut().find(|a| {
                    matches!(
                        a.kind,
                        AttachmentKind::Nozzle {
                            is_manhole: false,
                            ..
                        }
                    )
                })
                && let AttachmentKind::Nozzle { flange_spec, .. } = &mut att.kind
            {
                flange_spec.internal_projection_mm = 120.0;
                flange_spec.pipe_series = "A".to_string();
            }
        }

        let bonded =
            evaluate_document_lining_area_with_mode(&dished_doc, Some(PtfeLiningMode::SheetBonded));
        let molded =
            evaluate_document_lining_area_with_mode(&dished_doc, Some(PtfeLiningMode::MoldedTight));
        assert!(bonded.head_area_m2 > 4.0);
        assert!(bonded.nozzle_area_m2 > 0.0);
        assert!(
            bonded
                .nozzle_flaring_blanks
                .iter()
                .any(|b| b.pipe_lining_axial_len_mm > 120.0 && b.flaring_lip_od_mm > 0.0)
        );
        assert!((bonded.wastage_factor - 1.15).abs() < 1e-6);
        assert!((molded.wastage_factor - 1.10).abs() < 1e-6);
        assert!(bonded.total_gross_area_m2 > molded.total_gross_area_m2);

        // 验证 SphericalCap(缺省 crown_radius=0 不翻倍整球) 与 Torispherical 精确分段积分面积
        let cap_zero = dished_head_inner_area_m2(
            pv_model::SphericalHeadKind::SphericalCap,
            1000.0,
            0.0,
            0.0,
            0.0,
        );
        assert!(
            cap_zero > 1.2 && cap_zero < 1.65,
            "SphericalCap 缺省 Ri 不得翻倍成整球面积(3.14 m²)，实际 {cap_zero}"
        );
        let cap_1000 = dished_head_inner_area_m2(
            pv_model::SphericalHeadKind::SphericalCap,
            1000.0,
            1000.0,
            0.0,
            0.0,
        );
        assert!((cap_1000 - 0.8418).abs() < 0.01);

        let tori = dished_head_inner_area_m2(
            pv_model::SphericalHeadKind::Torispherical,
            1000.0,
            1000.0,
            100.0,
            0.0,
        );
        assert!(
            (tori - 0.9900).abs() < 0.01,
            "Di=1000/Ri=1000/r=100 碟形精确积分面积应约 0.990 m²，实际 {tori}"
        );
    }

    /// 端到端回归：换热器管板内衬/覆层面积不得归零（U 型管换热器 preset 含 1 块
    /// 管板 outer=1180/tube_od=25/hole_count=540，有效覆层面积应约 0.79 m²）
    #[test]
    fn test_exchanger_tubesheet_lining_area_not_zero() {
        let mut doc = pv_model::presets::preset_u_tube_exchanger();
        doc.lining = LiningSpec {
            kind: LiningKind::Ptfe,
            thickness_mm: 4.0,
            spark_test_kv: 15.0,
            vent_hole: true,
            extend_bolts: true,
        };
        let with_ts = evaluate_document_lining_area(&doc);
        assert!(
            with_ts.tubesheet_area_m2 > 0.5,
            "换热器管板覆层面积不得归零，实际 {}",
            with_ts.tubesheet_area_m2
        );

        // 手工核算口径：有效径 1180-2*8=1164 → 毛面 PI/4*1.164^2≈1.0647 m²；
        // 扣 540 孔 PI/4*25.5^2*540≈0.2758 m² → 净约 0.7889 m²
        let expected = PI / 4.0 * (1.164_f64.powi(2) - 540.0 * 0.0255_f64.powi(2));
        assert!(
            (with_ts.tubesheet_area_m2 - expected).abs() < 1e-9,
            "管板面积与手工核算不符：计算 {} vs 期望 {}",
            with_ts.tubesheet_area_m2,
            expected
        );

        // 剔除管板后整机总面积应精确减少管板覆层面积
        let mut doc_no_ts = doc.clone();
        for ap in &mut doc_no_ts.assemblies {
            ap.main_chain
                .retain(|mc| !matches!(mc.kind, MainComponentKind::Tubesheet { .. }));
        }
        let without_ts = evaluate_document_lining_area(&doc_no_ts);
        assert!(
            without_ts.tubesheet_area_m2 == 0.0,
            "剔除管板后管板面积应为 0"
        );
        assert!(
            with_ts.total_net_area_m2 - without_ts.total_net_area_m2 - with_ts.tubesheet_area_m2
                < 1e-9,
            "整机面积差应恰等于管板覆层面积"
        );
    }
}
