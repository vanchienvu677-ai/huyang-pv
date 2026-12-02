mod openings_and_clash;

use super::*;
#[allow(unused_imports)]
use crate::main_parts::*;
#[allow(unused_imports)]
use crate::mesh_builders::*;
#[allow(unused_imports)]
use crate::raycast::*;
use pv_model::presets::{
    preset_3e_128_kettle_exchanger, preset_u_tube_exchanger, preset_y101_spray_tower,
};
#[allow(unused_imports)]
use pv_model::{
    AssemblyPoint, Attachment, InternalBaffleKind, JacketKind, LegType, LiftingLugKind,
    MainComponent, SafetyReliefKind, SightGlassKind, SphericalHeadKind, TowerInternalKind,
};
#[allow(unused_imports)]
use std::f64::consts::PI;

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
        assert_eq!(
            bolt_hole_straddle_offset_deg(n),
            0.0,
            "奇孔数 n={n} 应返回 0"
        );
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
    assert!(
        (holes6
            .iter()
            .map(|h| h.rem_euclid(90.0))
            .fold(90.0, f64::min)
            - 15.0)
            .abs()
            < 1e-9
    );

    let holes10: Vec<f64> = (0..10).map(|m| bolt_hole_angle_deg(10, m)).collect();
    for expect in [
        9.0, 45.0, 81.0, 117.0, 153.0, 189.0, 225.0, 261.0, 297.0, 333.0,
    ] {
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
    for doc in [preset_3e_128_kettle_exchanger(), preset_u_tube_exchanger()] {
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
                            assert!(
                                d >= 1.0,
                                "预置法兰 n={n} 第 {m} 孔距主轴 {axis}° 仅 {d:.3}°"
                            );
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
    assert!(
        scene
            .instanced_batches
            .iter()
            .all(|b| b.bundle_pull_offset_mm.length() > 1000.0)
    );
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
                    sling_angle_deg: 0.0,
                    device_dn_mm: 0.0,
                    head_thk_mm: 16.0,
                    pin_shaft_dia_mm: 0.0,
                    head_kind_idx: 0,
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
                    glass_material: String::new(),
                    flange_material: String::new(),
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
                    support_ring_width_mm: 0.0,
                    support_ring_thickness_mm: 0.0,
                    downcomer_thickness_mm: 0.0,
                    packing_material: String::new(),
                    packing_bulk_density_kg_m3: 0.0,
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
                    has_drain_valve: false,
                    has_heat_tracing: false,
                    has_remote_transmitter: false,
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
                    outlet_dn_mm: 0.0,
                    set_pressure_mpa: 1.65,
                    projection_mm: 980.0,
                    axial_offset_mm: 450.0,
                    angle_deg: 0.0,
                    axial_datum: pv_model::AxialDatum::default(),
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
                    outlet_dn_mm: 0.0,
                    projection_mm: 960.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
                    has_flame_arrestor: true,
                    axial_datum: pv_model::AxialDatum::default(),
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
                    outlet_dn_mm: 0.0,
                    projection_mm: 940.0,
                    axial_offset_mm: 550.0,
                    angle_deg: 180.0,
                    pn_mpa: 1.6,
                    has_siphon_or_elbow: true,
                    elbow_drop_height_mm: 0.0,
                    has_skirt_sleeve: false,
                    axial_datum: pv_model::AxialDatum::default(),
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
    let doc = preset_y101_spray_tower();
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
    assert!(
        stair_wt > 1800.0 && stair_wt < 2400.0,
        "spiral stair weight={stair_wt}"
    );
    let plat_wt: f64 = scene
        .parts
        .iter()
        .filter(|p| p.type_label == "塔器平台")
        .map(|p| p.props.weight_kg)
        .sum();
    assert!(
        plat_wt > 1200.0 && plat_wt < 3200.0,
        "platform weight={plat_wt}"
    );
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
    assert!(
        front_y < center.y,
        "front_y={} center.y={}",
        front_y,
        center.y
    );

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
fn standard_fasteners_build_hex_nuts_washers_and_standard_specs() {
    // 1. GB/T 6170-2015 M20 六角螺母：对边宽 S=30mm、厚度 m=18mm，严格 18 条工程硬边（36 端点）
    let hex = make_hex_prism(30.0, 18.0);
    assert_eq!(hex.edge_positions.len(), 36);
    let hex_aabb = hex.compute_aabb();
    let expected_r = 30.0_f32 / 3.0_f32.sqrt();
    assert!((hex_aabb.max[0] - expected_r).abs() < 0.05);
    assert!((hex_aabb.max[2] - 18.0).abs() < 0.05);

    // 2. 规格解析与孔径反推
    assert_eq!(parse_metric_bolt_dia_mm("M20"), Some(20));
    assert_eq!(parse_metric_bolt_dia_mm("M24×160"), Some(24));
    assert_eq!(infer_standard_metric_dia_from_hole_mm(18.0), 16);
    assert_eq!(infer_standard_metric_dia_from_hole_mm(22.0), 20);
    assert_eq!(infer_standard_metric_dia_from_hole_mm(26.0), 24);

    // 3. 标准等长双头螺柱组件（NB/T 47027 重型六角螺母 H=d 无垫圈）与地脚双螺母组件外包络验证
    let stud = make_standard_stud_bolt_assembly(20, 0.0, 24.0, true, false);
    let stud_aabb = stud.compute_aabb();
    assert!(
        stud_aabb.max[0] > 16.5,
        "M20 重型六角螺母外接圆半径应 ≈ 17.32mm"
    );
    assert!(stud_aabb.min[2] < -25.0 && stud_aabb.max[2] > 49.0);

    let anchor = make_standard_anchor_bolt_assembly(36, 250.0, 0.0);
    let anchor_aabb = anchor.compute_aabb();
    assert!(
        anchor_aabb.max[0] > 32.0,
        "M36 地脚螺栓含垫圈/双螺母外半径应 > 32mm"
    );
    assert!(anchor_aabb.max[2] > 250.0 + 62.0);

    // M10×35 接地板成套六角头螺栓（GB/T 5783 + GB/T 97.1 + GB/T 93 + GB/T 6170）
    let ground_bolt = make_standard_hex_bolt_assembly(10, 35.0, -5.0, 5.0);
    let gb_aabb = ground_bolt.compute_aabb();
    assert!(gb_aabb.max[0] >= 9.9, "M10 平垫圈外半径应 ≈ 10mm");
    assert!(gb_aabb.max[2] - gb_aabb.min[2] > 40.0);

    // 4. 实盘预置：设备法兰与所有带法兰接管均须输出带国标号的重型六角螺母紧固件（走 GPU Instancing 批次）
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let eq_bolts: Vec<&InstancedFastenerBatch> = scene
        .instanced_fasteners
        .iter()
        .filter(|b| b.type_label == "法兰紧固件")
        .collect();
    assert!(!eq_bolts.is_empty());
    assert!(eq_bolts.iter().all(|b| b.spec.contains("NB/T 47027-2012")
        && b.spec.contains("重型六角螺母")
        && !b.instances.is_empty()));

    let noz_bolts: Vec<&InstancedFastenerBatch> = scene
        .instanced_fasteners
        .iter()
        .filter(|b| b.sub_part_key.as_deref() == Some("螺柱/螺母组") && b.type_label == "紧固件")
        .collect();
    assert!(!noz_bolts.is_empty());
    assert!(
        noz_bolts
            .iter()
            .all(|b| b.spec.contains("重型六角螺母") && !b.instances.is_empty())
    );

    // 5. 射线拾取应当支持直接点选命中实例化螺栓并返回所属接管 NodeId
    let sample_batch = noz_bolts[0];
    let first_inst = sample_batch.instances[0];
    let inst_xf = Mat4::from_cols_array_2d(&first_inst.model);
    let bolt_center = inst_xf.transform_point3(sample_batch.unit_mesh.compute_aabb().center());
    let ray_origin = bolt_center + Vec3::new(0.0, 0.0, 200.0);
    let hit = pick_ray(&scene, ray_origin, Vec3::NEG_Z, 0.0, 0.0, None);
    assert!(
        hit.is_some_and(|h| h.node_id == sample_batch.node_id),
        "射线穿透螺栓中心时应当命中紧固件所属接管节点 ID={}",
        sample_batch.node_id
    );
}

#[test]
fn nozzle_and_equipment_flange_fastener_rules_work_end_to_end() {
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, LiningKind, LiningSpec, MainComponent,
        MainComponentKind, MfgStatus, NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta,
        PvDocument, WorkMode,
    };

    // 1. 接管/人孔规则 + 内衬螺栓加长增量缓存失效 + 3D 长度同步
    let mut doc = PvDocument {
        schema_version: 1,
        title: "FASTENER-RULE-TEST".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 1,
    };
    let shell_id = doc.alloc_id();
    let open_noz_id = doc.alloc_id();
    let mating_noz_id = doc.alloc_id();
    let elbow_manhole_id = doc.alloc_id();
    let open_manhole_id = doc.alloc_id();

    let make_noz = |id,
                    name: &str,
                    angle: f64,
                    axial: f64,
                    is_mh: bool,
                    blind: bool,
                    mating: bool,
                    elbow: bool| {
        Attachment {
            id,
            name: name.to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: if is_mh { 450.0 } else { 150.0 },
                projection_mm: 950.0,
                wall_thickness_mm: 10.0,
                axial_offset_mm: axial,
                angle_deg: angle,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: is_mh,
                flange_spec: NozzleFlangeSpec {
                    standard: "ASME B16.5".to_string(),
                    class_rating: Some(150),
                    has_blind_flange: blind,
                    has_mating_fasteners: mating,
                    has_elbow: elbow,
                    ..NozzleFlangeSpec::default()
                },
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        }
    };

    let shell = MainComponent {
        id: shell_id,
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1400.0,
            thickness_mm: 14.0,
            length_mm: 3000.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: vec![
            make_noz(
                open_noz_id,
                "N1敞口",
                0.0,
                500.0,
                false,
                false,
                false,
                false,
            ),
            make_noz(
                mating_noz_id,
                "N2单配",
                90.0,
                1000.0,
                false,
                false,
                true,
                false,
            ),
            make_noz(
                elbow_manhole_id,
                "M1弯头互斥",
                180.0,
                1500.0,
                true,
                true,
                true,
                true,
            ),
            make_noz(
                open_manhole_id,
                "M2人孔成套",
                270.0,
                2200.0,
                true,
                false,
                false,
                false,
            ),
        ],
    };

    let ap_id = doc.alloc_id();
    doc.assemblies = vec![AssemblyPoint {
        id: ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![shell],
    }];

    let mut cache = GeometryCache::default();
    let s1 = evaluate_document_cached(&doc, &mut cache);
    assert!(
        !s1.parts
            .iter()
            .any(|p| p.node_id == open_noz_id && p.sub_part_key.as_deref() == Some("垫片"))
    );
    assert!(
        !s1.instanced_fasteners
            .iter()
            .any(|b| b.node_id == open_noz_id)
    );
    assert!(
        s1.parts
            .iter()
            .any(|p| p.node_id == mating_noz_id && p.sub_part_key.as_deref() == Some("垫片"))
    );
    assert!(
        s1.instanced_fasteners
            .iter()
            .any(|b| b.node_id == mating_noz_id)
    );
    assert!(
        !s1.parts
            .iter()
            .any(|p| p.node_id == mating_noz_id && p.sub_part_key.as_deref() == Some("法兰盖(BL)"))
    );
    assert!(
        !s1.parts
            .iter()
            .any(|p| p.node_id == elbow_manhole_id && p.sub_part_key.as_deref() == Some("垫片"))
    );
    assert!(
        !s1.instanced_fasteners
            .iter()
            .any(|b| b.node_id == elbow_manhole_id)
    );
    assert!(
        s1.parts.iter().any(
            |p| p.node_id == open_manhole_id && p.sub_part_key.as_deref() == Some("法兰盖(BL)")
        )
    );
    assert!(
        s1.parts
            .iter()
            .any(|p| p.node_id == open_manhole_id && p.sub_part_key.as_deref() == Some("垫片"))
    );
    assert!(
        s1.instanced_fasteners
            .iter()
            .any(|b| b.node_id == open_manhole_id)
    );

    let stud_len_before = s1
        .instanced_fasteners
        .iter()
        .find(|b| b.node_id == mating_noz_id)
        .map(|b| {
            let ab = b.unit_mesh.compute_aabb();
            ab.max[2] - ab.min[2]
        })
        .unwrap_or(0.0);

    // 启用内衬加长螺栓后，缓存必须失效重算，且 3D 螺柱总长实际增长
    doc.lining.kind = LiningKind::Ptfe;
    doc.lining.thickness_mm = 4.0;
    doc.lining.extend_bolts = true;
    let s2 = evaluate_document_cached(&doc, &mut cache);
    let stud_len_after = s2
        .instanced_fasteners
        .iter()
        .find(|b| b.node_id == mating_noz_id)
        .map(|b| {
            let ab = b.unit_mesh.compute_aabb();
            ab.max[2] - ab.min[2]
        })
        .unwrap_or(0.0);
    assert!(
        stud_len_after > stud_len_before + 1.0,
        "开启内衬螺栓加长后 3D 螺柱杆身长度应增加: before={stud_len_before}, after={stud_len_after}"
    );

    // 2. 设备法兰配对与孤立单法兰验证
    let mut eq_doc = PvDocument {
        schema_version: 1,
        title: "EQ-FLANGE-PAIR".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 1,
    };
    let f1 = eq_doc.alloc_id();
    let g1 = eq_doc.alloc_id();
    let ts = eq_doc.alloc_id();
    let g2 = eq_doc.alloc_id();
    let f2 = eq_doc.alloc_id();
    let cyl = eq_doc.alloc_id();
    let f_iso = eq_doc.alloc_id();

    let mk_flange = |id, name: &str, flipped: bool| MainComponent {
        id,
        name: name.to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1000.0,
            outer_diameter_mm: 1140.0,
            height_mm: 80.0,
            bolt_count: 28,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
            flipped,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let mk_gasket = |id, name: &str| MainComponent {
        id,
        name: name.to_string(),
        material: "304缠绕垫".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::Gasket {
            inner_diameter_mm: 1010.0,
            outer_diameter_mm: 1080.0,
            thickness_mm: 6.0,
            radial_expand_mm: 0.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let eq_ap_id = eq_doc.alloc_id();
    eq_doc.assemblies = vec![AssemblyPoint {
        id: eq_ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![
            mk_flange(f1, "法兰1", false),
            mk_gasket(g1, "垫片1"),
            MainComponent {
                id: ts,
                name: "管板1".to_string(),
                material: "16MnIII".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Tubesheet {
                    outer_diameter_mm: 1140.0,
                    thickness_mm: 60.0,
                    tube_od_mm: 25.0,
                    tube_pitch_mm: 32.0,
                    hole_count: 120,
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: Vec::new(),
            },
            mk_gasket(g2, "垫片2"),
            mk_flange(f2, "法兰2", true),
            MainComponent {
                id: cyl,
                name: "筒体".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 1000.0,
                    thickness_mm: 12.0,
                    length_mm: 1200.0,
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: Vec::new(),
            },
            mk_flange(f_iso, "孤立法兰", false),
        ],
    }];
    let eq_scene = evaluate_document(&eq_doc);
    assert_eq!(
        eq_scene
            .instanced_fasteners
            .iter()
            .filter(|b| b.node_id == f1)
            .count(),
        1,
        "5件夹管板主法兰应只生成1套贯通螺栓"
    );
    assert!(
        !eq_scene.instanced_fasteners.iter().any(|b| b.node_id == f2),
        "5件夹管板被配对的第二片法兰不应重复生成第二套螺栓"
    );
    assert!(
        !eq_scene
            .instanced_fasteners
            .iter()
            .any(|b| b.node_id == f_iso),
        "孤立单片设备法兰不应生成悬空螺栓"
    );
}

#[test]
fn eccentric_cone_azimuth_shifts_3d_bounding_box_and_invalidates_cache() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let cone_id = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::Cone { .. }))
        .map(|m| m.id)
        .unwrap_or(0);
    assert!(cone_id > 0);
    let mut cache = GeometryCache::default();

    doc.set_main_extra_meta(
        cone_id,
        &pv_model::MainPartExtraMeta {
            cone_kind: "偏心锥".to_string(),
            cone_eccentric_azimuth_deg: Some(0.0),
            ..Default::default()
        },
    );
    let s0 = evaluate_document_cached(&doc, &mut cache);
    let part0 = s0.parts.iter().find(|p| p.node_id == cone_id);
    assert!(part0.is_some());

    doc.set_main_extra_meta(
        cone_id,
        &pv_model::MainPartExtraMeta {
            cone_kind: "偏心锥".to_string(),
            cone_eccentric_azimuth_deg: Some(90.0),
            ..Default::default()
        },
    );
    let s90 = evaluate_document_cached(&doc, &mut cache);
    assert!(
        cache.last_stats().main_misses >= 1,
        "修改锥壳偏心方位应失效主构件缓存"
    );
    let part90 = s90.parts.iter().find(|p| p.node_id == cone_id);
    assert!(part90.is_some());
    if let (Some(p0), Some(p90)) = (part0, part90) {
        let diff = (p0.aabb.max[0] - p90.aabb.max[0]).abs()
            + (p0.aabb.max[1] - p90.aabb.max[1]).abs()
            + (p0.aabb.max[2] - p90.aabb.max[2]).abs();
        assert!(
            diff > 10.0,
            "偏心锥 0° 与 90° 应产生不同的空间包围盒，实际差值 {diff}"
        );
    }
}

#[test]
fn equipment_flange_extra_meta_drives_bolt_length_and_facing_mesh() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let pair = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
        .map(|m| m.id);
    if let Some(fid) = pair {
        doc.set_main_extra_meta(
            fid,
            &pv_model::MainPartExtraMeta {
                flange_type_label: "NB/T 47023 长颈对焊 (WN)".to_string(),
                flange_standard: "NB/T 47023-2012".to_string(),
                flange_bcd_mm: 1120.0,
                flange_bolt_dia_mm: Some(30.0),
                flange_ring_thickness_mm: Some(54.0),
                flange_neck_height_h2_mm: Some(46.0),
                flange_straight_height_h1_mm: Some(12.0),
                flange_facing_d_mm: Some(1060.0),
                flange_facing_f1_mm: Some(3.0),
                flange_stud_length_mm: Some(240.0),
                ..Default::default()
            },
        );
        let scene = evaluate_document(&doc);
        let fastener = scene.instanced_fasteners.iter().find(|b| b.node_id == fid);
        if let Some(fb) = fastener {
            assert!(
                fb.spec.contains("M30×240"),
                "3D 紧固件规格应消费侧表螺柱径与标准长度，实际：{}",
                fb.spec
            );
        }
        assert!(
            scene.parts.iter().any(|p| p.node_id == fid),
            "设备法兰网格应正常生成"
        );
    }
}

#[ignore]
#[test]
fn perf_baseline_kernel_and_raycast() {
    let mut heavy_doc = preset_3e_128_kettle_exchanger();
    for ap in &mut heavy_doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    outer_limit_dia_mm,
                    ..
                } = &mut att.kind
                {
                    *tube_od_mm = 19.0;
                    *pitch_mm = 24.0;
                    *outer_limit_dia_mm = 3000.0;
                }
            }
        }
    }

    let t0 = std::time::Instant::now();
    let mut cache = GeometryCache::default();
    let scene0 = evaluate_document_cached(&heavy_doc, &mut cache);
    let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let tube_count: usize = scene0
        .instanced_batches
        .iter()
        .map(|b| b.instances.len())
        .sum();

    // 微编辑 1：改单个接管的视觉颜色（所有主壳体与万管管束应命中缓存）
    let mut target_att_id = None;
    for ap in &heavy_doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if matches!(att.kind, AttachmentKind::Nozzle { .. }) {
                    target_att_id = Some(att.id);
                    break;
                }
            }
        }
    }
    let mut hit_samples = Vec::new();
    for step in 0..5 {
        if let Some(nid) = target_att_id
            && let Some(att) = heavy_doc.find_attachment_mut(nid)
        {
            att.visual.r = 100 + step as u8 * 10;
        }
        let ts = std::time::Instant::now();
        let _ = evaluate_document_cached(&heavy_doc, &mut cache);
        hit_samples.push(ts.elapsed().as_secs_f64() * 1000.0);
    }
    hit_samples.sort_by(f64::total_cmp);

    // 微编辑 2：改一个非穿孔普通附件名称/宽度（鞍座），检测父壳体和管束是否无谓重算
    let mut saddle_id = None;
    for ap in &heavy_doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if matches!(att.kind, AttachmentKind::Saddle { .. }) {
                    saddle_id = Some(att.id);
                    break;
                }
            }
        }
    }
    let mut saddle_samples = Vec::new();
    for step in 0..5 {
        if let Some(sid) = saddle_id
            && let Some(att) = heavy_doc.find_attachment_mut(sid)
            && let AttachmentKind::Saddle { width_mm, .. } = &mut att.kind
        {
            *width_mm = 200.0 + step as f64 * 10.0;
        }
        let ts = std::time::Instant::now();
        let _ = evaluate_document_cached(&heavy_doc, &mut cache);
        saddle_samples.push(ts.elapsed().as_secs_f64() * 1000.0);
    }
    saddle_samples.sort_by(f64::total_cmp);

    // 100 次射线拾取（混合管束命中、主壳体命中、空背景）
    let center = scene0.total_aabb.center();
    let tr = std::time::Instant::now();
    let mut hit_cnt = 0usize;
    for i in 0..100 {
        let phase = (i % 3) as f32;
        let (origin, dir) = if phase == 0.0 {
            (
                center + Vec3::new(0.0, -5000.0, (i as f32 - 50.0) * 5.0),
                Vec3::Y,
            )
        } else if phase == 1.0 {
            (
                center + Vec3::new((i as f32 - 50.0) * 15.0, -5000.0, 200.0),
                Vec3::Y,
            )
        } else {
            (center + Vec3::new(0.0, -5000.0, 9000.0), Vec3::Y)
        };
        if pick_ray(&scene0, origin, dir, 0.0, 0.0, None).is_some() {
            hit_cnt += 1;
        }
    }
    let ray100_ms = tr.elapsed().as_secs_f64() * 1000.0;

    // 净距碰撞自检耗时
    let tc = std::time::Instant::now();
    let clashes = detect_nozzle_clearances(&scene0.parts);
    let clearance_ms = tc.elapsed().as_secs_f64() * 1000.0;

    println!(
        "[PERF_KERNEL] parts={} tubes={} cold_ms={:.2} hit_edit_med_ms={:.2} saddle_edit_med_ms={:.2} ray100_ms={:.2} hits={} clearance_ms={:.2} clashes={} last_stats={:?}",
        scene0.parts.len(),
        tube_count,
        cold_ms,
        hit_samples[2],
        saddle_samples[2],
        ray100_ms,
        hit_cnt,
        clearance_ms,
        clashes.len(),
        cache.last_stats,
    );
}

