//! 换热器典型工程预置模板（釜式、U形管、绕管式、AES 浮头式）

use crate::{
    AssemblyPoint,
    Attachment,
    AttachmentKind,
    LiftingLugKind,
    LiningSpec,
    MainComponent,
    MainComponentKind,
    MfgStage,
    MfgStatus,
    Orientation,
    PartVisual,
    ProjectMeta,
    PvDocument,
    ReviewNote,
    TubeBundleKind,
    TubeLayoutPattern,
    WorkMode,
};

pub fn preset_3e_128_kettle_exchanger() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "3E-128.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "3E-128".to_string(),
            equipment_name: "卧式釜式固定管板换热器".to_string(),
            client: "中国寰球工程有限公司北京分公司".to_string(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string(),
            design_life_years: 20,
            equipment_type: "GB卧式换热器".to_string(),
            design_pressure_a_mpa: 0.2,
            design_pressure_b_mpa: 0.2,
            design_temp_a_c: 100.0,
            design_temp_b_c: 100.0,
            corr_allow_a_mm: 3.0,
            corr_allow_b_mm: 3.0,
            fluid_density_kg_m3: 1000.0,
            medium: "蒸汽 / 工艺水".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![
            ReviewNote {
                id: 1,
                target_node: None,
                author: "校核工程师".to_string(),
                content: "确认扩径壳体筒体2与管束防冲板净距满足 GB/T 151 要求（≥50mm）".to_string(),
                resolved: false,
            },
            ReviewNote {
                id: 2,
                target_node: None,
                author: "工艺组".to_string(),
                content: "D1 气相出口 DN500 配补强圈，已核对吊装重心偏移".to_string(),
                resolved: true,
            },
        ],
        checkpoints: Vec::new(),
        next_node_id: 100,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    // 1. 左端入口设备法兰1（黄绿色）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "设备法兰1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 720.0,
            outer_diameter_mm: 920.0,
            height_mm: 120.0,
            bolt_count: 24,
            facing: "RF".to_string(),
            pn_mpa: 1.0,
            flipped: false,
        },
        visual: PartVisual::rgb(186, 206, 52),
        mfg: MfgStatus {
            stage: MfgStage::Completed,
            operator: "机加一班".to_string(),
            heat_no: "H26-0118".to_string(),
            remark: "密封面车削检验合格".to_string(),
        },
        attachments: Vec::new(),
    });

    // 2. 左管箱锥壳1（半透明紫粉）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "锥壳1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 720.0,
            d2_mm: 1300.0,
            thickness_mm: 14.0,
            length_mm: 850.0,
        },
        visual: PartVisual::rgba(198, 92, 205, 165),
        mfg: MfgStatus {
            stage: MfgStage::Completed,
            operator: "下料卷板组".to_string(),
            heat_no: "H26-0120".to_string(),
            remark: "卷制成型合格".to_string(),
        },
        attachments: Vec::new(),
    });

    // 3. 左管箱短筒体5（青绿半透明）+ D4 排液口
    let d4_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "筒体5".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1300.0,
            thickness_mm: 14.0,
            length_mm: 480.0,
        },
        visual: PartVisual::rgba(74, 198, 178, 175),
        mfg: MfgStatus {
            stage: MfgStage::Welded,
            operator: "焊工二班".to_string(),
            heat_no: "H26-0122".to_string(),
            remark: "待RT拍片".to_string(),
        },
        attachments: vec![Attachment {
            id: d4_id,
            name: "D4".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 910.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 240.0,
                angle_deg: 180.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(218, 118, 66),
            mfg: MfgStatus::default(),
        }],
    });

    // 4. 左主设备法兰2（深紫+红）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "设备法兰2".to_string(),
        material: "16MnII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1300.0,
            outer_diameter_mm: 1520.0,
            height_mm: 135.0,
            bolt_count: 44,
            facing: "MFM".to_string(),
            pn_mpa: 1.6,
            flipped: false,
        },
        visual: PartVisual::rgb(132, 66, 206),
        mfg: MfgStatus {
            stage: MfgStage::Completed,
            operator: "机加一班".to_string(),
            heat_no: "H26-0125".to_string(),
            remark: "螺栓孔钻孔检验合格".to_string(),
        },
        attachments: Vec::new(),
    });

    // 5. 垫片1
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "垫片1".to_string(),
        material: "金属缠绕垫".to_string(),
        density_kg_m3: 3200.0,
        kind: MainComponentKind::Gasket {
            inner_diameter_mm: 1310.0,
            outer_diameter_mm: 1390.0,
            thickness_mm: 12.0,
        },
        visual: PartVisual::rgb(228, 72, 112),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 6. 固定管板1（鲜红紫边）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "固定管板1".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Tubesheet {
            outer_diameter_mm: 1480.0,
            thickness_mm: 70.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 36.0,
            hole_count: 680,
        },
        visual: PartVisual::rgb(212, 54, 98),
        mfg: MfgStatus {
            stage: MfgStage::Inspected,
            operator: "深孔钻班".to_string(),
            heat_no: "H26-0130".to_string(),
            remark: "数控钻孔完成".to_string(),
        },
        attachments: Vec::new(),
    });

    // 7. 壳程左筒体1 + 鞍座1 + 整机换热管束（贯穿筒体1~3）
    let bundle_id = doc.alloc_id();
    let saddle1_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "筒体1".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1300.0,
            thickness_mm: 16.0,
            length_mm: 1050.0,
        },
        visual: PartVisual::rgba(82, 204, 118, 125),
        mfg: MfgStatus {
            stage: MfgStage::Formed,
            operator: "卷板组".to_string(),
            heat_no: "H26-0131".to_string(),
            remark: "纵缝焊接完成".to_string(),
        },
        attachments: vec![
            Attachment {
                id: saddle1_id,
                name: "鞍座1(固定)".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 520.0,
                    center_height_mm: 1120.0,
                    wrap_angle_deg: 120.0,
                    width_mm: 260.0,
                                    spec: Default::default(),
                },
                visual: PartVisual::rgb(138, 184, 52),
                mfg: MfgStatus {
                    stage: MfgStage::Completed,
                    operator: "结构组".to_string(),
                    heat_no: "H26-0102".to_string(),
                    remark: "完工".to_string(),
                },
            },
            Attachment {
                id: bundle_id,
                name: "换热管束(680根)".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::TubeBundle {
                    bundle_kind: TubeBundleKind::FixedTubesheet,
                    layout_pattern: TubeLayoutPattern::Triangular30,
                    tube_od_mm: 25.0,
                    tube_wall_thickness_mm: 2.0,
                    pitch_mm: 44.0,
                    length_mm: 5400.0,
                    outer_limit_dia_mm: 1180.0,
                    baffle_count: 8,
                    baffle_cut_ratio: 0.25,
                    tie_rod_count: 6,
                    tie_rod_dia_mm: 12.0,
                    pass_partition_lanes: 0,
                    u_bend_min_radius_mm: 0.0,
                    axial_start_mm: -20.0,
                    center_exclude_dia_mm: 0.0,
                    disabled_tube_indices: Vec::new(),
                    tie_rod_tube_indices: Vec::new(),
                },
                visual: PartVisual::rgb(208, 148, 86),
                mfg: MfgStatus {
                    stage: MfgStage::Welded,
                    operator: "穿管班".to_string(),
                    heat_no: "H26-0155".to_string(),
                    remark: "胀焊完成70%".to_string(),
                },
            },
        ],
    });

    // 8. 扩径左锥壳2（半透明玫瑰粉）+ V1 顶部放空口
    let v1_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "锥壳2".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 1300.0,
            d2_mm: 2100.0,
            thickness_mm: 18.0,
            length_mm: 950.0,
        },
        visual: PartVisual::rgba(222, 92, 168, 118),
        mfg: MfgStatus::default(),
        attachments: vec![Attachment {
            id: v1_id,
            name: "V1".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 1420.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 650.0,
                angle_deg: 0.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(136, 178, 56),
            mfg: MfgStatus::default(),
        }],
    });

    // 9. 扩径主蒸发筒体2（高惠截图核心亮点：半透明品红大筒体 + D1/C1/L1A/L1B/L2A/L2B/D2 管口）
    let d1_id = doc.alloc_id();
    let c1_id = doc.alloc_id();
    let l1a_id = doc.alloc_id();
    let l1b_id = doc.alloc_id();
    let l2a_id = doc.alloc_id();
    let l2b_id = doc.alloc_id();
    let d2_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "筒体2".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 2100.0,
            thickness_mm: 18.0,
            length_mm: 1750.0,
        },
        visual: PartVisual::rgba(226, 74, 152, 112),
        mfg: MfgStatus {
            stage: MfgStage::Formed,
            operator: "大筒卷板组".to_string(),
            heat_no: "H26-0140".to_string(),
            remark: "半透明观察内部管束".to_string(),
        },
        attachments: vec![
            Attachment {
                id: d1_id,
                name: "D1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 450.0,
                    projection_mm: 1420.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 880.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(46, 198, 92),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: c1_id,
                name: "C1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 450.0,
                    projection_mm: 1320.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 680.0,
                    angle_deg: 90.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: true,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(168, 212, 42),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: l2a_id,
                name: "L2A".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 80.0,
                    projection_mm: 1260.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 320.0,
                    angle_deg: 82.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(228, 196, 48),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: l2b_id,
                name: "L2B".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 80.0,
                    projection_mm: 1260.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 320.0,
                    angle_deg: 125.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(132, 74, 212),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: l1a_id,
                name: "L1A".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 80.0,
                    projection_mm: 1260.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 1220.0,
                    angle_deg: 82.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(64, 206, 216),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: l1b_id,
                name: "L1B".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 80.0,
                    projection_mm: 1320.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 1450.0,
                    angle_deg: 175.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(218, 66, 148),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: d2_id,
                name: "D2".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 125.0,
                    projection_mm: 1320.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 360.0,
                    angle_deg: 180.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(52, 152, 214),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 10. 扩径右锥壳3（半透明棕黄）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "锥壳3".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 2100.0,
            d2_mm: 1300.0,
            thickness_mm: 18.0,
            length_mm: 820.0,
        },
        visual: PartVisual::rgba(196, 154, 108, 122),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 11. 右壳程筒体3 + 鞍座2 + D3 排污口
    let saddle2_id = doc.alloc_id();
    let d3_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "筒体3".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1300.0,
            thickness_mm: 16.0,
            length_mm: 850.0,
        },
        visual: PartVisual::rgba(182, 118, 152, 125),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: saddle2_id,
                name: "鞍座2(滑动)".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 320.0,
                    center_height_mm: 1120.0,
                    wrap_angle_deg: 120.0,
                    width_mm: 260.0,
                                    spec: Default::default(),
                },
                visual: PartVisual::rgb(46, 178, 92),
                mfg: MfgStatus {
                    stage: MfgStage::Completed,
                    operator: "结构组".to_string(),
                    heat_no: "H26-0103".to_string(),
                    remark: "滑动腰孔检验合格".to_string(),
                },
            },
            Attachment {
                id: d3_id,
                name: "D3".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 100.0,
                    projection_mm: 960.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 650.0,
                    angle_deg: 180.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(52, 118, 224),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 12. 固定管板2
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "固定管板2".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Tubesheet {
            outer_diameter_mm: 1480.0,
            thickness_mm: 70.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 36.0,
            hole_count: 680,
        },
        visual: PartVisual::rgb(44, 188, 128),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 13. 垫片2
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "垫片2".to_string(),
        material: "金属缠绕垫".to_string(),
        density_kg_m3: 3200.0,
        kind: MainComponentKind::Gasket {
            inner_diameter_mm: 1310.0,
            outer_diameter_mm: 1390.0,
            thickness_mm: 12.0,
        },
        visual: PartVisual::rgb(232, 152, 42),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 14. 右主设备法兰3（浅青绿）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "设备法兰3".to_string(),
        material: "16MnII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1300.0,
            outer_diameter_mm: 1520.0,
            height_mm: 135.0,
            bolt_count: 44,
            facing: "MFM".to_string(),
            pn_mpa: 1.6,
            flipped: false,
        },
        visual: PartVisual::rgb(64, 212, 198),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 15. 右管箱筒体4 + V2 放空口
    let v2_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "筒体4".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1300.0,
            thickness_mm: 14.0,
            length_mm: 420.0,
        },
        visual: PartVisual::rgba(142, 196, 86, 170),
        mfg: MfgStatus::default(),
        attachments: vec![Attachment {
            id: v2_id,
            name: "V2".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 920.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: 210.0,
                angle_deg: 0.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(198, 66, 152),
            mfg: MfgStatus::default(),
        }],
    });

    // 16. 右管箱锥壳4（经典工业蓝）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "锥壳4".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 1300.0,
            d2_mm: 720.0,
            thickness_mm: 14.0,
            length_mm: 860.0,
        },
        visual: PartVisual::rgb(66, 128, 212),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 17. 右端出口设备法兰4（黄绿色）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "设备法兰4".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 720.0,
            outer_diameter_mm: 920.0,
            height_mm: 120.0,
            bolt_count: 24,
            facing: "RF".to_string(),
            pn_mpa: 1.0,
            flipped: false,
        },
        visual: PartVisual::rgb(186, 206, 52),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain: chain,
    });

    doc
}

