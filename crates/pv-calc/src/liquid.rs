//! 液位体积与充液质量核算引擎（适配 HuyangPV 多装配点 `PvDocument`）
//!
//! - 立式设备：2:1 椭圆封头椭球缺解析积分 + 球缺解析积分 + 圆筒分段 + 锥壳截面积分
//! - 卧式设备：圆柱弓形精确 + 封头按弓形面积占比缩放
//! - 水饱和蒸气压：Antoine 双段方程（Lange's Handbook of Chemistry）

use crate::document_internal_volume_and_max_di;
use pv_geom::formulas::elliptical_head_2to1_volume_m3;
use pv_model::{AssemblyPoint, MainComponentKind, Orientation, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 液位核算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiquidLevelResult {
    /// 液位高度（自设备最低点起，mm）
    pub level_mm: f64,
    /// 液体体积（m³）
    pub volume_m3: f64,
    /// 充液质量（kg，= 体积 × 密度）
    pub mass_kg: f64,
    /// 容积充满率（0~1，相对内部总容积）
    pub fill_ratio: f64,
}

/// 椭球缺曲面部分体积：从曲面顶点起深度 `depth_mm` 处的部分体积（m³）
///
/// 椭球方程 `x²/r² + y²/r² + z²/b² = 1`，自顶点向下深度 `h` 的切片体积
/// `V(h) = πr²(h²/b − h³/(3b²))`（对 `z∈[b−h, b]` 积分：`πr²/b²·(bh² − h³/3)`）；
/// `h = b` 时精确退化为标准椭球半体积 `(2/3)πr²b`；`h→0` 时 `V ∝ h²`
/// （顶点截面为零，dV/dh(0)=0）。
#[must_use]
pub fn elliptical_dish_partial_volume_m3(
    inner_diameter_mm: f64,
    crown_depth_mm: f64,
    depth_mm: f64,
) -> f64 {
    let r_m = (inner_diameter_mm * 0.5) / 1000.0;
    let b_m = crown_depth_mm / 1000.0;
    if r_m <= 0.0 || b_m <= 0.0 || depth_mm <= 0.0 {
        return 0.0;
    }
    let h_m = (depth_mm / 1000.0).min(b_m);
    PI * r_m * r_m * (h_m * h_m / b_m - (h_m * h_m * h_m) / (3.0 * b_m * b_m))
}

/// 球缺部分体积：半径 `r_mm`，从球底起高度 `depth_mm` 的体积（m³）：`π h² (R - h/3)`
#[must_use]
pub fn spherical_cap_volume_m3(inner_diameter_mm: f64, depth_mm: f64) -> f64 {
    let r_m = (inner_diameter_mm * 0.5) / 1000.0;
    if r_m <= 0.0 || depth_mm <= 0.0 {
        return 0.0;
    }
    let h_m = (depth_mm / 1000.0).clamp(0.0, 2.0 * r_m);
    PI * h_m * h_m * (r_m - h_m / 3.0)
}

/// 计算单条立式装配点在绝对高度区间 `[0, level_mm]` 内的充液体积与总高度
fn vertical_assembly_volume_and_height(ap: &AssemblyPoint, level_mm: f64) -> (f64, f64) {
    let mut cursor_z = 0.0_f64;
    let mut vol = 0.0_f64;

    for mc in &ap.main_chain {
        match mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                length_mm,
                ..
            } => {
                let z0 = cursor_z;
                let z1 = z0 + length_mm.max(0.0);
                let fill = (level_mm - z0).clamp(0.0, length_mm.max(0.0));
                if fill > 0.0 {
                    let r_m = (inner_diameter_mm * 0.5) / 1000.0;
                    vol += PI * r_m * r_m * (fill / 1000.0);
                }
                cursor_z = z1;
            }
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                flipped,
                ..
            } => {
                let crown = inner_diameter_mm * 0.25;
                let sf = straight_flange_mm.max(0.0);
                let total_h = crown + sf;
                let z0 = cursor_z;
                let r_m = (inner_diameter_mm * 0.5) / 1000.0;

                if level_mm > z0 {
                    let local_h = (level_mm - z0).min(total_h);
                    if flipped {
                        // 下封头：先填曲面（自底向上），再填直边
                        let dish_h = local_h.min(crown);
                        vol += elliptical_dish_partial_volume_m3(inner_diameter_mm, crown, dish_h);
                        let sf_h = (local_h - crown).max(0.0).min(sf);
                        vol += PI * r_m * r_m * (sf_h / 1000.0);
                    } else {
                        // 上封头：先填直边，再填倒扣曲面（积分自赤道向上 = 满曲面 - 顶部空缺曲面）
                        let sf_h = local_h.min(sf);
                        vol += PI * r_m * r_m * (sf_h / 1000.0);
                        let dish_h = (local_h - sf).max(0.0).min(crown);
                        if dish_h > 0.0 {
                            let full_dish =
                                elliptical_dish_partial_volume_m3(inner_diameter_mm, crown, crown);
                            let empty_top = elliptical_dish_partial_volume_m3(
                                inner_diameter_mm,
                                crown,
                                crown - dish_h,
                            );
                            vol += (full_dish - empty_top).max(0.0);
                        }
                    }
                }
                cursor_z += total_h;
            }
            MainComponentKind::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                crown_radius_mm,
                knuckle_radius_mm,
                straight_flange_mm,
                flipped,
                ..
            } => {
                let dome_h = pv_model::spherical_head_dome_height_mm(
                    head_kind,
                    inner_diameter_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                );
                let sf = straight_flange_mm.max(0.0);
                let total_h = dome_h + sf;
                let z0 = cursor_z;
                let r_m = (inner_diameter_mm * 0.5) / 1000.0;
                let dish_partial = |depth_mm: f64| -> f64 {
                    match head_kind {
                        pv_model::SphericalHeadKind::Hemispherical => {
                            spherical_cap_volume_m3(inner_diameter_mm, depth_mm)
                        }
                        pv_model::SphericalHeadKind::SphericalCap => {
                            let d_cap = (crown_radius_mm.max(inner_diameter_mm * 0.5 + 1.0)) * 2.0;
                            spherical_cap_volume_m3(d_cap, depth_mm)
                        }
                        pv_model::SphericalHeadKind::Torispherical => {
                            elliptical_dish_partial_volume_m3(inner_diameter_mm, dome_h, depth_mm)
                        }
                    }
                };
                if level_mm > z0 {
                    let local_h = (level_mm - z0).min(total_h);
                    if flipped {
                        let dish_h = local_h.min(dome_h);
                        vol += dish_partial(dish_h);
                        let sf_h = (local_h - dome_h).max(0.0).min(sf);
                        vol += PI * r_m * r_m * (sf_h / 1000.0);
                    } else {
                        let sf_h = local_h.min(sf);
                        vol += PI * r_m * r_m * (sf_h / 1000.0);
                        let dish_h = (local_h - sf).max(0.0).min(dome_h);
                        if dish_h > 0.0 {
                            let full_dish = dish_partial(dome_h);
                            let empty_top = dish_partial(dome_h - dish_h);
                            vol += (full_dish - empty_top).max(0.0);
                        }
                    }
                }
                cursor_z += total_h;
            }
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                length_mm,
                ..
            } => {
                let len = length_mm.max(0.0);
                let z0 = cursor_z;
                let fill = (level_mm - z0).clamp(0.0, len);
                if fill > 0.0 && len > 0.0 {
                    let r1 = d1_mm * 0.5;
                    let r2 = d2_mm * 0.5;
                    let r_top = r1 + (r2 - r1) * (fill / len);
                    let ra = r1 / 1000.0;
                    let rb = r_top / 1000.0;
                    let h_m = fill / 1000.0;
                    vol += PI * h_m * (ra * ra + ra * rb + rb * rb) / 3.0;
                }
                cursor_z += len;
            }
            MainComponentKind::SphereShell {
                inner_diameter_mm, ..
            } => {
                let d = inner_diameter_mm.max(0.0);
                let fill = (level_mm - cursor_z).clamp(0.0, d);
                vol += spherical_cap_volume_m3(d, fill);
                cursor_z += d;
            }
            _ => {
                // 法兰/垫片/管板/平盖/裙座等不计有效盛液容积，但推进轴向坐标（裙座除外）
                if !matches!(mc.kind, MainComponentKind::Skirt { .. }) {
                    cursor_z += mc.kind.axial_advance_mm();
                }
            }
        }
    }

    (vol, cursor_z)
}

