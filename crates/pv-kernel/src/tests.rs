use super::*;
#[allow(unused_imports)]
use crate::main_parts::*;
#[allow(unused_imports)]
use crate::mesh_builders::*;
#[allow(unused_imports)]
use crate::raycast::*;
#[allow(unused_imports)]
use pv_model::{
    AssemblyPoint, Attachment, InternalBaffleKind, JacketKind, LegType, LiftingLugKind,
    MainComponent, SafetyReliefKind, SightGlassKind, SphericalHeadKind, TowerInternalKind,
};
#[allow(unused_imports)]
use std::f64::consts::PI;
use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_u_tube_exchanger};

/// SEC-17 回归：任意偶数孔数下，所有螺栓孔必须避开主正交轴（0/90/180/270°）。
///
/// 本测试为 BUG-3（`n = 4p+2` 时旧公式 `θ₀ = 180°/n` 精确命中 90°/270°）的防回归门禁。
#[test]
fn sec17_bolt_holes_never_land_on_orthogonal_axes() {
    for n in (2..=64u32).step_by(2) {
        for m in 0..n {
            let phi = bolt_hole_angle_deg(n, m);
            // 归一化到 [0, 360)
            let phi = phi.rem_euclid(360.0);
            for axis in [0.0, 90.0, 180.0, 270.0] {
                let delta = (phi - axis).abs().min(360.0 - (phi - axis).abs());
                assert!(
                    delta >= 1.0,
                    "SEC-17 违例：n={n} 第 {m} 孔 φ={phi:.3}° 距正交轴 {axis}° 仅 {delta:.3}°"
                );
            }
        }
    }
}

/// SEC-17：`n = 4p+2`（6/10/14/18…）必须采用 `90°/n` 而非 `180°/n`。
#[test]
fn sec17_offset_deg_matches_number_theory_solution() {
    // n = 4p：沿用 180°/n
    for n in [4u32, 8, 12, 16, 20, 24, 32, 48] {
        let expected = 180.0 / f64::from(n);
        assert!(
            (bolt_hole_straddle_offset_deg(n) - expected).abs() < 1e-12,
            "n={n} 期望 θ₀*={expected}°"
        );
    }
    // n = 4p+2：必须改用 90°/n
    for n in [6u32, 10, 14, 18, 22, 26, 30] {
        let expected = 90.0 / f64::from(n);
        assert!(
            (bolt_hole_straddle_offset_deg(n) - expected).abs() < 1e-12,
            "n={n} 期望 θ₀*={expected}°（旧公式 180°/n 会命中正交轴）"
        );
    }
    // 奇孔数不适用跨中规范，退化为 0
    for n in [3u32, 5, 7, 9, 11] {
        assert_eq!(bolt_hole_straddle_offset_deg(n), 0.0, "奇孔数 n={n} 应返回 0");
    }
}

/// SEC-17 实盘验算：`n = 6` 与 `n = 10` 的孔位集合与最小角裕度。
#[test]
fn sec17_known_hole_sets_for_n6_and_n10() {
    let holes6: Vec<f64> = (0..6).map(|m| bolt_hole_angle_deg(6, m)).collect();
    for expect in [15.0, 75.0, 135.0, 195.0, 255.0, 315.0] {
        assert!(
            holes6.iter().any(|h| (h - expect).abs() < 1e-9),
            "n=6 孔位应含 {expect}°，实际 {holes6:?}"
        );
    }
    assert!((holes6.iter().map(|h| h.rem_euclid(90.0)).fold(90.0, f64::min) - 15.0).abs() < 1e-9);

    let holes10: Vec<f64> = (0..10).map(|m| bolt_hole_angle_deg(10, m)).collect();
    for expect in [9.0, 45.0, 81.0, 117.0, 153.0, 189.0, 225.0, 261.0, 297.0, 333.0] {
        assert!(
            holes10.iter().any(|h| (h - expect).abs() < 1e-9),
            "n=10 孔位应含 {expect}°，实际 {holes10:?}"
        );
    }
}

/// SEC-17 退化输入：`n < 2` 不得产生 NaN/inf。
#[test]
fn sec17_degenerate_inputs_stay_finite() {
    for n in [0u32, 1] {
        assert!(bolt_hole_straddle_offset_deg(n).is_finite());
        for m in 0..4 {
            assert!(bolt_hole_angle_deg(n, m).is_finite());
        }
    }
}

