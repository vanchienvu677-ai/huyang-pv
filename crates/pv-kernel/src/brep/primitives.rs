//! SolidCore 主构件、封闭有理二次 NURBS 封头与精确母壳内腔实体构造器

use super::ensure_solidcore_session;
use pv_model::{MainComponent, MainComponentKind, spherical_head_dome_height_mm};
use solidcore_ops::blend::{Blend, BlendOptions, Corners, blend_ordered};
use solidcore_ops::boolean::{BooleanOp, boolean};
use solidcore_ops::sweep::{Curve, revolve};
use solidcore_ops::{Body, make_cone, make_cylinder, make_sphere};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// 构造中空圆柱筒体实体（利用轴向两端微延避开端面共面退化布尔）
pub fn make_hollow_cylinder_body(ri: f64, ro: f64, height: f64) -> Result<Body, String> {
    ensure_solidcore_session();
    let ro = ro.max(1.0);
    let h = height.max(1.0);
    let outer = make_cylinder([0.0, 0.0, 0.0], ro, h).map_err(|e| format!("建外圆柱失败: {e}"))?;
    if ri <= 0.5 || ri >= ro - 0.1 {
        return Ok(outer);
    }
    let eps = 2.0_f64.min(h * 0.15).max(0.2);
    let inner = make_cylinder([0.0, 0.0, -eps], ri, h + 2.0 * eps)
        .map_err(|e| format!("建内孔柱失败: {e}"))?;
    boolean(outer, inner, BooleanOp::Subtract)
        .map_err(|e| format!("圆柱布尔减孔失败: {e}"))?
        .ok_or_else(|| "圆柱布尔减孔后实体为空".to_string())
}

/// 构造中空圆台/锥壳实体
pub fn make_hollow_cone_body(
    r1_in: f64,
    r1_out: f64,
    r2_in: f64,
    r2_out: f64,
    height: f64,
) -> Result<Body, String> {
    ensure_solidcore_session();
    if (r1_out - r2_out).abs() < 0.05 && (r1_in - r2_in).abs() < 0.05 {
        return make_hollow_cylinder_body(0.5 * (r1_in + r2_in), 0.5 * (r1_out + r2_out), height);
    }
    let h = height.max(1.0);
    let r1_o = r1_out.max(1.0);
    let r2_o = r2_out.max(0.5);
    let outer = if (r1_o - r2_o).abs() < 0.05 {
        make_cylinder([0.0, 0.0, 0.0], r1_o, h).map_err(|e| format!("建锥壳外包失败: {e}"))?
    } else {
        make_cone([0.0, 0.0, 0.0], r1_o, r2_o, h).map_err(|e| format!("建外锥壳失败: {e}"))?
    };

    if r1_in <= 0.5 && r2_in <= 0.5 {
        return Ok(outer);
    }
    let eps = 2.0_f64.min(h * 0.1).max(0.2);
    let slope_r = (r2_in - r1_in) / h;
    let r1_ext = (r1_in - slope_r * eps).max(0.1);
    let r2_ext = (r2_in + slope_r * eps).max(0.1);
    let inner = if (r1_ext - r2_ext).abs() < 0.05 {
        make_cylinder([0.0, 0.0, -eps], r1_ext, h + 2.0 * eps)
            .map_err(|e| format!("建内锥柱失败: {e}"))?
    } else {
        make_cone([0.0, 0.0, -eps], r1_ext, r2_ext, h + 2.0 * eps)
            .map_err(|e| format!("建内锥台失败: {e}"))?
    };
    boolean(outer, inner, BooleanOp::Subtract)
        .map_err(|e| format!("锥壳布尔减孔失败: {e}"))?
        .ok_or_else(|| "锥壳布尔减孔后实体为空".to_string())
}

