//! 球罐、常压储罐与工业料仓典型工程预置模板（GB/T 12337 球罐、T-301 储罐、S-401 料仓）

use crate::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MfgStatus, Orientation, PartVisual, ProjectMeta, PvDocument, ReviewNote, WorkMode,
};

pub fn preset_spherical_tank() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "球形储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "T-201".to_string(),
            equipment_name: "400m³ 液氨球形储罐".to_string(),
            client: "石化仓储业主".to_string(),
            company_name: String::new(),
            design_code: "GB/T 12337-2014 《钢制球形储罐》".to_string(),
            design_life_years: 20,
            equipment_type: "GB钢制球形储罐".to_string(),
            design_pressure_a_mpa: 2.16,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 50.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 610.0,
            medium: "液氨".to_string(),
            weld_joint_efficiency: 1.0,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 300,
        standard_snapshot: None,
    };

    let ap_id = doc.alloc_id();
    let shell_id = doc.alloc_id();
    let col_id = doc.alloc_id();
    let top_nozzle = doc.alloc_id();
    let bot_nozzle = doc.alloc_id();

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: vec![MainComponent {
            id: shell_id,
            name: "球壳板1".to_string(),
            material: "Q370R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::SphereShell {
                inner_diameter_mm: 9100.0,
                thickness_mm: 37.0,
                petal_bands: 3,
            },
            visual: PartVisual::rgb(78, 174, 214),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: col_id,
                    name: "赤道支柱×8".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::SphereColumns {
                        count: 8,
                        column_od_mm: 480.0,
                        drop_height_mm: 5800.0,
                    },
                    visual: PartVisual::rgb(138, 184, 62),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: top_nozzle,
                    name: "A1(安全阀)".to_string(),
                    material: "16MnII".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 350.0,
                        projection_mm: 5250.0,
                        wall_thickness_mm: 18.0,
                        axial_offset_mm: 0.0,
                        angle_deg: 0.0,
                        has_repad: true,
                        pn_mpa: 4.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(228, 128, 56),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: bot_nozzle,
                    name: "B1(底出料)".to_string(),
                    material: "16MnII".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 400.0,
                        projection_mm: 5250.0,
                        wall_thickness_mm: 20.0,
                        axial_offset_mm: 0.0,
                        angle_deg: 180.0,
                        has_repad: true,
                        pn_mpa: 4.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(186, 78, 178),
                    mfg: MfgStatus::default(),
                },
            ],
        }],
    });

    doc
}

