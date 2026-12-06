//! 卧式容器双鞍座 Zick 强度校核输入组装与未校核项披露（NB/T 47042-2014）

use crate::handbook::lookup_gb150_material;
use crate::saddle_zick::{SaddleZickEngine, SaddleZickHeadKind, SaddleZickInput, SaddleZickResult};
use pv_model::{AttachmentKind, MainComponentKind, Orientation, PvDocument, SphericalHeadKind};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use pv_standards::saddle::zick_nbt47042 as zb;
use std::f64::consts::PI;

/// 文档级鞍座 Zick 校核产出（含结果与未校核显式说明）
#[derive(Debug, Default)]
pub(super) struct DocumentSaddleEval {
    /// 适用双鞍座卧式容器时的 Zick 校核结果
    pub result: Option<SaddleZickResult>,
    /// 未满足双鞍座 Zick 前置条件或存在表外未校核分项时的显式披露（阻断 `all_passed`）
    pub unchecked_reasons: Vec<String>,
}

struct SaddleEntry {
    name: String,
    z_global: f64,
    wrap_angle_deg: f64,
    width_mm: f64,
}

/// 对含承重鞍座的 `PvDocument` 自动组装 NB/T 47042-2014 Zick 输入并执行校核；
/// 不满足标准适用条件或超表/非对称时显式记录 `unchecked_reasons`，绝不静默伪造合格。
#[must_use]
pub(super) fn evaluate_saddle_zick_if_applicable(
    doc: &PvDocument,
    temp_c: f64,
) -> DocumentSaddleEval {
    let mut out = DocumentSaddleEval::default();
    let c2 = doc.meta.corr_allow_a_mm.max(0.0);
    let phi = doc.meta.weld_joint_efficiency;
    let fluid_rho = doc.meta.fluid_density_kg_m3.max(1000.0);

    for ap in &doc.assemblies {
        let mut saddles: Vec<SaddleEntry> = Vec::new();
        let mut cyl_start_z: Option<f64> = None;
        let mut cyl_end_z = 0.0_f64;
        let mut primary_cyl: Option<(f64, f64, String)> = None;
        let mut head_info: Option<(SaddleZickHeadKind, f64, f64)> = None;
        let mut z_cursor = 0.0_f64;
        let mut metal_mass_kg = 0.0_f64;

        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm().max(0.0);
            let z_start = if nested {
                (z_cursor - adv).max(0.0)
            } else {
                z_cursor
            };

            let rho = if mc.density_kg_m3 > 100.0 {
                mc.density_kg_m3
            } else {
                CARBON_STEEL_DENSITY_KG_M3
            };
            let snap_wt = doc
                .get_computed_snapshot(mc.id)
                .map(|s| s.weight_kg)
                .filter(|w| w.is_finite() && *w > 0.0);

            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    cyl_start_z = Some(cyl_start_z.map_or(z_start, |s| s.min(z_start)));
                    cyl_end_z = cyl_end_z.max(z_start + *length_mm);
                    if primary_cyl.is_none() {
                        primary_cyl =
                            Some((*inner_diameter_mm, *thickness_mm, mc.material.clone()));
                    }
                    metal_mass_kg += snap_wt.unwrap_or_else(|| {
                        let d_m = (inner_diameter_mm + thickness_mm) / 1000.0;
                        PI * d_m * (length_mm / 1000.0) * (thickness_mm / 1000.0) * rho
                    });
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    if head_info.is_none() {
                        head_info = Some((
                            SaddleZickHeadKind::Elliptical,
                            inner_diameter_mm * 0.25,
                            *thickness_mm,
                        ));
                    }
                    metal_mass_kg += snap_wt.unwrap_or_else(|| {
                        let di_m = inner_diameter_mm / 1000.0;
                        let area = 1.084 * PI * 0.25 * di_m * di_m
                            + PI * di_m * (straight_flange_mm / 1000.0);
                        area * (thickness_mm / 1000.0) * rho
                    });
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    if head_info.is_none() {
                        let zk = match head_kind {
                            SphericalHeadKind::Hemispherical => SaddleZickHeadKind::Hemispherical,
                            SphericalHeadKind::Torispherical | SphericalHeadKind::SphericalCap => {
                                SaddleZickHeadKind::Torispherical
                            }
                        };
                        let hi = pv_model::spherical_head_dome_height_mm(
                            *head_kind,
                            *inner_diameter_mm,
                            *crown_radius_mm,
                            *knuckle_radius_mm,
                        );
                        head_info = Some((zk, hi, *thickness_mm));
                    }
                    metal_mass_kg += snap_wt.unwrap_or_else(|| {
                        let di_m = inner_diameter_mm / 1000.0;
                        let area = 1.25 * PI * 0.25 * di_m * di_m
                            + PI * di_m * (straight_flange_mm / 1000.0);
                        area * (thickness_mm / 1000.0) * rho
                    });
                }
                _ => {
                    if let Some(w) = snap_wt {
                        metal_mass_kg += w;
                    }
                }
            }

            for att in &mc.attachments {
                if let AttachmentKind::Saddle {
                    axial_offset_mm,
                    wrap_angle_deg,
                    width_mm,
                    spec,
                    ..
                } = &att.kind
                {
                    // 跳过立式塔器临时运输鞍座，不混入卧式承重校核
                    if spec.is_transport_saddle {
                        continue;
                    }
                    saddles.push(SaddleEntry {
                        name: att.name.clone(),
                        z_global: z_start + *axial_offset_mm,
                        wrap_angle_deg: *wrap_angle_deg,
                        width_mm: *width_mm,
                    });
                }
            }

            if !nested {
                z_cursor += adv;
            }
        }

        if saddles.is_empty() {
            continue;
        }
        if ap.orientation != Orientation::Horizontal {
            out.unchecked_reasons.push(format!(
                "鞍座「{}」（非卧式装配体，不适用 NB/T 47042 双鞍座 Zick 自动校核）",
                saddles[0].name
            ));
            continue;
        }
        if saddles.len() != 2 {
            out.unchecked_reasons.push(format!(
                "鞍座「{}」（共 {} 座承重鞍座，仅标准双鞍座支持 NB/T 47042 自动校核，单座/多座超静定须人工专项校核）",
                saddles[0].name,
                saddles.len()
            ));
            continue;
        }
        let (Some(z0), Some((di, dn, mat))) = (cyl_start_z, primary_cyl) else {
            out.unchecked_reasons.push(format!(
                "鞍座「{}」（未识别所属卧式圆筒主壳体，Zick 校核未执行）",
                saddles[0].name
            ));
            continue;
        };
        let len = (cyl_end_z - z0).max(0.0);
        if len <= 0.0 || di <= 0.0 || dn <= 0.0 {
            out.unchecked_reasons.push(format!(
                "鞍座「{}」（圆筒几何参数无效，Zick 校核未执行）",
                saddles[0].name
            ));
            continue;
        }

        let mat_q = lookup_gb150_material(&mat, dn, temp_c);
        if !mat_q.exact_match || mat_q.range_violation.is_some() {
            out.unchecked_reasons.push(format!(
                "鞍座 Zick 校核（圆筒材料「{mat}」未命中 GB/T 150.2 标准表或超温超厚，禁止回退放行）"
            ));
            continue;
        }

        let (s_left, s_right) = if saddles[0].z_global <= saddles[1].z_global {
            (&saddles[0], &saddles[1])
        } else {
            (&saddles[1], &saddles[0])
        };
        let a_left = (s_left.z_global - z0).max(0.0);
        let a_right = (cyl_end_z - s_right.z_global).max(0.0);
        let a_eff = a_left.max(a_right);
        let asym_tol = (len * 0.05).max(50.0);
        if (a_left - a_right).abs() > asym_tol {
            out.unchecked_reasons.push(format!(
                "鞍座「{}/{}」非对称布置（左外伸 A1={a_left:.0}mm、右外伸 A2={a_right:.0}mm），按较大 A 初核并须人工复核偏心反力",
                s_left.name, s_right.name
            ));
        }
        if (s_left.wrap_angle_deg - s_right.wrap_angle_deg).abs() > 0.5
            || (s_left.width_mm - s_right.width_mm).abs() > 1.0
        {
            out.unchecked_reasons.push(format!(
                "鞍座「{}/{}」包角或宽度不一致（θ={:.0}°/{:.0}°，b={:.0}/{:.0}mm），须分别专项复核",
                s_left.name,
                s_right.name,
                s_left.wrap_angle_deg,
                s_right.wrap_angle_deg,
                s_left.width_mm,
                s_right.width_mm
            ));
        }

        let (vol_m3, _) = crate::document_internal_volume_and_max_di(doc);
        let total_mass_kg = (metal_mass_kg * 1.15 + vol_m3 * fluid_rho).max(100.0);
        let saddle_load_n = zb::saddle_reaction_force_n(total_mass_kg);
        let (head_kind, hi, head_dn) =
            head_info.unwrap_or((SaddleZickHeadKind::Elliptical, di * 0.25, dn));
        let de = (dn - mat_q.mill_tolerance_mm - c2).max(0.0);
        let dhe = (head_dn - mat_q.mill_tolerance_mm - c2).max(0.0);

        // 注：当前模型 SaddleDetailSpec 尚未存独立垫板厚/宽/包角，默认按无有效垫板保守校核
        let input = SaddleZickInput {
            inner_diameter_mm: di,
            nominal_thickness_mm: dn,
            effective_thickness_mm: de,
            shell_length_mm: len,
            head_depth_mm: hi,
            saddle_offset_a_mm: a_eff,
            wrap_angle_deg: s_left.wrap_angle_deg.min(s_right.wrap_angle_deg),
            saddle_width_b_mm: s_left.width_mm.min(s_right.width_mm),
            saddle_load_n,
            design_pressure_mpa: doc.meta.design_pressure_a_mpa,
            allowable_stress_mpa: mat_q.sigma_t_mpa,
            yield_strength_mpa: mat_q.sigma_20_mpa * 1.5,
            elastic_modulus_mpa: mat_q.elastic_modulus_mpa,
            weld_phi: phi,
            head_kind,
            head_effective_thickness_mm: dhe,
            has_wear_plate: false,
            ..SaddleZickInput::default()
        };
        let res = SaddleZickEngine::evaluate(&input);
        if res.passed.is_none() {
            out.unchecked_reasons.push(format!(
                "鞍座「{}/{}」NB/T 47042 Zick 存在未校核分项：{}",
                s_left.name, s_right.name, res.note
            ));
        }
        out.result = Some(res);
        break;
    }

    out
}
