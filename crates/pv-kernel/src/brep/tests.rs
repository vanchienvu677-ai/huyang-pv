//! L2 SolidCore B-Rep 统一几何底座、`solidcore-tess` 视口网格、真马鞍补强圈与 `solidcore_ops::measure` 单元测试

use super::{
    body_to_cad_mesh, build_main_component_body, build_nozzle_bodies,
    cut_nozzles_on_main_body_for_document, cut_nozzles_on_main_body_with_skip,
    make_hollow_cylinder_body, make_knuckled_cone_body, measure_body_physical_props,
    measure_brep_min_clearance,
};
use crate::{evaluate_document, set_brep_viewport_mode};
use pv_geom::PhysicalProps;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, JacketKind, MainComponent, MainComponentKind,
    NozzleFlangeSpec, Orientation, PartVisual, presets,
};

#[test]
fn brep_skew_nozzle_has_conformal_saddle_repad_flush_inner_wall_and_calibrated_mass()
-> Result<(), String> {
    let di = 1200.0;
    let thk = 14.0;
    let len = 2000.0;
    let shell_ri = di * 0.5;
    let shell_ro = shell_ri + thk;

    let mut doc = presets::empty_document(1);
    let mut ap = AssemblyPoint {
        id: doc.alloc_id(),
        name: "立式筒节".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: Vec::new(),
    };
    let nozzle_id = doc.alloc_id();
    let coil_id = doc.alloc_id();
    let mut mc = MainComponent {
        id: doc.alloc_id(),
        name: "主筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
        attachments: vec![Attachment {
            id: nozzle_id,
            name: "N1_斜偏心".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 250.0,
                projection_mm: 850.0,
                wall_thickness_mm: 10.0,
                axial_offset_mm: 1000.0,
                angle_deg: 30.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    eccentricity_mm: 140.0,
                    tilt_angle_deg: 120.0,
                    internal_projection_mm: 0.0,
                    ..Default::default()
                },
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        }],
    };
    mc.attachments.push(Attachment {
        id: coil_id,
        name: "外盘管测试件".to_string(),
        material: "20#".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm: 300.0,
            jacket_length_mm: 1200.0,
            gap_or_pipe_dn_mm: 34.0,
            wall_thickness_mm: 3.5,
            coil_pitch_mm: 160.0,
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
    });
    ap.main_chain.push(mc.clone());
    doc.assemblies.push(ap);

    // 1. 校验 B-Rep 主体开孔与流形检查 + 扣孔重量标定
    let raw_body = build_main_component_body(&mc)?;
    let raw_mass = measure_body_physical_props(&raw_body, 7850.0, PhysicalProps::default());
    let mut warnings = Vec::new();
    let (cut_body, cut_cnt) = cut_nozzles_on_main_body_with_skip(&mc, raw_body, &mut warnings, &[]);
    assert_eq!(cut_cnt, 1, "应当成功执行 1 处斜接管开孔布尔");
    let raw_skip_body = build_main_component_body(&mc)?;
    let mut skip_doc = doc.clone();
    skip_doc.set_attachment_extra(
        nozzle_id,
        &pv_model::AttachmentExtraSpec {
            sub_mode: "coil_nozzle".to_string(),
            ..Default::default()
        },
    );
    let (skipped_body, skipped_count) =
        cut_nozzles_on_main_body_for_document(&skip_doc, &mc, raw_skip_body, &mut warnings);
    assert_eq!(skipped_count, 0, "显式配套接管跳过名单必须阻止该开孔");
    let skipped_mass = measure_body_physical_props(&skipped_body, 7850.0, PhysicalProps::default());
    assert!(
        (skipped_mass.weight_kg - raw_mass.weight_kg).abs() < 1e-6,
        "配套接管 skip 后 B-Rep 壳体几何/质量应等于未开孔主体"
    );
    cut_body
        .check_solid()
        .map_err(|e| format!("B-Rep 实体自检报错: {e}"))?;

    let cut_mass = measure_body_physical_props(&cut_body, 7850.0, PhysicalProps::default());
    assert!(
        cut_mass.weight_kg < raw_mass.weight_kg - 3.0,
        "开 DN250 斜孔后 B-Rep 净重应明显低于毛重 (raw={:.2}kg, cut={:.2}kg)",
        raw_mass.weight_kg,
        cut_mass.weight_kg
    );

    // 2. 校验 solidcore-tess 输出无缝网格及真实三维相贯轮廓硬边
    let shell_mesh = body_to_cad_mesh(&cut_body, 3)?;
    assert!(!shell_mesh.vertices.is_empty());
    assert!(!shell_mesh.indices.is_empty());
    assert!(
        shell_mesh.edge_positions.len() >= 12,
        "B-Rep 网格应当保留真实开孔相贯线硬边"
    );

    // 3. 校验无内伸斜接管内壁严格平齐于主壳内径，以及马鞍形补强圈弧面外包络紧贴壳体外壁
    let nbodies = build_nozzle_bodies(&mc, &mc.attachments[0], &mut warnings);
    assert_eq!(nbodies.len(), 3, "应产出 管身/法兰/马鞍补强圈 三部分实体");
    let (_, _, pipe_body) = &nbodies[0];
    let (_, _, repad_body) = &nbodies[2];

    let pipe_mesh = body_to_cad_mesh(pipe_body, 3)?;
    let min_pipe_cyl_r = pipe_mesh
        .vertices
        .iter()
        .map(|v| (v.position[0] * v.position[0] + v.position[1] * v.position[1]).sqrt())
        .fold(f32::INFINITY, f32::min);
    assert!(
        f64::from(min_pipe_cyl_r) >= shell_ri - 1.2,
        "无内伸斜插接管内腔齐平修剪后不应穿入容器内径以内 (min_r={min_pipe_cyl_r:.2}, shell_ri={shell_ri})"
    );

    let repad_mesh = body_to_cad_mesh(repad_body, 3)?;
    let (mut repad_min_r, mut repad_max_r) = (f32::INFINITY, 0.0_f32);
    for v in &repad_mesh.vertices {
        let r = (v.position[0] * v.position[0] + v.position[1] * v.position[1]).sqrt();
        repad_min_r = repad_min_r.min(r);
        repad_max_r = repad_max_r.max(r);
    }
    let expected_repad_thk = pv_standards::find_reinforcing_pad(250)
        .map_or(thk.clamp(8.0, 20.0), |r| r.typical_thk_mm.clamp(6.0, 28.0));
    let expected_repad_outer = (shell_ro + expected_repad_thk) as f32;
    assert!(
        (f64::from(repad_min_r) - (shell_ro - 0.5)).abs() < 1.0,
        "马鞍形补强圈内弧面应紧贴母壳外半径 (实测={repad_min_r:.2}, 理论≈{:.2})",
        shell_ro - 0.5
    );
    assert!(
        (repad_max_r - expected_repad_outer).abs() < 1.5,
        "马鞍形补强圈外弧面应与母壳同心贴合且等厚 (实测={repad_max_r:.2}, 理论≈{expected_repad_outer:.2})"
    );

    // 4. 校验智能升级开关下整体 evaluate_document 直接产生 B-Rep 渲染网格
    let prev = set_brep_viewport_mode(false);
    let scene = evaluate_document(&doc);
    set_brep_viewport_mode(prev);
    let main_part = scene
        .parts
        .iter()
        .find(|p| p.name == "主筒体")
        .ok_or("未找到主筒体 RenderPart")?;
    assert!(
        main_part.props.weight_kg < raw_mass.weight_kg - 3.0,
        "智能 B-Rep 视口求值应自动用精确扣孔净重替代未扣孔估算"
    );
    Ok(())
}

