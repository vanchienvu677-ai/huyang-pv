//! 立卧式压力容器与塔器典型工程预置模板（V-1101 钢衬四氟、Y-101 喷淋塔、10m³ 压料罐）

use crate::{
    AssemblyPoint, Attachment, AttachmentKind, AxialDatum, GROUND_LUG_BOLT_SPEC,
    GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM, GROUND_LUG_PLATE_THICKNESS_MM,
    GROUND_LUG_PLATE_WIDTH_MM, LiftingLugKind, LiningKind, LiningSpec, MainComponent,
    MainComponentKind, MfgStage, MfgStatus, NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
    NAMEPLATE_BRACKET_PLATE_WIDTH_MM, Orientation, PartVisual, ProjectMeta, PvDocument, ReviewNote,
    WorkMode,
};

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
            design_code:
                "GB/T 150.1~150.4-2024 《压力容器》 / HG/T 20592-2009 《钢制管法兰（PN系列）》"
                    .to_string(),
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
            ..ProjectMeta::default()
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
        standard_snapshot: None,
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
            ..ProjectMeta::default()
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
        standard_snapshot: None,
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
                        sling_angle_deg: 0.0,
                        device_dn_mm: 0.0,
                        head_thk_mm: 16.0,
                        pin_shaft_dia_mm: 0.0,
                        head_kind_idx: 0,
                    },
                    visual: PartVisual::rgb(228, 148, 52),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "铭牌支架(件5a)".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::NameplateBracket {
                        axial_offset_mm: 1450.0,
                        angle_deg: 15.0,
                        insulation_thickness_mm: 60.0,
                        plate_width_mm: NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
                        plate_height_mm: NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
                        // 0 = 按保温厚度 + 40 焊脚余量自动推导（三端统一真值）
                        standoff_mm: 0.0,
                        axial_datum: Default::default(),
                    },
                    visual: PartVisual::rgb(224, 206, 78),
                    mfg: MfgStatus::default(),
                },
                Attachment {
                    id: doc.alloc_id(),
                    name: "静电接地板(件5b)".to_string(),
                    material: "S30408".to_string(),
                    density_kg_m3: 7930.0,
                    kind: AttachmentKind::GroundLug {
                        axial_offset_mm: 1230.0,
                        angle_deg: 105.0,
                        count: 2,
                        effective_length_mm: GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM,
                        plate_width_mm: GROUND_LUG_PLATE_WIDTH_MM,
                        plate_thickness_mm: GROUND_LUG_PLATE_THICKNESS_MM,
                        bolt_spec: GROUND_LUG_BOLT_SPEC.to_string(),
                        insulation_thickness_mm: 60.0,
                        axial_datum: Default::default(),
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
                    outlet_dn_mm: 0.0,
                    projection_mm: 1620.0,
                    axial_offset_mm: 0.0,
                    angle_deg: 0.0,
                    pn_mpa: 1.6,
                    has_siphon_or_elbow: true,
                    elbow_drop_height_mm: 0.0,
                    has_skirt_sleeve: true,
                    axial_datum: AxialDatum::default(),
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
                        has_fall_arrester: false,
                        intermediate_platform_elevations_mm: Vec::new(),
                        standard_code: String::new(),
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
                        has_fall_arrester: false,
                        intermediate_platform_elevations_mm: Vec::new(),
                        standard_code: String::new(),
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
                        sling_angle_deg: 0.0,
                        device_dn_mm: 0.0,
                        head_thk_mm: 16.0,
                        pin_shaft_dia_mm: 0.0,
                        head_kind_idx: 0,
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
    use crate::{InternalBaffleKind, MaterialPreset, NozzleFlangeSpec, SightGlassKind};

    let mut extra = std::collections::BTreeMap::new();
    extra.insert("公称容积".to_string(), "VN=10m³".to_string());
    extra.insert("工作压力(MPa)".to_string(), "1.0".to_string());
    extra.insert("工作温度(℃)".to_string(), "16~25".to_string());
    extra.insert("最低设计金属温度(℃)".to_string(), "-12.1".to_string());
    extra.insert(
        "水压试验压力(立置/卧置)".to_string(),
        "1.50 MPa / 1.53 MPa".to_string(),
    );
    extra.insert(
        "无损检测".to_string(),
        "A/B类 20% RT-III，C/D/E类 100% PT-I".to_string(),
    );
    extra.insert(
        "表面处理".to_string(),
        "不锈钢酸洗钝化；碳钢除锈涂底漆面漆各两遍".to_string(),
    );
    extra.insert(
        "图纸净重/充水重(kg)".to_string(),
        "2859 / 12859".to_string(),
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: "压送桶_VN10m3.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: "YDT-10".to_string(),
            equipment_name: "压送桶 VN=10m³".to_string(),
            client: String::new(),
            company_name: String::new(),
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
            ..ProjectMeta::default()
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
        standard_snapshot: None,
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
                        glass_material: "钢化硼硅玻璃".to_string(),
                        flange_material: String::new(),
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
                        glass_material: "钢化硼硅玻璃".to_string(),
                        flange_material: String::new(),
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
                        sling_angle_deg: 0.0,
                        device_dn_mm: 0.0,
                        head_thk_mm: 16.0,
                        pin_shaft_dia_mm: 0.0,
                        head_kind_idx: 0,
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