/// 湖阳工业经典案例：`V-1101_立式衬氟储罐.pvdoc`（DN1200×3000，PTFE 4mm 特种防腐内衬 + 回转盖人孔）
#[must_use]
pub fn preset_u_tube_exchanger() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "E-205_U形管换热器.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "E-205".to_string(),
            equipment_name: "卧式 U 形管管壳式换热器".to_string(),
            client: "化工工艺装置".to_string(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string(),
            design_life_years: 20,
            equipment_type: "GB U形管换热器".to_string(),
            design_pressure_a_mpa: 1.6,
            design_pressure_b_mpa: 2.5,
            design_temp_a_c: 180.0,
            design_temp_b_c: 220.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 2.0,
            fluid_density_kg_m3: 880.0,
            medium: "导热油 / 工艺介质".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![ReviewNote {
            id: 1,
            target_node: None,
            author: "换热器设计组".to_string(),
            content: "U 形管束最小弯曲半径 R≥2do (50mm)，支持整束抽芯清洗与热膨胀自由补偿".to_string(),
            resolved: false,
        }],
        checkpoints: Vec::new(),
        next_node_id: 400,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    // 1. 左管箱椭圆封头
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "管箱封头".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 14.0,
            min_formed_thickness_mm: 12.0,
            straight_flange_mm: 25.0,
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 2. 管箱筒体 + 管程进出口接管
    let t_in = doc.alloc_id();
    let t_out = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "管箱筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 520.0,
        },
        visual: PartVisual::rgba(86, 178, 218, 185),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: t_in,
                name: "T1(管程进)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 760.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: 260.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 2.5,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(52, 192, 118),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: t_out,
                name: "T2(管程出)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 760.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: 260.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 2.5,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(228, 134, 52),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 3. 管箱主法兰 + 单块 U 形管管板
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "管箱法兰".to_string(),
        material: "16MnII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1000.0,
            outer_diameter_mm: 1210.0,
            height_mm: 125.0,
            bolt_count: 36,
            facing: "MFM".to_string(),
            pn_mpa: 2.5,
            flipped: false,
        },
        visual: PartVisual::rgb(138, 86, 206),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "U形管管板".to_string(),
        material: "16MnIII".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Tubesheet {
            outer_diameter_mm: 1180.0,
            thickness_mm: 75.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: 540,
        },
        visual: PartVisual::rgb(214, 58, 98),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    // 4. 壳程筒体（半透明透视内部 U 形管束、弓形折流板与拉杆定距管）
    let bundle_id = doc.alloc_id();
    let s1_id = doc.alloc_id();
    let s2_id = doc.alloc_id();
    let sad1_id = doc.alloc_id();
    let sad2_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "壳程筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 4600.0,
        },
        visual: PartVisual::rgba(222, 84, 152, 110),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: bundle_id,
                name: "U形管束".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::TubeBundle {
                    bundle_kind: TubeBundleKind::UTube,
                    layout_pattern: TubeLayoutPattern::Triangular30,
                    tube_od_mm: 25.0,
                    tube_wall_thickness_mm: 2.0,
                    pitch_mm: 34.0,
                    length_mm: 3900.0,
                    outer_limit_dia_mm: 920.0,
                    baffle_count: 8,
                    baffle_cut_ratio: 0.25,
                    tie_rod_count: 6,
                    tie_rod_dia_mm: 12.0,
                    pass_partition_lanes: 1,
                    u_bend_min_radius_mm: 50.0,
                    axial_start_mm: 0.0,
                    center_exclude_dia_mm: 0.0,
                    disabled_tube_indices: Vec::new(),
                    tie_rod_tube_indices: Vec::new(),
                },
                visual: PartVisual::rgb(208, 148, 86),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: s1_id,
                name: "S1(壳程进)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 760.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: 550.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(68, 198, 212),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: s2_id,
                name: "S2(壳程出)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 760.0,
                    wall_thickness_mm: 10.0,
                    axial_offset_mm: 4050.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(176, 206, 54),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: sad1_id,
                name: "鞍座1(固定)".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 850.0,
                    center_height_mm: 920.0,
                    wrap_angle_deg: 120.0,
                    width_mm: 240.0,
                                    spec: Default::default(),
                },
                visual: PartVisual::rgb(138, 184, 52),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: sad2_id,
                name: "鞍座2(滑动)".to_string(),
                material: "Q235B".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Saddle {
                    axial_offset_mm: 3750.0,
                    center_height_mm: 920.0,
                    wrap_angle_deg: 120.0,
                    width_mm: 240.0,
                                    spec: Default::default(),
                },
                visual: PartVisual::rgb(46, 178, 92),
                mfg: MfgStatus::default(),
            },
        ],
    });

    // 5. 右端壳程封头（包覆 U 形管弯管区）
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "壳程右封头".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 14.0,
            min_formed_thickness_mm: 12.0,
            straight_flange_mm: 25.0,
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgba(78, 152, 218, 165),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain: chain,
    });

    doc
}