#[test]
fn raycast_instanced_extreme_nonuniform_scale_succeeds() {
    use pv_geom::{InstanceRaw, MeshVertex};

    // 构造不同网格尺寸的单位管：先测小网格无 BVH 路径，再测 >=48 三角形走 Unit BVH 路径
    for radial_segs in [8_usize, 32_usize] {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        // 底圆 z=0 环 + 顶圆 z=1 环 + 两端中心极点封盖
        let center_bot = 0_u32;
        let center_top = 1_u32;
        verts.push(MeshVertex {
            position: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        });
        verts.push(MeshVertex {
            position: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, 1.0],
        });
        for i in 0..radial_segs {
            let a = (i as f32) * std::f32::consts::TAU / (radial_segs as f32);
            let (s, c) = a.sin_cos();
            verts.push(MeshVertex {
                position: [c, s, 0.0],
                normal: [c, s, 0.0],
            });
            verts.push(MeshVertex {
                position: [c, s, 1.0],
                normal: [c, s, 0.0],
            });
        }
        for i in 0..radial_segs {
            let next = (i + 1) % radial_segs;
            let b0 = 2 + (i * 2) as u32;
            let t0 = b0 + 1;
            let b1 = 2 + (next * 2) as u32;
            let t1 = b1 + 1;
            // 侧面双三角形
            indices.extend_from_slice(&[b0, b1, t1, b0, t1, t0]);
            // 底盖与顶盖
            indices.extend_from_slice(&[center_bot, b1, b0]);
            indices.extend_from_slice(&[center_top, t0, t1]);
        }

        let unit_mesh = SharedMesh::new(CadMesh {
            vertices: verts,
            indices,
            ..Default::default()
        });
        // 极端非均匀缩放：半径 10mm，管长 10000mm（local_dir_len_Z = 1e-4）
        let model = Mat4::from_scale(Vec3::new(10.0, 10.0, 10000.0)).to_cols_array_2d();
        let batch = InstancedTubeBatch {
            node_id: 1,
            unit_mesh,
            instances: SharedInstances::new(vec![InstanceRaw {
                model,
                color: [0.8, 0.5, 0.2, 1.0],
            }]),
            aabb: Aabb {
                min: [-10.0, -10.0, 0.0],
                max: [10.0, 10.0, 10000.0],
            },
            visible: true,
            explode_offset_mm: Vec3::ZERO,
            bundle_pull_offset_mm: Vec3::ZERO,
            mfg_stage: MfgStage::NotStarted,
        };
        let mut scene = EvaluatedScene::default();
        scene.instanced_batches.push(batch);

        // 1. 沿 Z 轴正向直射端盖：之前未归一化 local_dir 时 |local_dir|=1e-4 导致 a.abs()<1e-6 全部漏拾取
        let hit_axial = pick_ray(&scene, Vec3::new(2.5, 1.5, -500.0), Vec3::Z, 0.0, 0.0, None);
        assert!(
            hit_axial.is_some(),
            "radial_segs={radial_segs}: 极端非均匀缩放沿轴线拾取端盖不应漏掉"
        );
        if let Some(h1) = hit_axial {
            assert!(
                (h1.distance_mm - 500.0).abs() < 1e-1,
                "dist={}",
                h1.distance_mm
            );
        }

        // 2. 沿 Y 轴侧向命中中段管壁（z = 5000mm）
        let hit_side = pick_ray(
            &scene,
            Vec3::new(0.0, -200.0, 5000.0),
            Vec3::Y,
            0.0,
            0.0,
            None,
        );
        assert!(
            hit_side.is_some(),
            "radial_segs={radial_segs}: 侧向拾取长管壁不应漏掉"
        );
        if let Some(h2) = hit_side {
            assert!(
                (h2.distance_mm - 190.0).abs() < 1.5,
                "dist={}",
                h2.distance_mm
            );
        }
    }
}