/// 构造大端/小端带平滑过渡直边与折边圆角（或 B-Rep `blend` 倒圆）的折边锥壳实体
///
/// 先构建带上下短直边的变径回转实体，再利用 SolidCore 实体滚球倒圆算法 `solidcore_ops::blend`
/// 对大端与小端直边交角环线做真三维滚球圆角过渡；若大/小端几何余量不足以容纳给定折边半径，
/// 则稳健退化为标准锥壳实体 `make_hollow_cone_body`。
pub fn make_knuckled_cone_body(
    r1_in: f64,
    r2_in: f64,
    thickness: f64,
    cone_height: f64,
    straight_flange_mm: f64,
    knuckle_radius_mm: f64,
) -> Result<Body, String> {
    ensure_solidcore_session();
    let thk = thickness.max(1.0);
    let sf = straight_flange_mm.max(0.0);
    let h = cone_height.max(10.0);
    if sf < 5.0 || knuckle_radius_mm < 5.0 || (r1_in - r2_in).abs() < 5.0 {
        return make_hollow_cone_body(r1_in, r1_in + thk, r2_in, r2_in + thk, h);
    }

    let r1_out = r1_in + thk;
    let r2_out = r2_in + thk;
    let total_h = h + 2.0 * sf;
    let profile = vec![
        Curve::Line {
            start: [r1_in, 0.0, 0.0],
            end: [r1_out, 0.0, 0.0],
        },
        Curve::Line {
            start: [r1_out, 0.0, 0.0],
            end: [r1_out, 0.0, sf],
        },
        Curve::Line {
            start: [r1_out, 0.0, sf],
            end: [r2_out, 0.0, sf + h],
        },
        Curve::Line {
            start: [r2_out, 0.0, sf + h],
            end: [r2_out, 0.0, total_h],
        },
        Curve::Line {
            start: [r2_out, 0.0, total_h],
            end: [r2_in, 0.0, total_h],
        },
        Curve::Line {
            start: [r2_in, 0.0, total_h],
            end: [r2_in, 0.0, sf + h],
        },
        Curve::Line {
            start: [r2_in, 0.0, sf + h],
            end: [r1_in, 0.0, sf],
        },
        Curve::Line {
            start: [r1_in, 0.0, sf],
            end: [r1_in, 0.0, 0.0],
        },
    ];
    let body = revolve(&profile, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], TAU, true)
        .map_err(|e| format!("旋转构造折边锥壳底坯失败: {e}"))?;

    // 通过边缘几何采样定位位于 z ≈ sf 和 z ≈ sf + h 的折边转角棱边，调用 SolidCore 实体滚球倒圆
    let rounded = round_body_edges_by_z(
        &body,
        &[sf, sf + h],
        2.5,
        knuckle_radius_mm.min(sf * 0.6).min(h * 0.25),
    )
    .map(|(b, _)| b)
    .unwrap_or(body);
    Ok(rounded)
}

/// 按 Z 轴高程匹配选中环边并调用 `solidcore_ops::blend::blend_ordered` 执行真三维实体滚球倒圆
#[must_use]
pub fn round_body_edges_by_z(
    body: &Body,
    target_z_list: &[f64],
    z_tol_mm: f64,
    radius_mm: f64,
) -> Option<(Body, usize)> {
    ensure_solidcore_session();
    if radius_mm < 0.5 || target_z_list.is_empty() {
        return None;
    }
    let work = body.copy().ok()?;
    let order = work.own_order();
    let samples = work.edge_samples(&order, &[0.5]).ok()?;
    let mut selected_edges = Vec::new();
    let mut sizes = Vec::new();
    for (edge_idx, pts) in samples.iter().enumerate() {
        let Some(mid) = pts.first() else {
            continue;
        };
        let z = mid[2];
        if target_z_list.iter().any(|tz| (z - *tz).abs() <= z_tol_mm) {
            selected_edges.push(edge_idx);
            sizes.push(radius_mm);
        }
    }
    if selected_edges.is_empty() {
        return None;
    }
    let blended = blend_ordered(
        &work,
        &order,
        Blend::Round,
        &selected_edges,
        &sizes,
        &[],
        Corners::Filled,
        BlendOptions::default(),
    )
    .ok()?;
    Some((work, blended.made.len()))
}

