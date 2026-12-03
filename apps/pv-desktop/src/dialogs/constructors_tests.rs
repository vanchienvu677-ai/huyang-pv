use super::*;
use pv_model::{
    InternalBaffleKind, JacketKind, LegType, LiftingLugKind, MainComponentKind, MfgStatus,
    NozzleFlangeSpec, PartVisual, SaddleDetailSpec, SafetyReliefKind, SightGlassKind,
    SkirtChairSpec, SphericalHeadKind, StiffeningRingSection, TankRoofKind, TowerInternalKind,
    TubeBundleKind, TubeLayoutPattern,
};

/// 回归测试：MainComponentKind 全部 13 个变体均须映射到专属编辑弹窗，不得错误降级为圆筒体
#[test]
fn from_main_component_covers_all_13_variants_without_cylinder_fallback() {
    let cases: Vec<(&str, MainComponentKind)> = vec![
        (
            "Cylinder",
            MainComponentKind::Cylinder {
                inner_diameter_mm: 1400.0,
                thickness_mm: 14.0,
                length_mm: 2000.0,
            },
        ),
        (
            "EllipticalHead",
            MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1400.0,
                thickness_mm: 14.0,
                blank_thickness_mm: 16.0,
                min_formed_thickness_mm: 13.6,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
        ),
        (
            "Cone",
            MainComponentKind::Cone {
                d1_mm: 1400.0,
                d2_mm: 1000.0,
                thickness_mm: 14.0,
                length_mm: 1000.0,
            },
        ),
        (
            "EquipmentFlange",
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1400.0,
                outer_diameter_mm: 1560.0,
                height_mm: 130.0,
                bolt_count: 36,
                facing: "RF".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            },
        ),
        (
            "Gasket",
            MainComponentKind::Gasket {
                inner_diameter_mm: 1400.0,
                outer_diameter_mm: 1440.0,
                thickness_mm: 4.5,
                radial_expand_mm: 0.0,
            },
        ),
        (
            "Tubesheet",
            MainComponentKind::Tubesheet {
                outer_diameter_mm: 1480.0,
                thickness_mm: 80.0,
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: 420,
            },
        ),
        (
            "SphereShell",
            MainComponentKind::SphereShell {
                inner_diameter_mm: 9200.0,
                thickness_mm: 34.0,
                petal_bands: 5,
            },
        ),
        (
            "FlatCover",
            MainComponentKind::FlatCover {
                outer_diameter_mm: 1400.0,
                thickness_mm: 45.0,
            },
        ),
        (
            "Skirt",
            MainComponentKind::Skirt {
                top_diameter_mm: 1428.0,
                bottom_diameter_mm: 1428.0,
                thickness_mm: 16.0,
                height_mm: 3000.0,
                overlap_bottom_head: true,
                base_ring_od_mm: 1660.0,
                base_ring_thickness_mm: 30.0,
                anchor_bolt_count: 16,
                anchor_bolt_size: "M30".to_string(),
                anchor_bolt_circle_mm: 1560.0,
                chair_spec: SkirtChairSpec::default(),
            },
        ),
        (
            "TankBottom",
            MainComponentKind::TankBottom {
                diameter_mm: 8500.0,
                plate_thickness_mm: 8.0,
                annular_ring_thickness_mm: 10.0,
                slope_ratio: 0.015,
            },
        ),
        (
            "TankRoof",
            MainComponentKind::TankRoof {
                diameter_mm: 8400.0,
                thickness_mm: 6.0,
                roof_kind: TankRoofKind::Dome,
                rise_height_mm: 1100.0,
            },
        ),
        (
            "SphericalDishedHead",
            MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Hemispherical,
                inner_diameter_mm: 1400.0,
                thickness_mm: 10.0,
                crown_radius_mm: 700.0,
                knuckle_radius_mm: 0.0,
                straight_flange_mm: 25.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
        ),
        (
            "ExpansionJoint",
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm: 1400.0,
                thickness_mm: 2.0,
                length_mm: 400.0,
                wave_count: 4,
                wave_height_mm: 60.0,
                wave_pitch_mm: 55.0,
                ply_count: 2,
                standard: "GB/T 16749-2018".to_string(),
            },
        ),
    ];

    assert_eq!(cases.len(), 13);
    for (idx, (label, kind)) in cases.into_iter().enumerate() {
        let id = (idx + 100) as u64;
        let mc = MainComponent {
            id,
            name: label.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind,
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let dlg = ActiveDialog::from_main_component(&mc);
        let matched = match (&dlg, label) {
            (
                ActiveDialog::Cylinder {
                    edit_id: Some(eid), ..
                },
                "Cylinder",
            ) => *eid == id,
            (
                ActiveDialog::EllipticalHead {
                    edit_id: Some(eid), ..
                },
                "EllipticalHead",
            ) => *eid == id,
            (
                ActiveDialog::Cone {
                    edit_id: Some(eid), ..
                },
                "Cone",
            ) => *eid == id,
            (
                ActiveDialog::EquipmentFlange {
                    edit_id: Some(eid), ..
                },
                "EquipmentFlange",
            ) => *eid == id,
            (
                ActiveDialog::Gasket {
                    edit_id: Some(eid), ..
                },
                "Gasket",
            ) => *eid == id,
            (
                ActiveDialog::Tubesheet {
                    edit_id: Some(eid), ..
                },
                "Tubesheet",
            ) => *eid == id,
            (
                ActiveDialog::SphereShell {
                    edit_id: Some(eid), ..
                },
                "SphereShell",
            ) => *eid == id,
            (
                ActiveDialog::FlatCover {
                    edit_id: Some(eid), ..
                },
                "FlatCover",
            ) => *eid == id,
            (
                ActiveDialog::Skirt {
                    edit_id: Some(eid), ..
                },
                "Skirt",
            ) => *eid == id,
            (
                ActiveDialog::TankBottom {
                    edit_id: Some(eid), ..
                },
                "TankBottom",
            ) => *eid == id,
            (
                ActiveDialog::TankRoof {
                    edit_id: Some(eid), ..
                },
                "TankRoof",
            ) => *eid == id,
            (
                ActiveDialog::SphericalDishedHead {
                    edit_id: Some(eid), ..
                },
                "SphericalDishedHead",
            ) => *eid == id,
            (
                ActiveDialog::ExpansionJoint {
                    edit_id: Some(eid), ..
                },
                "ExpansionJoint",
            ) => *eid == id,
            _ => false,
        };
        assert!(matched, "主构件 {label} 未正确回填至对应编辑弹窗: {dlg:?}");
    }
}

