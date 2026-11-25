//! 内置高保真示例设备模板（1:1 复刻 GHPV V2.1 & GHPV View 经典设备）

use crate::{
    AssemblyPoint, Attachment, AttachmentKind, LiftingLugKind, LiningKind,
    LiningSpec, MainComponent, MainComponentKind, MfgStage, MfgStatus, Orientation, PartVisual,
    ProjectMeta, PvDocument, ReviewNote, TubeBundleKind, TubeLayoutPattern, WorkMode,
};

/// 1:1 复刻高惠 V2.1 & GHPV View 截图中的标志性设备：`3E-128.pvdoc`（卧式扩径固定管板换热器）
///
/// 完整还原截图中的 16 个主构件链、半透明品红扩径蒸发包、内部多色换热管束与折流板、
/// 双鞍座以及 `V1 / D1 / C1 / L1A / L1B / L2A / L2B / D2 / D3 / D4 / V2` 全套管口。
#[must_use]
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
pub fn preset_v1101_vertical_ptfe_tank() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "V-1101_立式衬氟储罐.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "V-1101".to_string(),
            equipment_name: "立式衬四氟酸液储罐".to_string(),
            client: "化工工艺项目".to_string(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》 / HG/T 20592-2009 《钢制管法兰（PN系列）》".to_string(),
            design_life_years: 15,
            equipment_type: "GB立式特种内衬容器".to_string(),
            design_pressure_a_mpa: 0.6,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 120.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1180.0,
            medium: "31% 盐酸（强腐蚀）".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params: Default::default(),
        },
        lining: LiningSpec {
            kind: LiningKind::Ptfe,
            thickness_mm: 4.0,
            spark_test_kv: 15.0,
            vent_hole: true,
            extend_bolts: true,
        },
        assemblies: Vec::new(),
        notes: vec![ReviewNote {
            id: 1,
            target_node: None,
            author: "防腐工艺员".to_string(),
            content: "全内壁紧衬 4mm PTFE，法兰翻边加长螺栓，焊缝后置 Φ6 通气检漏孔".to_string(),
            resolved: false,
        }],
        checkpoints: Vec::new(),
        next_node_id: 200,
    };

    let ap_id = doc.alloc_id();
    let bot_id = doc.alloc_id();
    let n3_id = doc.alloc_id();
    let cyl_id = doc.alloc_id();
    let m1_id = doc.alloc_id();
    let lug_id = doc.alloc_id();
    let ring_id = doc.alloc_id();
    let n2_id = doc.alloc_id();
    let top_id = doc.alloc_id();
    let n1_id = doc.alloc_id();

    let chain = vec![
        MainComponent {
            id: bot_id,
            name: "下椭圆封头".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1200.0,
                thickness_mm: 12.0,
                blank_thickness_mm: 12.0,
                min_formed_thickness_mm: 10.2,
                straight_flange_mm: 25.0,
                flipped: true,
                standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
            },
            visual: PartVisual::rgb(78, 152, 218),
            mfg: MfgStatus {
                stage: MfgStage::Completed,
                operator: "封头外协".to_string(),
                heat_no: "H26-0881".to_string(),
                remark: "已进厂复验".to_string(),
            },
            attachments: vec![Attachment {
                id: n3_id,
                name: "N3(出料)".to_string(),
                material: "20#+PTFE".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 100.0,
                    projection_mm: 520.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 0.0,
                    angle_deg: 180.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(228, 134, 52),
                mfg: MfgStatus::default(),
            }],
        },
        MainComponent {
            id: cyl_id,
            name: "筒体1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1200.0,
                thickness_mm: 12.0,
                length_mm: 2600.0,
            },
            visual: PartVisual::rgba(92, 168, 224, 215),
            mfg: MfgStatus {
                stage: MfgStage::Welded,
                operator: "一车间".to_string(),
                heat_no: "H26-0882".to_string(),
                remark: "待内壁喷砂衬氟".to_string(),
            },
            attachments: vec![
                Attachment {
                    id: m1_id,
                    name: "M1(人孔)".to_string(),
                    material: "Q345R+PTFE".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 450.0,
                        projection_mm: 860.0,
                        wall_thickness_mm: 12.0,
                        axial_offset_mm: 720.0,
                        angle_deg: 0.0,
                        has_repad: true,
                        pn_mpa: 1.0,
                        is_manhole: true,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(218, 86, 86),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: n2_id,
                    name: "N2(液位)".to_string(),
                    material: "20#+PTFE".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 820.0,
                        wall_thickness_mm: 6.0,
                        axial_offset_mm: 1950.0,
                        angle_deg: 90.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(72, 198, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: lug_id,
                    name: "耳座×4".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::SupportLug {
                        axial_offset_mm: 1400.0,
                        count: 4,
                        start_angle_deg: 45.0,
                        slotted_hole: true,
                    },
                    visual: PartVisual::rgb(166, 186, 56),
                    mfg: MfgStatus {
                        stage: MfgStage::Completed,
                        operator: "结构班".to_string(),
                        heat_no: "H26-0805".to_string(),
                        remark: "完工".to_string(),
                    },
                },
                Attachment {
                    id: ring_id,
                    name: "外加强圈1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::StiffeningRing {
                        axial_offset_mm: 1650.0,
                        height_mm: 95.0,
                        thickness_mm: 14.0,
                                            section: Default::default(),
                    },
                    visual: PartVisual::rgb(232, 168, 48),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        MainComponent {
            id: top_id,
            name: "上椭圆封头".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1200.0,
                thickness_mm: 12.0,
                blank_thickness_mm: 12.0,
                min_formed_thickness_mm: 10.2,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
            },
            visual: PartVisual::rgb(78, 152, 218),
            mfg: MfgStatus::default(),
            attachments: vec![Attachment {
                id: n1_id,
                name: "N1(进料)".to_string(),
                material: "20#+PTFE".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 150.0,
                    projection_mm: 580.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 0.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(172, 102, 224),
                mfg: MfgStatus::default(),
            }],
        },
    ];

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