/// 构造真实壁厚封闭封头旋转实体（支持 2:1 椭圆、半球、碟形/球冠及直边与 `flipped` 朝向）
pub fn make_dome_head_body(
    ri: f64,
    thickness: f64,
    dome_h_in: f64,
    straight_flange: f64,
    flipped: bool,
) -> Result<Body, String> {
    ensure_solidcore_session();
    let ri = ri.max(5.0);
    let thk = thickness.max(1.0);
    let ro = ri + thk;
    let hi = dome_h_in.max(2.0);
    let ho = hi + thk;
    let sf = straight_flange.max(0.0);
    let total_h = ho + sf;
    let map_z = |z: f64| if flipped { total_h - z } else { z };

    let mut profile = Vec::new();
    profile.push(Curve::Line {
        start: [ri, 0.0, map_z(0.0)],
        end: [ro, 0.0, map_z(0.0)],
    });
    if sf > 0.5 {
        profile.push(Curve::Line {
            start: [ro, 0.0, map_z(0.0)],
            end: [ro, 0.0, map_z(sf)],
        });
    }
    profile.push(Curve::Nurbs {
        degree: 2,
        points: vec![
            [ro, 0.0, map_z(sf), 1.0],
            [ro, 0.0, map_z(sf + ho), FRAC_1_SQRT_2],
            [0.0, 0.0, map_z(sf + ho), 1.0],
        ],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    });
    profile.push(Curve::Line {
        start: [0.0, 0.0, map_z(sf + ho)],
        end: [0.0, 0.0, map_z(sf + hi)],
    });
    profile.push(Curve::Nurbs {
        degree: 2,
        points: vec![
            [0.0, 0.0, map_z(sf + hi), 1.0],
            [ri, 0.0, map_z(sf + hi), FRAC_1_SQRT_2],
            [ri, 0.0, map_z(sf), 1.0],
        ],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    });
    if sf > 0.5 {
        profile.push(Curve::Line {
            start: [ri, 0.0, map_z(sf)],
            end: [ri, 0.0, map_z(0.0)],
        });
    }

    revolve(&profile, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], TAU, true)
        .map_err(|e| format!("旋转构造封头 B-Rep 实体失败: {e}"))
}

/// 构造封闭半球壳实心内腔实体（供任意偏心/斜接管在主壳内壁齐平修剪）
fn make_dome_inner_cavity_body(
    ri: f64,
    thickness: f64,
    dome_h_in: f64,
    straight_flange: f64,
    flipped: bool,
) -> Option<Body> {
    let ri = ri.max(5.0);
    let hi = dome_h_in.max(2.0);
    let ho = hi + thickness.max(1.0);
    let sf = straight_flange.max(0.0);
    let total_h = ho + sf;
    let ext = 30.0_f64;
    let map_z = |z: f64| if flipped { total_h - z } else { z };

    let profile = vec![
        Curve::Line {
            start: [0.0, 0.0, map_z(-ext)],
            end: [ri, 0.0, map_z(-ext)],
        },
        Curve::Line {
            start: [ri, 0.0, map_z(-ext)],
            end: [ri, 0.0, map_z(sf)],
        },
        Curve::Nurbs {
            degree: 2,
            points: vec![
                [ri, 0.0, map_z(sf), 1.0],
                [ri, 0.0, map_z(sf + hi), FRAC_1_SQRT_2],
                [0.0, 0.0, map_z(sf + hi), 1.0],
            ],
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        },
        Curve::Line {
            start: [0.0, 0.0, map_z(sf + hi)],
            end: [0.0, 0.0, map_z(-ext)],
        },
    ];
    revolve(&profile, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], TAU, true).ok()
}