/// SEC-17：3D 设备法兰与管法兰螺栓孔数在实盘预置中必须全部通过跨中约束。
#[test]
fn sec17_preset_flange_bolt_counts_all_compliant() {
    for doc in [
        preset_3e_128_kettle_exchanger(),
        preset_u_tube_exchanger(),
    ] {
        let mut checked = 0usize;
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let count = match &mc.kind {
                    MainComponentKind::EquipmentFlange { bolt_count, .. } => Some(*bolt_count),
                    _ => None,
                };
                if let Some(raw) = count {
                    let n = raw.clamp(8, 48);
                    for m in 0..n {
                        let phi = bolt_hole_angle_deg(n, m).rem_euclid(360.0);
                        for axis in [0.0, 90.0, 180.0, 270.0] {
                            let d = (phi - axis).abs().min(360.0 - (phi - axis).abs());
                            assert!(d >= 1.0, "预置法兰 n={n} 第 {m} 孔距主轴 {axis}° 仅 {d:.3}°");
                        }
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "预置工程应至少包含一个设备法兰");
    }
}

#[test]
fn evaluate_3e_128_builds_parts_and_instanced_tubes() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    assert!(scene.revision > 0);
    assert!(scene.parts.len() >= 25);
    assert!(scene.summary.instance_count >= 400);
    assert!(scene.summary.dry_weight_kg > 5000.0);
    assert!(scene.total_aabb.is_valid());
    assert!(scene
        .instanced_batches
        .iter()
        .all(|b| b.bundle_pull_offset_mm.length() > 1000.0));
    // 换热管模板网格必须为空心管（无端盖圆心点，且同时包含内壁与外壁顶点）
    for batch in &scene.instanced_batches {
        let mut has_inner = false;
        let mut has_outer = false;
        for v in &batch.unit_mesh.vertices {
            let r = (v.position[0] * v.position[0] + v.position[1] * v.position[1]).sqrt();
            assert!(r > 0.4, "空心换热管不应出现实心端盖中心顶点，实际 r={r}");
            if r < 0.95 {
                has_inner = true;
            } else {
                has_outer = true;
            }
        }
        assert!(has_inner && has_outer, "换热管模板应同时具备内壁与外壁");
    }
}

#[test]
fn evaluate_u_tube_exchanger_builds_bends_baffles_and_tie_rods() {
    let doc = preset_u_tube_exchanger();
    let scene = evaluate_document(&doc);
    assert!(scene.summary.instance_count >= 300);
    assert_eq!(scene.summary.instance_count % 2, 0);
    assert!(scene.summary.triangle_count > 10_000);
    assert!(scene.total_aabb.is_valid());
}

#[test]
fn stress_tube_bundle_reaches_high_density_without_16mm_clamp() {
    let mut doc = preset_3e_128_kettle_exchanger();
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    ..
                } = &mut att.kind
                {
                    *tube_od_mm = 7.0;
                    *pitch_mm = 8.4;
                }
            }
        }
    }
    let scene = evaluate_document(&doc);
    assert!(scene.summary.instance_count >= 15_000);
}