/// 对应高惠 V2.1 截图第 2 个文档标签：`球形储罐.pvdoc`
#[must_use]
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
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 300,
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
pub fn empty_document(index: usize) -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: format!("未命名 {index}*"),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 10,
    };
    let ap_id = doc.alloc_id();
    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Vertical,
        custom_frame: None,
        main_chain: Vec::new(),
    });
    doc
}

/// Phase 2 经典立式常压拱顶储罐模板：`T-301_500m3常压储罐.pvdoc`（GB 50341 罐底+4圈变壁厚罐壁+拱顶+螺旋盘梯+顶部操作平台）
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
            design_code: "GB 50341-2014 《立式圆筒形钢制焊接油罐设计规范》 / HG/T 21543-2018 《化工设备梯子、平台设计规范》".to_string(),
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
            design_code: "GB 50077-2017 《钢筋混凝土筒仓设计标准》 / GB 50884-2013 《钢筒仓技术规范》".to_string(),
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

/// Phase 3 立式绕管式换热器模板：`E-301_绕管换热器.pvdoc`（裙座 + 封头 + 高压绕管壳体 + 芯筒多层螺旋管束概念表示）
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

/// 预置示例 9：Y-101 干熄焦除尘喷淋塔（Ø2500×30000，NB/T 47003.1-2022 常压容器 / NB/T 47041-2014 塔式容器）
///
/// 对标真实工程施工图 `AJD26XJ08-730-60-Y-101-01~07`：
/// - 2000mm 裙座搭接下封头 + 24-M48 基础环/地脚螺栓座 + 尾部吊耳 + V1~V4 排气孔
/// - 下封头底排液 90° 穿裙座引出弯管（Detail II/III）
/// - 四段变壁厚筒体（12/10/8/14mm，总高 30000mm，敞口烟囱顶，全容积 ≈139.63 m³）
/// - DN1800 超大烟气进口 N2（d/Di=0.72）+ N1/N4/N5a/N5b/N6/M1a/M1b 全套管口
/// - 双段盘梯（EL0→8227→14720）+ EL14720 操作平台（SJ-2000 三脚架 / LG-1/3 1230mm 栏杆）+ 轴耳 AXB-6-12.5-14
#[must_use]
pub fn preset_y101_spray_tower() -> PvDocument {
    let mut extra_params = std::collections::BTreeMap::new();
    extra_params.insert("基本风压Po(Pa)".to_string(), "850".to_string());
    extra_params.insert("抗震设防烈度".to_string(), "7度(0.15g) 第二组".to_string());
    extra_params.insert("保温层厚度(mm)".to_string(), "60".to_string());
    extra_params.insert("试验要求".to_string(), "盛水试漏".to_string());
    extra_params.insert(
        "无损检测".to_string(),
        "A/B类 20% RT-III, C/D类 100% MT-I".to_string(),
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: "Y-101_干熄焦喷淋塔.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "Y-101".to_string(),
            equipment_name: "干熄焦除尘喷淋塔".to_string(),
            client: "新疆天雨煤化集团有限公司".to_string(),
            company_name: String::new(),
            design_code: "NB/T 47003.1-2022 《钢制焊接常压容器》 / NB/T 47041-2014 《塔式容器》"
                .to_string(),
            design_life_years: 15,
            equipment_type: "常压塔式容器 (NB/T 47041)".to_string(),
            design_pressure_a_mpa: 0.0,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 100.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 1.5,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1000.0,
            medium: "含尘烟气 / 循环水".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: Default::default(),
            bom_include_tower_internals: true,
            extra_params,
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![
            ReviewNote {
                id: 1,
                target_node: None,
                author: "塔器设计组".to_string(),
                content: "N2 烟气进口 DN1800 (d/Di=0.72) 属超大开孔，需采用马鞍相贯裁剪并按分析设计校核局部补强。"
                    .to_string(),
                resolved: false,
            },
            ReviewNote {
                id: 2,
                target_node: None,
                author: "结构专业".to_string(),
                content: "基本风压 Po=850Pa，抗震设防 7度(0.15g)二类，采用 24-M48 地脚螺栓 (B.C.D.=2684)。"
                    .to_string(),
                resolved: false,
            },
        ],
        checkpoints: Vec::new(),
        next_node_id: 900,
    };

    let ap_id = doc.alloc_id();
    let chain = vec![
        // 1. 裙座（EL 0 ~ 2000，搭接下封头，24-M48 螺栓座 + 排气孔 V1~V4 + 检查孔 + 尾吊耳）
        MainComponent {
            id: doc.alloc_id(),
            name: "塔器裙座(件6)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Skirt {
                top_diameter_mm: 2500.0,
                bottom_diameter_mm: 2500.0,
                thickness_mm: 12.0,
                height_mm: 2000.0,
                overlap_bottom_head: true,
                base_ring_od_mm: 2824.0,
                base_ring_thickness_mm: 28.0,
                anchor_bolt_count: 24,
                anchor_bolt_size: "M48".to_string(),
                anchor_bolt_circle_mm: 2684.0,
                            chair_spec: Default::default(),
            },
            visual: PartVisual::rgb(112, 134, 158),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "V1(裙座排气)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 104.0,
                        projection_mm: 1320.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 1750.0,
                        angle_deg: 45.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(186, 198, 212),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "V2(裙座排气)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 104.0,
                        projection_mm: 1320.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 1750.0,
                        angle_deg: 135.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(186, 198, 212),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "V3(裙座排气)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 104.0,
                        projection_mm: 1320.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 1750.0,
                        angle_deg: 225.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(186, 198, 212),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "V4(裙座排气)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 104.0,
                        projection_mm: 1320.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 1750.0,
                        angle_deg: 315.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(186, 198, 212),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "尾部吊耳(件13)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::LiftingLug {
                        lug_kind: LiftingLugKind::TailLug,
                        count: 1,
                        rated_load_ton: 25.0,
                        axial_offset_mm: 480.0,
                        start_angle_deg: 180.0,
                        projection_mm: 280.0,
                    },
                    visual: PartVisual::rgb(228, 148, 52),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "铭牌与S30408接地极(件5)".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::NameplateAndGround {
                        axial_offset_mm: 1450.0,
                        angle_deg: 15.0,
                        insulation_thickness_mm: 60.0,
                        has_ground_lug: true,
                    },
                    visual: PartVisual::rgb(224, 206, 78),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        // 2. 下椭圆封头（件7，EHA2500×14(11.62)，套入裙座顶部搭接焊 + Detail II/III 穿裙座排液弯管 N3）
        MainComponent {
            id: doc.alloc_id(),
            name: "下椭圆封头(件7)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 2500.0,
                thickness_mm: 14.0,
                blank_thickness_mm: 14.0,
                min_formed_thickness_mm: 11.62,
                straight_flange_mm: 40.0,
                flipped: true,
                standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
            },
            visual: PartVisual::rgb(78, 152, 218),
            mfg: MfgStatus::default(),
            attachments: vec![Attachment {
                id: doc.alloc_id(),
                name: "N3(穿裙座底排液弯管)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::DrainAndVentSet {
                    dn_mm: 100.0,
                    projection_mm: 1620.0,
                    axial_offset_mm: 0.0,
                    angle_deg: 0.0,
                    pn_mpa: 1.6,
                    has_siphon_or_elbow: true,
                },
                visual: PartVisual::rgb(68, 198, 214),
                mfg: MfgStatus::default(),
            }],
        },
        // 3. 筒体1（件8，δ=12, L=9500, EL 2000~11500）
        MainComponent {
            id: doc.alloc_id(),
            name: "筒体1(件8,δ12)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2500.0,
                thickness_mm: 12.0,
                length_mm: 9500.0,
            },
            visual: PartVisual::rgba(82, 168, 224, 225),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "N1(工艺口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 1492.0,
                        wall_thickness_mm: 7.5,
                        axial_offset_mm: 1400.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 196, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "N2(烟气进口DN1800)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 1800.0,
                        projection_mm: 1680.0,
                        wall_thickness_mm: 12.0,
                        axial_offset_mm: 2500.0,
                        angle_deg: 270.0,
                        has_repad: true,
                        pn_mpa: 1.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(226, 86, 118),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "M1a(检查孔)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 257.0,
                        projection_mm: 1462.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 4600.0,
                        angle_deg: 90.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: true,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(218, 128, 56),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "M1b(检查孔)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 257.0,
                        projection_mm: 1462.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 7200.0,
                        angle_deg: 270.0,
                        has_repad: false,
                        pn_mpa: 0.0,
                        is_manhole: true,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(218, 128, 56),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "保温支承圈(筒体1)×3".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::InsulationSupportRing {
                        axial_start_mm: 1000.0,
                        ring_count: 3,
                        ring_spacing_mm: 3000.0,
                        ring_width_mm: 60.0,
                        ring_thickness_mm: 6.0,
                    },
                    visual: PartVisual::rgb(192, 168, 92),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "下段盘梯(EL0~8227,W650)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Ladder {
                        start_elevation_mm: -2000.0,
                        end_elevation_mm: 6227.0,
                        // 按 Y-101-02：起始 355° 逆时针扫角 ~331.2°（图纸 330.7°）至 326.2°，经过 N2(EL4500) 位于 176° 完全避开 270°
                        angle_deg: 355.0,
                        width_mm: 650.0,
                        is_spiral: true,
                        has_safety_cage: false,
                    },
                    visual: PartVisual::rgb(232, 182, 48),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "中间休息平台(EL8227)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Platform {
                        elevation_mm: 6227.0,
                        start_angle_deg: 325.0,
                        sweep_angle_deg: 46.1,
                        width_mm: 950.0,
                        guardrail_height_mm: 1050.0,
                        is_horizontal_vessel: false,
                    },
                    visual: PartVisual::rgb(176, 198, 56),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "上段盘梯(EL8227~14720,W650)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Ladder {
                        start_elevation_mm: 6227.0,
                        end_elevation_mm: 12720.0,
                        // 按 Y-101-02/04：从休息平台出口 9° 逆时针扫角 ~261.4°（图纸 261°）至 270.4° 精准衔接 EL14720 平台 270° 入口
                        angle_deg: 9.0,
                        width_mm: 650.0,
                        is_spiral: true,
                        has_safety_cage: false,
                    },
                    visual: PartVisual::rgb(232, 182, 48),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        // 4. 筒体2（件9，δ=10, L=7500, EL 11500~19000 + EL14720 操作平台）
        MainComponent {
            id: doc.alloc_id(),
            name: "筒体2(件9,δ10)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2500.0,
                thickness_mm: 10.0,
                length_mm: 7500.0,
            },
            visual: PartVisual::rgba(96, 178, 232, 220),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "N4(气体入口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 1492.0,
                        wall_thickness_mm: 7.5,
                        axial_offset_mm: 2600.0,
                        angle_deg: 90.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 196, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "N5a(手工检测口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 1492.0,
                        wall_thickness_mm: 7.5,
                        axial_offset_mm: 4600.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 196, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "N5b(手工检测口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 1492.0,
                        wall_thickness_mm: 7.5,
                        axial_offset_mm: 6200.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.0,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 196, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "操作平台(EL14720,SJ-2000)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Platform {
                        elevation_mm: 3220.0,
                        // 按 Y-101-04：270° 入口逆时针扫角 234°（R1410~R3410，W=2000mm，面积 ≈19.69m²）；EL14.720 < 20m 按规范统一为 1050mm 以平顺衔接盘梯扶手
                        start_angle_deg: 270.0,
                        sweep_angle_deg: 234.0,
                        width_mm: 2000.0,
                        guardrail_height_mm: 1050.0,
                        is_horizontal_vessel: false,
                    },
                    visual: PartVisual::rgb(176, 198, 56),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "保温支承圈×4".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::InsulationSupportRing {
                        axial_start_mm: 800.0,
                        ring_count: 4,
                        ring_spacing_mm: 2000.0,
                        ring_width_mm: 60.0,
                        ring_thickness_mm: 6.0,
                    },
                    visual: PartVisual::rgb(192, 168, 92),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        // 5. 筒体3（件10，δ=8, L=9000, EL 19000~28000 + 轴耳 AXB-6-12.5-14 ×2）
        MainComponent {
            id: doc.alloc_id(),
            name: "筒体3(件10,δ8)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2500.0,
                thickness_mm: 8.0,
                length_mm: 9000.0,
            },
            visual: PartVisual::rgba(74, 158, 214, 215),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "N6(检测口)".to_string(),
                    material: "20#".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 80.0,
                        projection_mm: 1492.0,
                        wall_thickness_mm: 7.5,
                        axial_offset_mm: 3200.0,
                        angle_deg: 180.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: Default::default(),
                    },
                    visual: PartVisual::rgb(52, 196, 128),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "三头螺旋抗风板(件12,160×10 L=23200)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::HelicalStrake {
                        // 对标 Y-101-01 件12：3条 120° 均布螺旋上升破风板 160×10，覆盖塔顶上部 EL19100~30000，单条展开长 ≈23200mm，总重 ≈874.2kg
                        axial_start_mm: 100.0,
                        height_mm: 10900.0,
                        pitch_mm: 4480.0,
                        starts: 3,
                        width_mm: 160.0,
                        thickness_mm: 10.0,
                        start_angle_deg: 0.0,
                    },
                    visual: PartVisual::rgb(232, 168, 48),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "保温支承圈(筒体3)×3".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::InsulationSupportRing {
                        axial_start_mm: 1200.0,
                        ring_count: 3,
                        ring_spacing_mm: 2800.0,
                        ring_width_mm: 60.0,
                        ring_thickness_mm: 6.0,
                    },
                    visual: PartVisual::rgb(192, 168, 92),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        // 6. 顶段加强筒体4（件15，δ=14, L=2000, EL 28000~30000，承载轴耳 AXB-6-12.5-14 与顶口加强环）
        MainComponent {
            id: doc.alloc_id(),
            name: "顶段加强筒体(件15,δ14)".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2500.0,
                thickness_mm: 14.0,
                length_mm: 2000.0,
            },
            visual: PartVisual::rgb(66, 138, 204),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: doc.alloc_id(),
                    name: "轴耳AXB-6-12.5-14(件14)".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::LiftingLug {
                        lug_kind: LiftingLugKind::TrunnionShaft,
                        count: 2,
                        rated_load_ton: 12.5,
                        axial_offset_mm: 1000.0,
                        start_angle_deg: 0.0,
                        projection_mm: 240.0,
                    },
                    visual: PartVisual::rgb(228, 148, 52),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "顶口加强环".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::StiffeningRing {
                        axial_offset_mm: 1960.0,
                        height_mm: 120.0,
                        thickness_mm: 12.0,
                                            section: Default::default(),
                    },
                    visual: PartVisual::rgb(232, 168, 48),
                    mfg: MfgStatus::default(),
                },
            ],
        },
    ];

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

