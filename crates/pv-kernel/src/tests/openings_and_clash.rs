#[allow(unused_imports)]
use crate::main_parts::*;
#[allow(unused_imports)]
use crate::mesh_builders::*;
use crate::*;
use pv_model::presets::preset_3e_128_kettle_exchanger;
use pv_model::{AssemblyPoint, Attachment, MainComponent};

#[test]
fn equipment_and_nozzle_flanges_show_real_bolt_holes() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let eq_flange = scene.parts.iter().find(|p| p.type_label == "设备法兰");
    let noz_flange = scene.parts.iter().find(|p| p.type_label == "管口法兰");
    assert!(eq_flange.is_some(), "3E-128 应包含设备法兰");
    assert!(noz_flange.is_some(), "3E-128 应包含管口法兰");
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
            assert!(
                r_xy >= 198.5,
                "球壳北极开孔内部出现残留顶点：r_xy={r_xy:.2}"
            );
        }
        if v.x > 800.0 {
            let r_yz = v.y.hypot(v.z);
            assert!(
                r_yz >= 178.5,
                "球壳赤道开孔内部出现残留顶点：r_yz={r_yz:.2}"
            );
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
            assert!(
                dist >= 88.5,
                "椭圆封头非极点径向开孔内部出现残留顶点：dist={dist:.2}"
            );
            if (dist - 90.0).abs() < 4.0 {
                rim_verts += 1;
            }
        }
    }
    assert!(
        rim_verts >= 24,
        "椭圆封头非极点径向开孔缺少壁厚孔壁顶点：实际 {rim_verts} 个"
    );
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
        standard_snapshot: None,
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
        standard_snapshot: None,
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
        standard_snapshot: None,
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
        standard_snapshot: None,
    };
    let scene = evaluate_document(&doc);
    let p0 = scene.parts.iter().find(|p| p.name == "H_0");
    let p180 = scene.parts.iter().find(|p| p.name == "H_180");
    let p90 = scene.parts.iter().find(|p| p.name == "H_90");
    assert!(p0.is_some() && p180.is_some() && p90.is_some());
    if let (Some(a), Some(b), Some(c)) = (p0, p180, p90) {
        assert!(a.aabb.center().x > 400.0, "0° E=500 应位于 +X≈500");
        assert!(b.aabb.center().x < -400.0, "180° E=500 应位于 -X≈-500");
        assert!(
            c.aabb.center().y > 400.0 && c.aabb.max[2] > 500.0,
            "90° E=500 应沿 +Z 伸出且在 +Y≈500"
        );
    }
    assert!(
        scene.clash_alerts.is_empty(),
        "三只封头偏心管口不应碰撞：{:?}",
        scene.clash_alerts
    );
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
        standard_snapshot: None,
    };
    let scene = evaluate_document(&doc);
    let bot = scene.parts.iter().find(|p| p.name == "底部鞍座");
    let top = scene.parts.iter().find(|p| p.name == "顶部鞍座");
    assert!(bot.is_some() && top.is_some());
    if let (Some(b), Some(t)) = (bot, top) {
        assert!(b.aabb.min[2] < -150.0, "180° 鞍座应在卧式容器底部(-Z)");
        assert!(t.aabb.max[2] > 150.0, "0° 鞍座应在卧式容器顶部(+Z)");
    }
    assert!(
        scene.clash_alerts.is_empty(),
        "上下双层鞍座不应互碰：{:?}",
        scene.clash_alerts
    );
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
        standard_snapshot: None,
    };
    let scene = evaluate_document(&doc);
    let plat = scene.parts.iter().find(|p| p.name == "卧式平台");
    assert!(plat.is_some());
    if let Some(p) = plat {
        assert!(
            p.aabb.min[2] > 350.0,
            "卧式平台应位于筒体上方，实测 min.z={}",
            p.aabb.min[2]
        );
    }
    assert!(
        scene.clash_alerts.is_empty(),
        "卧式顶部平台应完全避开 0° 接管与 180° 鞍座：{:?}",
        scene.clash_alerts
    );
}

/// 锥面盘管：半径随轴向高度增大，贴合渐缩锥面（非线性等径螺旋）
#[test]
fn conical_coil_radius_grows_with_height() {
    let mesh = make_helical_tube_mesh(200.0, 700.0, 12.0, 0.0, 1200.0, 150.0, false, 0.0);
    assert!(!mesh.vertices.is_empty(), "锥面盘管应生成非空网格");
    let zmin = mesh
        .vertices
        .iter()
        .map(|v| v.position[2])
        .fold(f32::INFINITY, f32::min);
    let zmax = mesh
        .vertices
        .iter()
        .map(|v| v.position[2])
        .fold(f32::NEG_INFINITY, f32::max);
    let zmid = (zmin + zmax) * 0.5;
    let r_max = |lo: f32, hi: f32| {
        mesh.vertices
            .iter()
            .filter(|v| v.position[2] >= lo && v.position[2] <= hi)
            .map(|v| (v.position[0] * v.position[0] + v.position[1] * v.position[1]).sqrt())
            .fold(0.0_f32, f32::max)
    };
    let lower = r_max(zmin, zmid);
    let upper = r_max(zmid, zmax);
    assert!(
        upper > lower + 100.0,
        "锥面盘管上端半径({upper})应显著大于下端({lower})"
    );
}