/// 回归测试：AttachmentKind 全部 26 个变体均须支持二次编辑且带回 edit_id
#[test]
fn from_attachment_covers_all_26_variants() {
    let cases: Vec<(&str, AttachmentKind)> = vec![
        (
            "Nozzle",
            AttachmentKind::Nozzle {
                dn_mm: 100.0,
                projection_mm: 850.0,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 500.0,
                angle_deg: 0.0,
                has_repad: false,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec::default(),
            },
        ),
        (
            "Saddle",
            AttachmentKind::Saddle {
                axial_offset_mm: 600.0,
                center_height_mm: 1100.0,
                wrap_angle_deg: 120.0,
                width_mm: 300.0,
                spec: SaddleDetailSpec::default(),
            },
        ),
        (
            "SupportLug",
            AttachmentKind::SupportLug {
                axial_offset_mm: 1200.0,
                count: 4,
                start_angle_deg: 45.0,
                slotted_hole: false,
            },
        ),
        (
            "TubeBundle",
            AttachmentKind::TubeBundle {
                bundle_kind: TubeBundleKind::FixedTubesheet,
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm: 25.0,
                tube_wall_thickness_mm: 2.5,
                pitch_mm: 32.0,
                length_mm: 4000.0,
                outer_limit_dia_mm: 1320.0,
                baffle_count: 6,
                baffle_cut_ratio: 0.25,
                tie_rod_count: 6,
                tie_rod_dia_mm: 16.0,
                pass_partition_lanes: 1,
                u_bend_min_radius_mm: 50.0,
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            },
        ),
        (
            "SphereColumns",
            AttachmentKind::SphereColumns {
                count: 8,
                column_od_mm: 480.0,
                drop_height_mm: 5800.0,
            },
        ),
        (
            "StiffeningRing",
            AttachmentKind::StiffeningRing {
                axial_offset_mm: 1000.0,
                height_mm: 80.0,
                thickness_mm: 12.0,
                section: StiffeningRingSection::default(),
            },
        ),
        (
            "Platform",
            AttachmentKind::Platform {
                elevation_mm: 3500.0,
                start_angle_deg: 0.0,
                sweep_angle_deg: 180.0,
                width_mm: 900.0,
                guardrail_height_mm: 1050.0,
                is_horizontal_vessel: false,
            },
        ),
        (
            "Ladder",
            AttachmentKind::Ladder {
                start_elevation_mm: 0.0,
                end_elevation_mm: 4000.0,
                angle_deg: 90.0,
                width_mm: 500.0,
                is_spiral: false,
                has_safety_cage: true,
                has_fall_arrester: false,
                intermediate_platform_elevations_mm: Vec::new(),
                standard_code: String::new(),
            },
        ),
        (
            "PreWeldClip",
            AttachmentKind::PreWeldClip {
                count: 12,
                latitude_deg: 25.0,
                clip_width_mm: 180.0,
                clip_height_mm: 140.0,
                azimuths_deg: Vec::new(),
            },
        ),
        (
            "SupportLeg",
            AttachmentKind::SupportLeg {
                leg_type: LegType::TypeA,
                count: 4,
                leg_height_mm: 1000.0,
                section_size_mm: 100.0,
                axial_offset_mm: 0.0,
                start_angle_deg: 45.0,
                has_repad: true,
            },
        ),
        (
            "LiftingLug",
            AttachmentKind::LiftingLug {
                lug_kind: LiftingLugKind::PlateSide,
                count: 2,
                rated_load_ton: 10.0,
                axial_offset_mm: 1000.0,
                start_angle_deg: 0.0,
                projection_mm: 220.0,
                sling_angle_deg: 0.0,
                device_dn_mm: 0.0,
                head_thk_mm: 16.0,
                pin_shaft_dia_mm: 0.0,
                head_kind_idx: 0,
            },
        ),
        (
            "SightGlass",
            AttachmentKind::SightGlass {
                glass_kind: SightGlassKind::Circular,
                dn_mm: 100.0,
                slot_length_mm: 0.0,
                projection_mm: 850.0,
                axial_offset_mm: 500.0,
                angle_deg: 90.0,
                pn_mpa: 1.6,
                glass_material: String::new(),
                flange_material: String::new(),
            },
        ),
        (
            "TowerInternal",
            AttachmentKind::TowerInternal {
                internal_kind: TowerInternalKind::SieveTray,
                axial_start_mm: 1000.0,
                layer_count: 5,
                tray_spacing_mm: 450.0,
                layer_thickness_mm: 3.0,
                diameter_mm: 1380.0,
                tray_start_no: 1,
                tray_no_step: 1,
                support_ring_width_mm: 0.0,
                support_ring_thickness_mm: 0.0,
                downcomer_thickness_mm: 0.0,
                packing_material: String::new(),
                packing_bulk_density_kg_m3: 0.0,
            },
        ),
        (
            "NameplateAndGround",
            AttachmentKind::NameplateAndGround {
                axial_offset_mm: 800.0,
                angle_deg: 0.0,
                insulation_thickness_mm: 0.0,
                has_ground_lug: true,
            },
        ),
        (
            "LevelGauge",
            AttachmentKind::LevelGauge {
                dn_mm: 20.0,
                center_distance_mm: 1200.0,
                projection_mm: 850.0,
                axial_offset_mm: 400.0,
                angle_deg: 90.0,
                pn_mpa: 1.6,
                is_magnetic: true,
                has_drain_valve: false,
                has_heat_tracing: false,
                has_remote_transmitter: false,
            },
        ),
        (
            "Handhole",
            AttachmentKind::Handhole {
                dn_mm: 150.0,
                projection_mm: 850.0,
                axial_offset_mm: 400.0,
                angle_deg: 0.0,
                pn_mpa: 1.6,
                is_quick_open: true,
            },
        ),
        (
            "InsulationSupportRing",
            AttachmentKind::InsulationSupportRing {
                axial_start_mm: 800.0,
                ring_count: 3,
                ring_spacing_mm: 2500.0,
                ring_width_mm: 60.0,
                ring_thickness_mm: 6.0,
            },
        ),
        (
            "HelicalStrake",
            AttachmentKind::HelicalStrake {
                axial_start_mm: 500.0,
                height_mm: 6000.0,
                pitch_mm: 3000.0,
                starts: 3,
                width_mm: 160.0,
                thickness_mm: 10.0,
                start_angle_deg: 0.0,
            },
        ),
        (
            "InternalBaffleOrPipe",
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm: 500.0,
                angle_deg: 0.0,
                size_mm: 200.0,
                thickness_mm: 8.0,
            },
        ),
        (
            "BracketSupport",
            AttachmentKind::BracketSupport {
                count: 4,
                support_height_mm: 200.0,
                base_width_mm: 220.0,
                axial_offset_mm: 600.0,
                start_angle_deg: 45.0,
                has_repad: true,
            },
        ),
        (
            "SafetyReliefDevice",
            AttachmentKind::SafetyReliefDevice {
                device_kind: SafetyReliefKind::SafetyValve,
                dn_mm: 50.0,
                outlet_dn_mm: 0.0,
                set_pressure_mpa: 1.76,
                projection_mm: 900.0,
                axial_offset_mm: 800.0,
                angle_deg: 0.0,
                axial_datum: AxialDatum::default(),
            },
        ),
        (
            "ExternalJacketOrCoil",
            AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::OverallJacket,
                axial_start_mm: 200.0,
                jacket_length_mm: 1600.0,
                gap_or_pipe_dn_mm: 50.0,
                wall_thickness_mm: 8.0,
                coil_pitch_mm: 120.0,
            },
        ),
        (
            "AgitatorAssembly",
            AttachmentKind::AgitatorAssembly {
                shaft_diameter_mm: 60.0,
                shaft_length_mm: 1800.0,
                impeller_diameter_mm: 700.0,
                impeller_stages: 2,
                motor_power_kw: 7.5,
                axial_mount_mm: 0.0,
            },
        ),
        (
            "BreatherAndArrestor",
            AttachmentKind::BreatherAndArrestor {
                dn_mm: 100.0,
                outlet_dn_mm: 0.0,
                projection_mm: 900.0,
                axial_offset_mm: 800.0,
                angle_deg: 0.0,
                has_flame_arrestor: true,
                axial_datum: AxialDatum::default(),
            },
        ),
        (
            "CathodicAnode",
            AttachmentKind::CathodicAnode {
                count: 6,
                anode_length_mm: 500.0,
                unit_weight_kg: 12.0,
                axial_start_mm: 300.0,
                axial_spacing_mm: 800.0,
            },
        ),
        (
            "DrainAndVentSet",
            AttachmentKind::DrainAndVentSet {
                dn_mm: 50.0,
                outlet_dn_mm: 0.0,
                projection_mm: 850.0,
                axial_offset_mm: 200.0,
                angle_deg: 180.0,
                pn_mpa: 1.6,
                has_siphon_or_elbow: true,
                elbow_drop_height_mm: 0.0,
                has_skirt_sleeve: false,
                axial_datum: AxialDatum::default(),
            },
        ),
    ];

    assert_eq!(cases.len(), 26);
    for (idx, (label, kind)) in cases.into_iter().enumerate() {
        let id = (idx + 200) as u64;
        let att = Attachment {
            id,
            name: label.to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind,
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };
        let dlg = ActiveDialog::from_attachment(&att);
        assert!(
            dlg.is_some(),
            "附属件 {label} 的 from_attachment 返回了 None"
        );
    }
}