/// 空白新建文档模板（对应 `未命名 1*`）
#[must_use]
pub fn preset_e301_spiral_wound_exchanger() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "E-301_绕管换热器.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "E-301".to_string(),
            equipment_name: "立式缠绕管式换热器 (SWHE)".to_string(),
            client: "煤化工低温甲醇洗装置".to_string(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string(),
            design_life_years: 20,
            equipment_type: "GB绕管换热器".to_string(),
            design_pressure_a_mpa: 4.2,
            design_pressure_b_mpa: 5.5,
            design_temp_a_c: -45.0,
            design_temp_b_c: 85.0,
            corr_allow_a_mm: 1.0,
            corr_allow_b_mm: 1.0,
            fluid_density_kg_m3: 790.0,
            medium: "甲醇 / 合成气".to_string(),
            weld_joint_efficiency: 1.0,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![ReviewNote {
            id: 1,
            target_node: None,
            author: "低温换热器组".to_string(),
            content: "多股流螺旋缠绕管束 Φ14×1.5，右旋/左旋交替缠绕，100% RT+UT 检测".to_string(),
            resolved: false,
        }],
        checkpoints: Vec::new(),
        next_node_id: 700,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "支承裙座".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Skirt {
            top_diameter_mm: 1600.0,
            bottom_diameter_mm: 1760.0,
            thickness_mm: 24.0,
            height_mm: 2200.0,
            overlap_bottom_head: true,
            base_ring_od_mm: 2040.0,
            base_ring_thickness_mm: 28.0,
            anchor_bolt_count: 16,
            anchor_bolt_size: "M36".to_string(),
            anchor_bolt_circle_mm: 1900.0,
                    chair_spec: Default::default(),
        },
        visual: PartVisual::rgb(112, 134, 158),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "下椭圆封头".to_string(),
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1600.0,
            thickness_mm: 32.0,
            blank_thickness_mm: 34.0,
            min_formed_thickness_mm: 29.0,
            straight_flange_mm: 40.0,
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    let n_shell_in = doc.alloc_id();
    let n_shell_out = doc.alloc_id();
    let n_tube_in = doc.alloc_id();
    let n_tube_out = doc.alloc_id();
    let bundle_id = doc.alloc_id();
    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "绕管主壳体".to_string(),
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1600.0,
            thickness_mm: 32.0,
            length_mm: 7200.0,
        },
        visual: PartVisual::rgba(82, 178, 224, 128),
        mfg: MfgStatus::default(),
        attachments: vec![
            Attachment {
                id: bundle_id,
                name: "多层螺旋绕管束".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::TubeBundle {
                    bundle_kind: TubeBundleKind::FixedTubesheet,
                    layout_pattern: TubeLayoutPattern::Triangular30,
                    tube_od_mm: 14.0,
                    tube_wall_thickness_mm: 1.5,
                    pitch_mm: 28.0,
                    length_mm: 6500.0,
                    outer_limit_dia_mm: 1520.0,
                    baffle_count: 10,
                    baffle_cut_ratio: 0.2,
                    tie_rod_count: 8,
                    tie_rod_dia_mm: 16.0,
                    pass_partition_lanes: 0,
                    u_bend_min_radius_mm: 0.0,
                    axial_start_mm: 350.0,
                    center_exclude_dia_mm: 0.0,
                    disabled_tube_indices: Vec::new(),
                    tie_rod_tube_indices: Vec::new(),
                },
                visual: PartVisual::rgb(218, 152, 74),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: n_shell_in,
                name: "S1(壳程进)".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 300.0,
                    projection_mm: 1180.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 6500.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 6.3,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(52, 196, 128),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: n_shell_out,
                name: "S2(壳程出)".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 300.0,
                    projection_mm: 1180.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 700.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 6.3,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(228, 134, 52),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: n_tube_in,
                name: "T1(管程进)".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 250.0,
                    projection_mm: 1160.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 1200.0,
                    angle_deg: 90.0,
                    has_repad: true,
                    pn_mpa: 6.3,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(172, 102, 224),
                mfg: MfgStatus::default(),
            },
            Attachment {
                id: n_tube_out,
                name: "T2(管程出)".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 250.0,
                    projection_mm: 1160.0,
                    wall_thickness_mm: 14.0,
                    axial_offset_mm: 6000.0,
                    angle_deg: 270.0,
                    has_repad: true,
                    pn_mpa: 6.3,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(68, 198, 214),
                mfg: MfgStatus::default(),
            },
        ],
    });

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "上椭圆封头".to_string(),
        material: "S30408".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1600.0,
            thickness_mm: 32.0,
            blank_thickness_mm: 34.0,
            min_formed_thickness_mm: 29.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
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