/// 卧式装配点充液体积（各段圆柱按各自内径弓形精确积分 + 封头/锥壳按弓形面积占比缩放）
fn horizontal_assembly_volume_and_height(ap: &AssemblyPoint, level_mm: f64) -> (f64, f64) {
    let mut max_di = 0.0_f64;
    let mut cyl_segments: Vec<(f64, f64)> = Vec::new();
    let mut other_vol_m3 = 0.0_f64;

    for mc in &ap.main_chain {
        match mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                length_mm,
                ..
            } if inner_diameter_mm > 0.0 => {
                max_di = max_di.max(inner_diameter_mm);
                cyl_segments.push((inner_diameter_mm, length_mm.max(0.0) / 1000.0));
            }
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                ..
            } if inner_diameter_mm > 0.0 => {
                max_di = max_di.max(inner_diameter_mm);
                other_vol_m3 += elliptical_head_2to1_volume_m3(inner_diameter_mm, straight_flange_mm);
            }
            MainComponentKind::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                crown_radius_mm,
                knuckle_radius_mm,
                straight_flange_mm,
                ..
            } if inner_diameter_mm > 0.0 => {
                max_di = max_di.max(inner_diameter_mm);
                other_vol_m3 += crate::spherical_dished_head_volume_m3(
                    head_kind,
                    inner_diameter_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                );
            }
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => {
                max_di = max_di.max(d1_mm.max(d2_mm));
                let (_, inner_vol, _, _) =
                    pv_geom::formulas::cone_props(d1_mm, d2_mm, thickness_mm, length_mm);
                other_vol_m3 += inner_vol;
            }
            _ => {}
        }
    }

    if max_di <= 0.0 {
        return (0.0, 0.0);
    }
    let circle_fill_ratio = |di_mm: f64, local_h_mm: f64| -> f64 {
        let r_m = (di_mm * 0.5) / 1000.0;
        if r_m <= 0.0 {
            return 0.0;
        }
        let h_m = (local_h_mm / 1000.0).clamp(0.0, 2.0 * r_m);
        let clamped = ((r_m - h_m) / r_m).clamp(-1.0, 1.0);
        let area = r_m * r_m * clamped.acos()
            - (r_m - h_m) * (2.0 * r_m * h_m - h_m * h_m).max(0.0).sqrt();
        let full_area = PI * r_m * r_m;
        if full_area > 0.0 {
            (area / full_area).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };

    let mut vol = 0.0_f64;
    for (di_mm, len_m) in cyl_segments {
        let r_m = (di_mm * 0.5) / 1000.0;
        // 卧式同轴容器：小径筒节底部高于最大筒节底部 (max_di - di) / 2
        let local_h = level_mm - (max_di - di_mm) * 0.5;
        let ratio = circle_fill_ratio(di_mm, local_h);
        vol += PI * r_m * r_m * len_m * ratio;
    }
    let global_ratio = circle_fill_ratio(max_di, level_mm);
    vol += other_vol_m3 * global_ratio;
    (vol, max_di)
}