#[test]
fn perforated_shells_and_flanges_are_watertight_closed_solids() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    for part in &scene.parts {
        eprintln!("{} closed={}", part.name, part.mesh.is_closed_solid());
        assert!(
            part.mesh.is_closed_solid(),
            "3E-128 实体部件「{}」网格必须保持严格水密闭合，否则 GPU 剖切会漏封口",
            part.name
        );
    }

    // 验证包含贴近端面开孔的筒体网格依然保持严格水密闭合
    let edge_openings = [
        ShellOpening {
            angle_rad: 0.4,
            axial_z: 90.0,
            hole_r: 110.0,
            eccentricity: 0.0,
            tilt_rad: 0.0,
        },
        ShellOpening {
            angle_rad: 2.8,
            axial_z: 920.0,
            hole_r: 100.0,
            eccentricity: 40.0,
            tilt_rad: 0.15,
        },
    ];
    let edge_shell = make_hollow_frustum_with_openings(
        400.0,
        416.0,
        450.0,
        466.0,
        0.0,
        1000.0,
        36,
        true,
        &edge_openings,
    );
    assert!(
        edge_shell.is_watertight_closed(),
        "贴近端面的双开孔锥筒壳体必须保持水密闭合"
    );

    // 验证大孔距比触发桥接带 (beta < half_sector) 与临界小数半径盲盖均水密闭合
    let bridged_flange = make_perforated_flange_ring(520.0, 620.0, 0.0, 45.0, 575.0, 14.0, 8, true);
    assert!(
        bridged_flange.is_watertight_closed(),
        "带扇区桥接带的少螺栓打孔法兰环必须保持水密闭合"
    );
    let atm_blind = make_perforated_blind_flange(280.0, 1003.0, 1013.0, 257.5, 9.0, 16, true);
    assert!(
        atm_blind.is_watertight_closed(),
        "临界径向步长 (.005mm 量化边界) 盲板法兰盖必须保持严格水密闭合"
    );
}

