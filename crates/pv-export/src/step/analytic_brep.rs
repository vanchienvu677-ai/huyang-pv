//! 解析回转体精确 B-Rep 写入器（ISO 10303-42 `ADVANCED_BREP_SHAPE_REPRESENTATION`）
//!
//! 覆盖容器核心解析主构件：
//! - 圆柱筒体 / 接管 / 法兰 / 管板 / 平盖：`CYLINDRICAL_SURFACE` + `PLANE` + `CIRCLE`
//! - 锥壳 / 裙座：`CONICAL_SURFACE` + `PLANE` + `CIRCLE`
//! - 球壳：`SPHERICAL_SURFACE`
//! - 2:1 标准椭圆封头：有理二次 B 样条母线（`B_SPLINE_CURVE_WITH_KNOTS`）绕 Z 轴回转（`SURFACE_OF_REVOLUTION`）

use crate::step::encoding::quote_step_string;
use crate::step::writer::{StepId, StepWriter};
use glam::{Mat4, Vec3};
use pv_model::MainComponentKind;

/// 将局部坐标到世界坐标的刚体变换转为 STEP `AXIS2_PLACEMENT_3D`
pub fn write_placement_from_mat4(writer: &mut StepWriter, name: &str, m: Mat4) -> StepId {
    let origin = m.transform_point3(Vec3::ZERO);
    let mut z_dir = m.transform_vector3(Vec3::Z).normalize_or_zero();
    if z_dir.length_squared() < 1e-6 {
        z_dir = Vec3::Z;
    }
    let mut x_dir = m.transform_vector3(Vec3::X).normalize_or_zero();
    if x_dir.length_squared() < 1e-6 || x_dir.dot(z_dir).abs() > 0.999 {
        x_dir = if z_dir.z.abs() < 0.9 {
            Vec3::Z.cross(z_dir).normalize_or_zero()
        } else {
            Vec3::X.cross(z_dir).normalize_or_zero()
        };
    }
    writer.axis2_placement_3d(
        name,
        [
            f64::from(origin.x),
            f64::from(origin.y),
            f64::from(origin.z),
        ],
        [f64::from(z_dir.x), f64::from(z_dir.y), f64::from(z_dir.z)],
        [f64::from(x_dir.x), f64::from(x_dir.y), f64::from(x_dir.z)],
    )
}