/// 构造带单个附加主构件的最小文档（供反建 + 回填往返测试复用）
fn doc_with_main(mc: &MainComponent) -> pv_model::PvDocument {
    let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    doc.assemblies[0].main_chain.push(mc.clone());
    doc
}

/// E7 回归：锥壳直边高度存 0（无直边）再二次编辑不得漂移为默认 25 mm；
/// 侧表缺失时仍回落弹窗默认 25 mm。
#[test]
fn cone_zero_straight_flange_survives_reopen_without_drift() {
    let cone = MainComponent {
        id: 9101,
        name: "锥壳变径段".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 1400.0,
            d2_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 1000.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };

    // 侧表记录显式 0 值（无直边）
    let mut doc = doc_with_main(&cone);
    doc.set_main_extra_meta(
        cone.id,
        &pv_model::MainPartExtraMeta {
            cone_kind: "双折边".to_string(),
            cone_r1_mm: 80.0,
            cone_r2_mm: 120.0,
            cone_h1_mm: Some(0.0),
            cone_h2_mm: Some(0.0),
            ..Default::default()
        },
    );
    let mut dlg = ActiveDialog::from_main_component(&cone);
    dlg.hydrate_from_doc(&doc);
    assert!(
        matches!(
            dlg,
            ActiveDialog::Cone {
                edit_id: Some(_),
                ..
            }
        ),
        "锥壳主构件应反建为锥壳编辑弹窗: {dlg:?}"
    );
    if let ActiveDialog::Cone {
        cone_kind,
        r1_mm,
        r2_mm,
        h1_mm,
        h2_mm,
        ..
    } = &dlg
    {
        assert_eq!(*h1_mm, 0.0, "显式无直边 h1=0 二次打开不得漂移为默认 25");
        assert_eq!(*h2_mm, 0.0, "显式无直边 h2=0 二次打开不得漂移为默认 25");
        assert_eq!(*r1_mm, 80.0);
        assert_eq!(*r2_mm, 120.0);
        assert_eq!(cone_kind, "双折边");
    }

    // 侧表缺失：回落弹窗默认 25 mm（旧行为保持）
    let doc_no_meta = doc_with_main(&cone);
    let mut dlg_default = ActiveDialog::from_main_component(&cone);
    dlg_default.hydrate_from_doc(&doc_no_meta);
    assert!(
        matches!(
            dlg_default,
            ActiveDialog::Cone {
                edit_id: Some(_),
                ..
            }
        ),
        "锥壳主构件应反建为锥壳编辑弹窗: {dlg_default:?}"
    );
    if let ActiveDialog::Cone { h1_mm, h2_mm, .. } = &dlg_default {
        assert_eq!(*h1_mm, 25.0, "侧表缺失时应回落默认直边高 25");
        assert_eq!(*h2_mm, 25.0);
    }
}