#[test]
fn brep_knuckled_cone_and_closest_faces_clearance() -> Result<(), String> {
    // 1. 测试带过渡直边与滚球折边圆角的锥壳生成 + 离散化网格
    let cone_body = make_knuckled_cone_body(600.0, 400.0, 12.0, 500.0, 40.0, 18.0)?;
    cone_body
        .check_solid()
        .map_err(|e| format!("折边锥壳自检失败: {e}"))?;
    let cone_mesh = body_to_cad_mesh(&cone_body, 2)?;
    assert!(!cone_mesh.vertices.is_empty());

    // 2. 测试两个平行放置圆柱体的 B-Rep 曲面精确最小净距（误差应 < 0.05mm）
    let cyl_a = make_hollow_cylinder_body(40.0, 50.0, 300.0)?;
    let cyl_b = make_hollow_cylinder_body(40.0, 50.0, 300.0)?;
    let xf = super::mat4_to_row_major_f64(glam::Mat4::from_translation(glam::Vec3::new(
        130.0, 0.0, 0.0,
    )));
    cyl_b
        .transform(&xf)
        .map_err(|e| format!("移动 cyl_b 失败: {e}"))?;
    let (dist, _from, _to) =
        measure_brep_min_clearance(&cyl_a, &cyl_b).ok_or("closest_faces 未返回距离")?;
    assert!(
        (dist - 30.0).abs() < 0.05,
        "两 R=50 圆柱中心距 130 理论净距应为 30.0mm，实测 {dist:.4}mm"
    );
    Ok(())
}