/// 生成单圆柱实体（如换热管原型、实心管板、平盖）的 `MANIFOLD_SOLID_BREP`
pub fn write_analytic_solid_cylinder(
    writer: &mut StepWriter,
    name: &str,
    radius_mm: f64,
    length_mm: f64,
    transform: Mat4,
) -> StepId {
    let r = radius_mm.max(0.5);
    let len = length_mm.max(1.0);
    let base_pl = write_placement_from_mat4(writer, "", transform);
    let top_m = transform * Mat4::from_translation(Vec3::new(0.0, 0.0, len as f32));
    let top_pl = write_placement_from_mat4(writer, "", top_m);

    let cyl_surf = writer.push(&format!("CYLINDRICAL_SURFACE('',#{base_pl},{r:.6})"));
    let bot_plane = writer.push(&format!("PLANE('',#{base_pl})"));
    let top_plane = writer.push(&format!("PLANE('',#{top_pl})"));

    let bot_circle = writer.push(&format!("CIRCLE('',#{base_pl},{r:.6})"));
    let top_circle = writer.push(&format!("CIRCLE('',#{top_pl},{r:.6})"));

    let p_bot = transform.transform_point3(Vec3::new(r as f32, 0.0, 0.0));
    let p_top = top_m.transform_point3(Vec3::new(r as f32, 0.0, 0.0));
    let v_bot = writer.point(
        "",
        [f64::from(p_bot.x), f64::from(p_bot.y), f64::from(p_bot.z)],
    );
    let v_top = writer.point(
        "",
        [f64::from(p_top.x), f64::from(p_top.y), f64::from(p_top.z)],
    );
    let vp_bot = writer.push(&format!("VERTEX_POINT('',#{v_bot})"));
    let vp_top = writer.push(&format!("VERTEX_POINT('',#{v_top})"));

    let ec_bot = writer.push(&format!(
        "EDGE_CURVE('',#{vp_bot},#{vp_bot},#{bot_circle},.T.)"
    ));
    let ec_top = writer.push(&format!(
        "EDGE_CURVE('',#{vp_top},#{vp_top},#{top_circle},.T.)"
    ));

    let oe_bot_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bot},.T.)"));
    let oe_bot_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bot},.F.)"));
    let oe_top_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_top},.T.)"));
    let oe_top_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_top},.F.)"));

    let lp_bot_t = writer.push(&format!("EDGE_LOOP('',(#{oe_bot_t}))"));
    let lp_bot_f = writer.push(&format!("EDGE_LOOP('',(#{oe_bot_f}))"));
    let lp_top_t = writer.push(&format!("EDGE_LOOP('',(#{oe_top_t}))"));
    let lp_top_f = writer.push(&format!("EDGE_LOOP('',(#{oe_top_f}))"));

    let fb_cyl_1 = writer.push(&format!("FACE_BOUND('',#{lp_bot_t},.T.)"));
    let fb_cyl_2 = writer.push(&format!("FACE_BOUND('',#{lp_top_f},.T.)"));
    let f_cyl = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_cyl_1},#{fb_cyl_2}),#{cyl_surf},.T.)"
    ));

    let fb_bot = writer.push(&format!("FACE_OUTER_BOUND('',#{lp_bot_f},.T.)"));
    let f_bot = writer.push(&format!("ADVANCED_FACE('',(#{fb_bot}),#{bot_plane},.F.)"));

    let fb_top = writer.push(&format!("FACE_OUTER_BOUND('',#{lp_top_t},.T.)"));
    let f_top = writer.push(&format!("ADVANCED_FACE('',(#{fb_top}),#{top_plane},.T.)"));

    let q_name = quote_step_string(name);
    let shell = writer.push(&format!(
        "CLOSED_SHELL({q_name},(#{f_cyl},#{f_bot},#{f_top}))"
    ));
    writer.push(&format!("MANIFOLD_SOLID_BREP({q_name},#{shell})"))
}