/// 封闭立方体网格（12 个三角形，所有无向边成对出现）；传入较少的三角形即得到开口盒
fn closed_box_mesh(triangle_count: usize) -> CadMesh {
    let positions = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
        [10.0, 0.0, 10.0],
        [10.0, 10.0, 10.0],
        [0.0, 10.0, 10.0],
    ];
    let tris: [[u32; 3]; 12] = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    CadMesh {
        vertices: positions
            .into_iter()
            .map(|position| pv_geom::MeshVertex {
                position,
                normal: [0.0, 0.0, 1.0],
            })
            .collect(),
        indices: tris
            .iter()
            .take(triangle_count.min(tris.len()))
            .flatten()
            .copied()
            .collect(),
        ..Default::default()
    }
}

/// 审核 P1-渲染2 回归（按主干现状重写）。
///
/// 主干不设 `RenderPart.topo_closed` 字段：拓扑闭合语义由 `SharedMesh::is_closed_solid()`
/// 惰性判定并缓存，GPU（`buffers.rs` → Stencil 实心封口阶段）与 CPU 光栅器直接消费该标记，
/// 非闭合薄片被排除出封口以防 Stencil 泄漏。本测试在 kernel 的全部构建入口锁定这一语义：
/// 外部 B-Rep 构件、只读参考底模、文档求值（主链 / 附件 / 实例化批，含增量缓存复用路径）
/// 产出的网格句柄必须「水密实体判闭合、开口薄片判不闭合」，且缓存标记与对网格的即时重算
/// 逐一吻合（防默认值 / 缓存错位造成 Stencil 泄漏或漏封口）。
#[test]
fn render_parts_carry_topology_closed_semantics() {
    let solid_mesh = closed_box_mesh(12);
    let open_mesh = closed_box_mesh(10); // 拆掉顶面 → 开口薄片
    assert!(solid_mesh.is_watertight_closed());
    assert!(!open_mesh.is_watertight_closed());

    // ① 外部 B-Rep 工程包解码构件构建入口
    let imported_solid = build_imported_brep_render_part(
        7001,
        "外部 B-Rep 实体".to_string(),
        "外部 B-Rep".to_string(),
        String::new(),
        false,
        PartVisual::default(),
        MfgStage::NotStarted,
        [0.0; 3],
        solid_mesh.clone(),
        PhysicalProps::default(),
    );
    let imported_sheet = build_imported_brep_render_part(
        7002,
        "外部 B-Rep 薄片".to_string(),
        "外部 B-Rep".to_string(),
        String::new(),
        false,
        PartVisual::default(),
        MfgStage::NotStarted,
        [0.0; 3],
        open_mesh.clone(),
        PhysicalProps::default(),
    );
    assert!(
        imported_solid.mesh.is_closed_solid(),
        "外部 B-Rep 水密实体在构建入口必须判闭合（可参与 Stencil 封口）"
    );
    assert!(
        !imported_sheet.mesh.is_closed_solid(),
        "外部 B-Rep 开口薄片在构建入口必须判不闭合（封口阶段必须跳过）"
    );

    // ② 只读外部参考底模构建入口
    let reference_solid =
        build_reference_render_part(0, "参考底模实体".to_string(), solid_mesh, 255, true);
    let reference_sheet =
        build_reference_render_part(1, "参考底模开口".to_string(), open_mesh, 255, true);
    assert!(
        reference_solid.mesh.is_closed_solid(),
        "参考底模水密实体必须判闭合"
    );
    assert!(
        !reference_sheet.mesh.is_closed_solid(),
        "参考底模开口薄片必须判不闭合"
    );

    // ③ 文档求值：预设场景主链 + 附件 + 实例化批
    for doc in [preset_3e_128_kettle_exchanger(), preset_u_tube_exchanger()] {
        assert_scene_closed_semantics_consistent(&evaluate_document(&doc), "预设场景");
    }

    // ④ 附件构建点 + 增量缓存复用路径：首帧冷建与命中缓存的后续求值必须携带同一语义
    let mut doc = preset_3e_128_kettle_exchanger();
    if let Some(mc) = doc.assemblies[0].main_chain.first_mut() {
        mc.attachments.extend([
            Attachment {
                id: 9301,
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
                id: 9302,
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
                    sling_angle_deg: 0.0,
                    device_dn_mm: 0.0,
                    head_thk_mm: 16.0,
                    pin_shaft_dia_mm: 0.0,
                    head_kind_idx: 0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            },
        ]);
    }
    let mut cache = GeometryCache::default();
    let cold = evaluate_document_cached(&doc, &mut cache);
    assert_scene_closed_semantics_consistent(&cold, "附件场景冷建");
    let warm = evaluate_document_cached(&doc, &mut cache);
    assert_scene_closed_semantics_consistent(&warm, "附件场景缓存命中");
    let attachment_part_cnt = warm
        .parts
        .iter()
        .filter(|p| p.node_id == 9301 || p.node_id == 9302)
        .count();
    assert!(attachment_part_cnt > 0, "附件构建点必须产出渲染部件");
    for part in warm.parts.iter().filter(|p| p.node_id == 9301) {
        assert!(
            part.mesh.is_closed_solid(),
            "支腿实体部件「{}」必须判闭合，否则剖切时支腿漏封口",
            part.name
        );
    }
}