/// E5 回归：设备法兰二次编辑须从侧表还原标准型式与配对垫片参数，
/// 不得退化为按几何反推；侧表缺失时仍按几何反推兜底。
#[test]
fn equipment_flange_reopen_restores_stored_type_gasket_and_bolt() {
    // 几何反推结果与侧表持久化型式（乙型平焊 B）不同：
    // 反建还原必须以侧表为准，证明不再走几何反推
    let flange = MainComponent {
        id: 9201,
        name: "设备法兰".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1000.0,
            outer_diameter_mm: 1130.0,
            height_mm: 100.0,
            bolt_count: 36,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
            flipped: false,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let mut doc = doc_with_main(&flange);
    doc.set_main_extra_meta(
        flange.id,
        &pv_model::MainPartExtraMeta {
            flange_type_label: "NB/T 47022 乙型平焊 (B)".to_string(),
            flange_standard: "NB/T 47022-2012".to_string(),
            flange_bcd_mm: 1080.0,
            flange_bolt_spec: "M27".to_string(),
            flange_bolt_dia_mm: Some(27.0),
            flange_gasket_thickness_mm: Some(3.2),
            flange_paired_with_gasket: Some(true),
            flange_ring_thickness_mm: Some(46.0),
            flange_neck_height_h2_mm: Some(38.0),
            flange_straight_height_h1_mm: Some(12.0),
            flange_fillet_r_mm: Some(6.0),
            flange_facing_d_mm: Some(1070.0),
            flange_facing_f1_mm: Some(2.5),
            flange_facing_f2_mm: Some(6.0),
            flange_facing_f3_mm: Some(5.0),
            flange_stud_length_mm: Some(190.0),
            ..Default::default()
        },
    );

    let mut dlg = ActiveDialog::from_main_component(&flange);
    dlg.hydrate_from_doc(&doc);
    assert!(
        matches!(
            dlg,
            ActiveDialog::EquipmentFlange {
                edit_id: Some(_),
                ..
            }
        ),
        "设备法兰主构件应反建为设备法兰编辑弹窗: {dlg:?}"
    );
    if let ActiveDialog::EquipmentFlange {
        flange_type,
        bolt_dia_mm,
        gasket_thickness_mm,
        paired_with_gasket,
        ring_thickness_mm,
        neck_height_h2_mm,
        straight_height_h1_mm,
        fillet_r_mm,
        facing_d_mm,
        facing_f1_mm,
        facing_f2_mm,
        facing_f3_mm,
        stud_length_mm,
        ..
    } = &dlg
    {
        assert_eq!(
            *flange_type,
            VesselFlangeType::TypeBFlatWeld,
            "侧表持久化的乙型平焊不得被几何反推改写"
        );
        assert_eq!(*bolt_dia_mm, 27.0, "螺柱径应取侧表持久值而非标准表回退");
        assert_eq!(
            *gasket_thickness_mm, 3.2,
            "垫片厚应取侧表持久值而非默认 4.5"
        );
        assert!(*paired_with_gasket, "配对垫片标记应从侧表还原");
        assert_eq!(*ring_thickness_mm, 46.0);
        assert_eq!(*neck_height_h2_mm, 38.0);
        assert_eq!(*straight_height_h1_mm, 12.0);
        assert_eq!(*fillet_r_mm, 6.0);
        assert_eq!(*facing_d_mm, 1070.0);
        assert_eq!(*facing_f1_mm, 2.5);
        assert_eq!(*facing_f2_mm, 6.0);
        assert_eq!(*facing_f3_mm, 5.0);
        assert_eq!(*stud_length_mm, 190.0);
    }

    // 侧表缺失：保持既有兜底行为（几何反推 + 标准表螺栓径）
    let doc_no_meta = doc_with_main(&flange);
    let mut dlg_fallback = ActiveDialog::from_main_component(&flange);
    dlg_fallback.hydrate_from_doc(&doc_no_meta);
    assert!(
        matches!(
            dlg_fallback,
            ActiveDialog::EquipmentFlange {
                edit_id: Some(_),
                ..
            }
        ),
        "设备法兰主构件应反建为设备法兰编辑弹窗: {dlg_fallback:?}"
    );
    if let ActiveDialog::EquipmentFlange {
        flange_type,
        bolt_dia_mm,
        paired_with_gasket,
        ..
    } = &dlg_fallback
    {
        let inferred = infer_vessel_flange_type(1.6, 1000.0, 1130.0, 100.0);
        assert_eq!(
            *flange_type, inferred,
            "侧表缺失时按几何反推兜底（与生产同款推断函数一致）"
        );
        assert!(*bolt_dia_mm > 0.0);
        assert!(!*paired_with_gasket, "侧表缺失时配对垫片标记默认未勾选");
    }
}

/// P1① 回归：筒体削边 L1/δ1/L2/δ2 从侧表还原到编辑弹窗；未配置端保持 0
#[test]
fn cylinder_trim_params_restore_from_side_table() {
    let cyl = MainComponent {
        id: 9301,
        name: "筒节".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1200.0,
            thickness_mm: 14.0,
            length_mm: 1800.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let mut doc = doc_with_main(&cyl);
    doc.set_main_extra_meta(
        cyl.id,
        &pv_model::MainPartExtraMeta {
            shell_kind: "卷制筒体".to_string(),
            cyl_trim_start_len_mm: Some(45.0),
            cyl_trim_start_thk_mm: Some(12.0),
            ..Default::default()
        },
    );

    let mut dlg = ActiveDialog::from_main_component(&cyl);
    dlg.hydrate_from_doc(&doc);
    assert!(
        matches!(
            dlg,
            ActiveDialog::Cylinder {
                edit_id: Some(_),
                ..
            }
        ),
        "筒体主构件应反建为筒体编辑弹窗: {dlg:?}"
    );
    if let ActiveDialog::Cylinder {
        shell_kind,
        trim_l1_mm,
        trim_d1_mm,
        trim_l2_mm,
        trim_d2_mm,
        ..
    } = &dlg
    {
        assert_eq!(shell_kind, "卷制筒体");
        assert_eq!(*trim_l1_mm, 45.0, "始端削边长度应从侧表还原");
        assert_eq!(*trim_d1_mm, 12.0, "始端削边厚度应从侧表还原");
        assert_eq!(*trim_l2_mm, 0.0, "未配置末端削边应保持 0");
        assert_eq!(*trim_d2_mm, 0.0, "未配置末端削边应保持 0");
    }

    // 经文档序列化往返后再反建，削边参数仍保持一致
    let json = serde_json::to_string(&doc).ok();
    assert!(json.is_some(), "文档序列化不应失败");
    if let Some(j) = json
        && let Ok(restored) = serde_json::from_str::<pv_model::PvDocument>(&j)
    {
        let mut dlg2 = ActiveDialog::from_main_component(&cyl);
        dlg2.hydrate_from_doc(&restored);
        if let ActiveDialog::Cylinder {
            trim_l1_mm,
            trim_d1_mm,
            trim_l2_mm,
            trim_d2_mm,
            ..
        } = &dlg2
        {
            assert_eq!(*trim_l1_mm, 45.0);
            assert_eq!(*trim_d1_mm, 12.0);
            assert_eq!(*trim_l2_mm, 0.0);
            assert_eq!(*trim_d2_mm, 0.0);
        }
    }
}

/// P1② 回归：锥壳偏心方位角与上下翻转朝向经文档往返后从侧表精确还原
#[test]
fn cone_eccentric_azimuth_and_flip_restore_from_side_table() {
    let cone = MainComponent {
        id: 9302,
        name: "偏心锥壳".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cone {
            d1_mm: 1000.0,
            d2_mm: 1600.0,
            thickness_mm: 14.0,
            length_mm: 900.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let mut doc = doc_with_main(&cone);
    doc.set_main_extra_meta(
        cone.id,
        &pv_model::MainPartExtraMeta {
            cone_kind: "偏心带折边".to_string(),
            cone_r1_mm: 80.0,
            cone_r2_mm: 120.0,
            cone_h1_mm: Some(0.0),
            cone_h2_mm: Some(25.0),
            cone_eccentric_azimuth_deg: Some(180.0),
            cone_flipped: Some(true),
            ..Default::default()
        },
    );

    if let Ok(json) = serde_json::to_string(&doc)
        && let Ok(restored) = serde_json::from_str::<pv_model::PvDocument>(&json)
    {
        let mut dlg = ActiveDialog::from_main_component(&cone);
        dlg.hydrate_from_doc(&restored);
        assert!(matches!(
            dlg,
            ActiveDialog::Cone {
                edit_id: Some(_),
                ..
            }
        ));
        if let ActiveDialog::Cone {
            cone_kind,
            eccentric_azimuth_deg,
            flipped,
            h1_mm,
            h2_mm,
            ..
        } = &dlg
        {
            assert_eq!(cone_kind, "偏心带折边");
            assert_eq!(*eccentric_azimuth_deg, 180.0);
            assert!(*flipped);
            assert_eq!(*h1_mm, 0.0);
            assert_eq!(*h2_mm, 25.0);
        }
    }
}

/// E2 回归：垫片径向扩大 ΔD 已落模型，反建弹窗必须读取模型值而非固定 0
#[test]
fn from_main_component_gasket_reads_persisted_radial_expand() {
    let mc = MainComponent {
        id: 9001,
        name: "垫片1".to_string(),
        material: "金属缠绕垫".to_string(),
        density_kg_m3: 7930.0,
        kind: MainComponentKind::Gasket {
            inner_diameter_mm: 1010.0,
            outer_diameter_mm: 1080.0,
            thickness_mm: 6.0,
            radial_expand_mm: 8.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let dlg = ActiveDialog::from_main_component(&mc);
    assert!(
        matches!(dlg, ActiveDialog::Gasket { .. }),
        "垫片构件应回填至垫片弹窗，实际为: {dlg:?}"
    );
    let ActiveDialog::Gasket {
        edit_id,
        inner_diameter_mm,
        outer_diameter_mm,
        thickness_mm,
        radial_expand_mm,
        ..
    } = dlg
    else {
        return;
    };
    assert_eq!(edit_id, Some(9001));
    assert!(
        (radial_expand_mm - 8.0).abs() < 1e-9,
        "反建应读取模型 ΔD 值"
    );
    assert!((inner_diameter_mm - 1010.0).abs() < 1e-9);
    assert!((outer_diameter_mm - 1080.0).abs() < 1e-9);
    assert!((thickness_mm - 6.0).abs() < 1e-9);
}

// ===== CustomPart 反建与更新字段级回归（5 种几何来源） =====

/// 构造 CustomPart 附属件
fn custom_part_attachment(id: u64, shape: pv_model::CustomPartShape) -> Attachment {
    Attachment {
        id,
        name: "非标件".to_string(),
        material: "304".to_string(),
        density_kg_m3: 7930.0,
        kind: AttachmentKind::CustomPart {
            part_no: "STD-CUSTOM-01".to_string(),
            shape,
            axial_offset_mm: 1200.0,
            angle_deg: 135.0,
            radial_offset_mm: 750.0,
            rot_deg: [10.0, 20.0, 30.0],
            override_weight_kg: Some(42.0),
            is_purchased: true,
            remark: "现场非标件".to_string(),
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
    }
}

/// 断言反建弹窗的非几何字段与模型一致
fn assert_custom_part_common_fields(dlg: &ActiveDialog, id: u64) {
    assert!(
        matches!(dlg, ActiveDialog::CustomPart { .. }),
        "CustomPart 附属件应回填至自定义部件弹窗: {dlg:?}"
    );
    let ActiveDialog::CustomPart {
        edit_id,
        part_no,
        axial_offset_mm,
        angle_deg,
        radial_offset_mm,
        rot_deg,
        use_override_weight,
        override_weight_kg,
        is_purchased,
        remark,
        ..
    } = dlg
    else {
        return;
    };
    assert_eq!(*edit_id, Some(id));
    assert_eq!(part_no, "STD-CUSTOM-01");
    assert!((axial_offset_mm - 1200.0).abs() < 1e-9);
    assert!((angle_deg - 135.0).abs() < 1e-9);
    assert!((radial_offset_mm - 750.0).abs() < 1e-9);
    assert_eq!(*rot_deg, [10.0, 20.0, 30.0]);
    assert!(*use_override_weight);
    assert!((override_weight_kg - 42.0).abs() < 1e-9);
    assert!(*is_purchased);
    assert_eq!(remark, "现场非标件");
}

/// 反建路径（模型 → 弹窗）：长方体
#[test]
fn from_attachment_custom_part_box_maps_fields() {
    let att = custom_part_attachment(
        7001,
        pv_model::CustomPartShape::Box {
            length_mm: 320.0,
            width_mm: 210.0,
            height_mm: 180.0,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7001);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 0);
    assert!((length_mm - 320.0).abs() < 1e-9);
    assert!((width_mm - 210.0).abs() < 1e-9);
    assert!((height_mm - 180.0).abs() < 1e-9);
    assert!(
        imported_brep.is_none(),
        "非 ImportedBrep 来源不应携带保真快照"
    );
}

/// 反建路径（模型 → 弹窗）：圆柱/圆管
#[test]
fn from_attachment_custom_part_cylinder_maps_fields() {
    let att = custom_part_attachment(
        7002,
        pv_model::CustomPartShape::Cylinder {
            od_mm: 273.0,
            id_mm: 220.0,
            length_mm: 480.0,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7002);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        od_mm,
        id_mm,
        length_mm,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 1);
    assert!((od_mm - 273.0).abs() < 1e-9);
    assert!((id_mm - 220.0).abs() < 1e-9);
    assert!((length_mm - 480.0).abs() < 1e-9);
}

/// 反建路径（模型 → 弹窗）：2D 回转截面，profile_text 必须可经解析器还原回原点列
#[test]
fn from_attachment_custom_part_revolved_profile_maps_fields() {
    let profile: Vec<[f64; 2]> = vec![[60.0, 0.0], [110.0, 40.0], [90.0, 140.0], [60.0, 180.0]];
    let att = custom_part_attachment(
        7003,
        pv_model::CustomPartShape::RevolvedProfile {
            profile_rz_mm: profile.clone(),
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7003);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        profile_text,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 2);
    let reparsed = pv_model::CustomPartShape::parse_revolved_profile_text(profile_text);
    assert_eq!(reparsed, profile, "轮廓文本应可还原回原点列");
}

/// 反建路径（模型 → 弹窗）：外部网格（mesh_path 与 scale 逐一映射）
#[test]
fn from_attachment_custom_part_external_mesh_maps_fields() {
    let att = custom_part_attachment(
        7004,
        pv_model::CustomPartShape::ExternalMesh {
            mesh_path: "/tmp/silencer.stl".to_string(),
            scale: 1.25,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7004);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 3);
    assert_eq!(mesh_path, "/tmp/silencer.stl");
    assert!((mesh_scale - 1.25).abs() < 1e-9);
    assert!(imported_brep.is_none());
}

/// 反建路径（模型 → 弹窗）：ImportedBrep 保真——整份 B-Rep 记录（含特征历史）快照到弹窗
#[test]
fn from_attachment_custom_part_imported_brep_keeps_full_fidelity() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/nozzle_assy.step".to_string(),
        brep_record_json: "{\"nodes\": [1, 2, 3]}".to_string(),
        scale: 2.0,
        features: vec![pv_model::CustomPartFeature::CylindricalCut {
            origin_mm: [0.0, 0.0, -40.0],
            radius_mm: 18.0,
            height_mm: 320.0,
        }],
    };
    let att = custom_part_attachment(7005, shape.clone());
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7005);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 3);
    assert_eq!(
        mesh_path, "/tmp/nozzle_assy.step",
        "mesh_path 应携带 B-Rep 源文件"
    );
    assert!((mesh_scale - 2.0).abs() < 1e-9);
    assert!(imported_brep.is_some(), "ImportedBrep 来源必须携带保真快照");
    let Some(snapshot) = imported_brep else {
        return;
    };
    assert_eq!(
        snapshot, &shape,
        "快照必须整份保真（含 brep_record_json 与特征历史）"
    );
}

/// 更新路径（弹窗 → 模型）：提交重建与模型反建构成往返，ImportedBrep 特征历史保真
#[test]
fn custom_part_update_round_trip_preserves_brep_features() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/pipe_cap.step".to_string(),
        brep_record_json: "{\"nodes\": [9]}".to_string(),
        scale: 1.5,
        features: Vec::new(),
    };
    let att = custom_part_attachment(7006, shape.clone());
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        od_mm,
        id_mm,
        profile_text,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    // 模拟提交：勾选圆柱切除特征后重建
    let rebuilt = attachments_special::custom_part_shape_from_dialog_fields(
        *shape_mode,
        *length_mm,
        *width_mm,
        *height_mm,
        *od_mm,
        *id_mm,
        profile_text,
        mesh_path,
        *mesh_scale,
        imported_brep.as_ref(),
        true,
        [0.0, 0.0, -20.0],
        15.0,
        280.0,
    );
    let pv_model::CustomPartShape::ImportedBrep {
        source_file,
        brep_record_json,
        scale,
        features,
    } = &rebuilt
    else {
        unreachable!("ImportedBrep 弹窗提交应重建 ImportedBrep，实际为: {rebuilt:?}");
    };
    assert_eq!(source_file, "/tmp/pipe_cap.step");
    assert_eq!(brep_record_json, "{\"nodes\": [9]}");
    assert!((scale - 1.5).abs() < 1e-9, "提交时应同步弹窗缩放值");
    assert_eq!(
        features,
        &vec![pv_model::CustomPartFeature::CylindricalCut {
            origin_mm: [0.0, 0.0, -20.0],
            radius_mm: 15.0,
            height_mm: 280.0,
        }],
        "提交应把圆柱切除特征追加进特征历史"
    );
    // 反建 → 提交 → 反建：特征历史不丢
    let rebuilt_att = custom_part_attachment(7006, rebuilt);
    let dlg2 = ActiveDialog::from_attachment(&rebuilt_att);
    assert!(dlg2.is_some(), "from_attachment 不应返回 None");
    let Some(dlg2) = dlg2 else {
        return;
    };
    assert!(
        matches!(&dlg2, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart { imported_brep, .. } = &dlg2 else {
        return;
    };
    assert!(
        imported_brep.is_some(),
        "二次反建应继续携带 ImportedBrep 快照"
    );
    let Some(snapshot) = imported_brep else {
        return;
    };
    assert!(
        matches!(snapshot, pv_model::CustomPartShape::ImportedBrep { .. }),
        "快照应为 ImportedBrep"
    );
    let pv_model::CustomPartShape::ImportedBrep { features, .. } = snapshot else {
        return;
    };
    assert_eq!(features.len(), 1, "特征历史应保真");
}

/// 更新路径（弹窗 → 模型）：ImportedBrep 源文件被改动时退化为 ExternalMesh，不污染旧 B-Rep 记录
#[test]
fn custom_part_update_rebuilds_external_mesh_when_source_changed() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/old.step".to_string(),
        brep_record_json: "{}".to_string(),
        scale: 1.0,
        features: Vec::new(),
    };
    let att = custom_part_attachment(7007, shape);
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        od_mm,
        id_mm,
        profile_text,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    let rebuilt = attachments_special::custom_part_shape_from_dialog_fields(
        *shape_mode,
        *length_mm,
        *width_mm,
        *height_mm,
        *od_mm,
        *id_mm,
        profile_text,
        "/tmp/new.obj",
        *mesh_scale,
        imported_brep.as_ref(),
        false,
        [0.0, 0.0, 0.0],
        10.0,
        100.0,
    );
    assert_eq!(
        rebuilt,
        pv_model::CustomPartShape::ExternalMesh {
            mesh_path: "/tmp/new.obj".to_string(),
            scale: 1.0,
        },
        "源文件路径不一致时应退化为外部网格"
    );
}

/// 票4 X2：批量管口预置行全部为显式值——不得被预检标注误判为默认/推断
#[test]
fn batch_nozzles_preset_rows_carry_no_default_or_inferred_flags() -> Result<(), &'static str> {
    let doc = pv_model::presets::empty_document(0);
    let dlg = ActiveDialog::new_nozzle_workbench(&doc, 1600.0, 0);
    let ActiveDialog::NozzleWorkbench { new_rows, .. } = &dlg else {
        return Err("new_nozzle_workbench 应构造 NozzleWorkbench 弹窗");
    };
    assert!(!new_rows.is_empty());
    for r in new_rows {
        let a = &r.annotations;
        assert!(!a.projection_mm_is_default, "预置行外伸应为显式值");
        assert!(!a.wall_thickness_mm_is_inferred, "预置行壁厚应为显式值");
        assert!(!a.axial_offset_mm_is_default);
        assert!(!a.angle_deg_is_default);
        assert!(!a.pn_mpa_is_default);
        assert!(!a.material_is_default);
        assert!(!a.manhole_is_inferred);
        assert!(!a.repad_forced_by_manhole);
    }
    Ok(())
}