/// 生成空心圆管实体（如换热管原型）的解析 `MANIFOLD_SOLID_BREP`（外圆柱面 + 内圆柱面 + 两端环形端面）
pub fn write_analytic_hollow_cylinder(
    writer: &mut StepWriter,
    name: &str,
    inner_radius_mm: f64,
    outer_radius_mm: f64,
    length_mm: f64,
    transform: Mat4,
) -> StepId {
    let ro = outer_radius_mm.max(0.5);
    let ri = inner_radius_mm;
    if ri <= 0.1 || ri >= ro - 0.1 {
        return write_analytic_solid_cylinder(writer, name, ro, length_mm, transform);
    }
    let len = length_mm.max(1.0);
    let base_pl = write_placement_from_mat4(writer, "", transform);
    let top_m = transform * Mat4::from_translation(Vec3::new(0.0, 0.0, len as f32));
    let top_pl = write_placement_from_mat4(writer, "", top_m);

    let cyl_out = writer.push(&format!("CYLINDRICAL_SURFACE('',#{base_pl},{ro:.6})"));
    let cyl_in = writer.push(&format!("CYLINDRICAL_SURFACE('',#{base_pl},{ri:.6})"));
    let bot_plane = writer.push(&format!("PLANE('',#{base_pl})"));
    let top_plane = writer.push(&format!("PLANE('',#{top_pl})"));

    let bot_out_c = writer.push(&format!("CIRCLE('',#{base_pl},{ro:.6})"));
    let top_out_c = writer.push(&format!("CIRCLE('',#{top_pl},{ro:.6})"));
    let bot_in_c = writer.push(&format!("CIRCLE('',#{base_pl},{ri:.6})"));
    let top_in_c = writer.push(&format!("CIRCLE('',#{top_pl},{ri:.6})"));

    let p_bo = transform.transform_point3(Vec3::new(ro as f32, 0.0, 0.0));
    let p_to = top_m.transform_point3(Vec3::new(ro as f32, 0.0, 0.0));
    let p_bi = transform.transform_point3(Vec3::new(ri as f32, 0.0, 0.0));
    let p_ti = top_m.transform_point3(Vec3::new(ri as f32, 0.0, 0.0));
    let v_bo = writer.point(
        "",
        [f64::from(p_bo.x), f64::from(p_bo.y), f64::from(p_bo.z)],
    );
    let v_to = writer.point(
        "",
        [f64::from(p_to.x), f64::from(p_to.y), f64::from(p_to.z)],
    );
    let v_bi = writer.point(
        "",
        [f64::from(p_bi.x), f64::from(p_bi.y), f64::from(p_bi.z)],
    );
    let v_ti = writer.point(
        "",
        [f64::from(p_ti.x), f64::from(p_ti.y), f64::from(p_ti.z)],
    );
    let vp_bo = writer.push(&format!("VERTEX_POINT('',#{v_bo})"));
    let vp_to = writer.push(&format!("VERTEX_POINT('',#{v_to})"));
    let vp_bi = writer.push(&format!("VERTEX_POINT('',#{v_bi})"));
    let vp_ti = writer.push(&format!("VERTEX_POINT('',#{v_ti})"));

    let ec_bo = writer.push(&format!(
        "EDGE_CURVE('',#{vp_bo},#{vp_bo},#{bot_out_c},.T.)"
    ));
    let ec_to = writer.push(&format!(
        "EDGE_CURVE('',#{vp_to},#{vp_to},#{top_out_c},.T.)"
    ));
    let ec_bi = writer.push(&format!("EDGE_CURVE('',#{vp_bi},#{vp_bi},#{bot_in_c},.T.)"));
    let ec_ti = writer.push(&format!("EDGE_CURVE('',#{vp_ti},#{vp_ti},#{top_in_c},.T.)"));

    let oe_bo_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bo},.T.)"));
    let oe_bo_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bo},.F.)"));
    let oe_to_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_to},.T.)"));
    let oe_to_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_to},.F.)"));
    let oe_bi_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bi},.T.)"));
    let oe_bi_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_bi},.F.)"));
    let oe_ti_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_ti},.T.)"));
    let oe_ti_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec_ti},.F.)"));

    let lp_bo_t = writer.push(&format!("EDGE_LOOP('',(#{oe_bo_t}))"));
    let lp_bo_f = writer.push(&format!("EDGE_LOOP('',(#{oe_bo_f}))"));
    let lp_to_t = writer.push(&format!("EDGE_LOOP('',(#{oe_to_t}))"));
    let lp_to_f = writer.push(&format!("EDGE_LOOP('',(#{oe_to_f}))"));
    let lp_bi_t = writer.push(&format!("EDGE_LOOP('',(#{oe_bi_t}))"));
    let lp_bi_f = writer.push(&format!("EDGE_LOOP('',(#{oe_bi_f}))"));
    let lp_ti_t = writer.push(&format!("EDGE_LOOP('',(#{oe_ti_t}))"));
    let lp_ti_f = writer.push(&format!("EDGE_LOOP('',(#{oe_ti_f}))"));

    // 外圆柱面（外法向）
    let fb_co_1 = writer.push(&format!("FACE_BOUND('',#{lp_bo_t},.T.)"));
    let fb_co_2 = writer.push(&format!("FACE_BOUND('',#{lp_to_f},.T.)"));
    let f_out = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_co_1},#{fb_co_2}),#{cyl_out},.T.)"
    ));

    // 内圆柱面（内法向指向轴心）
    let fb_ci_1 = writer.push(&format!("FACE_BOUND('',#{lp_bi_f},.T.)"));
    let fb_ci_2 = writer.push(&format!("FACE_BOUND('',#{lp_ti_t},.T.)"));
    let f_in = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_ci_1},#{fb_ci_2}),#{cyl_in},.F.)"
    ));

    // 底端环形平面（-Z 法向，外环 + 内孔）
    let fb_bot_out = writer.push(&format!("FACE_OUTER_BOUND('',#{lp_bo_f},.T.)"));
    let fb_bot_in = writer.push(&format!("FACE_BOUND('',#{lp_bi_t},.T.)"));
    let f_bot = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_bot_out},#{fb_bot_in}),#{bot_plane},.F.)"
    ));

    // 顶端环形平面（+Z 法向，外环 + 内孔）
    let fb_top_out = writer.push(&format!("FACE_OUTER_BOUND('',#{lp_to_t},.T.)"));
    let fb_top_in = writer.push(&format!("FACE_BOUND('',#{lp_ti_f},.T.)"));
    let f_top = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_top_out},#{fb_top_in}),#{top_plane},.T.)"
    ));

    let q_name = quote_step_string(name);
    let shell = writer.push(&format!(
        "CLOSED_SHELL({q_name},(#{f_out},#{f_in},#{f_bot},#{f_top}))"
    ));
    writer.push(&format!("MANIFOLD_SOLID_BREP({q_name},#{shell})"))
}

