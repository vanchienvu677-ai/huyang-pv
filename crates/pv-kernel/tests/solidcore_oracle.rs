//! SolidCore B-Rep 压力容器黄金用例 Oracle 回归测试集（对标 SolidCraft `docs/oracle.md`）
//!
//! 覆盖 8 类典型压力容器 B-Rep 几何操作（圆筒、同心锥、折边锥壳倒圆、2:1 椭圆封头、
//! 径向接管开孔、多接管顺序布尔、偏心斜插接管+马鞍补强圈、双体精确净距），
//! 统一校验 `check_solid()` 流形合法性、解析重量误差边界与 `solidcore-tess` 离散完整性。
#![cfg(feature = "solidcore-brep")]

use glam::{Mat4, Vec3};
use pv_geom::PhysicalProps;
use pv_kernel::brep::{
    body_to_cad_mesh, build_main_component_body, build_nozzle_bodies,
    cut_nozzles_on_main_body_with_skip, make_hollow_cone_body, make_hollow_cylinder_body,
    make_knuckled_cone_body, mat4_to_row_major_f64, measure_body_physical_props,
    measure_brep_min_clearance,
};
use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, NozzleFlangeSpec, PartVisual,
    presets,
};
use std::f64::consts::PI;

const STEEL_DENSITY: f64 = 7850.0;