/// 逐部件核对场景的拓扑闭合语义：缓存标记与对网格的即时重算一致，且场景同时存在
/// 水密实体（可参与 Stencil 封口）与带三角面的部件；实例化批单元网格必须水密闭合
fn assert_scene_closed_semantics_consistent(scene: &EvaluatedScene, label: &str) {
    assert!(!scene.parts.is_empty(), "{label}必须产出渲染部件");
    let mut closed_cnt = 0_usize;
    for part in &scene.parts {
        if part.mesh.indices.is_empty() {
            continue;
        }
        assert_eq!(
            part.mesh.is_closed_solid(),
            part.mesh.is_watertight_closed(),
            "{label}部件「{}」的拓扑闭合标记与网格检查不一致",
            part.name
        );
        if part.mesh.is_closed_solid() {
            closed_cnt += 1;
        }
    }
    assert!(closed_cnt > 0, "{label}必须存在水密实体部件（Solid 语义）");
    for batch in &scene.instanced_batches {
        assert_eq!(
            batch.unit_mesh.is_closed_solid(),
            batch.unit_mesh.is_watertight_closed(),
            "{label}实例化批单元网格的拓扑闭合标记与网格检查不一致"
        );
        assert!(
            batch.unit_mesh.is_closed_solid(),
            "{label}换热管束单元网格必须水密闭合，否则 GPU 封口阶段会整批跳过管束封口"
        );
    }
}

#[test]
fn manhole_standard_table_atmospheric_and_mechanisms_are_watertight() {
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
        MfgStatus, NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta, PvDocument, WorkMode,
    };

    let mut doc = PvDocument {
        schema_version: 1,
        title: "MANHOLE-MECH-TEST".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 1,
    };
    let shell_id = doc.alloc_id();
    let atm_id = doc.alloc_id();
    let left_id = doc.alloc_id();
    let right_id = doc.alloc_id();
    let vdavit_id = doc.alloc_id();
    let hdavit_id = doc.alloc_id();
    let quick_id = doc.alloc_id();

    let mk_mh =
        |id, name: &str, axial: f64, pn: f64, std: &str, face: &str, dir: &str| Attachment {
            id,
            name: name.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 450.0,
                projection_mm: 1000.0,
                wall_thickness_mm: 10.0,
                axial_offset_mm: axial,
                angle_deg: 0.0,
                has_repad: false,
                pn_mpa: pn,
                is_manhole: true,
                flange_spec: NozzleFlangeSpec {
                    manhole_standard: std.to_string(),
                    manhole_facing: face.to_string(),
                    manhole_open_dir: dir.to_string(),
                    ..NozzleFlangeSpec::default()
                },
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };

    let shell = MainComponent {
        id: shell_id,
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1600.0,
            thickness_mm: 12.0,
            length_mm: 4000.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: vec![
            mk_mh(atm_id, "M1常压", 600.0, 0.0, "HG/T 21515-2014", "FF", ""),
            mk_mh(
                left_id,
                "M2左开",
                1300.0,
                1.6,
                "HG/T 21517-2014",
                "RF",
                "垂直左开",
            ),
            mk_mh(
                right_id,
                "M3右开",
                2000.0,
                1.6,
                "HG/T 21517-2014",
                "RF",
                "垂直右开",
            ),
            mk_mh(
                vdavit_id,
                "M4垂吊",
                3300.0,
                1.6,
                "HG/T 21520-2014",
                "RF",
                "垂直右开",
            ),
            mk_mh(
                hdavit_id,
                "M5平吊",
                2650.0,
                1.6,
                "HG/T 21524-2014",
                "RF",
                "水平转臂",
            ),
            mk_mh(
                quick_id,
                "M6快开",
                950.0,
                0.0,
                "HG/T 21525-2014",
                "FF",
                "垂直右开",
            ),
        ],
    };
    let ap_id = doc.alloc_id();
    doc.assemblies = vec![AssemblyPoint {
        id: ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![shell],
    }];

    let scene = evaluate_document(&doc);

    // 1. 常压人孔（PN=0）必须完整生成管法兰、垫片、法兰盖(BL)、螺柱与启闭机构
    for sk in ["管法兰", "垫片", "法兰盖(BL)", "启闭机构"] {
        assert!(
            scene
                .parts
                .iter()
                .any(|p| p.node_id == atm_id && p.sub_part_key.as_deref() == Some(sk)),
            "常压人孔 M1 缺少子件：{sk}"
        );
    }
    assert!(
        scene
            .instanced_fasteners
            .iter()
            .any(|b| b.node_id == atm_id),
        "常压人孔 M1 应生成成套螺柱/螺母组"
    );

    // 2. 所有人孔子件网格必须严格水密闭合
    for part in &scene.parts {
        assert!(
            part.mesh.is_closed_solid(),
            "人孔测试部件「{}」网格必须保持严格水密闭合",
            part.name
        );
    }

    // 3. 垂直左开 vs 垂直右开：在 angle=0° 径向坐标系下局部 +X 对应世界 +Y，铰链位置应沿 Y 对称翻转
    let left_mech = scene
        .parts
        .iter()
        .find(|p| p.node_id == left_id && p.sub_part_key.as_deref() == Some("启闭机构"));
    let right_mech = scene
        .parts
        .iter()
        .find(|p| p.node_id == right_id && p.sub_part_key.as_deref() == Some("启闭机构"));
    assert!(left_mech.is_some() && right_mech.is_some());
    if let (Some(lm), Some(rm)) = (left_mech, right_mech) {
        assert!(
            lm.aabb.min[1] < -300.0 && rm.aabb.max[1] > 300.0,
            "垂直左开与右开铰链应分别位于 -Y 与 +Y 侧：left={:?}, right={:?}",
            lm.aabb,
            rm.aabb
        );
    }

    // 4. 垂直吊盖人孔的启闭机构应带标准规格说明，且 90° 弯管转臂沿容器轴向(+Z)高出盲盖顶缘
    let vd_mech = scene
        .parts
        .iter()
        .find(|p| p.node_id == vdavit_id && p.sub_part_key.as_deref() == Some("启闭机构"));
    assert!(
        vd_mech.is_some_and(|p| p.spec.contains("垂直吊盖") && p.aabb.max[2] > 3680.0),
        "垂直吊盖人孔启闭机构应包含竖向套筒与 90° 弯管悬臂并高出盲盖顶缘"
    );

    // 5. 水平吊盖（HG/T 21524）与常压快开手轮（HG/T 21525）启闭机构均应生成且水密闭合
    let hd_mech = scene
        .parts
        .iter()
        .find(|p| p.node_id == hdavit_id && p.sub_part_key.as_deref() == Some("启闭机构"));
    assert!(
        hd_mech.is_some_and(|p| p.spec.contains("水平吊盖") && !p.mesh.indices.is_empty()),
        "水平吊盖人孔应生成非空水密启闭机构"
    );
    let qk_mech = scene
        .parts
        .iter()
        .find(|p| p.node_id == quick_id && p.sub_part_key.as_deref() == Some("启闭机构"));
    assert!(
        qk_mech.is_some_and(|p| p.spec.contains("快开") && !p.mesh.indices.is_empty()),
        "常压快开手轮人孔应生成非空水密手轮启闭机构"
    );
}

#[test]
fn oblong_manhole_21526_builds_watertight_racetrack_and_perimeter_bolts() {
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
        MfgStatus, NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta, PvDocument, WorkMode,
    };

    let mut doc = PvDocument {
        schema_version: 1,
        title: "OBLONG-21526-TEST".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 1,
    };
    let shell_id = doc.alloc_id();
    let mh_450_id = doc.alloc_id();
    let mh_500_id = doc.alloc_id();

    let mk_oblong = |id, name: &str, dn: f64, axial: f64| Attachment {
        id,
        name: name.to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::Nozzle {
            dn_mm: dn,
            projection_mm: 1050.0,
            wall_thickness_mm: 10.0,
            axial_offset_mm: axial,
            angle_deg: 0.0,
            has_repad: true,
            pn_mpa: 0.6,
            is_manhole: true,
            flange_spec: NozzleFlangeSpec {
                manhole_standard: "HG/T 21526-2014".to_string(),
                manhole_facing: "GF".to_string(),
                manhole_open_dir: "垂直右开".to_string(),
                ..NozzleFlangeSpec::default()
            },
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
    };

    let shell = MainComponent {
        id: shell_id,
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1600.0,
            thickness_mm: 12.0,
            length_mm: 3200.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: vec![
            mk_oblong(mh_450_id, "M1长圆450", 450.0, 900.0),
            mk_oblong(mh_500_id, "M2长圆500", 500.0, 2200.0),
        ],
    };
    let ap_id = doc.alloc_id();
    doc.assemblies = vec![AssemblyPoint {
        id: ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![shell],
    }];

    let scene = evaluate_document(&doc);

    // 1. 全部长圆形人孔子件（含跑道型筒节、补强圈、法兰、垫片、盲盖、启闭机构）必须严格水密闭合
    for part in &scene.parts {
        assert!(
            part.mesh.is_closed_solid(),
            "长圆形人孔部件「{}」网格必须保持严格水密闭合",
            part.name
        );
    }

    // 2. 在立式容器 angle=0° 处，局部 Y(跑道长轴) 对应世界 Z，局部 X(短轴) 对应世界 Y：法兰与盲盖 Z 跨度应比 Y 跨度大约 100mm
    for (nid, expected_bolts) in [(mh_450_id, 16usize), (mh_500_id, 20usize)] {
        let flg = scene
            .parts
            .iter()
            .find(|p| p.node_id == nid && p.sub_part_key.as_deref() == Some("管法兰"));
        assert!(flg.is_some());
        if let Some(f) = flg {
            let span_y = f.aabb.max[1] - f.aabb.min[1];
            let span_z = f.aabb.max[2] - f.aabb.min[2];
            assert!(
                span_z - span_y > 85.0 && span_z - span_y < 115.0,
                "长圆形法兰应呈跑道型(Z长轴比Y短轴大~100mm): span_y={span_y:.1}, span_z={span_z:.1}"
            );
        }
        let batch = scene.instanced_fasteners.iter().find(|b| b.node_id == nid);
        assert_eq!(
            batch.map(|b| b.instances.len()),
            Some(expected_bolts),
            "HG/T 21526 长圆形人孔螺柱数应匹配标准表"
        );
    }
}