/// 尝试为标准主构件生成解析 `MANIFOLD_SOLID_BREP`；复杂件返回 `None` 交由网格兜底
pub fn try_write_main_component_brep(
    writer: &mut StepWriter,
    name: &str,
    kind: &MainComponentKind,
    transform: Mat4,
) -> Option<StepId> {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            Some(write_analytic_solid_cylinder(
                writer, name, ro, *length_mm, transform,
            ))
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        }
        | MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => Some(write_analytic_solid_cylinder(
            writer,
            name,
            outer_diameter_mm * 0.5,
            *thickness_mm,
            transform,
        )),
        MainComponentKind::Gasket { thickness_mm, .. } => {
            // E2：STEP 解析体按径扩后有效外径输出
            let ro = kind
                .gasket_effective_diameters_mm()
                .map_or(0.0, |(_, eff_out)| eff_out * 0.5);
            Some(write_analytic_solid_cylinder(
                writer,
                name,
                ro,
                *thickness_mm,
                transform,
            ))
        }
        MainComponentKind::EquipmentFlange {
            outer_diameter_mm,
            height_mm,
            ..
        } => Some(write_analytic_solid_cylinder(
            writer,
            name,
            outer_diameter_mm * 0.5,
            *height_mm,
            transform,
        )),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => Some(write_analytic_cone(
            writer,
            name,
            d1_mm * 0.5 + thickness_mm,
            d2_mm * 0.5 + thickness_mm,
            *length_mm,
            transform,
        )),
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => Some(write_analytic_cone(
            writer,
            name,
            bottom_diameter_mm * 0.5 + thickness_mm,
            top_diameter_mm * 0.5 + thickness_mm,
            *height_mm,
            transform,
        )),
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let center_m = transform * Mat4::from_translation(Vec3::new(0.0, 0.0, ro as f32));
            let pl = write_placement_from_mat4(writer, "", center_m);
            let sph = writer.push(&format!("SPHERICAL_SURFACE('',#{pl},{ro:.6})"));
            let face = writer.push(&format!("ADVANCED_FACE('',(),#{sph},.T.)"));
            let q_name = quote_step_string(name);
            let shell = writer.push(&format!("CLOSED_SHELL({q_name},(#{face}))"));
            Some(writer.push(&format!("MANIFOLD_SOLID_BREP({q_name},#{shell})")))
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            flipped,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            Some(write_analytic_dome_head(
                writer,
                name,
                ro,
                ro * 0.5,
                *straight_flange_mm,
                *flipped,
                transform,
            ))
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            ..
        } => Some(write_analytic_solid_cylinder(
            writer,
            name,
            diameter_mm * 0.5,
            *plate_thickness_mm,
            transform,
        )),
        MainComponentKind::TankRoof {
            diameter_mm,
            rise_height_mm,
            ..
        } => Some(write_analytic_cone(
            writer,
            name,
            diameter_mm * 0.5,
            10.0,
            *rise_height_mm,
            transform,
        )),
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
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let dome_h = pv_model::spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            Some(write_analytic_dome_head(
                writer,
                name,
                ro,
                dome_h + thickness_mm,
                *straight_flange_mm,
                *flipped,
                transform,
            ))
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            wave_height_mm,
            ..
        } => Some(write_analytic_solid_cylinder(
            writer,
            name,
            inner_diameter_mm * 0.5 + thickness_mm + wave_height_mm,
            *length_mm,
            transform,
        )),
    }
}