#[test]
fn evaluate_batch3_standard_parts_builds_valid_meshes_and_weights() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let ap = &mut doc.assemblies[0];
    ap.main_chain.push(MainComponent {
        id: 9001,
        name: "碟形封头1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1600.0,
            thickness_mm: 14.0,
            crown_radius_mm: 1440.0,
            knuckle_radius_mm: 160.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
        attachments: vec![],
    });
    ap.main_chain.push(MainComponent {
        id: 9002,
        name: "波纹膨胀节1".to_string(),
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::ExpansionJoint {
            inner_diameter_mm: 1600.0,
            thickness_mm: 10.0,
            length_mm: 650.0,
            wave_count: 4,
            wave_height_mm: 55.0,
            wave_pitch_mm: 70.0,
            ply_count: 2,
            standard: "GB/T 16749-2018".to_string(),
        },
        visual: PartVisual::default(),
        mfg: Default::default(),
        attachments: vec![
            Attachment {
                id: 9003,
                name: "C型支腿1".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::SupportLeg {
                    leg_type: LegType::TypeC,
                    count: 4,
                    leg_height_mm: 1200.0,
                    section_size_mm: 140.0,
                    axial_offset_mm: 100.0,
                    start_angle_deg: 45.0,
                    has_repad: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9004,
                name: "轴耳1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::LiftingLug {
                    lug_kind: LiftingLugKind::TrunnionShaft,
                    count: 2,
                    rated_load_ton: 15.0,
                    axial_offset_mm: 300.0,
                    start_angle_deg: 90.0,
                    projection_mm: 240.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9005,
                name: "SG1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::SightGlass {
                    glass_kind: SightGlassKind::Oblong,
                    dn_mm: 100.0,
                    slot_length_mm: 320.0,
                    projection_mm: 980.0,
                    axial_offset_mm: 220.0,
                    angle_deg: 90.0,
                    pn_mpa: 1.6,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9006,
                name: "塔盘组1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::TowerInternal {
                    internal_kind: TowerInternalKind::SieveTray,
                    axial_start_mm: 120.0,
                    layer_count: 4,
                    tray_spacing_mm: 450.0,
                    layer_thickness_mm: 20.0,
                    diameter_mm: 1560.0,
                    tray_start_no: 1,
                    tray_no_step: 1,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
        ],
    });
    let scene = evaluate_document(&doc);
    for id in [9001, 9002, 9003, 9004, 9005, 9006] {
        let props = scene.props_by_id.get(&id);
        assert!(props.is_some_and(|p| p.weight_kg > 1.0));
    }
}

#[test]
fn evaluate_batch4_common_attachments_builds_valid_meshes_and_weights() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let ap = &mut doc.assemblies[0];
    if let Some(mc) = ap.main_chain.first_mut() {
        mc.attachments.extend([
            Attachment {
                id: 9101,
                name: "铭牌与接地1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::NameplateAndGround {
                    axial_offset_mm: 500.0,
                    angle_deg: 90.0,
                    insulation_thickness_mm: 80.0,
                    has_ground_lug: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9102,
                name: "LG1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::LevelGauge {
                    dn_mm: 25.0,
                    center_distance_mm: 1200.0,
                    projection_mm: 950.0,
                    axial_offset_mm: 300.0,
                    angle_deg: 90.0,
                    pn_mpa: 1.6,
                    is_magnetic: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9103,
                name: "H1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Handhole {
                    dn_mm: 200.0,
                    projection_mm: 920.0,
                    axial_offset_mm: 700.0,
                    angle_deg: 0.0,
                    pn_mpa: 1.6,
                    is_quick_open: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9104,
                name: "保温支承圈1".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::InsulationSupportRing {
                    axial_start_mm: 300.0,
                    ring_count: 3,
                    ring_spacing_mm: 1200.0,
                    ring_width_mm: 80.0,
                    ring_thickness_mm: 6.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9105,
                name: "防冲板1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: InternalBaffleKind::ImpingementPlate,
                    axial_offset_mm: 600.0,
                    angle_deg: 0.0,
                    size_mm: 240.0,
                    thickness_mm: 8.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9106,
                name: "支承式支座1".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::BracketSupport {
                    count: 4,
                    support_height_mm: 550.0,
                    base_width_mm: 240.0,
                    axial_offset_mm: 200.0,
                    start_angle_deg: 45.0,
                    has_repad: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
        ]);
    }
    let scene = evaluate_document(&doc);
    for id in [9101, 9102, 9103, 9104, 9105, 9106] {
        let props = scene.props_by_id.get(&id);
        assert!(props.is_some_and(|p| p.weight_kg > 1.0));
    }
}

#[test]
fn evaluate_batch5_process_attachments_builds_valid_meshes_and_weights() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let ap = &mut doc.assemblies[0];
    if let Some(mc) = ap.main_chain.first_mut() {
        mc.attachments.extend([
            Attachment {
                id: 9201,
                name: "PSV1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::SafetyReliefDevice {
                    device_kind: SafetyReliefKind::ValveAndDisc,
                    dn_mm: 50.0,
                    set_pressure_mpa: 1.65,
                    projection_mm: 980.0,
                    axial_offset_mm: 450.0,
                    angle_deg: 0.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9202,
                name: "外半管盘管1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::ExternalJacketOrCoil {
                    jacket_kind: JacketKind::HalfPipeCoil,
                    axial_start_mm: 200.0,
                    jacket_length_mm: 1800.0,
                    gap_or_pipe_dn_mm: 80.0,
                    wall_thickness_mm: 6.0,
                    coil_pitch_mm: 160.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9203,
                name: "顶置搅拌器1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::AgitatorAssembly {
                    shaft_diameter_mm: 65.0,
                    shaft_length_mm: 2200.0,
                    impeller_diameter_mm: 760.0,
                    impeller_stages: 2,
                    motor_power_kw: 11.0,
                    axial_mount_mm: 2600.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9204,
                name: "BV1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::BreatherAndArrestor {
                    dn_mm: 150.0,
                    projection_mm: 960.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
                    has_flame_arrestor: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9205,
                name: "牺牲阳极组1".to_string(),
                material: "Al-Zn-In".to_string(),
                density_kg_m3: 2750.0,
                kind: AttachmentKind::CathodicAnode {
                    count: 6,
                    anode_length_mm: 500.0,
                    unit_weight_kg: 16.0,
                    axial_start_mm: 300.0,
                    axial_spacing_mm: 400.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
            Attachment {
                id: 9206,
                name: "DR1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::DrainAndVentSet {
                    dn_mm: 40.0,
                    projection_mm: 940.0,
                    axial_offset_mm: 550.0,
                    angle_deg: 180.0,
                    pn_mpa: 1.6,
                    has_siphon_or_elbow: true,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
        ]);
    }
    let scene = evaluate_document(&doc);
    for id in [9201, 9202, 9203, 9204, 9205, 9206] {
        let props = scene.props_by_id.get(&id);
        assert!(props.is_some_and(|p| p.weight_kg > 1.0));
    }
}

#[test]
fn evaluate_y101_spray_tower_builds_saddle_nozzle_elbow_and_realistic_weights() {
    let doc = pv_model::presets::preset_y101_spray_tower();
    let scene = evaluate_document(&doc);
    assert!(scene.parts.len() >= 25);
    // 验证总高 30m 塔器标杆模型重量在合理工程区间（本体 22801.61 + 盘梯 2095.69 + 平台 1817.86 ≈ 26715 kg）
    assert!(scene.summary.dry_weight_kg > 20_000.0 && scene.summary.dry_weight_kg < 32_000.0);
    // 验证大口径烟气进口 N2 (DN1800, 270° 沿 -Y, 外伸 1680mm) 采用马鞍口相贯线后不会穿透到塔内中心轴
    let n2 = scene.parts.iter().find(|p| p.name.starts_with("N2"));
    assert!(n2.is_some());
    if let Some(part) = n2 {
        assert!(
            part.aabb.min[1] < -1600.0 && part.aabb.max[1] < -200.0,
            "N2 aabb_y=({}, {})",
            part.aabb.min[1],
            part.aabb.max[1]
        );
    }
    // 验证盘梯与平台算重校准（盘梯对标 Y-101-02 ~2096 kg，平台含中间休息平台 + EL14720 主操作平台）
    let stair_wt: f64 = scene
        .parts
        .iter()
        .filter(|p| p.type_label == "螺旋盘梯")
        .map(|p| p.props.weight_kg)
        .sum();
    assert!(stair_wt > 1800.0 && stair_wt < 2400.0, "spiral stair weight={stair_wt}");
    let plat_wt: f64 = scene
        .parts
        .iter()
        .filter(|p| p.type_label == "塔器平台")
        .map(|p| p.props.weight_kg)
        .sum();
    assert!(plat_wt > 1200.0 && plat_wt < 3200.0, "platform weight={plat_wt}");
}

#[test]
fn head_axial_nozzles_connect_without_floating_gap() {
    // 1. V-1101 预设的底/顶椭圆封头中心接管均须与母封头相交连接，不得悬空
    let v1101 = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    let scene = evaluate_document(&v1101);
    let bot_head = scene.parts.iter().find(|p| p.name == "下椭圆封头");
    let n3 = scene.parts.iter().find(|p| p.name == "N3(出料)");
    let top_head = scene.parts.iter().find(|p| p.name == "上椭圆封头");
    let n1 = scene.parts.iter().find(|p| p.name == "N1(进料)");
    assert!(bot_head.is_some() && n3.is_some() && top_head.is_some() && n1.is_some());
    if let (Some(bh), Some(p_n3), Some(th), Some(p_n1)) = (bot_head, n3, top_head, n1) {
        assert!(
            p_n3.aabb.max[2] >= bh.aabb.min[2] && p_n3.aabb.min[2] < bh.aabb.min[2],
            "下封头管口应从封头底向 -Z 伸出并与封头贴合：head={:?}, n3={:?}",
            bh.aabb,
            p_n3.aabb
        );
        assert!(
            p_n1.aabb.min[2] <= th.aabb.max[2] && p_n1.aabb.max[2] > th.aabb.max[2],
            "上封头管口应从封头顶向 +Z 伸出并与封头贴合：head={:?}, n1={:?}",
            th.aabb,
            p_n1.aabb
        );
    }

    // 2. 碟形封头（含 flipped=true/false）极轴中心接管贴合与方向校验
    let doc = PvDocument {
        schema_version: 1,
        title: "DISHED-HEAD-NOZ.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![
                MainComponent {
                    id: 2,
                    name: "下碟形封头".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::SphericalDishedHead {
                        head_kind: SphericalHeadKind::Torispherical,
                        inner_diameter_mm: 1200.0,
                        thickness_mm: 14.0,
                        crown_radius_mm: 1080.0,
                        knuckle_radius_mm: 120.0,
                        straight_flange_mm: 40.0,
                        flipped: true,
                        standard: "GB/T 25198-2023".to_string(),
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![Attachment {
                        id: 3,
                        name: "ND_BOT".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 480.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 180.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    }],
                },
                MainComponent {
                    id: 4,
                    name: "上碟形封头".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::SphericalDishedHead {
                        head_kind: SphericalHeadKind::Torispherical,
                        inner_diameter_mm: 1200.0,
                        thickness_mm: 14.0,
                        crown_radius_mm: 1080.0,
                        knuckle_radius_mm: 120.0,
                        straight_flange_mm: 40.0,
                        flipped: false,
                        standard: "GB/T 25198-2023".to_string(),
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![Attachment {
                        id: 5,
                        name: "ND_TOP".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 480.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    }],
                },
            ],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 20,
    };
    let scene2 = evaluate_document(&doc);
    let db = scene2.parts.iter().find(|p| p.name == "下碟形封头");
    let nd_bot = scene2.parts.iter().find(|p| p.name == "ND_BOT");
    let dt = scene2.parts.iter().find(|p| p.name == "上碟形封头");
    let nd_top = scene2.parts.iter().find(|p| p.name == "ND_TOP");
    assert!(db.is_some() && nd_bot.is_some() && dt.is_some() && nd_top.is_some());
    if let (Some(h_b), Some(n_b), Some(h_t), Some(n_t)) = (db, nd_bot, dt, nd_top) {
        assert!(n_b.aabb.max[2] >= h_b.aabb.min[2] && n_b.aabb.min[2] < h_b.aabb.min[2]);
        assert!(n_t.aabb.min[2] <= h_t.aabb.max[2] && n_t.aabb.max[2] > h_t.aabb.max[2]);
    }
}

#[test]
fn cone_radial_nozzle_interpolates_local_radius() {
    let doc = PvDocument {
        schema_version: 1,
        title: "CONE-NOZ.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "锥壳1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cone {
                    d1_mm: 2000.0,
                    d2_mm: 1000.0,
                    thickness_mm: 12.0,
                    length_mm: 1000.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![Attachment {
                    id: 3,
                    name: "NC_SMALL".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 100.0,
                        projection_mm: 750.0,
                        wall_thickness_mm: 6.0,
                        axial_offset_mm: 900.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                }],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 20,
    };
    let scene = evaluate_document(&doc);
    let noz = scene.parts.iter().find(|p| p.name == "NC_SMALL");
    assert!(noz.is_some());
    if let Some(p) = noz {
        // t=0.9 时局部内半径 r=550mm，起点 start_r=467.5mm，绝不能从大端 r=850mm 开始悬空
        assert!(
            p.aabb.min[0] < 550.0 && p.aabb.max[0] > 700.0,
            "锥壳小端接管起点应小于局部内半径 550mm，实际 aabb={:?}",
            p.aabb
        );
    }
}

#[test]
fn pick_ray_multi_clip_filters_positive_inverted_and_combined_planes() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let center = scene.total_aabb.center();
    // 避开 C1 人孔（DN450）打孔通孔区域，将测试射线偏移至完整的筒体实体壁段
    let test_x = center.x + 400.0;
    let ray_origin = Vec3::new(test_x, scene.total_aabb.min[1] - 2000.0, center.z);
    let ray_dir = Vec3::Y;

    // 1. 无剖切：命中前壁（Y 小于中心）
    let hit_unclipped = pick_ray_multi_clip(&scene, ray_origin, ray_dir, 0.0, 0.0, [None; 3]);
    assert!(hit_unclipped.is_some());
    let front_y = hit_unclipped.map_or(0.0, |h| h.point_mm.y);
    assert!(front_y < center.y, "front_y={} center.y={}", front_y, center.y);

    // 2. 反向 Y 剖切（剔除 Y < center.y）：跳过前壁，穿透命中后壁（Y >= center.y）
    let hit_inv_y = pick_ray_multi_clip(
        &scene,
        ray_origin,
        ray_dir,
        0.0,
        0.0,
        [None, Some((center.y, true)), None],
    );
    assert!(hit_inv_y.is_some());
    let back_y = hit_inv_y.map_or(0.0, |h| h.point_mm.y);
    assert!(back_y >= center.y - 1e-3);

    // 3. 正向 X + 反向 Y 联合剖切（额外剔除 X > test_x - 10.0）：整条射线落入裁剪区，命中为空
    let hit_combined = pick_ray_multi_clip(
        &scene,
        ray_origin,
        ray_dir,
        0.0,
        0.0,
        [Some((test_x - 10.0, false)), Some((center.y, true)), None],
    );
    assert!(hit_combined.is_none());
}

#[test]
fn perforated_flange_ring_punches_real_through_holes_at_sec17_angles() {
    let r_in = 100.0_f32;
    let r_out = 180.0_f32;
    let bcd_r = 145.0_f32;
    let hole_r = 11.0_f32;
    let n_bolts = 8_u32;
    let mesh = make_perforated_flange_ring(r_in, r_out, 0.0, 24.0, bcd_r, hole_r, n_bolts, true);
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    assert!(!mesh.edge_positions.is_empty());

    // 每个 SEC-17 螺栓孔内部严禁有任何顶点侵入，且每个孔壁上都必须存在多组柱面顶点
    for bi in 0..n_bolts {
        let ang = bolt_hole_angle_deg(n_bolts, bi).to_radians() as f32;
        let cx = bcd_r * ang.cos();
        let cy = bcd_r * ang.sin();
        let mut bore_verts = 0usize;
        for v in &mesh.vertices {
            let dx = v.position[0] - cx;
            let dy = v.position[1] - cy;
            let dist = dx.hypot(dy);
            assert!(
                dist >= hole_r - 0.15,
                "法兰孔 {bi} 内部出现侵入顶点：dist={dist:.3} < hole_r={hole_r}"
            );
            if (dist - hole_r).abs() < 0.25 {
                bore_verts += 1;
            }
        }
        assert!(
            bore_verts >= 24,
            "法兰孔 {bi} 缺少完整通孔内壁顶点，实际仅 {bore_verts} 个"
        );
    }
}

#[test]
fn equipment_and_nozzle_flanges_show_real_bolt_holes() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let eq_flange = scene.parts.iter().find(|p| p.type_label == "设备法兰");
    let noz_flange = scene.parts.iter().find(|p| p.type_label == "接管法兰");
    assert!(eq_flange.is_some(), "3E-128 应包含设备法兰");
    assert!(noz_flange.is_some(), "3E-128 应包含接管法兰");
    if let Some(ef) = eq_flange {
        // 带孔设备法兰比旧实心环（约 384 三角面）具有更丰富的通孔网格与孔口硬边
        assert!(
            ef.mesh.indices.len() / 3 >= 800,
            "设备法兰三角面过少，疑似未生成通孔网格：{}",
            ef.mesh.indices.len() / 3
        );
    }
    if let Some(nf) = noz_flange {
        assert!(
            nf.mesh.indices.len() / 3 >= 400,
            "接管法兰三角面过少，疑似未生成通孔网格：{}",
            nf.mesh.indices.len() / 3
        );
    }
}

#[test]
fn cylinder_shell_cuts_real_through_openings_for_radial_nozzles() {
    let openings = vec![ShellOpening {
        angle_rad: 0.0,
        axial_z: 1000.0,
        hole_r: 150.0,
        eccentricity: 0.0,
        tilt_rad: 0.0,
    }];
    let mesh = make_hollow_frustum_with_openings(
        600.0, 620.0, 600.0, 620.0, 0.0, 2000.0, 48, true, &openings,
    );
    assert!(!mesh.vertices.is_empty());
    let mut bore_rim_verts = 0usize;
    for vert in &mesh.vertices {
        let p = vert.position;
        if p[0] > 300.0 {
            let dist = p[1].hypot(p[2] - 1000.0);
            assert!(
                dist >= 149.0,
                "筒体径向接管开孔内部出现残留顶点：dist={dist:.2} < 150.0"
            );
            if (dist - 150.0).abs() < 3.0 {
                bore_rim_verts += 1;
            }
        }
    }
    assert!(
        bore_rim_verts >= 32,
        "筒体开孔边缘缺少孔壁厚度顶点，实际仅 {bore_rim_verts} 个"
    );
}

#[test]
fn elliptical_head_cuts_real_polar_opening_for_axial_nozzle() {
    let hole_r = 125.0;
    let mesh = make_elliptical_head(600.0, 16.0, 40.0, false, 48, 16, hole_r, &[]);
    assert!(!mesh.vertices.is_empty());
    let mut rim_verts = 0usize;
    for vert in &mesh.vertices {
        let p = vert.position;
        let r = p[0].hypot(p[1]);
        assert!(
            r >= hole_r - 0.5,
            "椭圆封头极点开孔内部出现残留顶点：r={r:.2} < {hole_r}"
        );
        if (r - hole_r).abs() < 0.5 {
            rim_verts += 1;
        }
    }
    assert!(
        rim_verts >= 96,
        "椭圆封头极点开孔缺少完整内孔壁顶点，实际仅 {rim_verts} 个"
    );
}

#[test]
fn sphere_shell_cuts_real_polar_and_radial_openings() {
    let r_in = 1500.0f32;
    let thk = 24.0f32;
    let center = Vec3::new(0.0, 0.0, r_in + thk);
    let openings = vec![
        SphereOpening {
            origin: center,
            dir: Vec3::Z,
            hole_r: 200.0,
        },
        SphereOpening {
            origin: center,
            dir: Vec3::X,
            hole_r: 180.0,
        },
    ];
    let mesh = make_uv_sphere_with_openings(r_in, thk, center, 40, 24, &openings);
    assert!(!mesh.vertices.is_empty());
    for vert in &mesh.vertices {
        let p = vert.position;
        let v = Vec3::from_array(p) - center;
        if v.z > 800.0 {
            let r_xy = v.x.hypot(v.y);
            assert!(r_xy >= 198.5, "球壳北极开孔内部出现残留顶点：r_xy={r_xy:.2}");
        }
        if v.x > 800.0 {
            let r_yz = v.y.hypot(v.z);
            assert!(r_yz >= 178.5, "球壳赤道开孔内部出现残留顶点：r_yz={r_yz:.2}");
        }
    }
}

#[test]
fn flat_cover_and_tank_bottom_cut_real_openings() {
    let holes = vec![(0.0, 0.0, 100.0), (260.0, 0.0, 80.0)];
    let mesh = make_perforated_disc_with_openings(500.0, 28.0, &holes, 48);
    assert!(!mesh.vertices.is_empty());
    for vert in &mesh.vertices {
        let p = vert.position;
        let d0 = p[0].hypot(p[1]);
        let d1 = (p[0] - 260.0).hypot(p[1]);
        assert!(d0 >= 99.0, "平盖中心开孔内部出现残留顶点：d0={d0:.2}");
        assert!(d1 >= 79.0, "平盖偏心开孔内部出现残留顶点：d1={d1:.2}");
    }
}

#[test]
fn elliptical_head_cuts_radial_off_axis_opening() {
    let openings = vec![ShellOpening {
        angle_rad: 0.0,
        axial_z: 140.0,
        hole_r: 90.0,
        eccentricity: 0.0,
        tilt_rad: 0.0,
    }];
    let mesh = make_elliptical_head(600.0, 16.0, 60.0, false, 48, 16, 0.0, &openings);
    assert!(!mesh.vertices.is_empty());
    let mut rim_verts = 0usize;
    for vert in &mesh.vertices {
        let p = vert.position;
        if p[0] > 200.0 {
            let dist = p[1].hypot(p[2] - 140.0);
            assert!(dist >= 88.5, "椭圆封头非极点径向开孔内部出现残留顶点：dist={dist:.2}");
            if (dist - 90.0).abs() < 4.0 {
                rim_verts += 1;
            }
        }
    }
    assert!(rim_verts >= 24, "椭圆封头非极点径向开孔缺少壁厚孔壁顶点：实际 {rim_verts} 个");
}

#[test]
fn hollow_elbow_90_generates_smooth_curved_geometry() {
    let r_in = 100.0f32;
    let r_out = 108.0f32;
    let bend_r = 300.0f32;
    let mesh = make_hollow_elbow_90(r_in, r_out, bend_r, 16, 20, true);
    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    assert!(!mesh.edge_positions.is_empty());

    // 验证起始端（alpha=0）与终止端（alpha=PI/2）顶点范围
    let mut has_start_z0 = false;
    let mut has_end_y_max = false;
    for vert in &mesh.vertices {
        let p = vert.position;
        if p[2].abs() < 1.0 && p[1].abs() < 120.0 {
            has_start_z0 = true;
        }
        if (p[1] - bend_r).abs() < 120.0 && (p[2] - bend_r).abs() < 120.0 {
            has_end_y_max = true;
        }
    }
    assert!(has_start_z0, "90° 弯头起始截面缺少与主管道切向对齐顶点");
    assert!(has_end_y_max, "90° 弯头终止截面缺少 90° 转角出管顶点");
}

#[test]
fn custom_assembly_frame_evaluates_reverse_vertical_and_rotated_horizontal() {
    use pv_model::AssemblyFrame;

    let doc = PvDocument {
        schema_version: 1,
        title: "CUSTOM-FRAME.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![
            // 倒立立式液包：起点 (1000,0,0) 沿 -Z 向下生长 800mm
            AssemblyPoint {
                id: 1,
                name: "倒立液包".to_string(),
                origin_mm: [1000.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: Some(AssemblyFrame {
                    axis_dir: [0.0, 0.0, -1.0],
                    zero_angle_dir: [1.0, 0.0, 0.0],
                }),
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "倒立筒体".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 400.0,
                        thickness_mm: 10.0,
                        length_mm: 800.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![],
                }],
            },
            // 水平面旋转卧式：起点 (-325,563,13160)，轴向 (0.4983,-0.867,0)，0° 接管指向 +Z
            AssemblyPoint {
                id: 3,
                name: "旋转卧式".to_string(),
                origin_mm: [-325.0, 563.0, 13160.0],
                orientation: Orientation::Horizontal,
                custom_frame: Some(AssemblyFrame {
                    axis_dir: [0.4983, -0.867, 0.0],
                    zero_angle_dir: [0.0, 0.0, 1.0],
                }),
                main_chain: vec![MainComponent {
                    id: 4,
                    name: "斜向筒体".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 500.0,
                        thickness_mm: 10.0,
                        length_mm: 1000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: Default::default(),
                    attachments: vec![Attachment {
                        id: 5,
                        name: "N_TOP".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 600.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 500.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    }],
                }],
            },
        ],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 20,
    };

    let scene = evaluate_document(&doc);
    let rev_cyl = scene.parts.iter().find(|p| p.name == "倒立筒体");
    assert!(rev_cyl.is_some());
    if let Some(p) = rev_cyl {
        assert!(
            p.aabb.min[2] < -790.0 && p.aabb.max[2] < 10.0,
            "倒立筒体应沿 -Z 生长至 [-800, 0]，实际 z=({}, {})",
            p.aabb.min[2],
            p.aabb.max[2]
        );
    }

    let rot_cyl = scene.parts.iter().find(|p| p.name == "斜向筒体");
    let top_noz = scene.parts.iter().find(|p| p.name == "N_TOP");
    assert!(rot_cyl.is_some() && top_noz.is_some());
    if let (Some(c), Some(n)) = (rot_cyl, top_noz) {
        // 沿 (0.4983, -0.867, 0) 生长 1000mm，终点约 (+173, -304, 13160)
        assert!(c.aabb.max[0] > 150.0 && c.aabb.min[1] < -280.0);
        // 0° 接管应向 +Z 伸出 600mm（超出筒体顶面 13160+260=13420）
        assert!(
            n.aabb.max[2] > 13700.0,
            "旋转卧式 0° 接管应指向 +Z，实际 max.z={}",
            n.aabb.max[2]
        );
    }
}

#[test]
fn ring_platform_opposite_nozzle_has_no_false_clash() {
    let doc = PvDocument {
        schema_version: 1,
        title: "PLAT-NOZ.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1(立)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "塔筒".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 2000.0,
                    thickness_mm: 20.0,
                    length_mm: 6000.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "PF1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Platform {
                            elevation_mm: 3000.0,
                            start_angle_deg: 315.0,
                            sweep_angle_deg: 270.0,
                            width_mm: 900.0,
                            guardrail_height_mm: 1050.0,
                            is_horizontal_vessel: false,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "N_OPP".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 1400.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 3200.0,
                            angle_deg: 270.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };

    let scene = evaluate_document(&doc);
    let plat_part = scene.parts.iter().find(|p| p.name == "PF1");
    let noz_part = scene.parts.iter().find(|p| p.name == "N_OPP");
    assert!(plat_part.is_some() && noz_part.is_some());
    if let (Some(p), Some(n)) = (plat_part, noz_part) {
        assert!(
            p.aabb.intersects_with_clearance(&n.aabb, 0.0),
            "前置条件：270° 环形平台与缺口方位管口整体 AABB 应有重叠区"
        );
    }
    assert!(
        scene.clash_alerts.is_empty(),
        "270° 环形平台与 270° 缺口方位管口实际不干涉，实测 {:?}",
        scene.clash_alerts
    );
}

#[test]
fn close_nozzles_distinguish_hard_clash_and_measured_clearance() {
    let make_doc = |axial_b: f64| PvDocument {
        schema_version: 1,
        title: "NOZ-DIST.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1(立)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "筒体".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 1600.0,
                    thickness_mm: 16.0,
                    length_mm: 3000.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "NA".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 1100.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 1000.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 0.0,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "NB".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 1100.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: axial_b,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 0.0,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };

    // 管外壁半径 56mm，两管中心距 132mm => 净距约 20mm（触发净距预警）
    let near_scene = evaluate_document(&make_doc(1132.0));
    assert_eq!(near_scene.clash_alerts.len(), 1);
    assert!(!near_scene.clash_alerts[0].is_hard_clash);
    assert!(near_scene.clash_alerts[0].message.contains("实测最小净距"));

    // 两管中心距 40mm => 硬干涉
    let hard_scene = evaluate_document(&make_doc(1040.0));
    assert_eq!(hard_scene.clash_alerts.len(), 1);
    assert!(hard_scene.clash_alerts[0].is_hard_clash);
}

#[test]
fn eccentric_head_nozzles_separate_cleanly_along_axial_direction() {
    let fs_a = pv_model::NozzleFlangeSpec {
        eccentricity_mm: 500.0,
        ..Default::default()
    };
    let fs_b = pv_model::NozzleFlangeSpec {
        eccentricity_mm: 500.0,
        ..Default::default()
    };
    let fs_c = pv_model::NozzleFlangeSpec {
        eccentricity_mm: 500.0,
        ..Default::default()
    };

    let doc = PvDocument {
        schema_version: 1,
        title: "HEAD-ECC.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1(立)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "顶封头".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::EllipticalHead {
                    inner_diameter_mm: 1600.0,
                    thickness_mm: 14.0,
                    blank_thickness_mm: 16.0,
                    min_formed_thickness_mm: 12.6,
                    straight_flange_mm: 25.0,
                    flipped: false,
                    standard: "GB/T 25198-2023".to_string(),
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "H_0".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 80.0,
                            projection_mm: 550.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: fs_a,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "H_180".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 80.0,
                            projection_mm: 550.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 180.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: fs_b,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 5,
                        name: "H_90".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 80.0,
                            projection_mm: 550.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 90.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: fs_c,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };
    let scene = evaluate_document(&doc);
    let p0 = scene.parts.iter().find(|p| p.name == "H_0");
    let p180 = scene.parts.iter().find(|p| p.name == "H_180");
    let p90 = scene.parts.iter().find(|p| p.name == "H_90");
    assert!(p0.is_some() && p180.is_some() && p90.is_some());
    if let (Some(a), Some(b), Some(c)) = (p0, p180, p90) {
        assert!(a.aabb.center().x > 400.0, "0° E=500 应位于 +X≈500");
        assert!(b.aabb.center().x < -400.0, "180° E=500 应位于 -X≈-500");
        assert!(c.aabb.center().y > 400.0 && c.aabb.max[2] > 500.0, "90° E=500 应沿 +Z 伸出且在 +Y≈500");
    }
    assert!(scene.clash_alerts.is_empty(), "三只封头偏心管口不应碰撞：{:?}", scene.clash_alerts);
}

#[test]
fn stacked_top_and_bottom_saddles_have_zero_clash() {
    let doc = PvDocument {
        schema_version: 1,
        title: "STACK-SADDLE.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1(卧)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "筒体1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 400.0,
                    thickness_mm: 10.0,
                    length_mm: 3000.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "底部鞍座".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: 600.0,
                            center_height_mm: 400.0,
                            wrap_angle_deg: 120.0,
                            width_mm: 140.0,
                            spec: pv_model::SaddleDetailSpec::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "顶部鞍座".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: 600.0,
                            center_height_mm: 400.0,
                            wrap_angle_deg: 120.0,
                            width_mm: 140.0,
                            spec: pv_model::SaddleDetailSpec {
                                angle_deg: 0.0,
                                ..Default::default()
                            },
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };
    let scene = evaluate_document(&doc);
    let bot = scene.parts.iter().find(|p| p.name == "底部鞍座");
    let top = scene.parts.iter().find(|p| p.name == "顶部鞍座");
    assert!(bot.is_some() && top.is_some());
    if let (Some(b), Some(t)) = (bot, top) {
        assert!(b.aabb.min[2] < -150.0, "180° 鞍座应在卧式容器底部(-Z)");
        assert!(t.aabb.max[2] > 150.0, "0° 鞍座应在卧式容器顶部(+Z)");
    }
    assert!(scene.clash_alerts.is_empty(), "上下双层鞍座不应互碰：{:?}", scene.clash_alerts);
}

#[test]
fn horizontal_vessel_top_platform_clears_top_nozzle_and_bottom_saddle() {
    let doc = PvDocument {
        schema_version: 1,
        title: "HORIZ-PLAT.pvdoc".to_string(),
        dirty: false,
        work_mode: pv_model::WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1(卧)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: 2,
                name: "筒体1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 1000.0,
                    thickness_mm: 10.0,
                    length_mm: 2400.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: 3,
                        name: "N1".to_string(),
                        material: "20#".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 50.0,
                            projection_mm: 710.0,
                            wall_thickness_mm: 5.0,
                            axial_offset_mm: 600.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 4,
                        name: "S1".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: 400.0,
                            center_height_mm: 800.0,
                            wrap_angle_deg: 120.0,
                            width_mm: 170.0,
                            spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: 5,
                        name: "卧式平台".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Platform {
                            elevation_mm: 700.0,
                            start_angle_deg: 0.0,
                            sweep_angle_deg: 180.0,
                            width_mm: 1000.0,
                            guardrail_height_mm: 1050.0,
                            is_horizontal_vessel: true,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };
    let scene = evaluate_document(&doc);
    let plat = scene.parts.iter().find(|p| p.name == "卧式平台");
    assert!(plat.is_some());
    if let Some(p) = plat {
        assert!(p.aabb.min[2] > 350.0, "卧式平台应位于筒体上方，实测 min.z={}", p.aabb.min[2]);
    }
    assert!(
        scene.clash_alerts.is_empty(),
        "卧式顶部平台应完全避开 0° 接管与 180° 鞍座：{:?}",
        scene.clash_alerts
    );
}
