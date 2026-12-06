//! 塔式容器风载荷、抗震与裙座/地脚螺栓座校核输入组装（NB/T 47041-2014）

use crate::tower_wind::{TowerWindSeismicEngine, TowerWindSeismicInput, TowerWindSeismicResult};
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;

/// 构造螺栓座校输入所需的裙座几何（避免入参超过 clippy 上限）
struct SkirtDimsForChair<'a> {
    bottom_diameter_mm: f64,
    thickness_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thickness_mm: f64,
    anchor_bolt_count: u32,
    anchor_bolt_size: &'a str,
    anchor_bolt_circle_mm: f64,
    bolt_d_mm: f64,
}

/// 螺栓座材料属性（设计温度下）
struct ChairMaterialProps {
    allowable_stress_mpa: f64,
    elastic_modulus_mpa: f64,
}

/// 由裙座螺栓座配置构造 NB/T 47041-2014 图 21 的几何与材料输入。
///
/// 派生尺寸（筋板径向宽度、筋板切向间距）取自 `pv_model::skirt_chair_steel`——与 3D 内核
/// 同一真源；筋板长度 lk 取筋板高度（与 3D 建模一致）；单螺栓筋板数 n1 取 2（与内核每螺栓
/// 两块筋板一致）。材料许用应力与弹性模量取自裙座材料（螺栓座通常同材质）。
fn build_chair_geometry_input(
    skirt: &SkirtDimsForChair<'_>,
    chair_spec: &pv_model::SkirtChairSpec,
    material: &ChairMaterialProps,
) -> Option<crate::tower_wind::ChairGeometryInput> {
    use crate::tower_wind::ChairGeometryInput;
    let kind = chair_spec.chair_type.trim();
    if kind.is_empty() || kind == "单环板" || material.allowable_stress_mpa <= 0.0 {
        return None;
    }
    let skirt_od_mm = skirt.bottom_diameter_mm + 2.0 * skirt.thickness_mm;
    let steel = pv_model::skirt_chair_steel_for_bolt(
        skirt.bottom_diameter_mm,
        skirt_od_mm,
        skirt.base_ring_od_mm,
        skirt.base_ring_thickness_mm,
        skirt.anchor_bolt_count,
        skirt.anchor_bolt_circle_mm,
        Some(skirt.anchor_bolt_size),
        chair_spec,
    )?;
    let pad_width_mm = if steel.pad_width_mm > 0.0 {
        steel.pad_width_mm
    } else {
        (skirt.bolt_d_mm * 2.4).max(75.0)
    };
    Some(ChairGeometryInput {
        rib_length_mm: steel.rib_height_mm,
        rib_width_mm: steel.rib_width_mm,
        rib_thickness_mm: steel.rib_thickness_mm,
        rib_inner_spacing_mm: (2.0 * steel.rib_half_span_mm - steel.rib_thickness_mm).max(10.0),
        pad_width_mm,
        pad_thickness_mm: steel.pad_thickness_mm,
        cap_thickness_mm: steel.cap_thickness_mm,
        ribs_per_bolt: 2,
        is_ring_cap: steel.is_ring_cap,
        has_pad: true,
        rib_allowable_stress_mpa: material.allowable_stress_mpa,
        cap_allowable_stress_mpa: material.allowable_stress_mpa,
        elastic_modulus_mpa: material.elastic_modulus_mpa,
        bolt_nominal_d_mm: skirt.bolt_d_mm,
    })
}