fn write_analytic_cone(
    writer: &mut StepWriter,
    name: &str,
    r1_mm: f64,
    r2_mm: f64,
    length_mm: f64,
    transform: Mat4,
) -> StepId {
    let r1 = r1_mm.max(0.5);
    let r2 = r2_mm.max(0.5);
    let len = length_mm.max(1.0);
    if (r1 - r2).abs() < 1e-4 {
        return write_analytic_solid_cylinder(writer, name, r1, len, transform);
    }

    let base_pl = write_placement_from_mat4(writer, "", transform);
    let top_m = transform * Mat4::from_translation(Vec3::new(0.0, 0.0, len as f32));
    let top_pl = write_placement_from_mat4(writer, "", top_m);

    let semi_angle = ((r2 - r1).abs() / len).atan();
    let cone_pl = if r2 > r1 {
        base_pl
    } else {
        // 渐缩锥壳从上端反向构造半角
        let rev_m = top_m * Mat4::from_rotation_x(std::f32::consts::PI);
        write_placement_from_mat4(writer, "", rev_m)
    };
    let r_ref = r1.min(r2);
    let cone_surf = writer.push(&format!(
        "CONICAL_SURFACE('',#{cone_pl},{r_ref:.6},{semi_angle:.8})"
    ));

    let bot_plane = writer.push(&format!("PLANE('',#{base_pl})"));
    let top_plane = writer.push(&format!("PLANE('',#{top_pl})"));
    let bot_circle = writer.push(&format!("CIRCLE('',#{base_pl},{r1:.6})"));
    let top_circle = writer.push(&format!("CIRCLE('',#{top_pl},{r2:.6})"));

    let p1 = transform.transform_point3(Vec3::new(r1 as f32, 0.0, 0.0));
    let p2 = top_m.transform_point3(Vec3::new(r2 as f32, 0.0, 0.0));
    let vp1 = writer.point("", [f64::from(p1.x), f64::from(p1.y), f64::from(p1.z)]);
    let vp2 = writer.point("", [f64::from(p2.x), f64::from(p2.y), f64::from(p2.z)]);
    let v1 = writer.push(&format!("VERTEX_POINT('',#{vp1})"));
    let v2 = writer.push(&format!("VERTEX_POINT('',#{vp2})"));

    let ec1 = writer.push(&format!("EDGE_CURVE('',#{v1},#{v1},#{bot_circle},.T.)"));
    let ec2 = writer.push(&format!("EDGE_CURVE('',#{v2},#{v2},#{top_circle},.T.)"));
    let oe1_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec1},.T.)"));
    let oe1_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec1},.F.)"));
    let oe2_t = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec2},.T.)"));
    let oe2_f = writer.push(&format!("ORIENTED_EDGE('',*,*,#{ec2},.F.)"));

    let lp1_t = writer.push(&format!("EDGE_LOOP('',(#{oe1_t}))"));
    let lp1_f = writer.push(&format!("EDGE_LOOP('',(#{oe1_f}))"));
    let lp2_t = writer.push(&format!("EDGE_LOOP('',(#{oe2_t}))"));
    let lp2_f = writer.push(&format!("EDGE_LOOP('',(#{oe2_f}))"));

    let fb_c1 = writer.push(&format!("FACE_BOUND('',#{lp1_t},.T.)"));
    let fb_c2 = writer.push(&format!("FACE_BOUND('',#{lp2_f},.T.)"));
    let f_cone = writer.push(&format!(
        "ADVANCED_FACE('',(#{fb_c1},#{fb_c2}),#{cone_surf},.T.)"
    ));
    let fb_b = writer.push(&format!("FACE_OUTER_BOUND('',#{lp1_f},.T.)"));
    let f_bot = writer.push(&format!("ADVANCED_FACE('',(#{fb_b}),#{bot_plane},.F.)"));
    let fb_t = writer.push(&format!("FACE_OUTER_BOUND('',#{lp2_t},.T.)"));
    let f_top = writer.push(&format!("ADVANCED_FACE('',(#{fb_t}),#{top_plane},.T.)"));

    let q_name = quote_step_string(name);
    let shell = writer.push(&format!(
        "CLOSED_SHELL({q_name},(#{f_cone},#{f_bot},#{f_top}))"
    ));
    writer.push(&format!("MANIFOLD_SOLID_BREP({q_name},#{shell})"))
}