/// 经典卧式 U 形管换热器模板：`E-205_U形管换热器.pvdoc`（单管板 + 弓形折流板 + 拉杆定距管 + 180° U 形弯管 + 可抽芯）
#[must_use]
pub fn preset_t301_atmospheric_storage_tank() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "T-301_500m3常压储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "T-301".to_string(),
            equipment_name: "500m³ 立式常压拱顶储罐".to_string(),
            client: "化工储运项目".to_string(),
            company_name: String::new(),
            design_code: "GB 50341-2014 《立式圆筒形钢制焊接油罐设计规范》 / HG/T 21543-2009 《圆形塔平台通用图》".to_string(),
            design_life_years: 20,
            equipment_type: "GB立式常压储罐".to_string(),
            design_pressure_a_mpa: 0.002,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 60.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 1.5,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1000.0,
            medium: "工业水 / 化工原料".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![ReviewNote {
            id: 1,
            target_node: None,
            author: "储罐设计组".to_string(),
            content: "GB 50341 定点法 4 圈变壁厚（8/6/6/6mm）+ 螺旋盘梯 + 顶部 120° 检修平台".to_string(),
            resolved: false,
        }],
        checkpoints: Vec::new(),
        next_node_id: 500,
        standard_snapshot: None,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    // 1. 罐底板
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "罐底板".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::TankBottom {
            diameter_mm: 9100.0,
            plate_thickness_mm: 8.0,
            annular_ring_thickness_mm: 10.0,
            slope_ratio: 0.015,
        },
        visual: PartVisual::rgb(112, 134, 158),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 2. 第 1 圈底圈罐壁（8mm）+ 人孔 + 进出料口 + 整罐螺旋盘梯 + 顶部操作平台
    let spiral_id = doc.alloc_id();
    let plat_id = doc.alloc_id();
    let mh_id = doc.alloc_id();
    let out_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "罐壁第1圈(8mm)".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 9000.0,
            thickness_mm: 8.0,
            length_mm: 2000.0,
        },
        visual: PartVisual::rgb(78, 158, 214),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: mh_id,
                name: "M1(罐壁人孔)".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 600.0,
                    projection_mm: 4850.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: 750.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 0.6,
                    is_manhole: true,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(218, 92, 78),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: out_id,
                name: "N1(出料口)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 4820.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 450.0,
                    angle_deg: 90.0,
                    has_repad: true,
                    pn_mpa: 1.0,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(68, 196, 128),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: spiral_id,
                name: "储罐螺旋盘梯".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Ladder {
                    start_elevation_mm: 0.0,
                    end_elevation_mm: 8000.0,
                    angle_deg: 210.0,
                    width_mm: 750.0,
                    is_spiral: true,
                    has_safety_cage: false,
                    has_fall_arrester: false,
                    intermediate_platform_elevations_mm: Vec::new(),
                    standard_code: String::new(),
                },
                visual: PartVisual::rgb(232, 182, 48),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: plat_id,
                name: "罐顶操作平台".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Platform {
                    elevation_mm: 7800.0,
                    start_angle_deg: 290.0,
                    sweep_angle_deg: 120.0,
                    width_mm: 950.0,
                    guardrail_height_mm: 1050.0,
                    is_horizontal_vessel: false,
                },
                visual: PartVisual::rgb(176, 198, 56),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 3~5. 第 2~4 圈罐壁（6mm）
    for (idx, color) in [
        (2, PartVisual::rgb(96, 174, 224)),
        (3, PartVisual::rgb(74, 162, 218)),
        (4, PartVisual::rgb(112, 186, 232)),
    ] {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: format!("罐壁第{idx}圈(6mm)"),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 9000.0,
                thickness_mm: 6.0,
                length_mm: 2000.0,
            },
            visual: color,
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    // 6. 自支撑拱顶
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "自支撑拱顶".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::TankRoof {
            diameter_mm: 9000.0,
            thickness_mm: 6.0,
            roof_kind: crate::TankRoofKind::Dome,
            rise_height_mm: 1200.0,
        },
        visual: PartVisual::rgb(198, 212, 226),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: chain,
    });

    doc
}