/// 构造与主构件完美贴合的内部流体域实心 `Body`（供全壳型/斜偏心接管与内壁精确平齐裁剪）
#[must_use]
pub fn make_shell_inner_cavity_body(mc: &MainComponent) -> Option<Body> {
    ensure_solidcore_session();
    match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            length_mm,
            ..
        } => {
            let ri = (inner_diameter_mm * 0.5).max(5.0);
            make_cylinder([0.0, 0.0, -50.0], ri, length_mm + 100.0).ok()
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let h = length_mm.max(2.0);
            let r1 = (d1_mm * 0.5).max(3.0);
            let r2 = (d2_mm * 0.5).max(3.0);
            let eps = 30.0_f64;
            let slope = (r2 - r1) / h;
            let r1_ext = (r1 - slope * eps).max(0.5);
            let r2_ext = (r2 + slope * eps).max(0.5);
            if (r1_ext - r2_ext).abs() < 0.05 {
                make_cylinder([0.0, 0.0, -eps], r1_ext, h + 2.0 * eps).ok()
            } else {
                make_cone([0.0, 0.0, -eps], r1_ext, r2_ext, h + 2.0 * eps).ok()
            }
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = inner_diameter_mm * 0.5;
            make_dome_inner_cavity_body(ri, *thickness_mm, ri * 0.5, *straight_flange_mm, *flipped)
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = inner_diameter_mm * 0.5;
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            make_dome_inner_cavity_body(ri, *thickness_mm, dome_h, *straight_flange_mm, *flipped)
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let ri = (inner_diameter_mm * 0.5).max(5.0);
            let ro = ri + thickness_mm.max(1.0);
            make_sphere([0.0, 0.0, ro], ri).ok()
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => {
            let t = thickness_mm.max(2.0);
            let r_bot = (diameter_mm * 0.5 - t).max(10.0);
            let r_top = 12.0_f64.min(r_bot * 0.5).max(1.0);
            let h = rise_height_mm.max(20.0);
            let eps = 20.0_f64;
            let slope = (r_top - r_bot) / h;
            let r_bot_ext = (r_bot - slope * eps).max(1.0);
            make_cone([0.0, 0.0, -eps], r_bot_ext, r_top, h + eps).ok()
        }
        _ => None,
    }
}