/// 椭球/球冠/碟形/半球封头解析回转面（有理二次 B 样条母线 + 可选直边圆柱段，绕主轴回转）
fn write_analytic_dome_head(
    writer: &mut StepWriter,
    name: &str,
    outer_radius_mm: f64,
    dome_height_mm: f64,
    straight_flange_mm: f64,
    flipped: bool,
    transform: Mat4,
) -> StepId {
    let r = outer_radius_mm.max(1.0);
    let dome_h = dome_height_mm.max(1.0);
    let sf = straight_flange_mm.max(0.0);
    let total_h = dome_h + sf;

    let map_z = |z: f64| if flipped { total_h - z } else { z };

    // 有理二次 B 样条精确表示 1/4 椭圆/圆弧：P0=(R, sf), P1=(R, sf+dome_h) 权重 √2/2, P2=(0, sf+dome_h)
    let p0_l = Vec3::new(r as f32, 0.0, map_z(sf) as f32);
    let p1_l = Vec3::new(r as f32, 0.0, map_z(sf + dome_h) as f32);
    let p2_l = Vec3::new(0.0, 0.0, map_z(sf + dome_h) as f32);

    let p0 = transform.transform_point3(p0_l);
    let p1 = transform.transform_point3(p1_l);
    let p2 = transform.transform_point3(p2_l);

    let cp0 = writer.point("", [f64::from(p0.x), f64::from(p0.y), f64::from(p0.z)]);
    let cp1 = writer.point("", [f64::from(p1.x), f64::from(p1.y), f64::from(p1.z)]);
    let cp2 = writer.point("", [f64::from(p2.x), f64::from(p2.y), f64::from(p2.z)]);

    let w_mid = std::f64::consts::FRAC_1_SQRT_2;
    let curve = writer.push(&format!(
        "(BOUNDED_CURVE() B_SPLINE_CURVE(2,(#{cp0},#{cp1},#{cp2}),.ELLIPTIC_ARC.,.F.,.F.) B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.0,1.0),.PIECEWISE_BEZIER_KNOTS.) CURVE() GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_CURVE((1.0,{w_mid:.10},1.0)) REPRESENTATION_ITEM(''))"
    ));

    let axis_o = transform.transform_point3(Vec3::ZERO);
    let mut axis_d = transform.transform_vector3(Vec3::Z).normalize_or_zero();
    if axis_d.length_squared() < 1e-6 {
        axis_d = Vec3::Z;
    }
    let ax_pt = writer.point(
        "",
        [
            f64::from(axis_o.x),
            f64::from(axis_o.y),
            f64::from(axis_o.z),
        ],
    );
    let ax_dir = writer.direction(
        "",
        [
            f64::from(axis_d.x),
            f64::from(axis_d.y),
            f64::from(axis_d.z),
        ],
    );
    let rev_axis = writer.push(&format!("AXIS1_PLACEMENT('',#{ax_pt},#{ax_dir})"));

    let rev_surf = writer.push(&format!("SURFACE_OF_REVOLUTION('',#{curve},#{rev_axis})"));
    let f_dome = writer.push(&format!("ADVANCED_FACE('',(),#{rev_surf},.T.)"));

    let faces_list = if sf > 0.5 {
        let base_pl = write_placement_from_mat4(writer, "", transform);
        let cyl_surf = writer.push(&format!("CYLINDRICAL_SURFACE('',#{base_pl},{r:.6})"));
        let f_sf = writer.push(&format!("ADVANCED_FACE('',(),#{cyl_surf},.T.)"));
        format!("#{f_dome},#{f_sf}")
    } else {
        format!("#{f_dome}")
    };

    let q_name = quote_step_string(name);
    let shell = writer.push(&format!("CLOSED_SHELL({q_name},({faces_list}))"));
    writer.push(&format!("MANIFOLD_SOLID_BREP({q_name},#{shell})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::SphericalHeadKind;

    #[test]
    fn hemispherical_head_without_straight_flange_uses_true_dome_height_and_skips_cylinder() {
        let mut writer = StepWriter::new();
        let kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Hemispherical,
            inner_diameter_mm: 1000.0,
            thickness_mm: 10.0,
            crown_radius_mm: 500.0,
            knuckle_radius_mm: 0.0,
            straight_flange_mm: 0.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        };
        let id = try_write_main_component_brep(&mut writer, "半球封头", &kind, Mat4::IDENTITY);
        assert!(id.is_some());
        let text = writer.finish("hemi.stp", "test", "pvstudio");
        assert!(text.contains("SURFACE_OF_REVOLUTION"));
        assert!(
            text.contains("(0.000000,0.000000,510.000000)"),
            "半球封头顶控制点高度应为 ro=510.000000"
        );
        assert!(
            !text.contains("CYLINDRICAL_SURFACE"),
            "直边为 0 时不应导出退化 CYLINDRICAL_SURFACE"
        );
    }

    #[test]
    fn flipped_torispherical_head_with_flange_emits_revolution_and_cylinder() {
        let mut writer = StepWriter::new();
        let kind = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1200.0,
            thickness_mm: 12.0,
            crown_radius_mm: 1080.0,
            knuckle_radius_mm: 120.0,
            straight_flange_mm: 40.0,
            flipped: true,
            standard: "GB/T 25198-2023".to_string(),
        };
        let id = try_write_main_component_brep(&mut writer, "碟形封头", &kind, Mat4::IDENTITY);
        assert!(id.is_some());
        let text = writer.finish("tori.stp", "test", "pvstudio");
        assert!(text.contains("SURFACE_OF_REVOLUTION"));
        assert!(text.contains("CYLINDRICAL_SURFACE"));
    }

    #[test]
    fn hollow_cylinder_brep_emits_inner_and_outer_cylindrical_surfaces() {
        let mut writer = StepWriter::new();
        let _id = write_analytic_hollow_cylinder(
            &mut writer,
            "换热管原型",
            10.5,
            12.5,
            4500.0,
            Mat4::IDENTITY,
        );
        let text = writer.finish("tube.stp", "test", "pvstudio");
        assert_eq!(text.matches("CYLINDRICAL_SURFACE(").count(), 2);
        assert_eq!(text.matches("PLANE(").count(), 2);
        assert!(text.contains("12.500000"));
        assert!(text.contains("10.500000"));
    }
}