#[test]
fn manhole_open_angle_kinematics_rotates_cover_and_stays_watertight() {
    use pv_model::{
        AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
        MfgStatus, NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta, PvDocument, WorkMode,
    };

    let build_scene = |open_deg: f64| {
        let mut doc = PvDocument {
            schema_version: 1,
            title: "MH-OPEN-KIN".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta::default(),
            lining: LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 1,
        };
        let shell_id = doc.alloc_id();
        let swing_id = doc.alloc_id();
        let vdavit_id = doc.alloc_id();
        let hdavit_id = doc.alloc_id();
        let atm_id = doc.alloc_id();

        let mk =
            |id, name: &str, axial: f64, pn: f64, std: &str, face: &str, dir: &str| Attachment {
                id,
                name: name.to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 450.0,
                    projection_mm: 1050.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: axial,
                    angle_deg: 0.0,
                    has_repad: false,
                    pn_mpa: pn,
                    is_manhole: true,
                    flange_spec: NozzleFlangeSpec {
                        manhole_standard: std.to_string(),
                        manhole_facing: face.to_string(),
                        manhole_open_dir: dir.to_string(),
                        manhole_open_angle_deg: open_deg,
                        ..NozzleFlangeSpec::default()
                    },
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
            };

        let shell = MainComponent {
            id: shell_id,
            name: "筒体1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1600.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: vec![
                mk(
                    swing_id,
                    "M1回转",
                    700.0,
                    1.6,
                    "HG/T 21517-2014",
                    "RF",
                    "垂直右开",
                ),
                mk(
                    vdavit_id,
                    "M2垂吊",
                    1600.0,
                    1.6,
                    "HG/T 21520-2014",
                    "RF",
                    "垂直右开",
                ),
                mk(
                    hdavit_id,
                    "M3平吊",
                    2500.0,
                    1.6,
                    "HG/T 21524-2014",
                    "RF",
                    "水平转臂",
                ),
                mk(atm_id, "M4常压", 3400.0, 0.0, "HG/T 21515-2014", "FF", ""),
            ],
        };
        let ap_id = doc.alloc_id();
        doc.assemblies = vec![AssemblyPoint {
            id: ap_id,
            name: "主装配点".to_string(),
            origin_mm: [0.0; 3],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![shell],
        }];
        (
            evaluate_document(&doc),
            [swing_id, vdavit_id, hdavit_id, atm_id],
        )
    };

    let (closed_scene, ids_closed) = build_scene(0.0);
    let (open_scene, ids_open) = build_scene(90.0);

    // 1. 开盖 90° 后全部网格依然严格水密闭合
    for part in &open_scene.parts {
        assert!(
            part.mesh.is_closed_solid(),
            "开盖 90° 后部件「{}」必须保持严格水密闭合",
            part.name
        );
    }

    // 2. 回转盖/垂吊盖/常压盲盖在 angle=0° 径向(+X)开盖 90° 后，盲盖外伸包络(+X)应明显前移
    for idx in [0usize, 1, 3] {
        let b0 = closed_scene.parts.iter().find(|p| {
            p.node_id == ids_closed[idx] && p.sub_part_key.as_deref() == Some("法兰盖(BL)")
        });
        let b1 = open_scene.parts.iter().find(|p| {
            p.node_id == ids_open[idx] && p.sub_part_key.as_deref() == Some("法兰盖(BL)")
        });
        assert!(b0.is_some() && b1.is_some());
        if let (Some(p0), Some(p1)) = (b0, b1) {
            assert!(
                p1.aabb.max[0] > p0.aabb.max[0] + 120.0,
                "人孔 idx={idx} 开盖 90° 后盲盖应向外摆开/抽出: closed_max_x={:.1}, open_max_x={:.1}",
                p0.aabb.max[0],
                p1.aabb.max[0]
            );
        }
    }

    // 3. 水平吊盖绕 +Z 回转 90° 后，盲盖中心应沿切向/轴向明显偏离原位
    let h0 = closed_scene
        .parts
        .iter()
        .find(|p| p.node_id == ids_closed[2] && p.sub_part_key.as_deref() == Some("法兰盖(BL)"));
    let h1 = open_scene
        .parts
        .iter()
        .find(|p| p.node_id == ids_open[2] && p.sub_part_key.as_deref() == Some("法兰盖(BL)"));
    assert!(h0.is_some() && h1.is_some());
    if let (Some(p0), Some(p1)) = (h0, h1) {
        let shift = (p1.aabb.center() - p0.aabb.center()).length();
        assert!(
            shift > 200.0,
            "水平吊盖开盖 90° 后盲盖中心应绕套筒回转偏移 >200mm，实际 {shift:.1}"
        );
    }
}