fn make_cylinder_component(
    doc: &mut pv_model::PvDocument,
    di: f64,
    thk: f64,
    len: f64,
    attachments: Vec<Attachment>,
) -> MainComponent {
    MainComponent {
        id: doc.alloc_id(),
        name: "主筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: STEEL_DENSITY,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
        attachments,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_nozzle(
    doc: &mut pv_model::PvDocument,
    name: &str,
    dn: f64,
    wall: f64,
    axial: f64,
    angle_deg: f64,
    has_repad: bool,
    flange_spec: NozzleFlangeSpec,
) -> Attachment {
    Attachment {
        id: doc.alloc_id(),
        name: name.to_string(),
        material: "20#".to_string(),
        density_kg_m3: STEEL_DENSITY,
        kind: AttachmentKind::Nozzle {
            dn_mm: dn,
            projection_mm: 780.0,
            wall_thickness_mm: wall,
            axial_offset_mm: axial,
            angle_deg,
            has_repad,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec,
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
    }
}

#[test]
fn oracle_01_hollow_cylinder_mass_and_manifold() -> Result<(), String> {
    let ri = 500.0;
    let thk = 12.0;
    let ro = ri + thk;
    let h = 2000.0;
    let body = make_hollow_cylinder_body(ri, ro, h)?;
    body.check_solid()
        .map_err(|e| format!("oracle_01 流形校验失败: {e}"))?;

    let props = measure_body_physical_props(&body, STEEL_DENSITY, PhysicalProps::default());
    let analytical_kg = PI * (ro * ro - ri * ri) * h * 1e-9 * STEEL_DENSITY;
    let rel_err = (props.weight_kg - analytical_kg).abs() / analytical_kg.max(1.0);
    assert!(
        rel_err < 0.005,
        "中空圆柱 B-Rep 积分重量误差超限: got={:.3}kg analytical={:.3}kg rel={:.4}",
        props.weight_kg,
        analytical_kg,
        rel_err
    );

    let mesh = body_to_cad_mesh(&body, 3)?;
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    assert!(!mesh.edge_positions.is_empty());
    Ok(())
}

#[test]
fn oracle_02_concentric_cone_mass_and_manifold() -> Result<(), String> {
    let r1_in = 600.0;
    let r2_in = 400.0;
    let thk = 12.0;
    let h = 800.0;
    let body = make_hollow_cone_body(r1_in, r1_in + thk, r2_in, r2_in + thk, h)?;
    body.check_solid()
        .map_err(|e| format!("oracle_02 同心锥流形校验失败: {e}"))?;

    let frustum_vol = |r1: f64, r2: f64| (PI * h / 3.0) * (r1 * r1 + r1 * r2 + r2 * r2);
    let analytical_kg =
        (frustum_vol(r1_in + thk, r2_in + thk) - frustum_vol(r1_in, r2_in)) * 1e-9 * STEEL_DENSITY;
    let props = measure_body_physical_props(&body, STEEL_DENSITY, PhysicalProps::default());
    let rel_err = (props.weight_kg - analytical_kg).abs() / analytical_kg.max(1.0);
    assert!(
        rel_err < 0.015,
        "同心锥 B-Rep 重量误差超限: got={:.3}kg analytical={:.3}kg rel={:.4}",
        props.weight_kg,
        analytical_kg,
        rel_err
    );

    let mesh = body_to_cad_mesh(&body, 2)?;
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    Ok(())
}

#[test]
fn oracle_03_knuckled_cone_blend_and_manifold() -> Result<(), String> {
    let body = make_knuckled_cone_body(600.0, 400.0, 12.0, 600.0, 40.0, 18.0)?;
    body.check_solid()
        .map_err(|e| format!("oracle_03 折边锥壳流形校验失败: {e}"))?;
    let props = measure_body_physical_props(&body, STEEL_DENSITY, PhysicalProps::default());
    assert!(props.weight_kg > 100.0, "折边锥壳重量应合理大于 100kg");
    let mesh = body_to_cad_mesh(&body, 2)?;
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    Ok(())
}

#[test]
fn oracle_04_elliptical_head_mass_and_manifold() -> Result<(), String> {
    let mut doc = presets::empty_document(1);
    let head = MainComponent {
        id: doc.alloc_id(),
        name: "EHA1200封头".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: STEEL_DENSITY,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1200.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 16.0,
            min_formed_thickness_mm: 12.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
        attachments: Vec::new(),
    };
    let body = build_main_component_body(&head)?;
    body.check_solid()
        .map_err(|e| format!("oracle_04 椭圆封头流形校验失败: {e}"))?;

    let props = measure_body_physical_props(&body, STEEL_DENSITY, PhysicalProps::default());
    // EHA1200×14 理论重量约 170~230 kg
    assert!(
        (120.0..=280.0).contains(&props.weight_kg),
        "EHA1200×14 封头 B-Rep 积分重量异常: {:.2}kg",
        props.weight_kg
    );
    let mesh = body_to_cad_mesh(&body, 2)?;
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    Ok(())
}

#[test]
fn oracle_05_radial_nozzle_cut_mass_delta() -> Result<(), String> {
    let mut doc = presets::empty_document(1);
    let n1 = make_nozzle(
        &mut doc,
        "N1_径向",
        200.0,
        8.0,
        1000.0,
        0.0,
        false,
        NozzleFlangeSpec::default(),
    );
    let mc = make_cylinder_component(&mut doc, 1200.0, 14.0, 2000.0, vec![n1]);

    let raw_body = build_main_component_body(&mc)?;
    let raw_mass = measure_body_physical_props(&raw_body, STEEL_DENSITY, PhysicalProps::default());
    let mut warnings = Vec::new();
    let (cut_body, cut_cnt) = cut_nozzles_on_main_body_with_skip(&mc, raw_body, &mut warnings, &[]);
    assert_eq!(cut_cnt, 1, "径向接管应成功开孔 1 处");
    cut_body
        .check_solid()
        .map_err(|e| format!("oracle_05 开孔后壳体流形校验失败: {e}"))?;

    let cut_mass = measure_body_physical_props(&cut_body, STEEL_DENSITY, PhysicalProps::default());
    let delta_kg = raw_mass.weight_kg - cut_mass.weight_kg;
    // DN200（外径约 219mm）在 14mm 厚壳体上扣孔理论质量约 3.5~5.0kg
    assert!(
        (2.0..=8.0).contains(&delta_kg),
        "DN200 径向开孔扣重超出合理区间: delta={delta_kg:.3}kg"
    );
    Ok(())
}

#[test]
fn oracle_06_multi_nozzle_sequential_cuts() -> Result<(), String> {
    let mut doc = presets::empty_document(1);
    let n1 = make_nozzle(
        &mut doc,
        "N1",
        150.0,
        8.0,
        500.0,
        0.0,
        false,
        NozzleFlangeSpec::default(),
    );
    let n2 = make_nozzle(
        &mut doc,
        "N2",
        200.0,
        8.0,
        1100.0,
        90.0,
        false,
        NozzleFlangeSpec::default(),
    );
    let n3 = make_nozzle(
        &mut doc,
        "N3",
        100.0,
        6.0,
        1650.0,
        210.0,
        false,
        NozzleFlangeSpec::default(),
    );
    let mc = make_cylinder_component(&mut doc, 1200.0, 14.0, 2200.0, vec![n1, n2, n3]);

    let raw_body = build_main_component_body(&mc)?;
    let raw_mass = measure_body_physical_props(&raw_body, STEEL_DENSITY, PhysicalProps::default());
    let mut warnings = Vec::new();
    let (cut_body, cut_cnt) = cut_nozzles_on_main_body_with_skip(&mc, raw_body, &mut warnings, &[]);
    assert_eq!(cut_cnt, 3, "3 处错开接管应全部成功顺序开孔");
    cut_body
        .check_solid()
        .map_err(|e| format!("oracle_06 多接管开孔后流形校验失败: {e}"))?;

    let cut_mass = measure_body_physical_props(&cut_body, STEEL_DENSITY, PhysicalProps::default());
    assert!(
        cut_mass.weight_kg < raw_mass.weight_kg - 5.0,
        "3 处开孔后净重应显著低于毛重 (raw={:.2}kg, cut={:.2}kg)",
        raw_mass.weight_kg,
        cut_mass.weight_kg
    );
    Ok(())
}

#[test]
fn oracle_07_skew_eccentric_nozzle_with_saddle_repad() -> Result<(), String> {
    let mut doc = presets::empty_document(1);
    let n1 = make_nozzle(
        &mut doc,
        "N1_斜偏心补强",
        250.0,
        10.0,
        1000.0,
        45.0,
        true,
        NozzleFlangeSpec {
            eccentricity_mm: 120.0,
            tilt_angle_deg: 115.0,
            internal_projection_mm: 0.0,
            ..Default::default()
        },
    );
    let mc = make_cylinder_component(&mut doc, 1200.0, 14.0, 2000.0, vec![n1]);
    let mut warnings = Vec::new();
    let bodies = build_nozzle_bodies(&mc, &mc.attachments[0], &mut warnings);
    assert_eq!(
        bodies.len(),
        3,
        "斜偏心补强接管应输出管身/法兰/马鞍补强圈三体"
    );
    for (idx, (_, _, b)) in bodies.iter().enumerate() {
        b.check_solid()
            .map_err(|e| format!("oracle_07 接管子体 #{idx} 流形校验失败: {e}"))?;
        let m = body_to_cad_mesh(b, 2)?;
        assert!(!m.vertices.is_empty());
        assert!(!m.indices.is_empty());
    }
    Ok(())
}

#[test]
fn oracle_08_closest_faces_clearance_precision() -> Result<(), String> {
    let cyl_a = make_hollow_cylinder_body(40.0, 50.0, 400.0)?;
    let cyl_b = make_hollow_cylinder_body(40.0, 50.0, 400.0)?;
    // 外径 50+50=100，中心距 125.0mm -> 理论净距 25.0mm
    let xf = mat4_to_row_major_f64(Mat4::from_translation(Vec3::new(125.0, 0.0, 0.0)));
    cyl_b
        .transform(&xf)
        .map_err(|e| format!("oracle_08 平移实体失败: {e}"))?;

    let (dist, _, _) =
        measure_brep_min_clearance(&cyl_a, &cyl_b).ok_or("closest_faces 未返回有效最小净距")?;
    assert!(
        (dist - 25.0).abs() < 0.05,
        "双圆柱净距 Oracle 误差超限: expected=25.0mm actual={dist:.4}mm"
    );
    Ok(())
}