/// 1:1 依据新疆湖阳工业设备有限公司图纸《20250918 压送桶》建模：`压送桶 VN=10m³`
///
/// 规格：立式不锈钢压力容器，DN2000×10，筒体高 H=2455mm，上下标准椭圆封头 EHA2000×10 (h=25)，
/// 全机主体材料 S30408，设计压力 1.2 MPa / 工作压力 1.0 MPa，设计温度 60℃，净重 2859 kg / 充水重 12859 kg；
/// 含 4 台 B4 支承式支座 (h=612)、2 只 TPB-2-3.5-10 顶吊耳、A/B/C/D/E 管口、F1/F2 视镜、DN500 人孔 M 与内部中心立管分配罩。
#[must_use]
pub fn preset_pressure_transfer_drum_10m3() -> PvDocument {
    use crate::{
        InternalBaffleKind, MaterialPreset, NozzleFlangeSpec, SightGlassKind,
    };

    let mut extra = std::collections::BTreeMap::new();
    extra.insert("公称容积".to_string(), "VN=10m³".to_string());
    extra.insert("工作压力(MPa)".to_string(), "1.0".to_string());
    extra.insert("工作温度(℃)".to_string(), "16~25".to_string());
    extra.insert("最低设计金属温度(℃)".to_string(), "-12.1".to_string());
    extra.insert("水压试验压力(立置/卧置)".to_string(), "1.50 MPa / 1.53 MPa".to_string());
    extra.insert("无损检测".to_string(), "A/B类 20% RT-III，C/D/E类 100% PT-I".to_string());
    extra.insert("表面处理".to_string(), "不锈钢酸洗钝化；碳钢除锈涂底漆面漆各两遍".to_string());
    extra.insert("图纸净重/充水重(kg)".to_string(), "2859 / 12859".to_string());

    let mut doc = PvDocument {
        schema_version: 1,
        title: "压送桶_VN10m3.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "YDT-10".to_string(),
            equipment_name: "压送桶 VN=10m³".to_string(),
            client: String::new(),
            company_name: "新疆湖阳工业设备有限公司".to_string(),
            design_code: "GB/T 150-2024 《压力容器》 / NB/T 47003.1-2022".to_string(),
            design_life_years: 10,
            equipment_type: "立式压力容器 (第II类)".to_string(),
            design_pressure_a_mpa: 1.2,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 60.0,
            design_temp_b_c: 20.0,
            corr_allow_a_mm: 0.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1000.0,
            medium: "胶 (第二组)".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: MaterialPreset::stainless_s30408(),
            bom_include_tower_internals: true,
            extra_params: extra,
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: vec![
            ReviewNote {
                id: 1,
                target_node: None,
                author: "图面核对".to_string(),
                content: "依据 20250918 压送桶.pdf 1:1 建模：DN2000×10, H=2455, EHA2000×10(h=25), B4支座×4(h=612), E口DN250 135°弯管外伸1450mm。".to_string(),
                resolved: true,
            },
        ],
        checkpoints: Vec::new(),
        next_node_id: 200,
    };

    let ap_id = doc.alloc_id();
    let pl_flange = NozzleFlangeSpec {
        standard: "HG/T 20592-2009".to_string(),
        flange_type: "PL".to_string(),
        facing: "RF".to_string(),
        flange_material: "S30408".to_string(),
        ..Default::default()
    };
    let mh_flange = NozzleFlangeSpec {
        standard: "HG/T 21520-2014".to_string(),
        flange_type: "SO".to_string(),
        facing: "RF".to_string(),
        flange_material: "S30408".to_string(),
        ..Default::default()
    };

    // 1. 件2：下封头 EHA2000×10 (h=25) + 件1 支承式支座 B4×4 + E 口 DN250 135° 底出料弯管
    let head_bot_id = doc.alloc_id();
    let sup_id = doc.alloc_id();
    let noz_e_id = doc.alloc_id();

    // 2. 件3：筒体 DN2000×10 H=2455 + B/C/D 管口 + M 人孔 + 内部中心立管与顶部防冲分配罩
    let shell_id = doc.alloc_id();
    let noz_b_id = doc.alloc_id();
    let noz_c_id = doc.alloc_id();
    let noz_d_id = doc.alloc_id();
    let noz_m_id = doc.alloc_id();
    let int_pipe_id = doc.alloc_id();
    let int_cap_id = doc.alloc_id();

    // 3. 件2：上封头 EHA2000×10 (h=25) + A 口 DN50 + F1/F2 视镜 DN125 + 件4 顶板式吊耳×2
    let head_top_id = doc.alloc_id();
    let noz_a_id = doc.alloc_id();
    let sg_f1_id = doc.alloc_id();
    let sg_f2_id = doc.alloc_id();
    let lug_id = doc.alloc_id();

    let chain = vec![
        MainComponent {
            id: head_bot_id,
            name: "下封头(件2)".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 2000.0,
                thickness_mm: 10.0,
                blank_thickness_mm: 10.0,
                min_formed_thickness_mm: 8.5,
                straight_flange_mm: 25.0,
                flipped: true,
                standard: "GB/T 25198-2023".to_string(),
            },
            visual: PartVisual::rgb(198, 206, 214),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: sup_id,
                    name: "支承式支座B4×4(件1)".to_string(),
                    material: "Q235B/S30408".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::BracketSupport {
                        count: 4,
                        support_height_mm: 612.0,
                        base_width_mm: 260.0,
                        axial_offset_mm: 289.0,
                        start_angle_deg: 0.0,
                        has_repad: true,
                    },
                    visual: PartVisual::rgb(132, 146, 164),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: noz_e_id,
                    name: "E".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 250.0,
                        projection_mm: 1450.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 314.0,
                        angle_deg: 135.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: NozzleFlangeSpec {
                            has_elbow: true,
                            service_purpose: "出料口".to_string(),
                            ..pl_flange.clone()
                        },
                    },
                    visual: PartVisual::rgb(182, 194, 208),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        MainComponent {
            id: shell_id,
            name: "筒体(件3)".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2000.0,
                thickness_mm: 10.0,
                length_mm: 2455.0,
            },
            visual: PartVisual::rgb(188, 198, 208),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: noz_b_id,
                    name: "B".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 50.0,
                        projection_mm: 1160.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 2305.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: pl_flange.clone(),
                    },
                    visual: PartVisual::rgb(174, 190, 206),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: noz_c_id,
                    name: "C".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 200.0,
                        projection_mm: 1210.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 187.0,
                        angle_deg: 270.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: pl_flange.clone(),
                    },
                    visual: PartVisual::rgb(174, 190, 206),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: noz_d_id,
                    name: "D".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 150.0,
                        projection_mm: 1160.0,
                        wall_thickness_mm: 8.0,
                        axial_offset_mm: 187.0,
                        angle_deg: 90.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: pl_flange.clone(),
                    },
                    visual: PartVisual::rgb(174, 190, 206),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: noz_m_id,
                    name: "M".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 500.0,
                        projection_mm: 1310.0,
                        wall_thickness_mm: 10.0,
                        axial_offset_mm: 501.0,
                        angle_deg: 180.0,
                        has_repad: false,
                        pn_mpa: 1.0,
                        is_manhole: true,
                        flange_spec: mh_flange,
                    },
                    visual: PartVisual::rgb(164, 182, 200),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: int_pipe_id,
                    name: "中心立管与顶分配罩(Φ325×8 L=1593 + Φ480×8)".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::CenterStandpipe,
                        axial_offset_mm: 187.0,
                        angle_deg: 0.0,
                        size_mm: 1593.0,
                        thickness_mm: 8.0,
                    },
                    visual: PartVisual::rgb(138, 176, 196),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: int_cap_id,
                    name: "螺旋导流曲线叶片×3(R655~R975 P=1593)".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::HelicalGuideVane,
                        axial_offset_mm: 833.0,
                        angle_deg: 0.0,
                        size_mm: 1593.0,
                        thickness_mm: 8.0,
                    },
                    visual: PartVisual::rgb(106, 168, 206),
                    mfg: MfgStatus::default(),
                },
            ],
        },
        MainComponent {
            id: head_top_id,
            name: "上封头(件2)".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 2000.0,
                thickness_mm: 10.0,
                blank_thickness_mm: 10.0,
                min_formed_thickness_mm: 8.5,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            visual: PartVisual::rgb(198, 206, 214),
            mfg: MfgStatus::default(),
            attachments: vec![
                Attachment {
                    id: noz_a_id,
                    name: "A".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::Nozzle {
                        dn_mm: 50.0,
                        projection_mm: 685.0,
                        wall_thickness_mm: 5.0,
                        axial_offset_mm: 25.0,
                        angle_deg: 0.0,
                        has_repad: false,
                        pn_mpa: 1.6,
                        is_manhole: false,
                        flange_spec: pl_flange,
                    },
                    visual: PartVisual::rgb(174, 190, 206),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: sg_f1_id,
                    name: "F1".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::SightGlass {
                        glass_kind: SightGlassKind::Circular,
                        dn_mm: 125.0,
                        slot_length_mm: 0.0,
                        projection_mm: 1050.0,
                        axial_offset_mm: 260.0,
                        angle_deg: 270.0,
                        pn_mpa: 1.6,
                    },
                    visual: PartVisual::rgb(118, 178, 218),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: sg_f2_id,
                    name: "F2".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::SightGlass {
                        glass_kind: SightGlassKind::Circular,
                        dn_mm: 125.0,
                        slot_length_mm: 0.0,
                        projection_mm: 1050.0,
                        axial_offset_mm: 260.0,
                        angle_deg: 90.0,
                        pn_mpa: 1.6,
                    },
                    visual: PartVisual::rgb(118, 178, 218),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: lug_id,
                    name: "吊耳TPB-2-3.5-10×2(件4)".to_string(),
                    material: "Q235B/S30408".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::LiftingLug {
                        lug_kind: LiftingLugKind::TopPlate,
                        count: 2,
                        rated_load_ton: 3.5,
                        axial_offset_mm: 420.0,
                        start_angle_deg: 90.0,
                        projection_mm: 160.0,
                    },
                    visual: PartVisual::rgb(228, 178, 56),
                    mfg: MfgStatus::default(),
                },
            ],
        },
    ];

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