/// Phase 3 工业散料筒仓模板：`S-401_200m3工业料仓.pvdoc`（裙座 + 60° 卸料锥斗 + Φ5000×9000 仓壁 + 锥顶 + 顶部平台与直梯）
#[must_use]
pub fn preset_s401_industrial_silo() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "S-401_200m3工业料仓.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "S-401".to_string(),
            equipment_name: "200m³ 工业散料筒仓".to_string(),
            client: "粉体储运项目".to_string(),
            company_name: String::new(),
            design_code:
                "GB 50077-2017 《钢筋混凝土筒仓设计标准》 / GB 50884-2013 《钢筒仓技术规范》"
                    .to_string(),
            design_life_years: 20,
            equipment_type: "工业料仓".to_string(),
            design_pressure_a_mpa: 0.005,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 65.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 850.0,
            medium: "化工粉粒料（堆积密度 850 kg/m³）".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![ReviewNote {
            id: 1,
            target_node: None,
            author: "料仓结构组".to_string(),
            content: "按 Janssen 深仓侧压力校核仓壁厚度，卸料锥斗半顶角 32° 防架桥".to_string(),
            resolved: false,
        }],
        checkpoints: Vec::new(),
        next_node_id: 600,
        standard_snapshot: None,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    // 1. 底部支承裙座
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "支承裙座".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Skirt {
            top_diameter_mm: 5000.0,
            bottom_diameter_mm: 5200.0,
            thickness_mm: 12.0,
            height_mm: 2400.0,
            overlap_bottom_head: false,
            base_ring_od_mm: 5500.0,
            base_ring_thickness_mm: 24.0,
            anchor_bolt_count: 24,
            anchor_bolt_size: "M36".to_string(),
            anchor_bolt_circle_mm: 5360.0,
            chair_spec: Default::default(),
        },
        visual: PartVisual::rgb(122, 140, 162),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 2. 60° 卸料锥斗
    let out_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "卸料锥斗".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 500.0,
            d2_mm: 5000.0,
            thickness_mm: 10.0,
            length_mm: 3600.0,
        },
        visual: PartVisual::rgb(96, 162, 214),
        mfg: MfgStatus::default(),
        attachments: vec![Attachment {
            id: out_id,
            name: "N2(底部卸料口)".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 500.0,
                projection_mm: 520.0,
                wall_thickness_mm: 10.0,
                axial_offset_mm: 100.0,
                angle_deg: 180.0,
                has_repad: false,
                pn_mpa: 0.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(224, 134, 58),
            mfg: MfgStatus::default(),
        }],
    });

    // 3. 直筒仓壁 Φ5000×9000 + 外加强圈 + 顶部平台 + 带护笼直梯 + 料位计口
    let ring_id = doc.alloc_id();
    let plat_id = doc.alloc_id();
    let lad_id = doc.alloc_id();
    let lvl_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "仓壁筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 5000.0,
            thickness_mm: 8.0,
            length_mm: 9000.0,
        },
        visual: PartVisual::rgb(78, 168, 224),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: ring_id,
                name: "仓壁加强圈".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::StiffeningRing {
                    axial_offset_mm: 4500.0,
                    height_mm: 120.0,
                    thickness_mm: 12.0,
                    section: Default::default(),
                },
                visual: PartVisual::rgb(232, 168, 52),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: lvl_id,
                name: "L1(雷达料位)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 150.0,
                    projection_mm: 2820.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 8200.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 0.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(68, 198, 134),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: plat_id,
                name: "仓顶检修平台".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Platform {
                    elevation_mm: 8800.0,
                    start_angle_deg: 0.0,
                    sweep_angle_deg: 360.0,
                    width_mm: 900.0,
                    guardrail_height_mm: 1050.0,
                    is_horizontal_vessel: false,
                },
                visual: PartVisual::rgb(176, 198, 56),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: lad_id,
                name: "带护笼直梯".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Ladder {
                    start_elevation_mm: -2000.0,
                    end_elevation_mm: 8900.0,
                    angle_deg: 210.0,
                    width_mm: 450.0,
                    is_spiral: false,
                    has_safety_cage: true,
                    has_fall_arrester: false,
                    intermediate_platform_elevations_mm: Vec::new(),
                    standard_code: String::new(),
                },
                visual: PartVisual::rgb(232, 182, 48),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 4. 料仓锥顶 + 顶部进料口
    let feed_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "料仓锥顶".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::TankRoof {
            diameter_mm: 5000.0,
            thickness_mm: 6.0,
            roof_kind: crate::TankRoofKind::Cone,
            rise_height_mm: 950.0,
        },
        visual: PartVisual::rgb(198, 212, 226),
        mfg: MfgStatus::default(),
        attachments: vec![Attachment {
            id: feed_id,
            name: "N1(气力进料)".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 250.0,
                projection_mm: 1200.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 600.0,
                angle_deg: 0.0,
                has_repad: true,
                pn_mpa: 0.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(172, 102, 224),
            mfg: MfgStatus::default(),
        }],
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: chain,
    });

    doc
}