/// E2 + P2 + P3 内核消费端回归：垫片径扩、P2 新增细部字段及平台/梯子细部规格必须驱动几何与物理属性
#[test]
fn e2_p2_p3_kernel_consumes_gasket_expand_p2_fields_and_platform_ladder_specs() {
    // 1. E2 垫片径向扩大影响有效外径与质量
    let make_gasket_doc = |expand_mm: f64| -> (PvDocument, u64) {
        let mut doc = preset_3e_128_kettle_exchanger();
        let gid = doc.alloc_id();
        let ap_id = doc.alloc_id();
        doc.assemblies = vec![AssemblyPoint {
            id: ap_id,
            name: "装配点1".to_string(),
            origin_mm: [0.0; 3],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: gid,
                name: "垫片".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: MainComponentKind::Gasket {
                    inner_diameter_mm: 800.0,
                    outer_diameter_mm: 860.0,
                    thickness_mm: 6.0,
                    radial_expand_mm: expand_mm,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: Vec::new(),
            }],
        }];
        (doc, gid)
    };
    let (gdoc0, gid0) = make_gasket_doc(0.0);
    let (gdoc1, gid1) = make_gasket_doc(40.0);
    let gs0 = evaluate_document(&gdoc0);
    let gs1 = evaluate_document(&gdoc1);
    if let (Some(p0), Some(p1)) = (gs0.props_by_id.get(&gid0), gs1.props_by_id.get(&gid1)) {
        assert!(
            p1.weight_kg > p0.weight_kg && (p1.unfold_length_mm - 900.0).abs() < 1e-6,
            "垫片径向扩大应增大有效外径及重量"
        );
    } else {
        unreachable!("垫片物理属性不应缺失");
    }

    // 2. P2 液位计（排污阀/伴热/远传）、安全阀（出口DN/基准）、排净口（弯管下垂/套管/出口DN）
    let mut p2_doc = preset_y101_spray_tower();
    let cyl_id = p2_doc.alloc_id();
    let lg0_id = p2_doc.alloc_id();
    let lg1_id = p2_doc.alloc_id();
    let sv0_id = p2_doc.alloc_id();
    let sv1_id = p2_doc.alloc_id();
    let dv0_id = p2_doc.alloc_id();
    let dv1_id = p2_doc.alloc_id();
    let plat_id = p2_doc.alloc_id();
    let lad_id = p2_doc.alloc_id();
    let head_id = p2_doc.alloc_id();
    let ap_id = p2_doc.alloc_id();
    p2_doc.assemblies = vec![AssemblyPoint {
        id: ap_id,
        name: "主装配点".to_string(),
        origin_mm: [0.0; 3],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![
            MainComponent {
                id: head_id,
                name: "下封头".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::EllipticalHead {
                    inner_diameter_mm: 1600.0,
                    thickness_mm: 12.0,
                    blank_thickness_mm: 14.0,
                    min_formed_thickness_mm: 11.0,
                    straight_flange_mm: 40.0,
                    flipped: true,
                    standard: "GB/T 25198-2023".to_string(),
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: Vec::new(),
            },
            MainComponent {
                id: cyl_id,
                name: "筒体1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 1600.0,
                    thickness_mm: 12.0,
                    length_mm: 4000.0,
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
                attachments: vec![
                    Attachment {
                        id: lg0_id,
                        name: "LG0".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::LevelGauge {
                            dn_mm: 25.0,
                            center_distance_mm: 1000.0,
                            projection_mm: 1020.0,
                            axial_offset_mm: 500.0,
                            angle_deg: 0.0,
                            pn_mpa: 1.6,
                            is_magnetic: true,
                            has_drain_valve: false,
                            has_heat_tracing: false,
                            has_remote_transmitter: false,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: lg1_id,
                        name: "LG1".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::LevelGauge {
                            dn_mm: 25.0,
                            center_distance_mm: 1000.0,
                            projection_mm: 1020.0,
                            axial_offset_mm: 500.0,
                            angle_deg: 90.0,
                            pn_mpa: 1.6,
                            is_magnetic: true,
                            has_drain_valve: true,
                            has_heat_tracing: true,
                            has_remote_transmitter: true,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: sv0_id,
                        name: "SV0".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::SafetyReliefDevice {
                            device_kind: SafetyReliefKind::SafetyValve,
                            dn_mm: 50.0,
                            outlet_dn_mm: 0.0,
                            set_pressure_mpa: 1.6,
                            projection_mm: 1020.0,
                            axial_offset_mm: 1000.0,
                            angle_deg: 0.0,
                            axial_datum: pv_model::AxialDatum::ComponentStart,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: sv1_id,
                        name: "SV1".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::SafetyReliefDevice {
                            device_kind: SafetyReliefKind::SafetyValve,
                            dn_mm: 50.0,
                            outlet_dn_mm: 100.0,
                            set_pressure_mpa: 1.6,
                            projection_mm: 1020.0,
                            axial_offset_mm: 1000.0,
                            angle_deg: 180.0,
                            axial_datum: pv_model::AxialDatum::HeadTangent,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: dv0_id,
                        name: "DV0".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::DrainAndVentSet {
                            dn_mm: 40.0,
                            outlet_dn_mm: 0.0,
                            projection_mm: 980.0,
                            axial_offset_mm: 200.0,
                            angle_deg: 0.0,
                            pn_mpa: 1.6,
                            has_siphon_or_elbow: true,
                            elbow_drop_height_mm: 0.0,
                            has_skirt_sleeve: false,
                            axial_datum: pv_model::AxialDatum::ComponentStart,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: dv1_id,
                        name: "DV1".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::DrainAndVentSet {
                            dn_mm: 40.0,
                            outlet_dn_mm: 80.0,
                            projection_mm: 980.0,
                            axial_offset_mm: 200.0,
                            angle_deg: 90.0,
                            pn_mpa: 1.6,
                            has_siphon_or_elbow: true,
                            elbow_drop_height_mm: 420.0,
                            has_skirt_sleeve: true,
                            axial_datum: pv_model::AxialDatum::HeadTangent,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: plat_id,
                        name: "PF1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Platform {
                            elevation_mm: 2800.0,
                            start_angle_deg: 0.0,
                            sweep_angle_deg: 180.0,
                            width_mm: 900.0,
                            guardrail_height_mm: 1050.0,
                            is_horizontal_vessel: false,
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                    Attachment {
                        id: lad_id,
                        name: "LD1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Ladder {
                            start_elevation_mm: 0.0,
                            end_elevation_mm: 3000.0,
                            angle_deg: 45.0,
                            width_mm: 700.0,
                            is_spiral: true,
                            has_safety_cage: false,
                            has_fall_arrester: false,
                            intermediate_platform_elevations_mm: Vec::new(),
                            standard_code: "GB 4053.2-2009".to_string(),
                        },
                        visual: PartVisual::default(),
                        mfg: Default::default(),
                    },
                ],
            },
        ],
    }];

    let base_scene = evaluate_document(&p2_doc);
    let (Some(lg0), Some(lg1)) = (
        base_scene.props_by_id.get(&lg0_id),
        base_scene.props_by_id.get(&lg1_id),
    ) else {
        unreachable!("液位计属性缺失");
    };
    assert!(
        lg1.weight_kg > lg0.weight_kg + 5.0,
        "液位计配套选项应增加重量"
    );
    let (Some(sv0), Some(sv1)) = (
        base_scene.props_by_id.get(&sv0_id),
        base_scene.props_by_id.get(&sv1_id),
    ) else {
        unreachable!("安全阀属性缺失");
    };
    assert!(sv1.weight_kg > sv0.weight_kg, "安全阀大出口 DN 应增加重量");
    assert!(
        sv1.cg_offset_mm < sv0.cg_offset_mm,
        "封头切线基准应使局部轴向偏移扣减直边长度"
    );
    let (Some(dv0), Some(dv1)) = (
        base_scene.props_by_id.get(&dv0_id),
        base_scene.props_by_id.get(&dv1_id),
    ) else {
        unreachable!("排净口属性缺失");
    };
    assert!(
        dv1.weight_kg > dv0.weight_kg + 2.0,
        "排净口下垂弯管/套管/出口DN应增加重量"
    );

    // 3. P3 平台与梯子细部规格写入后驱动内核变化
    let base_plat_w = base_scene
        .props_by_id
        .get(&plat_id)
        .map_or(0.0, |p| p.weight_kg);
    let base_plat_aabb = base_scene
        .parts
        .iter()
        .find(|p| p.node_id == plat_id)
        .map(|p| p.aabb);
    let base_lad_aabb = base_scene
        .parts
        .iter()
        .find(|p| p.node_id == lad_id)
        .map(|p| p.aabb);

    p2_doc.set_platform_spec(
        plat_id,
        &pv_model::PlatformDetailSpec {
            insulation_thickness_mm: 150.0,
            deck_type: "钢格栅板(G325/30/100)".to_string(),
            load_kn_m2: 4.0,
            ..Default::default()
        },
    );
    p2_doc.set_ladder_spec(
        lad_id,
        &pv_model::LadderDetailSpec {
            slope_or_span_hint: 30.0,
            ccw_spiral: false,
            ..Default::default()
        },
    );
    let mod_scene = evaluate_document(&p2_doc);
    let mod_plat_w = mod_scene
        .props_by_id
        .get(&plat_id)
        .map_or(0.0, |p| p.weight_kg);
    let mod_plat_aabb = mod_scene
        .parts
        .iter()
        .find(|p| p.node_id == plat_id)
        .map(|p| p.aabb);
    let mod_lad_aabb = mod_scene
        .parts
        .iter()
        .find(|p| p.node_id == lad_id)
        .map(|p| p.aabb);

    assert!(
        (mod_plat_w - base_plat_w).abs() > 1.0,
        "平台铺板/活载荷/保温层变化应改变平台重量: base={base_plat_w}, mod={mod_plat_w}"
    );
    assert_ne!(base_plat_aabb, mod_plat_aabb, "绝热层厚度应改变平台外包络");
    assert_ne!(
        base_lad_aabb, mod_lad_aabb,
        "盘梯坡度/旋向应改变梯子三维包络"
    );
}

#[cfg(feature = "solidcore-brep")]
#[test]
fn test_brep_preserves_xy_centroid() {
    let mut doc = preset_3e_128_kettle_exchanger();
    doc.assemblies.clear();
    doc.meta
        .extra_params
        .insert("__kernel.brep_viewport".to_string(), "true".to_string());
    let cyl_id = 1001;
    let noz_id = 1002;
    doc.assemblies.push(AssemblyPoint {
        id: 1000,
        name: "主装配".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![MainComponent {
            id: cyl_id,
            name: "开孔筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 20.0,
                length_mm: 2000.0,
            },
            attachments: vec![Attachment {
                id: noz_id,
                name: "人孔".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 400.0,
                    projection_mm: 250.0,
                    wall_thickness_mm: 12.0,
                    axial_offset_mm: 1000.0,
                    angle_deg: 0.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: true,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::default(),
                mfg: Default::default(),
            }],
            visual: PartVisual::default(),
            mfg: Default::default(),
        }],
    });
    let scene = evaluate_document(&doc);
    if let Some(props) = scene.props_by_id.get(&cyl_id) {
        // 0° 方向开 DN400 大孔后，质心应向 -X 方向偏移，不再被归零为 0
        assert!(
            props.cg_world_mm[0].abs() > 0.5,
            "单侧大开孔筒体 B-Rep 质心 X 坐标应保留非零偏移，实际={:?}",
            props.cg_world_mm
        );
    }
}

#[test]
fn test_cache_hit_stable_revision_on_single_shell_edit() {
    let mut doc = preset_3e_128_kettle_exchanger();
    let mut cache = GeometryCache::default();

    let s1 = evaluate_document_cached(&doc, &mut cache);
    assert!(s1.revision > 0);

    // 100% 命中再求值：revision 必须保持稳定
    let s2 = evaluate_document_cached(&doc, &mut cache);
    assert_eq!(s2.revision, s1.revision, "100% 命中不应递增 scene.revision");
    assert_eq!(cache.last_stats().main_misses, 0);
    assert_eq!(cache.last_stats().attachment_misses, 0);

    // 修改非几何衬里字段（电火花电压 / 通气孔）：不失效且 revision 保持稳定
    doc.lining.spark_test_kv = 15.0;
    doc.lining.vent_hole = true;
    let s3 = evaluate_document_cached(&doc, &mut cache);
    assert_eq!(
        s3.revision, s1.revision,
        "修改非几何 lining 字段不应导致缓存失效或递增 revision"
    );
    assert_eq!(cache.last_stats().main_misses, 0);
    assert_eq!(cache.last_stats().attachment_misses, 0);

    // 仅修改单个主壳体的非尺寸属性（名称）：仅该主壳体 miss，其余主壳体全命中
    let total_mains: usize = doc.assemblies.iter().map(|a| a.main_chain.len()).sum();
    if let Some(mc) = doc
        .assemblies
        .first_mut()
        .and_then(|a| a.main_chain.first_mut())
    {
        mc.name = "改名筒体".to_string();
    }
    let s4 = evaluate_document_cached(&doc, &mut cache);
    assert_ne!(s4.revision, s1.revision, "发生节点重建时应递增 revision");
    assert_eq!(cache.last_stats().main_misses, 1);
    assert_eq!(
        cache.last_stats().main_hits,
        total_mains.saturating_sub(1),
        "修改单个主壳体不应级联失效其余主壳体"
    );
}

#[test]
fn test_cache_invalidates_on_lining_kind_toggle_and_preserves_independent_explode() {
    // 1. thickness_mm 与 extend_bolts=true 不变，仅切换 LiningKind::None <-> Ptfe 必须失效重建螺栓
    let mut doc = preset_3e_128_kettle_exchanger();
    doc.lining.kind = LiningKind::None;
    doc.lining.thickness_mm = 4.0;
    doc.lining.extend_bolts = true;
    let mut cache = GeometryCache::default();
    let s1 = evaluate_document_cached(&doc, &mut cache);

    doc.lining.kind = LiningKind::Ptfe;
    let s2 = evaluate_document_cached(&doc, &mut cache);
    assert_ne!(
        s2.revision, s1.revision,
        "保持 thickness_mm/extend_bolts 不变而切换 lining.kind 必须触发缓存失效并递增 revision"
    );
    assert!(
        cache.last_stats().main_misses > 0 || cache.last_stats().attachment_misses > 0,
        "切换 lining.kind 时应重建受影响的螺栓节点"
    );

    // 2. 改变后续主壳体长度以变化链总长（影响前段/后续段 parent_explode），验证 TubeBundle 命中时不误加 delta
    let mut doc_b = preset_3e_128_kettle_exchanger();
    let mut cache_b = GeometryCache::default();
    let _ = evaluate_document_cached(&doc_b, &mut cache_b);

    if let Some(ap) = doc_b.assemblies.first_mut()
        && let Some(mc) = ap.main_chain.last_mut()
        && let MainComponentKind::Cylinder { length_mm, .. } = &mut mc.kind
    {
        *length_mm += 800.0;
    } else if let Some(ap) = doc_b.assemblies.first_mut()
        && let Some(mc) = ap.main_chain.first_mut()
        && let MainComponentKind::Cylinder { length_mm, .. } = &mut mc.kind
    {
        *length_mm += 800.0;
    }
    // 也改最后一个壳体名称/长度以外的段以确保链半长变更触发 parent_explode 变化
    if let Some(ap) = doc_b.assemblies.first_mut() {
        for mc in &mut ap.main_chain {
            if matches!(mc.kind, MainComponentKind::Cylinder { .. })
                && mc.attachments.is_empty()
                && let MainComponentKind::Cylinder { length_mm, .. } = &mut mc.kind
            {
                *length_mm += 600.0;
                break;
            }
        }
    }

    let cached_scene = evaluate_document_cached(&doc_b, &mut cache_b);
    let fresh_scene = evaluate_document(&doc_b);
    for (cp, fp) in cached_scene.parts.iter().zip(fresh_scene.parts.iter()) {
        assert_eq!(cp.node_id, fp.node_id);
        assert!(
            (cp.explode_offset_mm - fp.explode_offset_mm).length() < 1e-3,
            "缓存求值 explode_offset_mm 必须与全量求值一致: {} cached={:?} fresh={:?}",
            cp.name,
            cp.explode_offset_mm,
            fp.explode_offset_mm
        );
    }
    for (cb, fb) in cached_scene
        .instanced_batches
        .iter()
        .zip(fresh_scene.instanced_batches.iter())
    {
        assert!(
            (cb.explode_offset_mm - fb.explode_offset_mm).length() < 1e-3,
            "管束 InstancedBatch 缓存爆炸位移不得误叠加 parent_explode: cached={:?} fresh={:?}",
            cb.explode_offset_mm,
            fb.explode_offset_mm
        );
    }
}

#[test]
fn test_pick_filter_skips_isolated_hidden_parts() {
    let make_quad = |z: f32| CadMesh {
        vertices: vec![
            pv_geom::MeshVertex {
                position: [-100.0, -100.0, z],
                normal: [0.0, 0.0, 1.0],
            },
            pv_geom::MeshVertex {
                position: [100.0, -100.0, z],
                normal: [0.0, 0.0, 1.0],
            },
            pv_geom::MeshVertex {
                position: [100.0, 100.0, z],
                normal: [0.0, 0.0, 1.0],
            },
            pv_geom::MeshVertex {
                position: [-100.0, 100.0, z],
                normal: [0.0, 0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    let front_mesh = make_quad(0.0);
    let back_mesh = make_quad(500.0);
    let mut scene = EvaluatedScene::default();
    let front_aabb = front_mesh.compute_aabb();
    let back_aabb = back_mesh.compute_aabb();
    scene.parts.push(RenderPart {
        node_id: 101,
        sub_part_key: None,
        name: "前景遮挡件".to_string(),
        type_label: "筒体".to_string(),
        spec: String::new(),
        is_shell: true,
        visual: PartVisual::default(),
        mfg_stage: MfgStage::NotStarted,
        explode_offset_mm: Vec3::ZERO,
        bundle_pull_offset_mm: Vec3::ZERO,
        mesh: front_mesh.into(),
        aabb: front_aabb,
        props: PhysicalProps::default(),
        nozzle_label: None,
    });
    scene.parts.push(RenderPart {
        node_id: 202,
        sub_part_key: None,
        name: "后景隔离目标".to_string(),
        type_label: "管束".to_string(),
        spec: String::new(),
        is_shell: false,
        visual: PartVisual::default(),
        mfg_stage: MfgStage::NotStarted,
        explode_offset_mm: Vec3::ZERO,
        bundle_pull_offset_mm: Vec3::ZERO,
        mesh: back_mesh.into(),
        aabb: back_aabb,
        props: PhysicalProps::default(),
        nozzle_label: None,
    });

    // 无过滤时命中前景 101
    let hit_all = pick_ray_with_filter(
        &scene,
        Vec3::new(0.0, 0.0, -300.0),
        Vec3::Z,
        &[],
        &PickFilter::default(),
    );
    assert_eq!(hit_all.map(|h| h.node_id), Some(101));

    // 开启隔离隐藏（仅保留 202）：必须跳过 101 命中 202
    let targets = [202_u64];
    let filter = PickFilter {
        isolate_visible_nodes: Some(&targets),
        ..PickFilter::default()
    };
    let hit_iso = pick_ray_with_filter(&scene, Vec3::new(0.0, 0.0, -300.0), Vec3::Z, &[], &filter);
    assert_eq!(hit_iso.map(|h| h.node_id), Some(202));
}