/// 对带裙座的立式塔式容器自动组装 NB/T 47041-2014 风载与抗震输入并执行校核
pub(super) fn evaluate_tower_wind_if_applicable(
    doc: &PvDocument,
    temp_c: f64,
) -> Option<TowerWindSeismicResult> {
    use std::f64::consts::PI;

    let ap = doc
        .assemblies
        .iter()
        .find(|a| a.orientation == Orientation::Vertical)?;

    let skirt_mc = ap
        .main_chain
        .iter()
        .find(|mc| matches!(mc.kind, MainComponentKind::Skirt { .. }))?;

    let MainComponentKind::Skirt {
        bottom_diameter_mm,
        thickness_mm: skirt_thk,
        height_mm: skirt_h,
        base_ring_od_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_size,
        anchor_bolt_circle_mm,
        chair_spec,
        ..
    } = &skirt_mc.kind
    else {
        return None;
    };

    let (shell_id_mm, shell_thickness_mm) = ap
        .main_chain
        .iter()
        .find_map(|mc| match mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                ..
            } => Some((inner_diameter_mm, thickness_mm)),
            _ => None,
        })
        .unwrap_or((*bottom_diameter_mm, *skirt_thk));

    // 累计塔体总高（排除套入裙座的下封头重复高度）并按主构件 + 全部附属件明细计算空塔质量
    let mut total_height_mm = 0.0_f64;
    let mut main_mass_kg = 0.0_f64;
    let mut attachment_mass_kg = 0.0_f64;
    let mut has_tower_internals = false;
    for (idx, mc) in ap.main_chain.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
        let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
        if !nested {
            total_height_mm += mc.kind.axial_advance_mm();
        }
        let rho = if mc.density_kg_m3 > 100.0 {
            mc.density_kg_m3
        } else {
            CARBON_STEEL_DENSITY_KG_M3
        };
        let mc_snap_wt = doc
            .get_computed_snapshot(mc.id)
            .map(|s| s.weight_kg)
            .filter(|w| w.is_finite() && *w >= 0.0);
        main_mass_kg += if let Some(w) = mc_snap_wt {
            w
        } else {
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let d_m = (inner_diameter_mm + thickness_mm) / 1000.0;
                    PI * d_m * (length_mm / 1000.0) * (thickness_mm / 1000.0) * rho
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let di_m = inner_diameter_mm / 1000.0;
                    let t_m = thickness_mm / 1000.0;
                    let area_m2 =
                        1.084 * PI * 0.25 * di_m * di_m + PI * di_m * (straight_flange_mm / 1000.0);
                    area_m2 * t_m * rho
                }
                MainComponentKind::SphericalDishedHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let di_m = inner_diameter_mm / 1000.0;
                    let t_m = thickness_mm / 1000.0;
                    let area_m2 =
                        1.25 * PI * 0.25 * di_m * di_m + PI * di_m * (straight_flange_mm / 1000.0);
                    area_m2 * t_m * rho
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let r1 = d1_mm * 0.5 / 1000.0;
                    let r2 = d2_mm * 0.5 / 1000.0;
                    let slant = (r1 - r2).hypot(length_mm / 1000.0);
                    PI * (r1 + r2) * slant * (thickness_mm / 1000.0) * rho
                }
                MainComponentKind::Skirt {
                    top_diameter_mm,
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    base_ring_od_mm: br_od,
                    base_ring_thickness_mm: br_thk,
                    ..
                } => {
                    let d_avg_m = (top_diameter_mm + bottom_diameter_mm) * 0.5 / 1000.0;
                    let shell_kg =
                        PI * d_avg_m * (height_mm / 1000.0) * (thickness_mm / 1000.0) * rho;
                    let br_kg = if *br_od > *bottom_diameter_mm && *br_thk > 0.0 {
                        let br_id = (bottom_diameter_mm - 240.0).max(100.0);
                        let area_m2 = PI * 0.25 * (br_od * br_od - br_id * br_id) / 1.0e6;
                        area_m2 * (br_thk / 1000.0) * rho
                    } else {
                        0.0
                    };
                    shell_kg + br_kg
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm,
                    outer_diameter_mm,
                    height_mm,
                    ..
                } => {
                    let area_m2 = PI
                        * 0.25
                        * (outer_diameter_mm * outer_diameter_mm
                            - inner_diameter_mm * inner_diameter_mm)
                        / 1.0e6;
                    area_m2 * (height_mm / 1000.0) * 0.55 * rho
                }
                MainComponentKind::FlatCover {
                    outer_diameter_mm,
                    thickness_mm,
                } => {
                    PI * 0.25 * (outer_diameter_mm / 1000.0).powi(2) * (thickness_mm / 1000.0) * rho
                }
                _ => {
                    let d_m = mc.kind.end_diameter_mm() / 1000.0;
                    let h_m = mc.kind.axial_advance_mm() / 1000.0;
                    PI * d_m * h_m * 0.010 * rho
                }
            }
        };

        let parent_d_mm = mc.kind.end_diameter_mm().max(shell_id_mm);
        for att in &mc.attachments {
            if matches!(att.kind, AttachmentKind::TowerInternal { .. }) {
                has_tower_internals = true;
            }
            let att_snap_wt = doc
                .get_computed_snapshot(att.id)
                .map(|s| s.weight_kg)
                .filter(|w| w.is_finite() && *w >= 0.0);
            if let Some(w) = att_snap_wt {
                attachment_mass_kg += w;
                continue;
            }
            let a_rho = if att.density_kg_m3 > 100.0 {
                att.density_kg_m3
            } else {
                CARBON_STEEL_DENSITY_KG_M3
            };
            attachment_mass_kg += match &att.kind {
                AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    has_repad,
                    ..
                } => {
                    let len_m = (projection_mm - parent_d_mm * 0.5).max(150.0) / 1000.0;
                    let pipe_kg =
                        PI * (dn_mm / 1000.0) * (wall_thickness_mm / 1000.0) * len_m * a_rho;
                    pipe_kg * if *has_repad { 1.8 } else { 1.45 }
                }
                AttachmentKind::Platform {
                    sweep_angle_deg,
                    width_mm,
                    ..
                } => {
                    let sweep_rad = sweep_angle_deg.clamp(15.0, 360.0).to_radians();
                    let r_mid_m = (parent_d_mm * 0.5 + width_mm * 0.5) / 1000.0;
                    sweep_rad * r_mid_m * (width_mm / 1000.0) * 65.0
                }
                AttachmentKind::Ladder {
                    start_elevation_mm,
                    end_elevation_mm,
                    is_spiral,
                    has_safety_cage,
                    ..
                } => {
                    let h_m = (end_elevation_mm - start_elevation_mm).abs() / 1000.0;
                    let kg_per_m = if *is_spiral {
                        55.0
                    } else if *has_safety_cage {
                        35.0
                    } else {
                        22.0
                    };
                    h_m * kg_per_m
                }
                AttachmentKind::StiffeningRing {
                    height_mm,
                    thickness_mm,
                    section,
                    ..
                } => section.ring_weight_kg(parent_d_mm, *height_mm, *thickness_mm, a_rho),
                AttachmentKind::InsulationSupportRing {
                    ring_count,
                    ring_width_mm,
                    ring_thickness_mm,
                    ..
                } => {
                    let d_m = (parent_d_mm + ring_width_mm) / 1000.0;
                    f64::from(*ring_count)
                        * PI
                        * d_m
                        * (ring_width_mm / 1000.0)
                        * (ring_thickness_mm / 1000.0)
                        * a_rho
                }
                AttachmentKind::HelicalStrake {
                    height_mm,
                    pitch_mm,
                    starts,
                    width_mm,
                    thickness_mm,
                    ..
                } => {
                    let turns = (height_mm / pitch_mm.max(500.0)).max(0.25);
                    let turn_len_m = (PI * parent_d_mm).hypot(*pitch_mm) / 1000.0;
                    f64::from(*starts)
                        * turns
                        * turn_len_m
                        * (width_mm / 1000.0)
                        * (thickness_mm / 1000.0)
                        * a_rho
                }
                AttachmentKind::TowerInternal {
                    internal_kind,
                    layer_count,
                    layer_thickness_mm,
                    diameter_mm,
                    ..
                } => {
                    has_tower_internals = true;
                    let area_m2 = PI * 0.25 * (diameter_mm / 1000.0).powi(2);
                    let unit_kg_m2 = match internal_kind {
                        pv_model::TowerInternalKind::MeshDemister => 80.0,
                        pv_model::TowerInternalKind::StructuredPacking => {
                            (layer_thickness_mm / 1000.0).max(0.3) * 180.0
                        }
                        pv_model::TowerInternalKind::SieveTray => 55.0,
                    };
                    f64::from(*layer_count) * area_m2 * unit_kg_m2
                }
                AttachmentKind::LiftingLug {
                    count,
                    rated_load_ton,
                    ..
                } => f64::from(*count) * (rated_load_ton * 12.0).max(25.0),
                AttachmentKind::Handhole { dn_mm, .. }
                | AttachmentKind::SightGlass { dn_mm, .. }
                | AttachmentKind::SafetyReliefDevice { dn_mm, .. }
                | AttachmentKind::BreatherAndArrestor { dn_mm, .. }
                | AttachmentKind::DrainAndVentSet { dn_mm, .. } => (dn_mm * 0.18).max(12.0),
                AttachmentKind::LevelGauge {
                    center_distance_mm, ..
                } => 18.0 + (center_distance_mm / 1000.0) * 12.0,
                AttachmentKind::InternalBaffleOrPipe {
                    size_mm,
                    thickness_mm,
                    ..
                } => (size_mm / 1000.0).powi(2) * (thickness_mm / 1000.0) * a_rho * 1.4,
                AttachmentKind::CustomPart {
                    shape,
                    override_weight_kg,
                    ..
                } => override_weight_kg
                    .filter(|w| w.is_finite() && *w >= 0.0)
                    .unwrap_or_else(|| shape.estimated_volume_m3() * a_rho),
                AttachmentKind::CathodicAnode {
                    count,
                    unit_weight_kg,
                    ..
                } => f64::from(*count) * unit_weight_kg,
                AttachmentKind::AgitatorAssembly {
                    motor_power_kw,
                    shaft_length_mm,
                    ..
                } => 120.0 + motor_power_kw * 18.0 + (shaft_length_mm / 1000.0) * 35.0,
                AttachmentKind::NameplateAndGround { .. } => 8.0,
                // 独立拆分节点参考重：支架 2.4 kg、接地板保温型双处 2×0.85 kg（与 3D 同源）
                AttachmentKind::NameplateBracket { .. } => 2.4,
                AttachmentKind::GroundLug { .. } => 1.7,
                _ => 30.0,
            };
        }
    }

    // 叠加特种防腐内衬质量
    let lining_mass_kg =
        if doc.lining.kind != pv_model::LiningKind::None && doc.lining.thickness_mm > 0.0 {
            let lining_area = crate::evaluate_document_lining_area(doc);
            lining_area.total_net_area_m2
                * (doc.lining.thickness_mm / 1000.0)
                * doc.lining.kind.density_kg_m3()
        } else {
            0.0
        };

    let parse_first_f64 = |s: &str| -> Option<f64> {
        let mut buf = String::new();
        for ch in s.chars() {
            if ch.is_ascii_digit() || ch == '.' {
                buf.push(ch);
            } else if !buf.is_empty() {
                break;
            }
        }
        buf.parse::<f64>().ok()
    };

    // 单位由键名显式决定，不再按数值大小猜：
    // - 中文规范键「基本风压Po(Pa)」与 GHPv 导入后的归一化值均为 Pa；
    // - 高惠原生键 BASEWINDPRESSURE 的约定单位为 kN/m²。
    let parse_wind_pressure_pa = |s: &str, legacy_kn: bool| -> Option<f64> {
        let val = parse_first_f64(s)?;
        if !val.is_finite() || val <= 0.0 {
            return None;
        }
        Some(if legacy_kn { val * 1000.0 } else { val })
    };

    let basic_wind_pressure_pa = doc
        .meta
        .extra_params
        .get("基本风压Po(Pa)")
        .and_then(|s| parse_wind_pressure_pa(s, false))
        .or_else(|| {
            doc.meta
                .extra_params
                .get("BASEWINDPRESSURE")
                .and_then(|s| parse_wind_pressure_pa(s, true))
        })
        .unwrap_or(550.0);
    let insulation_thickness_mm = doc
        .meta
        .extra_params
        .get("保温层厚度(mm)")
        .and_then(|s| parse_first_f64(s))
        .or_else(|| {
            doc.meta
                .extra_params
                .get("insuthicknessA")
                .and_then(|s| parse_first_f64(s))
        })
        .or_else(|| {
            doc.meta
                .extra_params
                .get("InsulationLayerA")
                .and_then(|s| parse_first_f64(s))
                // 高惠原生 InsulationLayerA 常为 "0"/"1" 布尔开关，仅 ≥10 时视作毫米厚度
                .filter(|&v| v >= 10.0)
        })
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let (seismic_intensity_deg, seismic_accel_g) = doc
        .meta
        .extra_params
        .get("抗震设防烈度")
        .or_else(|| doc.meta.extra_params.get("SEISMICINTENSITY"))
        .map(|s| {
            let trimmed = s.trim();
            if trimmed.contains("不设防")
                || trimmed.contains("不考虑")
                || trimmed == "无"
                || parse_first_f64(trimmed).is_some_and(|v| v <= 0.0)
            {
                return (0_u8, 0.0_f64);
            }
            let deg = parse_first_f64(trimmed).map_or(7, |v| (v.round() as u8).clamp(6, 9));
            let accel = if trimmed.contains("0.30") || trimmed.contains("0.3g") {
                0.30
            } else if trimmed.contains("0.20") || trimmed.contains("0.2g") {
                0.20
            } else if trimmed.contains("0.15") {
                0.15
            } else if trimmed.contains("0.10") || trimmed.contains("0.1g") {
                0.10
            } else if trimmed.contains("0.05") {
                0.05
            } else {
                match deg {
                    9 => 0.40,
                    8 => 0.20,
                    7 => 0.10,
                    _ => 0.05,
                }
            };
            (deg, accel)
        })
        .unwrap_or((7, 0.10));
    let site_class: u8 = doc
        .meta
        .extra_params
        .get("场地类别")
        .or_else(|| doc.meta.extra_params.get("siteclass"))
        .map(|s| {
            let t = s.trim();
            if t.contains('Ⅳ') || t.contains('4') || t.contains("IV") {
                4
            } else if t.contains('Ⅲ') || t.contains('3') || t.contains("III") {
                3
            } else if t.contains('Ⅱ') || t.contains('2') || t.contains("II") {
                2
            } else if t.contains('Ⅰ') || t.contains('1') || t.starts_with('I') {
                1
            } else {
                2
            }
        })
        .unwrap_or(2);

    // 空塔质量（主壳体 + 全部附属件 + 内衬 + 5% 焊缝/紧固件裕量）
    let empty_weight_kg = ((main_mass_kg + attachment_mass_kg + lining_mass_kg) * 1.05).max(2000.0);
    // 保温层质量（按岩棉/硅酸铝 + 铝皮外护 120 kg/m³ 估算）
    let insulation_mass_kg = if insulation_thickness_mm > 0.0 {
        let d_ins_m = (shell_id_mm + 2.0 * shell_thickness_mm + insulation_thickness_mm) / 1000.0;
        let h_body_m = (total_height_mm - *skirt_h).max(1000.0) / 1000.0;
        PI * d_ins_m * h_body_m * (insulation_thickness_mm / 1000.0) * 120.0
    } else {
        0.0
    };
    // 操作介质质量：基于真实几何内腔容积，区分气液/喷淋/塔盘塔（12% 塔底液封+持液）与满液立式储罐（充装系数，默认 0.85）
    let (internal_vol_m3, _) = crate::document_internal_volume_and_max_di(doc);
    let medium_and_name = format!("{} {}", doc.meta.medium, doc.meta.equipment_name);
    let is_gas_or_spray_tower = has_tower_internals
        || [
            "烟气", "废气", "气体", "空气", "蒸汽", "喷淋", "洗涤", "吸收", "脱硫", "精馏", "解析",
        ]
        .iter()
        .any(|kw| medium_and_name.contains(kw));
    let fill_factor = doc
        .meta
        .extra_params
        .get("充装系数")
        .or_else(|| doc.meta.extra_params.get("fillfactorA"))
        .and_then(|s| parse_first_f64(s))
        .map_or(0.85, |v| v.clamp(0.1, 1.0));
    let holdup_ratio = if is_gas_or_spray_tower {
        0.12
    } else {
        fill_factor
    };
    let fluid_rho = doc.meta.fluid_density_kg_m3.max(1000.0);
    let operating_fluid_kg = internal_vol_m3 * holdup_ratio * fluid_rho;
    let operating_weight_kg = empty_weight_kg + insulation_mass_kg + operating_fluid_kg;

    let bolt_d = parse_first_f64(anchor_bolt_size)
        .unwrap_or(36.0)
        .clamp(16.0, 64.0);
    let skirt_q = crate::handbook::lookup_gb150_material(&skirt_mc.material, *skirt_thk, temp_c);
    let (skirt_st, skirt_e_mpa, skirt_exact, skirt_range) = (
        skirt_q.sigma_t_mpa,
        skirt_q.elastic_modulus_mpa,
        skirt_q.exact_match,
        skirt_q.range_violation,
    );

    let input = TowerWindSeismicInput {
        shell_id_mm,
        shell_thickness_mm,
        insulation_thickness_mm,
        total_height_mm: total_height_mm.max(3000.0),
        skirt_height_mm: *skirt_h,
        skirt_od_mm: bottom_diameter_mm + 2.0 * skirt_thk,
        skirt_thickness_mm: *skirt_thk,
        basic_wind_pressure_pa,
        seismic_intensity_deg,
        seismic_accel_g,
        site_class,
        operating_weight_kg,
        empty_weight_kg,
        anchor_bolt_count: (*anchor_bolt_count).max(8),
        anchor_bolt_diameter_mm: bolt_d,
        anchor_bolt_circle_mm: if *anchor_bolt_circle_mm > *bottom_diameter_mm {
            *anchor_bolt_circle_mm
        } else {
            bottom_diameter_mm + 180.0
        },
        skirt_allowable_stress_mpa: skirt_st,
        bolt_allowable_stress_mpa: 130.0,
        base_ring_od_mm: *base_ring_od_mm,
        base_ring_thickness_mm: *base_ring_thickness_mm,
        concrete_allowable_bearing_mpa: 10.0,
        chair: build_chair_geometry_input(
            &SkirtDimsForChair {
                bottom_diameter_mm: *bottom_diameter_mm,
                thickness_mm: *skirt_thk,
                base_ring_od_mm: *base_ring_od_mm,
                base_ring_thickness_mm: *base_ring_thickness_mm,
                anchor_bolt_count: *anchor_bolt_count,
                anchor_bolt_size: anchor_bolt_size.as_str(),
                anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
                bolt_d_mm: bolt_d,
            },
            chair_spec,
            &ChairMaterialProps {
                allowable_stress_mpa: skirt_st,
                elastic_modulus_mpa: skirt_e_mpa,
            },
        ),
    };
    let mut res = TowerWindSeismicEngine::evaluate(&input);
    // 审核 A4：判定字段为 Option<bool>；裙座材料未核实/超范围时不给出判定（None=未校核），
    // 仅以 note 前缀如实披露阻断原因（evaluate 阶段恒为 None，此处显式重申，
    // 防将来接入标准原文启用判定后漏拦此分支）。
    if !skirt_exact {
        res.skirt_passed = None;
        res.skirt_top_passed = None;
        res.passed = None;
        res.note = format!(
            "⚠ 裙座材料牌号「{}」未命中 GB/T 150.2 标准表，禁止静默按默认钢种放行（待核实许用应力 TBD）；{}",
            skirt_mc.material, res.note
        );
    } else if let Some(reason) = &skirt_range {
        res.skirt_passed = None;
        res.skirt_top_passed = None;
        res.passed = None;
        res.note = format!(
            "⚠ 裙座材料「{}」：{reason}，风震校核结论不成立；{}",
            skirt_mc.material, res.note
        );
    }
    Some(res)
}