/// 根据主构件规格构建本地坐标系未开孔 B-Rep 实体
pub fn build_main_component_body(mc: &MainComponent) -> Result<Body, String> {
    ensure_solidcore_session();
    match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => make_hollow_cylinder_body(
            inner_diameter_mm * 0.5,
            inner_diameter_mm * 0.5 + thickness_mm,
            *length_mm,
        ),
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = inner_diameter_mm * 0.5;
            make_dome_head_body(ri, *thickness_mm, ri * 0.5, *straight_flange_mm, *flipped)
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ri = inner_diameter_mm * 0.5;
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            make_dome_head_body(ri, *thickness_mm, dome_h, *straight_flange_mm, *flipped)
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let r1_in = d1_mm * 0.5;
            let r2_in = d2_mm * 0.5;
            make_hollow_cone_body(
                r1_in,
                r1_in + thickness_mm,
                r2_in,
                r2_in + thickness_mm,
                *length_mm,
            )
        }
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => {
            let r1_in = bottom_diameter_mm * 0.5;
            let r2_in = top_diameter_mm * 0.5;
            make_hollow_cone_body(
                r1_in,
                r1_in + thickness_mm,
                r2_in,
                r2_in + thickness_mm,
                *height_mm,
            )
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            flipped,
            ..
        } => {
            let ri = (inner_diameter_mm * 0.5).max(5.0);
            let ro = (outer_diameter_mm * 0.5).max(ri + 10.0);
            let h = height_mm.max(10.0);
            let r_neck_lo = ri + (ro - ri) * 0.22;
            let r_neck_hi = ri + (ro - ri) * 0.35;
            let z_split = if *flipped { h * 0.45 } else { h * 0.55 };
            let profile = if *flipped {
                vec![
                    Curve::Line {
                        start: [ri, 0.0, 0.0],
                        end: [r_neck_lo, 0.0, 0.0],
                    },
                    Curve::Line {
                        start: [r_neck_lo, 0.0, 0.0],
                        end: [r_neck_hi, 0.0, z_split],
                    },
                    Curve::Line {
                        start: [r_neck_hi, 0.0, z_split],
                        end: [ro, 0.0, z_split],
                    },
                    Curve::Line {
                        start: [ro, 0.0, z_split],
                        end: [ro, 0.0, h],
                    },
                    Curve::Line {
                        start: [ro, 0.0, h],
                        end: [ri, 0.0, h],
                    },
                    Curve::Line {
                        start: [ri, 0.0, h],
                        end: [ri, 0.0, 0.0],
                    },
                ]
            } else {
                vec![
                    Curve::Line {
                        start: [ri, 0.0, 0.0],
                        end: [ro, 0.0, 0.0],
                    },
                    Curve::Line {
                        start: [ro, 0.0, 0.0],
                        end: [ro, 0.0, z_split],
                    },
                    Curve::Line {
                        start: [ro, 0.0, z_split],
                        end: [r_neck_hi, 0.0, z_split],
                    },
                    Curve::Line {
                        start: [r_neck_hi, 0.0, z_split],
                        end: [r_neck_lo, 0.0, h],
                    },
                    Curve::Line {
                        start: [r_neck_lo, 0.0, h],
                        end: [ri, 0.0, h],
                    },
                    Curve::Line {
                        start: [ri, 0.0, h],
                        end: [ri, 0.0, 0.0],
                    },
                ]
            };
            revolve(&profile, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], TAU, true)
                .or_else(|_| make_hollow_cylinder_body(ri, ro, h))
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            // E2：径向扩大随模型持久化，B-Rep 实体按扩径后内外径生成
            let eff_inner_mm = inner_diameter_mm + radial_expand_mm;
            let eff_outer_mm = outer_diameter_mm + radial_expand_mm;
            make_hollow_cylinder_body(eff_inner_mm * 0.5, eff_outer_mm * 0.5, *thickness_mm)
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => make_cylinder(
            [0.0, 0.0, 0.0],
            (outer_diameter_mm * 0.5).max(1.0),
            thickness_mm.max(1.0),
        )
        .map_err(|e| format!("建圆盘主构件失败: {e}")),
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let ri = (inner_diameter_mm * 0.5).max(1.0);
            let ro = ri + thickness_mm.max(1.0);
            let outer =
                make_sphere([0.0, 0.0, ro], ro).map_err(|e| format!("建外球壳失败: {e}"))?;
            let inner =
                make_sphere([0.0, 0.0, ro], ri).map_err(|e| format!("建内球腔失败: {e}"))?;
            boolean(outer, inner, BooleanOp::Subtract)
                .map_err(|e| format!("球壳挖内腔失败: {e}"))?
                .ok_or_else(|| "球壳布尔为空".to_string())
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            ..
        } => make_cylinder(
            [0.0, 0.0, 0.0],
            (diameter_mm * 0.5).max(1.0),
            plate_thickness_mm.max(1.0),
        )
        .map_err(|e| format!("建罐底失败: {e}")),
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => {
            let r_base = (diameter_mm * 0.5).max(10.0);
            let t = thickness_mm.max(4.0);
            let h = (*rise_height_mm).max(20.0);
            let r_top_in = 12.0_f64.min((r_base - t - 10.0).max(2.0));
            make_hollow_cone_body(
                (r_base - t).max(2.0),
                r_base,
                r_top_in,
                (r_top_in + t).min(r_base),
                h,
            )
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            wave_height_mm,
            ..
        } => make_hollow_cylinder_body(
            inner_diameter_mm * 0.5,
            inner_diameter_mm * 0.5 + thickness_mm + wave_height_mm,
            *length_mm,
        ),
    }
}