/// 获取文档最大有效液位高度（mm）
#[must_use]
pub fn document_max_level_mm(doc: &PvDocument) -> f64 {
    let mut max_h = 0.0_f64;
    for ap in &doc.assemblies {
        let (_, h) = match ap.orientation {
            Orientation::Horizontal => horizontal_assembly_volume_and_height(ap, 0.0),
            Orientation::Vertical | Orientation::Tilted { .. } => {
                vertical_assembly_volume_and_height(ap, 0.0)
            }
        };
        max_h = max_h.max(h);
    }
    max_h
}

/// 计算 `PvDocument` 在指定液位下的充液体积与质量
#[must_use]
pub fn liquid_level_for_document(
    doc: &PvDocument,
    level_mm: f64,
    fluid_density_kg_m3: f64,
) -> LiquidLevelResult {
    let (total_vol, _) = document_internal_volume_and_max_di(doc);
    let max_level = document_max_level_mm(doc);
    let clamped_level = if level_mm.is_finite() {
        level_mm.clamp(0.0, max_level)
    } else {
        0.0
    };
    let safe_density = if fluid_density_kg_m3.is_finite() {
        fluid_density_kg_m3.max(0.0)
    } else {
        0.0
    };

    let mut vol_m3 = 0.0_f64;
    for ap in &doc.assemblies {
        let (v, _) = match ap.orientation {
            Orientation::Horizontal => horizontal_assembly_volume_and_height(ap, clamped_level),
            Orientation::Vertical | Orientation::Tilted { .. } => {
                vertical_assembly_volume_and_height(ap, clamped_level)
            }
        };
        vol_m3 += v;
    }

    let vol_m3 = vol_m3.min(total_vol.max(0.0));
    LiquidLevelResult {
        level_mm: clamped_level,
        volume_m3: vol_m3,
        mass_kg: vol_m3 * safe_density,
        fill_ratio: if total_vol > 0.0 {
            vol_m3 / total_vol
        } else {
            0.0
        },
    }
}