/// 回归测试：筒体与锥壳弹窗关闭/提交清理 `clear_dialog_sheet_preview` 不得在
/// `ctx.data_mut` 闭包内重入 `ctx.data_mut` 锁导致主线程死锁
#[test]
fn closing_cylinder_and_cone_dialogs_never_deadlock_ctx_data_lock() -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::spawn(move || {
        let mut app = PvStudioApp::new_for_test();
        let ctx = Context::default();
        for (label, dlg) in [
            ("cylinder", ActiveDialog::new_cylinder(1600.0)),
            ("cone", ActiveDialog::new_cone(1600.0)),
        ] {
            app.dialogs.active_dialog = Some(dlg);
            let mut out_open = ctx.run_ui(egui::RawInput::default(), |ui| {
                show_active_dialog(&mut app, ui.ctx(), false);
            });
            out_open.textures_delta.clear();
            let mut out_close = ctx.run_ui(egui::RawInput::default(), |ui| {
                show_active_dialog(&mut app, ui.ctx(), true);
            });
            out_close.textures_delta.clear();
            if app.dialogs.active_dialog.is_some() {
                let _ = tx.send(Err(format!("{label} 弹窗按 Esc 后未能正常关闭")));
                return;
            }
        }
        let _ = tx.send(Ok(()));
    });
    rx.recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("弹窗关闭帧发生超时（疑似 ctx.data_mut 同线程重入死锁）: {e}"))?
}
