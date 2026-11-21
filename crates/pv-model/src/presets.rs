//! 内置高保真示例设备模板（1:1 复刻 GHPV V2.1 & GHPV View 经典设备）

use crate::{
    AssemblyPoint, Attachment, AttachmentKind, LiningKind, LiningSpec, MainComponent,
    MainComponentKind, MfgStage, MfgStatus, Orientation, PartVisual, ProjectMeta, PvDocument,
    ReviewNote, WorkMode,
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
            company_name: "上海高惠 / 湖阳工业联合基准模型".to_string(),
            design_code: "GB/T 150 / GB/T 151".to_string(),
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
                    tube_od_mm: 25.0,
                    pitch_mm: 44.0,
                    length_mm: 5400.0,
                    outer_limit_dia_mm: 1180.0,
                    baffle_count: 8,
                    axial_start_mm: -20.0,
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
            client: "湖阳工业化工项目".to_string(),
            company_name: "湖阳工业".to_string(),
            design_code: "GB/T 150 / HG/T 20592".to_string(),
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
                standard: "GB/T 25198-2023".to_string(),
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
                standard: "GB/T 25198-2023".to_string(),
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
            company_name: "湖阳工业".to_string(),
            design_code: "GB/T 12337-2026".to_string(),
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
                    },
                    visual: PartVisual::rgb(186, 78, 178),
                    mfg: MfgStatus::default(),
                },
            ],
        }],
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
        main_chain: Vec::new(),
    });
    doc
}