/// 水饱和蒸气压（Antoine 方程，双段参数，Lange's Handbook of Chemistry）
///
/// `log10(P/mmHg) = A - B / (C + t℃)`；适用范围 `0~374℃`，超出返回 `None`。
#[must_use]
pub fn sat_vapor_pressure_mpa(temp_c: f64) -> Option<f64> {
    if !(0.0..=374.0).contains(&temp_c) {
        return None;
    }
    let (a, b, c) = if temp_c < 99.0 {
        (8.07131, 1730.63, 233.426)
    } else {
        (8.14019, 1810.94, 244.485)
    };
    let log_p_mmhg = a - b / (c + temp_c);
    let p_mpa = 10f64.powf(log_p_mmhg) * 133.322 / 1e6;
    Some(p_mpa)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn vertical_tank_empty_and_full_match_total_volume() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let (total_vol, _) = document_internal_volume_and_max_di(&doc);
        let max_h = document_max_level_mm(&doc);

        let empty = liquid_level_for_document(&doc, 0.0, 1000.0);
        assert!(empty.volume_m3 < 1e-9);

        let full = liquid_level_for_document(&doc, max_h, 1000.0);
        assert!((full.volume_m3 - total_vol).abs() / total_vol < 1e-5);
        assert!((full.fill_ratio - 1.0).abs() < 1e-5);
    }

    #[test]
    fn elliptical_dish_partial_matches_full_at_crown() {
        let di = 1400.0;
        let crown = di * 0.25;
        let partial = elliptical_dish_partial_volume_m3(di, crown, crown);
        let expected = elliptical_head_2to1_volume_m3(di, 0.0);
        assert!((partial - expected).abs() / expected < 1e-9);
    }

    /// 非退化手算锚点（审核 A1）：V(h)=πr²(h²/b − h³/3b²)，DN1400、b=0.35 m、r=0.7 m。
    ///
    /// 手算（分数精确，πr² = 1.5393804002590）：
    /// - h=0.25b=0.0875：h²/b=980/44800=0.021875；h³/3b²=(343/512000)·(400/147)=2800/1536000≈0.0018229167；
    ///   V=1.5393804×0.0200520833≈0.030868 m³
    /// - h=0.5b=0.175：h²/b=0.0875；h³/3b²=2800/192000≈0.0145833333；
    ///   V=1.5393804×0.0729166667≈0.112246 m³
    /// - h=0.75b=0.2625：h²/b=0.196875；h³/3b²=25200/512000=0.04921875；
    ///   V=1.5393804×0.14765625≈0.227299 m³
    ///
    /// 旧错公式（πr²(h−h³/3b²)）在同点分别给 0.131891/0.246935/0.328321 m³——
    /// 本测试即防回退到旧式的回归锚点（h=b 退化点两式同值，无法区分，见 crown 测试的局限）。
    #[test]
    fn elliptical_dish_partial_nondegenerate_hand_calc_anchors() {
        let di = 1400.0;
        let crown = di * 0.25; // b = 0.35 m
        let cases = [
            (0.25, 0.030868),
            (0.5, 0.112246),
            (0.75, 0.227299),
        ];
        for (frac, expected) in cases {
            let v = elliptical_dish_partial_volume_m3(di, crown, crown * frac);
            assert!(
                (v - expected).abs() / expected < 1e-4,
                "frac={frac}: got {v}, expected {expected}"
            );
        }
    }

    /// 物理性质锚点（审核 A1）：顶点截面为零 → h→0 时 V ∝ h²，V(2h)/V(h)→4。
    /// 旧错公式在 h→0 处 V ∝ h（dV/dh(0)=πr²>0），此测试同样防回退。
    #[test]
    fn elliptical_dish_partial_quadratic_near_vertex() {
        let di = 1400.0;
        let crown = di * 0.25;
        let eps = crown * 0.001;
        let v1 = elliptical_dish_partial_volume_m3(di, crown, eps);
        let v2 = elliptical_dish_partial_volume_m3(di, crown, 2.0 * eps);
        let ratio = v2 / v1;
        // 精确值 (4−8u/3)/(1−u/3)，u=0.001 → 3.99867
        assert!((ratio - 4.0).abs() < 0.005, "ratio={ratio}");
        assert!(v1 > 0.0);
    }

    #[test]
    fn sat_vapor_pressure_known_points() -> Result<(), String> {
        let p100 = sat_vapor_pressure_mpa(100.0).ok_or("100℃ 应在适用范围内")?;
        assert!((p100 - 0.101_325).abs() / 0.101_325 < 0.01);
        assert!(sat_vapor_pressure_mpa(-1.0).is_none());
        assert!(sat_vapor_pressure_mpa(380.0).is_none());
        Ok(())
    }
}