/// 预置示例 8：E-208 AES 浮头式换热器（GB/T 150.1~150.4-2024 / GB/T 151-2014）
///
/// 完整构建前管箱平盖 + 设备法兰 + 固定管板 + 可抽芯浮头管束 + 双鞍座 + 外头盖筒体 + 浮头小管板 + 外头盖椭圆封头。
#[must_use]
pub fn preset_aes_floating_head_exchanger() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "E-208_AES浮头式换热器.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "E-208".to_string(),
            equipment_name: "AES 浮头式换热器".to_string(),
            client: "化工炼化装置".to_string(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string(),
            design_life_years: 20,
            equipment_type: "GB浮头式换热器 (AES)".to_string(),
            design_pressure_a_mpa: 1.6,
            design_pressure_b_mpa: 2.5,
            design_temp_a_c: 180.0,
            design_temp_b_c: 220.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 2.0,
            fluid_density_kg_m3: 860.0,
            medium: "壳程：循环油 / 管程：工艺气".to_string(),
            weld_joint_efficiency: 1.0,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 800,
    };

    let ap_id = doc.alloc_id();
    let chain = vec![
        MainComponent {
            id: doc.alloc_id(),
            name: "管箱平盖".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::FlatCover {
                outer_diameter_mm: 1180.0,
                thickness_mm: 72.0,
            },
            visual: PartVisual::rgb(78, 146, 214),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "管箱端设备法兰".to_string(),
            material: "16MnII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1000.0,
                outer_diameter_mm: 1180.0,
                height_mm: 115.0,
                bolt_count: 36,
                facing: "MFM".to_string(),
                pn_mpa: 2.5,
                flipped: false,
            },
            visual: PartVisual::rgb(218, 92, 68),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "前管箱筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 16.0,
                length_mm: 560.0,
            },
            visual: PartVisual::rgba(82, 178, 224, 210),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "T1(管程入口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 200.0,
                        projection_mm: 760.0,
                        wall_thickness_mm: 10.0,
                        axial_offset_mm: 280.0,
                        angle_deg: 0.0,
                        has_repad: true,
                        pn_mpa: 2.5,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 198, 96),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "T2(管程出口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 200.0,
                        projection_mm: 760.0,
                        wall_thickness_mm: 10.0,
                        axial_offset_mm: 280.0,
                        angle_deg: 180.0,
                        has_repad: true,
                        pn_mpa: 2.5,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 198, 96),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "固定管板".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: 1180.0,
                thickness_mm: 76.0,
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: 612,
            },
            visual: PartVisual::rgb(214, 58, 98),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "壳程主筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 14.0,
                length_mm: 4500.0,
            },
            visual: PartVisual::rgba(222, 84, 152, 118),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "可抽芯浮头管束".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::TubeBundle {
                        bundle_kind: TubeBundleKind::FixedTubesheet,
                        layout_pattern: TubeLayoutPattern::Triangular30,
                        tube_od_mm: 25.0,
                        tube_wall_thickness_mm: 2.0,
                        pitch_mm: 32.0,
                        length_mm: 4460.0,
                        outer_limit_dia_mm: 910.0,
                        baffle_count: 9,
                        baffle_cut_ratio: 0.25,
                        tie_rod_count: 6,
                        tie_rod_dia_mm: 12.0,
                        pass_partition_lanes: 1,
                        u_bend_min_radius_mm: 0.0,
                        axial_start_mm: 0.0,
                        center_exclude_dia_mm: 0.0,
                        disabled_tube_indices: Vec::new(),
                        tie_rod_tube_indices: Vec::new(),
                    },
                    visual: PartVisual::rgb(214, 154, 78),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "S1(壳程入口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 250.0,
                        projection_mm: 780.0,
                        wall_thickness_mm: 10.0,
                        axial_offset_mm: 520.0,
                        angle_deg: 0.0,
                        has_repad: true,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(232, 146, 48),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "S2(壳程出口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 250.0,
                        projection_mm: 780.0,
                        wall_thickness_mm: 10.0,
                        axial_offset_mm: 3980.0,
                        angle_deg: 180.0,
                        has_repad: true,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(232, 146, 48),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "鞍座1(固定端)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Saddle {
                        axial_offset_mm: 950.0,
                        center_height_mm: 920.0,
                        wrap_angle_deg: 120.0,
                        width_mm: 240.0,
                                            spec: Default::default(),
                    },
                    visual: PartVisual::rgb(138, 184, 52),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "鞍座2(滑动端)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Saddle {
                        axial_offset_mm: 3550.0,
                        center_height_mm: 920.0,
                        wrap_angle_deg: 120.0,
                        width_mm: 240.0,
                                            spec: Default::default(),
                    },
                    visual: PartVisual::rgb(138, 184, 52),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "吊耳×2".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::LiftingLug {
                        lug_kind: LiftingLugKind::PlateSide,
                        count: 2,
                        rated_load_ton: 10.0,
                        axial_offset_mm: 2250.0,
                        start_angle_deg: 0.0,
                        projection_mm: 210.0,
                    },
                    visual: PartVisual::rgb(186, 128, 224),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "外头盖设备法兰".to_string(),
            material: "16MnII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1120.0,
                outer_diameter_mm: 1320.0,
                height_mm: 125.0,
                bolt_count: 40,
                facing: "MFM".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            },
            visual: PartVisual::rgb(218, 92, 68),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "浮头外头盖筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1120.0,
                thickness_mm: 16.0,
                length_mm: 620.0,
            },
            visual: PartVisual::rgba(92, 196, 152, 180),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
        MainComponent {
            id: doc.alloc_id(),
            name: "浮头外头盖封头".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1120.0,
                thickness_mm: 16.0,
                blank_thickness_mm: 18.0,
                min_formed_thickness_mm: 13.8,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
            },
            visual: PartVisual::rgb(78, 152, 218),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        },
    ];

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain: chain,
    });
    doc
}
