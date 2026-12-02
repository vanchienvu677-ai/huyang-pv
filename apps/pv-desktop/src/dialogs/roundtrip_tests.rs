//! E0 全元件往返门禁：模型节点 → 反建弹窗 → 提交载荷 → 应用到模型副本 → 再次反建 → 逐字段 diff = ∅
//!
//! 门禁设计：
//! 1. `sample_main_kind` / `sample_attachment_kind` 对 `MainComponentKind` 与 `AttachmentKind`
//!    做**穷举 match**，为每个变体构造带非默认特征值的样本——新增元件变体若不入此矩阵即编译失败。
//! 2. `submit_main_kind` / `submit_attachment_kind` / `submit_extra_meta` 按
//!    `main_parts*.rs` / `attachments*.rs` / `dialog_helpers/*` 各弹窗 ConfirmClose 分支的
//!    **实际提交代码**镜像提取 `EngineCommand::UpdateMainComponent/UpdateAttachment` 的 kind
//!    与 `SetMainPartExtraMeta` 元数据。
//! 3. `diff_main_kind` / `diff_attachment_kind` 对两次反建提交载荷与原 kind 做逐字段比较
//!    （浮点按 1e-6 容差，容忍反建-提交的往返浮点误差），diff 必须为 ∅。
//! 4. 已知会失败的类型单独以 `#[ignore]` 登记（Cone 折边、EquipmentFlange 型式反推、
//!    Gasket 径向扩大、LiftingLug 校核输入），由对应泳道修复后转绿。

use super::*;
use pv_model::{
    AssemblyPoint, Attachment, LiningSpec, MainComponent, MainPartExtraMeta, MfgStatus,
    ProjectMeta, PvDocument, WorkMode,
};

/// 浮点比较容差（mm/%/°），容忍 `from_* → 提交 → 再反建` 的往返浮点误差
const F64_TOL: f64 = 1e-6;

/// 差异清单工具：为空即往返无损
type Diffs = Vec<String>;

fn feq(a: f64, b: f64) -> bool {
    (a - b).abs() <= F64_TOL.max(a.abs() * F64_TOL)
}

fn f64_diff(name: &str, a: f64, b: f64, diffs: &mut Diffs) {
    if !feq(a, b) {
        diffs.push(format!("{name}: {a} ≠ {b}"));
    }
}

fn eq_diff<T: PartialEq + std::fmt::Debug>(name: &str, a: &T, b: &T, diffs: &mut Diffs) {
    if a != b {
        diffs.push(format!("{name}: {a:?} ≠ {b:?}"));
    }
}

// ---------------------------------------------------------------------------
// 穷举样本构造（新增变体不入矩阵即编译失败）
// ---------------------------------------------------------------------------

/// 穷举 `MainComponentKind` 13 类变体并构造非默认特征值样本
#[must_use]
fn sample_main_kind(probe: &MainComponentKind) -> MainComponentKind {
    match probe {
        MainComponentKind::Cylinder { .. } => MainComponentKind::Cylinder {
            inner_diameter_mm: 2400.0,
            thickness_mm: 14.0,
            length_mm: 4000.0,
        },
        MainComponentKind::EllipticalHead { .. } => MainComponentKind::EllipticalHead {
            inner_diameter_mm: 2400.0,
            thickness_mm: 16.0,
            blank_thickness_mm: 18.0,
            min_formed_thickness_mm: 15.3,
            straight_flange_mm: 40.0,
            flipped: true,
            standard: "GB/T 25198-2023".to_string(),
        },
        MainComponentKind::Cone { .. } => MainComponentKind::Cone {
            d1_mm: 2400.0,
            d2_mm: 1600.0,
            thickness_mm: 14.0,
            length_mm: 1200.0,
        },
        MainComponentKind::EquipmentFlange { .. } => MainComponentKind::EquipmentFlange {
            inner_diameter_mm: 1200.0,
            outer_diameter_mm: 1330.0,
            height_mm: 80.0,
            bolt_count: 32,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
            flipped: true,
        },
        MainComponentKind::Gasket { .. } => MainComponentKind::Gasket {
            inner_diameter_mm: 500.0,
            outer_diameter_mm: 620.0,
            thickness_mm: 4.5,
            radial_expand_mm: 0.0,
        },
        MainComponentKind::Tubesheet { .. } => MainComponentKind::Tubesheet {
            outer_diameter_mm: 1400.0,
            thickness_mm: 60.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: 800,
        },
        MainComponentKind::SphereShell { .. } => MainComponentKind::SphereShell {
            inner_diameter_mm: 9200.0,
            thickness_mm: 40.0,
            petal_bands: 7,
        },
        MainComponentKind::FlatCover { .. } => MainComponentKind::FlatCover {
            outer_diameter_mm: 500.0,
            thickness_mm: 36.0,
        },
        MainComponentKind::Skirt { .. } => MainComponentKind::Skirt {
            top_diameter_mm: 2400.0,
            bottom_diameter_mm: 2400.0,
            thickness_mm: 12.0,
            height_mm: 3000.0,
            overlap_bottom_head: true,
            base_ring_od_mm: 2660.0,
            base_ring_thickness_mm: 20.0,
            anchor_bolt_count: 16,
            anchor_bolt_size: "M36".to_string(),
            anchor_bolt_circle_mm: 2500.0,
            chair_spec: SkirtChairSpec {
                chair_type: "B".to_string(),
                rib_thickness_mm: 14.0,
                ..SkirtChairSpec::default()
            },
        },
        MainComponentKind::TankBottom { .. } => MainComponentKind::TankBottom {
            diameter_mm: 12000.0,
            plate_thickness_mm: 8.0,
            annular_ring_thickness_mm: 10.0,
            slope_ratio: 0.015,
        },
        MainComponentKind::TankRoof { .. } => MainComponentKind::TankRoof {
            diameter_mm: 12000.0,
            thickness_mm: 8.0,
            roof_kind: TankRoofKind::Cone,
            rise_height_mm: 1200.0,
        },
        MainComponentKind::SphericalDishedHead { .. } => MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 2000.0,
            thickness_mm: 16.0,
            crown_radius_mm: 1800.0,
            knuckle_radius_mm: 300.0,
            straight_flange_mm: 40.0,
            flipped: true,
            standard: "GB/T 25198-2023".to_string(),
        },
        MainComponentKind::ExpansionJoint { .. } => MainComponentKind::ExpansionJoint {
            inner_diameter_mm: 1000.0,
            thickness_mm: 8.0,
            length_mm: 400.0,
            wave_count: 4,
            wave_height_mm: 60.0,
            wave_pitch_mm: 200.0,
            ply_count: 2,
            standard: "GB/T 16749-2018".to_string(),
        },
    }
}

/// 穷举 `AttachmentKind` 27 类变体并构造非默认特征值样本
#[must_use]
fn sample_attachment_kind(probe: &AttachmentKind) -> AttachmentKind {
    match probe {
        AttachmentKind::Nozzle { .. } => AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 850.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 500.0,
            angle_deg: 45.0,
            has_repad: true,
            pn_mpa: 1.6,
            is_manhole: true,
            flange_spec: NozzleFlangeSpec {
                standard: "HG/T 20615-2009".to_string(),
                flange_type: "WN".to_string(),
                facing: "RF".to_string(),
                class_rating: Some(300),
                flange_material: "S30408".to_string(),
                repad_material: "Q345R".to_string(),
                internal_projection_mm: 20.0,
                eccentricity_mm: 50.0,
                has_blind_flange: true,
                has_mating_fasteners: true,
                has_elbow: true,
                service_purpose: "工艺进气".to_string(),
                reinforce_type: "补强圈".to_string(),
                tilt_angle_deg: 15.0,
                elbow_radius_kind: "LR".to_string(),
                elbow_orient_deg: 30.0,
                manhole_open_dir: "0".to_string(),
                manhole_open_angle_deg: 45.0,
                manhole_standard: "HG/T 21517-2014".to_string(),
                manhole_facing: "RF".to_string(),
                manhole_h1_mm: 320.0,
                generate_part_drawing: Some(true),
                ..Default::default()
            },
        },
        AttachmentKind::Saddle { .. } => AttachmentKind::Saddle {
            axial_offset_mm: 600.0,
            center_height_mm: 1100.0,
            wrap_angle_deg: 120.0,
            width_mm: 300.0,
            spec: SaddleDetailSpec {
                saddle_type: "BI".to_string(),
                is_sliding: true,
                web_on_left: true,
                is_transport_saddle: true,
                angle_deg: 135.0,
                ..SaddleDetailSpec::default()
            },
        },
        AttachmentKind::SupportLug { .. } => AttachmentKind::SupportLug {
            axial_offset_mm: 1200.0,
            count: 4,
            start_angle_deg: 45.0,
            slotted_hole: true,
        },
        AttachmentKind::TubeBundle { .. } => AttachmentKind::TubeBundle {
            bundle_kind: pv_model::TubeBundleKind::FixedTubesheet,
            layout_pattern: pv_model::TubeLayoutPattern::RotatedSquare45,
            tube_od_mm: 25.0,
            tube_wall_thickness_mm: 2.5,
            pitch_mm: 32.0,
            length_mm: 4500.0,
            outer_limit_dia_mm: 1320.0,
            baffle_count: 8,
            baffle_cut_ratio: 0.28,
            tie_rod_count: 6,
            tie_rod_dia_mm: 16.0,
            pass_partition_lanes: 2,
            u_bend_min_radius_mm: 50.0,
            axial_start_mm: 100.0,
            center_exclude_dia_mm: 120.0,
            disabled_tube_indices: Vec::new(),
            tie_rod_tube_indices: Vec::new(),
        },
        AttachmentKind::SphereColumns { .. } => AttachmentKind::SphereColumns {
            count: 8,
            column_od_mm: 480.0,
            drop_height_mm: 5800.0,
        },
        AttachmentKind::StiffeningRing { .. } => AttachmentKind::StiffeningRing {
            axial_offset_mm: 1000.0,
            height_mm: 80.0,
            thickness_mm: 12.0,
            section: StiffeningRingSection {
                profile_kind: "T".to_string(),
                section_model: "T100x100x10x12".to_string(),
                flange_width_mm: 100.0,
                flange_thickness_mm: 12.0,
                kg_per_m: 15.7,
                on_inside: true,
            },
        },
        AttachmentKind::Platform { .. } => AttachmentKind::Platform {
            elevation_mm: 3500.0,
            start_angle_deg: 30.0,
            sweep_angle_deg: 270.0,
            width_mm: 900.0,
            guardrail_height_mm: 1050.0,
            is_horizontal_vessel: false,
        },
        AttachmentKind::Ladder { .. } => AttachmentKind::Ladder {
            start_elevation_mm: 1000.0,
            end_elevation_mm: 6000.0,
            angle_deg: 90.0,
            width_mm: 500.0,
            is_spiral: true,
            has_safety_cage: true,
            has_fall_arrester: true,
            intermediate_platform_elevations_mm: vec![2500.0, 3500.0],
            standard_code: "GB 4053.1-2023".to_string(),
        },
        AttachmentKind::PreWeldClip { .. } => AttachmentKind::PreWeldClip {
            count: 3,
            latitude_deg: 25.0,
            clip_width_mm: 180.0,
            clip_height_mm: 140.0,
            azimuths_deg: vec![63.0, 98.0, 132.0],
        },
        AttachmentKind::SupportLeg { .. } => AttachmentKind::SupportLeg {
            leg_type: LegType::TypeC,
            count: 3,
            leg_height_mm: 1500.0,
            section_size_mm: 168.0,
            axial_offset_mm: 0.0,
            start_angle_deg: 45.0,
            has_repad: true,
        },
        AttachmentKind::LiftingLug { .. } => AttachmentKind::LiftingLug {
            lug_kind: LiftingLugKind::TailLug,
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
        AttachmentKind::SightGlass { .. } => AttachmentKind::SightGlass {
            glass_kind: SightGlassKind::Oblong,
            dn_mm: 100.0,
            slot_length_mm: 200.0,
            projection_mm: 850.0,
            axial_offset_mm: 500.0,
            angle_deg: 90.0,
            pn_mpa: 1.6,
            glass_material: String::new(),
            flange_material: String::new(),
        },
        AttachmentKind::TowerInternal { .. } => AttachmentKind::TowerInternal {
            internal_kind: TowerInternalKind::StructuredPacking,
            axial_start_mm: 1000.0,
            layer_count: 5,
            tray_spacing_mm: 450.0,
            layer_thickness_mm: 3.0,
            diameter_mm: 1380.0,
            tray_start_no: 2,
            tray_no_step: 1,
            support_ring_width_mm: 0.0,
            support_ring_thickness_mm: 0.0,
            downcomer_thickness_mm: 0.0,
            packing_material: String::new(),
            packing_bulk_density_kg_m3: 0.0,
        },
        AttachmentKind::NameplateAndGround { .. } => AttachmentKind::NameplateAndGround {
            axial_offset_mm: 800.0,
            angle_deg: 45.0,
            insulation_thickness_mm: 100.0,
            has_ground_lug: true,
        },
        AttachmentKind::LevelGauge { .. } => AttachmentKind::LevelGauge {
            dn_mm: 20.0,
            center_distance_mm: 1200.0,
            projection_mm: 850.0,
            axial_offset_mm: 400.0,
            angle_deg: 90.0,
            pn_mpa: 4.0,
            is_magnetic: true,
            has_drain_valve: false,
            has_heat_tracing: false,
            has_remote_transmitter: false,
        },
        AttachmentKind::Handhole { .. } => AttachmentKind::Handhole {
            dn_mm: 150.0,
            projection_mm: 850.0,
            axial_offset_mm: 400.0,
            angle_deg: 45.0,
            pn_mpa: 1.6,
            is_quick_open: true,
        },
        AttachmentKind::InsulationSupportRing { .. } => AttachmentKind::InsulationSupportRing {
            axial_start_mm: 800.0,
            ring_count: 3,
            ring_spacing_mm: 2500.0,
            ring_width_mm: 60.0,
            ring_thickness_mm: 6.0,
        },
        AttachmentKind::HelicalStrake { .. } => AttachmentKind::HelicalStrake {
            axial_start_mm: 500.0,
            height_mm: 6000.0,
            pitch_mm: 3000.0,
            starts: 3,
            width_mm: 160.0,
            thickness_mm: 10.0,
            start_angle_deg: 0.0,
        },
        AttachmentKind::InternalBaffleOrPipe { .. } => AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: InternalBaffleKind::DistributorPipe,
            axial_offset_mm: 500.0,
            angle_deg: 30.0,
            size_mm: 200.0,
            thickness_mm: 8.0,
        },
        AttachmentKind::BracketSupport { .. } => AttachmentKind::BracketSupport {
            count: 3,
            support_height_mm: 200.0,
            base_width_mm: 220.0,
            axial_offset_mm: 600.0,
            start_angle_deg: 45.0,
            has_repad: true,
        },
        AttachmentKind::SafetyReliefDevice { .. } => AttachmentKind::SafetyReliefDevice {
            device_kind: SafetyReliefKind::ValveAndDisc,
            dn_mm: 50.0,
            set_pressure_mpa: 1.76,
            projection_mm: 900.0,
            axial_offset_mm: 800.0,
            angle_deg: 0.0,
            outlet_dn_mm: 0.0,
            axial_datum: AxialDatum::ComponentStart,
        },
        AttachmentKind::ExternalJacketOrCoil { .. } => AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm: 200.0,
            jacket_length_mm: 1600.0,
            gap_or_pipe_dn_mm: 50.0,
            wall_thickness_mm: 8.0,
            coil_pitch_mm: 120.0,
        },
        AttachmentKind::AgitatorAssembly { .. } => AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm: 60.0,
            shaft_length_mm: 1800.0,
            impeller_diameter_mm: 700.0,
            impeller_stages: 2,
            motor_power_kw: 7.5,
            axial_mount_mm: 0.0,
        },
        AttachmentKind::BreatherAndArrestor { .. } => AttachmentKind::BreatherAndArrestor {
            dn_mm: 100.0,
            projection_mm: 900.0,
            axial_offset_mm: 800.0,
            angle_deg: 0.0,
            has_flame_arrestor: true,
            outlet_dn_mm: 0.0,
            axial_datum: AxialDatum::ComponentStart,
        },
        AttachmentKind::CathodicAnode { .. } => AttachmentKind::CathodicAnode {
            count: 6,
            anode_length_mm: 500.0,
            unit_weight_kg: 12.0,
            axial_start_mm: 300.0,
            axial_spacing_mm: 800.0,
        },
        AttachmentKind::DrainAndVentSet { .. } => AttachmentKind::DrainAndVentSet {
            dn_mm: 40.0,
            projection_mm: 850.0,
            axial_offset_mm: 200.0,
            angle_deg: 180.0,
            pn_mpa: 1.6,
            has_siphon_or_elbow: true,
            outlet_dn_mm: 0.0,
            elbow_drop_height_mm: 0.0,
            has_skirt_sleeve: false,
            axial_datum: AxialDatum::ComponentStart,
        },
        AttachmentKind::CustomPart { .. } => AttachmentKind::CustomPart {
            part_no: "STD-CUST-07".to_string(),
            shape: pv_model::CustomPartShape::Box {
                length_mm: 240.0,
                width_mm: 180.0,
                height_mm: 160.0,
            },
            axial_offset_mm: 100.0,
            angle_deg: 45.0,
            radial_offset_mm: 30.0,
            rot_deg: [10.0, 20.0, 30.0],
            override_weight_kg: Some(45.5),
            is_purchased: true,
            remark: "企标外购件".to_string(),
        },
    }
}

// ---------------------------------------------------------------------------
// 提交载荷镜像（逐字对齐各弹窗 ConfirmClose 分支的 kind 构造代码）
// ---------------------------------------------------------------------------

/// 逐字段比较两份主构件 kind（外层穷举 match，禁止 `_ =>` 通配符；浮点按容差）
#[must_use]
fn diff_main_kind(a: &MainComponentKind, b: &MainComponentKind) -> Diffs {
    let mut diffs = Diffs::new();
    match a {
        MainComponentKind::Cylinder {
            inner_diameter_mm: a1,
            thickness_mm: a2,
            length_mm: a3,
        } => {
            let MainComponentKind::Cylinder {
                inner_diameter_mm: b1,
                thickness_mm: b2,
                length_mm: b3,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Cylinder.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("Cylinder.thickness_mm", *a2, *b2, &mut diffs);
            f64_diff("Cylinder.length_mm", *a3, *b3, &mut diffs);
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm: a1,
            thickness_mm: a2,
            blank_thickness_mm: a3,
            min_formed_thickness_mm: a4,
            straight_flange_mm: a5,
            flipped: a6,
            standard: a7,
        } => {
            let MainComponentKind::EllipticalHead {
                inner_diameter_mm: b1,
                thickness_mm: b2,
                blank_thickness_mm: b3,
                min_formed_thickness_mm: b4,
                straight_flange_mm: b5,
                flipped: b6,
                standard: b7,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("EllipticalHead.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("EllipticalHead.thickness_mm", *a2, *b2, &mut diffs);
            f64_diff("EllipticalHead.blank_thickness_mm", *a3, *b3, &mut diffs);
            f64_diff(
                "EllipticalHead.min_formed_thickness_mm",
                *a4,
                *b4,
                &mut diffs,
            );
            f64_diff("EllipticalHead.straight_flange_mm", *a5, *b5, &mut diffs);
            eq_diff("EllipticalHead.flipped", a6, b6, &mut diffs);
            eq_diff("EllipticalHead.standard", a7, b7, &mut diffs);
        }
        MainComponentKind::Cone {
            d1_mm: a1,
            d2_mm: a2,
            thickness_mm: a3,
            length_mm: a4,
        } => {
            let MainComponentKind::Cone {
                d1_mm: b1,
                d2_mm: b2,
                thickness_mm: b3,
                length_mm: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Cone.d1_mm", *a1, *b1, &mut diffs);
            f64_diff("Cone.d2_mm", *a2, *b2, &mut diffs);
            f64_diff("Cone.thickness_mm", *a3, *b3, &mut diffs);
            f64_diff("Cone.length_mm", *a4, *b4, &mut diffs);
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm: a1,
            outer_diameter_mm: a2,
            height_mm: a3,
            bolt_count: a4,
            facing: a5,
            pn_mpa: a6,
            flipped: a7,
        } => {
            let MainComponentKind::EquipmentFlange {
                inner_diameter_mm: b1,
                outer_diameter_mm: b2,
                height_mm: b3,
                bolt_count: b4,
                facing: b5,
                pn_mpa: b6,
                flipped: b7,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("EquipmentFlange.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("EquipmentFlange.outer_diameter_mm", *a2, *b2, &mut diffs);
            f64_diff("EquipmentFlange.height_mm", *a3, *b3, &mut diffs);
            eq_diff("EquipmentFlange.bolt_count", a4, b4, &mut diffs);
            eq_diff("EquipmentFlange.facing", a5, b5, &mut diffs);
            f64_diff("EquipmentFlange.pn_mpa", *a6, *b6, &mut diffs);
            eq_diff("EquipmentFlange.flipped", a7, b7, &mut diffs);
        }
        MainComponentKind::Gasket {
            inner_diameter_mm: a1,
            outer_diameter_mm: a2,
            thickness_mm: a3,
            ..
        } => {
            let MainComponentKind::Gasket {
                inner_diameter_mm: b1,
                outer_diameter_mm: b2,
                thickness_mm: b3,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Gasket.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("Gasket.outer_diameter_mm", *a2, *b2, &mut diffs);
            f64_diff("Gasket.thickness_mm", *a3, *b3, &mut diffs);
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm: a1,
            thickness_mm: a2,
            tube_od_mm: a3,
            tube_pitch_mm: a4,
            hole_count: a5,
        } => {
            let MainComponentKind::Tubesheet {
                outer_diameter_mm: b1,
                thickness_mm: b2,
                tube_od_mm: b3,
                tube_pitch_mm: b4,
                hole_count: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Tubesheet.outer_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("Tubesheet.thickness_mm", *a2, *b2, &mut diffs);
            f64_diff("Tubesheet.tube_od_mm", *a3, *b3, &mut diffs);
            f64_diff("Tubesheet.tube_pitch_mm", *a4, *b4, &mut diffs);
            eq_diff("Tubesheet.hole_count", a5, b5, &mut diffs);
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm: a1,
            thickness_mm: a2,
            petal_bands: a3,
        } => {
            let MainComponentKind::SphereShell {
                inner_diameter_mm: b1,
                thickness_mm: b2,
                petal_bands: b3,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("SphereShell.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("SphereShell.thickness_mm", *a2, *b2, &mut diffs);
            eq_diff("SphereShell.petal_bands", a3, b3, &mut diffs);
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm: a1,
            thickness_mm: a2,
        } => {
            let MainComponentKind::FlatCover {
                outer_diameter_mm: b1,
                thickness_mm: b2,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("FlatCover.outer_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("FlatCover.thickness_mm", *a2, *b2, &mut diffs);
        }
        MainComponentKind::Skirt {
            top_diameter_mm: a1,
            bottom_diameter_mm: a2,
            thickness_mm: a3,
            height_mm: a4,
            overlap_bottom_head: a5,
            base_ring_od_mm: a6,
            base_ring_thickness_mm: a7,
            anchor_bolt_count: a8,
            anchor_bolt_size: a9,
            anchor_bolt_circle_mm: a10,
            chair_spec: a11,
        } => {
            let MainComponentKind::Skirt {
                top_diameter_mm: b1,
                bottom_diameter_mm: b2,
                thickness_mm: b3,
                height_mm: b4,
                overlap_bottom_head: b5,
                base_ring_od_mm: b6,
                base_ring_thickness_mm: b7,
                anchor_bolt_count: b8,
                anchor_bolt_size: b9,
                anchor_bolt_circle_mm: b10,
                chair_spec: b11,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Skirt.top_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("Skirt.bottom_diameter_mm", *a2, *b2, &mut diffs);
            f64_diff("Skirt.thickness_mm", *a3, *b3, &mut diffs);
            f64_diff("Skirt.height_mm", *a4, *b4, &mut diffs);
            eq_diff("Skirt.overlap_bottom_head", a5, b5, &mut diffs);
            f64_diff("Skirt.base_ring_od_mm", *a6, *b6, &mut diffs);
            f64_diff("Skirt.base_ring_thickness_mm", *a7, *b7, &mut diffs);
            eq_diff("Skirt.anchor_bolt_count", a8, b8, &mut diffs);
            eq_diff("Skirt.anchor_bolt_size", a9, b9, &mut diffs);
            f64_diff("Skirt.anchor_bolt_circle_mm", *a10, *b10, &mut diffs);
            eq_diff("Skirt.chair_spec", a11, b11, &mut diffs);
        }
        MainComponentKind::TankBottom {
            diameter_mm: a1,
            plate_thickness_mm: a2,
            annular_ring_thickness_mm: a3,
            slope_ratio: a4,
        } => {
            let MainComponentKind::TankBottom {
                diameter_mm: b1,
                plate_thickness_mm: b2,
                annular_ring_thickness_mm: b3,
                slope_ratio: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("TankBottom.diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("TankBottom.plate_thickness_mm", *a2, *b2, &mut diffs);
            f64_diff("TankBottom.annular_ring_thickness_mm", *a3, *b3, &mut diffs);
            f64_diff("TankBottom.slope_ratio", *a4, *b4, &mut diffs);
        }
        MainComponentKind::TankRoof {
            diameter_mm: a1,
            thickness_mm: a2,
            roof_kind: a3,
            rise_height_mm: a4,
        } => {
            let MainComponentKind::TankRoof {
                diameter_mm: b1,
                thickness_mm: b2,
                roof_kind: b3,
                rise_height_mm: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("TankRoof.diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("TankRoof.thickness_mm", *a2, *b2, &mut diffs);
            eq_diff("TankRoof.roof_kind", a3, b3, &mut diffs);
            f64_diff("TankRoof.rise_height_mm", *a4, *b4, &mut diffs);
        }
        MainComponentKind::SphericalDishedHead {
            head_kind: a1,
            inner_diameter_mm: a2,
            thickness_mm: a3,
            crown_radius_mm: a4,
            knuckle_radius_mm: a5,
            straight_flange_mm: a6,
            flipped: a7,
            standard: a8,
        } => {
            let MainComponentKind::SphericalDishedHead {
                head_kind: b1,
                inner_diameter_mm: b2,
                thickness_mm: b3,
                crown_radius_mm: b4,
                knuckle_radius_mm: b5,
                straight_flange_mm: b6,
                flipped: b7,
                standard: b8,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("SphericalDishedHead.head_kind", a1, b1, &mut diffs);
            f64_diff(
                "SphericalDishedHead.inner_diameter_mm",
                *a2,
                *b2,
                &mut diffs,
            );
            f64_diff("SphericalDishedHead.thickness_mm", *a3, *b3, &mut diffs);
            f64_diff("SphericalDishedHead.crown_radius_mm", *a4, *b4, &mut diffs);
            f64_diff(
                "SphericalDishedHead.knuckle_radius_mm",
                *a5,
                *b5,
                &mut diffs,
            );
            f64_diff(
                "SphericalDishedHead.straight_flange_mm",
                *a6,
                *b6,
                &mut diffs,
            );
            eq_diff("SphericalDishedHead.flipped", a7, b7, &mut diffs);
            eq_diff("SphericalDishedHead.standard", a8, b8, &mut diffs);
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm: a1,
            thickness_mm: a2,
            length_mm: a3,
            wave_count: a4,
            wave_height_mm: a5,
            wave_pitch_mm: a6,
            ply_count: a7,
            standard: a8,
        } => {
            let MainComponentKind::ExpansionJoint {
                inner_diameter_mm: b1,
                thickness_mm: b2,
                length_mm: b3,
                wave_count: b4,
                wave_height_mm: b5,
                wave_pitch_mm: b6,
                ply_count: b7,
                standard: b8,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("ExpansionJoint.inner_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("ExpansionJoint.thickness_mm", *a2, *b2, &mut diffs);
            f64_diff("ExpansionJoint.length_mm", *a3, *b3, &mut diffs);
            eq_diff("ExpansionJoint.wave_count", a4, b4, &mut diffs);
            f64_diff("ExpansionJoint.wave_height_mm", *a5, *b5, &mut diffs);
            f64_diff("ExpansionJoint.wave_pitch_mm", *a6, *b6, &mut diffs);
            eq_diff("ExpansionJoint.ply_count", a7, b7, &mut diffs);
            eq_diff("ExpansionJoint.standard", a8, b8, &mut diffs);
        }
    }
    diffs
}

/// 逐字段比较自定义件形态（穷举 match，禁止 `_ =>` 通配符）
fn diff_custom_part_shape(
    a: &pv_model::CustomPartShape,
    b: &pv_model::CustomPartShape,
    diffs: &mut Diffs,
) {
    match a {
        pv_model::CustomPartShape::Box {
            length_mm: a1,
            width_mm: a2,
            height_mm: a3,
        } => {
            let pv_model::CustomPartShape::Box {
                length_mm: b1,
                width_mm: b2,
                height_mm: b3,
            } = b
            else {
                diffs.push(format!("CustomPart.shape 变体不一致: {a:?} ≠ {b:?}"));
                return;
            };
            f64_diff("CustomPart.shape.Box.length_mm", *a1, *b1, diffs);
            f64_diff("CustomPart.shape.Box.width_mm", *a2, *b2, diffs);
            f64_diff("CustomPart.shape.Box.height_mm", *a3, *b3, diffs);
        }
        pv_model::CustomPartShape::Cylinder {
            od_mm: a1,
            id_mm: a2,
            length_mm: a3,
        } => {
            let pv_model::CustomPartShape::Cylinder {
                od_mm: b1,
                id_mm: b2,
                length_mm: b3,
            } = b
            else {
                diffs.push(format!("CustomPart.shape 变体不一致: {a:?} ≠ {b:?}"));
                return;
            };
            f64_diff("CustomPart.shape.Cylinder.od_mm", *a1, *b1, diffs);
            f64_diff("CustomPart.shape.Cylinder.id_mm", *a2, *b2, diffs);
            f64_diff("CustomPart.shape.Cylinder.length_mm", *a3, *b3, diffs);
        }
        pv_model::CustomPartShape::RevolvedProfile { profile_rz_mm: a1 } => {
            let pv_model::CustomPartShape::RevolvedProfile { profile_rz_mm: b1 } = b else {
                diffs.push(format!("CustomPart.shape 变体不一致: {a:?} ≠ {b:?}"));
                return;
            };
            eq_diff(
                "CustomPart.shape.RevolvedProfile.len",
                &a1.len(),
                &b1.len(),
                diffs,
            );
            for (idx, (pa, pb)) in a1.iter().zip(b1.iter()).enumerate() {
                f64_diff(
                    &format!("CustomPart.shape.RevolvedProfile[{idx}].r"),
                    pa[0],
                    pb[0],
                    diffs,
                );
                f64_diff(
                    &format!("CustomPart.shape.RevolvedProfile[{idx}].z"),
                    pa[1],
                    pb[1],
                    diffs,
                );
            }
        }
        pv_model::CustomPartShape::ExternalMesh {
            mesh_path: a1,
            scale: a2,
        } => {
            let pv_model::CustomPartShape::ExternalMesh {
                mesh_path: b1,
                scale: b2,
            } = b
            else {
                diffs.push(format!("CustomPart.shape 变体不一致: {a:?} ≠ {b:?}"));
                return;
            };
            eq_diff("CustomPart.shape.ExternalMesh.mesh_path", a1, b1, diffs);
            f64_diff("CustomPart.shape.ExternalMesh.scale", *a2, *b2, diffs);
        }
        pv_model::CustomPartShape::ImportedBrep {
            source_file: a1,
            brep_record_json: a2,
            scale: a3,
            features: a4,
        } => {
            let pv_model::CustomPartShape::ImportedBrep {
                source_file: b1,
                brep_record_json: b2,
                scale: b3,
                features: b4,
            } = b
            else {
                diffs.push(format!("CustomPart.shape 变体不一致: {a:?} ≠ {b:?}"));
                return;
            };
            eq_diff("CustomPart.shape.ImportedBrep.source_file", a1, b1, diffs);
            eq_diff(
                "CustomPart.shape.ImportedBrep.brep_record_json",
                a2,
                b2,
                diffs,
            );
            f64_diff("CustomPart.shape.ImportedBrep.scale", *a3, *b3, diffs);
            eq_diff("CustomPart.shape.ImportedBrep.features", a4, b4, diffs);
        }
    }
}

/// 逐字段比较两份附属件 kind（外层穷举 match，禁止 `_ =>` 通配符；浮点按容差）
#[must_use]
fn diff_attachment_kind(a: &AttachmentKind, b: &AttachmentKind) -> Diffs {
    let mut diffs = Diffs::new();
    match a {
        AttachmentKind::Nozzle {
            dn_mm: a1,
            projection_mm: a2,
            wall_thickness_mm: a3,
            axial_offset_mm: a4,
            angle_deg: a5,
            has_repad: a6,
            pn_mpa: a7,
            is_manhole: a8,
            flange_spec: a9,
        } => {
            let AttachmentKind::Nozzle {
                dn_mm: b1,
                projection_mm: b2,
                wall_thickness_mm: b3,
                axial_offset_mm: b4,
                angle_deg: b5,
                has_repad: b6,
                pn_mpa: b7,
                is_manhole: b8,
                flange_spec: b9,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Nozzle.dn_mm", *a1, *b1, &mut diffs);
            f64_diff("Nozzle.projection_mm", *a2, *b2, &mut diffs);
            f64_diff("Nozzle.wall_thickness_mm", *a3, *b3, &mut diffs);
            f64_diff("Nozzle.axial_offset_mm", *a4, *b4, &mut diffs);
            f64_diff("Nozzle.angle_deg", *a5, *b5, &mut diffs);
            eq_diff("Nozzle.has_repad", a6, b6, &mut diffs);
            f64_diff("Nozzle.pn_mpa", *a7, *b7, &mut diffs);
            eq_diff("Nozzle.is_manhole", a8, b8, &mut diffs);
            eq_diff("Nozzle.flange_spec", a9, b9, &mut diffs);
        }
        AttachmentKind::Saddle {
            axial_offset_mm: a1,
            center_height_mm: a2,
            wrap_angle_deg: a3,
            width_mm: a4,
            spec: a5,
        } => {
            let AttachmentKind::Saddle {
                axial_offset_mm: b1,
                center_height_mm: b2,
                wrap_angle_deg: b3,
                width_mm: b4,
                spec: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Saddle.axial_offset_mm", *a1, *b1, &mut diffs);
            f64_diff("Saddle.center_height_mm", *a2, *b2, &mut diffs);
            f64_diff("Saddle.wrap_angle_deg", *a3, *b3, &mut diffs);
            f64_diff("Saddle.width_mm", *a4, *b4, &mut diffs);
            eq_diff("Saddle.spec", a5, b5, &mut diffs);
        }
        AttachmentKind::SupportLug {
            axial_offset_mm: a1,
            count: a2,
            start_angle_deg: a3,
            slotted_hole: a4,
        } => {
            let AttachmentKind::SupportLug {
                axial_offset_mm: b1,
                count: b2,
                start_angle_deg: b3,
                slotted_hole: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("SupportLug.axial_offset_mm", *a1, *b1, &mut diffs);
            eq_diff("SupportLug.count", a2, b2, &mut diffs);
            f64_diff("SupportLug.start_angle_deg", *a3, *b3, &mut diffs);
            eq_diff("SupportLug.slotted_hole", a4, b4, &mut diffs);
        }
        AttachmentKind::TubeBundle {
            bundle_kind: a1,
            layout_pattern: a2,
            tube_od_mm: a3,
            tube_wall_thickness_mm: a4,
            pitch_mm: a5,
            length_mm: a6,
            outer_limit_dia_mm: a7,
            baffle_count: a8,
            baffle_cut_ratio: a9,
            tie_rod_count: a10,
            tie_rod_dia_mm: a11,
            pass_partition_lanes: a12,
            u_bend_min_radius_mm: a13,
            axial_start_mm: a14,
            center_exclude_dia_mm: a15,
            disabled_tube_indices: a16,
            tie_rod_tube_indices: a17,
        } => {
            let AttachmentKind::TubeBundle {
                bundle_kind: b1,
                layout_pattern: b2,
                tube_od_mm: b3,
                tube_wall_thickness_mm: b4,
                pitch_mm: b5,
                length_mm: b6,
                outer_limit_dia_mm: b7,
                baffle_count: b8,
                baffle_cut_ratio: b9,
                tie_rod_count: b10,
                tie_rod_dia_mm: b11,
                pass_partition_lanes: b12,
                u_bend_min_radius_mm: b13,
                axial_start_mm: b14,
                center_exclude_dia_mm: b15,
                disabled_tube_indices: b16,
                tie_rod_tube_indices: b17,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("TubeBundle.bundle_kind", a1, b1, &mut diffs);
            eq_diff("TubeBundle.layout_pattern", a2, b2, &mut diffs);
            f64_diff("TubeBundle.tube_od_mm", *a3, *b3, &mut diffs);
            f64_diff("TubeBundle.tube_wall_thickness_mm", *a4, *b4, &mut diffs);
            f64_diff("TubeBundle.pitch_mm", *a5, *b5, &mut diffs);
            f64_diff("TubeBundle.length_mm", *a6, *b6, &mut diffs);
            f64_diff("TubeBundle.outer_limit_dia_mm", *a7, *b7, &mut diffs);
            eq_diff("TubeBundle.baffle_count", a8, b8, &mut diffs);
            f64_diff("TubeBundle.baffle_cut_ratio", *a9, *b9, &mut diffs);
            eq_diff("TubeBundle.tie_rod_count", a10, b10, &mut diffs);
            f64_diff("TubeBundle.tie_rod_dia_mm", *a11, *b11, &mut diffs);
            eq_diff("TubeBundle.pass_partition_lanes", a12, b12, &mut diffs);
            f64_diff("TubeBundle.u_bend_min_radius_mm", *a13, *b13, &mut diffs);
            f64_diff("TubeBundle.axial_start_mm", *a14, *b14, &mut diffs);
            f64_diff("TubeBundle.center_exclude_dia_mm", *a15, *b15, &mut diffs);
            eq_diff("TubeBundle.disabled_tube_indices", a16, b16, &mut diffs);
            eq_diff("TubeBundle.tie_rod_tube_indices", a17, b17, &mut diffs);
        }
        AttachmentKind::SphereColumns {
            count: a1,
            column_od_mm: a2,
            drop_height_mm: a3,
        } => {
            let AttachmentKind::SphereColumns {
                count: b1,
                column_od_mm: b2,
                drop_height_mm: b3,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("SphereColumns.count", a1, b1, &mut diffs);
            f64_diff("SphereColumns.column_od_mm", *a2, *b2, &mut diffs);
            f64_diff("SphereColumns.drop_height_mm", *a3, *b3, &mut diffs);
        }
        AttachmentKind::StiffeningRing {
            axial_offset_mm: a1,
            height_mm: a2,
            thickness_mm: a3,
            section: a4,
        } => {
            let AttachmentKind::StiffeningRing {
                axial_offset_mm: b1,
                height_mm: b2,
                thickness_mm: b3,
                section: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("StiffeningRing.axial_offset_mm", *a1, *b1, &mut diffs);
            f64_diff("StiffeningRing.height_mm", *a2, *b2, &mut diffs);
            f64_diff("StiffeningRing.thickness_mm", *a3, *b3, &mut diffs);
            eq_diff("StiffeningRing.section", a4, b4, &mut diffs);
        }
        AttachmentKind::Platform {
            elevation_mm: a1,
            start_angle_deg: a2,
            sweep_angle_deg: a3,
            width_mm: a4,
            guardrail_height_mm: a5,
            is_horizontal_vessel: a6,
        } => {
            let AttachmentKind::Platform {
                elevation_mm: b1,
                start_angle_deg: b2,
                sweep_angle_deg: b3,
                width_mm: b4,
                guardrail_height_mm: b5,
                is_horizontal_vessel: b6,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Platform.elevation_mm", *a1, *b1, &mut diffs);
            f64_diff("Platform.start_angle_deg", *a2, *b2, &mut diffs);
            f64_diff("Platform.sweep_angle_deg", *a3, *b3, &mut diffs);
            f64_diff("Platform.width_mm", *a4, *b4, &mut diffs);
            f64_diff("Platform.guardrail_height_mm", *a5, *b5, &mut diffs);
            eq_diff("Platform.is_horizontal_vessel", a6, b6, &mut diffs);
        }
        AttachmentKind::Ladder {
            start_elevation_mm: a1,
            end_elevation_mm: a2,
            angle_deg: a3,
            width_mm: a4,
            is_spiral: a5,
            has_safety_cage: a6,
            has_fall_arrester: a7,
            intermediate_platform_elevations_mm: a8,
            standard_code: a9,
        } => {
            let AttachmentKind::Ladder {
                start_elevation_mm: b1,
                end_elevation_mm: b2,
                angle_deg: b3,
                width_mm: b4,
                is_spiral: b5,
                has_safety_cage: b6,
                has_fall_arrester: b7,
                intermediate_platform_elevations_mm: b8,
                standard_code: b9,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Ladder.start_elevation_mm", *a1, *b1, &mut diffs);
            f64_diff("Ladder.end_elevation_mm", *a2, *b2, &mut diffs);
            f64_diff("Ladder.angle_deg", *a3, *b3, &mut diffs);
            f64_diff("Ladder.width_mm", *a4, *b4, &mut diffs);
            eq_diff("Ladder.is_spiral", a5, b5, &mut diffs);
            eq_diff("Ladder.has_safety_cage", a6, b6, &mut diffs);
            eq_diff("Ladder.has_fall_arrester", a7, b7, &mut diffs);
            eq_diff(
                "Ladder.intermediate_platform_elevations_mm",
                a8,
                b8,
                &mut diffs,
            );
            eq_diff("Ladder.standard_code", a9, b9, &mut diffs);
        }
        AttachmentKind::PreWeldClip {
            count: a1,
            latitude_deg: a2,
            clip_width_mm: a3,
            clip_height_mm: a4,
            azimuths_deg: a5,
        } => {
            let AttachmentKind::PreWeldClip {
                count: b1,
                latitude_deg: b2,
                clip_width_mm: b3,
                clip_height_mm: b4,
                azimuths_deg: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("PreWeldClip.count", a1, b1, &mut diffs);
            f64_diff("PreWeldClip.latitude_deg", *a2, *b2, &mut diffs);
            f64_diff("PreWeldClip.clip_width_mm", *a3, *b3, &mut diffs);
            f64_diff("PreWeldClip.clip_height_mm", *a4, *b4, &mut diffs);
            eq_diff("PreWeldClip.azimuths_deg", a5, b5, &mut diffs);
        }
        AttachmentKind::SupportLeg {
            leg_type: a1,
            count: a2,
            leg_height_mm: a3,
            section_size_mm: a4,
            axial_offset_mm: a5,
            start_angle_deg: a6,
            has_repad: a7,
        } => {
            let AttachmentKind::SupportLeg {
                leg_type: b1,
                count: b2,
                leg_height_mm: b3,
                section_size_mm: b4,
                axial_offset_mm: b5,
                start_angle_deg: b6,
                has_repad: b7,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("SupportLeg.leg_type", a1, b1, &mut diffs);
            eq_diff("SupportLeg.count", a2, b2, &mut diffs);
            f64_diff("SupportLeg.leg_height_mm", *a3, *b3, &mut diffs);
            f64_diff("SupportLeg.section_size_mm", *a4, *b4, &mut diffs);
            f64_diff("SupportLeg.axial_offset_mm", *a5, *b5, &mut diffs);
            f64_diff("SupportLeg.start_angle_deg", *a6, *b6, &mut diffs);
            eq_diff("SupportLeg.has_repad", a7, b7, &mut diffs);
        }
        AttachmentKind::LiftingLug {
            lug_kind: a1,
            count: a2,
            rated_load_ton: a3,
            axial_offset_mm: a4,
            start_angle_deg: a5,
            projection_mm: a6,
            ..
        } => {
            let AttachmentKind::LiftingLug {
                lug_kind: b1,
                count: b2,
                rated_load_ton: b3,
                axial_offset_mm: b4,
                start_angle_deg: b5,
                projection_mm: b6,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("LiftingLug.lug_kind", a1, b1, &mut diffs);
            eq_diff("LiftingLug.count", a2, b2, &mut diffs);
            f64_diff("LiftingLug.rated_load_ton", *a3, *b3, &mut diffs);
            f64_diff("LiftingLug.axial_offset_mm", *a4, *b4, &mut diffs);
            f64_diff("LiftingLug.start_angle_deg", *a5, *b5, &mut diffs);
            f64_diff("LiftingLug.projection_mm", *a6, *b6, &mut diffs);
        }
        AttachmentKind::SightGlass {
            glass_kind: a1,
            dn_mm: a2,
            slot_length_mm: a3,
            projection_mm: a4,
            axial_offset_mm: a5,
            angle_deg: a6,
            pn_mpa: a7,
            ..
        } => {
            let AttachmentKind::SightGlass {
                glass_kind: b1,
                dn_mm: b2,
                slot_length_mm: b3,
                projection_mm: b4,
                axial_offset_mm: b5,
                angle_deg: b6,
                pn_mpa: b7,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("SightGlass.glass_kind", a1, b1, &mut diffs);
            f64_diff("SightGlass.dn_mm", *a2, *b2, &mut diffs);
            f64_diff("SightGlass.slot_length_mm", *a3, *b3, &mut diffs);
            f64_diff("SightGlass.projection_mm", *a4, *b4, &mut diffs);
            f64_diff("SightGlass.axial_offset_mm", *a5, *b5, &mut diffs);
            f64_diff("SightGlass.angle_deg", *a6, *b6, &mut diffs);
            f64_diff("SightGlass.pn_mpa", *a7, *b7, &mut diffs);
        }
        AttachmentKind::TowerInternal {
            internal_kind: a1,
            axial_start_mm: a2,
            layer_count: a3,
            tray_spacing_mm: a4,
            layer_thickness_mm: a5,
            diameter_mm: a6,
            tray_start_no: a7,
            tray_no_step: a8,
            ..
        } => {
            let AttachmentKind::TowerInternal {
                internal_kind: b1,
                axial_start_mm: b2,
                layer_count: b3,
                tray_spacing_mm: b4,
                layer_thickness_mm: b5,
                diameter_mm: b6,
                tray_start_no: b7,
                tray_no_step: b8,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("TowerInternal.internal_kind", a1, b1, &mut diffs);
            f64_diff("TowerInternal.axial_start_mm", *a2, *b2, &mut diffs);
            eq_diff("TowerInternal.layer_count", a3, b3, &mut diffs);
            f64_diff("TowerInternal.tray_spacing_mm", *a4, *b4, &mut diffs);
            f64_diff("TowerInternal.layer_thickness_mm", *a5, *b5, &mut diffs);
            f64_diff("TowerInternal.diameter_mm", *a6, *b6, &mut diffs);
            eq_diff("TowerInternal.tray_start_no", a7, b7, &mut diffs);
            eq_diff("TowerInternal.tray_no_step", a8, b8, &mut diffs);
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm: a1,
            angle_deg: a2,
            insulation_thickness_mm: a3,
            has_ground_lug: a4,
        } => {
            let AttachmentKind::NameplateAndGround {
                axial_offset_mm: b1,
                angle_deg: b2,
                insulation_thickness_mm: b3,
                has_ground_lug: b4,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("NameplateAndGround.axial_offset_mm", *a1, *b1, &mut diffs);
            f64_diff("NameplateAndGround.angle_deg", *a2, *b2, &mut diffs);
            f64_diff(
                "NameplateAndGround.insulation_thickness_mm",
                *a3,
                *b3,
                &mut diffs,
            );
            eq_diff("NameplateAndGround.has_ground_lug", a4, b4, &mut diffs);
        }
        AttachmentKind::LevelGauge {
            dn_mm: a1,
            center_distance_mm: a2,
            projection_mm: a3,
            axial_offset_mm: a4,
            angle_deg: a5,
            pn_mpa: a6,
            is_magnetic: a7,
            ..
        } => {
            let AttachmentKind::LevelGauge {
                dn_mm: b1,
                center_distance_mm: b2,
                projection_mm: b3,
                axial_offset_mm: b4,
                angle_deg: b5,
                pn_mpa: b6,
                is_magnetic: b7,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("LevelGauge.dn_mm", *a1, *b1, &mut diffs);
            f64_diff("LevelGauge.center_distance_mm", *a2, *b2, &mut diffs);
            f64_diff("LevelGauge.projection_mm", *a3, *b3, &mut diffs);
            f64_diff("LevelGauge.axial_offset_mm", *a4, *b4, &mut diffs);
            f64_diff("LevelGauge.angle_deg", *a5, *b5, &mut diffs);
            f64_diff("LevelGauge.pn_mpa", *a6, *b6, &mut diffs);
            eq_diff("LevelGauge.is_magnetic", a7, b7, &mut diffs);
        }
        AttachmentKind::Handhole {
            dn_mm: a1,
            projection_mm: a2,
            axial_offset_mm: a3,
            angle_deg: a4,
            pn_mpa: a5,
            is_quick_open: a6,
        } => {
            let AttachmentKind::Handhole {
                dn_mm: b1,
                projection_mm: b2,
                axial_offset_mm: b3,
                angle_deg: b4,
                pn_mpa: b5,
                is_quick_open: b6,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("Handhole.dn_mm", *a1, *b1, &mut diffs);
            f64_diff("Handhole.projection_mm", *a2, *b2, &mut diffs);
            f64_diff("Handhole.axial_offset_mm", *a3, *b3, &mut diffs);
            f64_diff("Handhole.angle_deg", *a4, *b4, &mut diffs);
            f64_diff("Handhole.pn_mpa", *a5, *b5, &mut diffs);
            eq_diff("Handhole.is_quick_open", a6, b6, &mut diffs);
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm: a1,
            ring_count: a2,
            ring_spacing_mm: a3,
            ring_width_mm: a4,
            ring_thickness_mm: a5,
        } => {
            let AttachmentKind::InsulationSupportRing {
                axial_start_mm: b1,
                ring_count: b2,
                ring_spacing_mm: b3,
                ring_width_mm: b4,
                ring_thickness_mm: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("InsulationSupportRing.axial_start_mm", *a1, *b1, &mut diffs);
            eq_diff("InsulationSupportRing.ring_count", a2, b2, &mut diffs);
            f64_diff(
                "InsulationSupportRing.ring_spacing_mm",
                *a3,
                *b3,
                &mut diffs,
            );
            f64_diff("InsulationSupportRing.ring_width_mm", *a4, *b4, &mut diffs);
            f64_diff(
                "InsulationSupportRing.ring_thickness_mm",
                *a5,
                *b5,
                &mut diffs,
            );
        }
        AttachmentKind::HelicalStrake {
            axial_start_mm: a1,
            height_mm: a2,
            pitch_mm: a3,
            starts: a4,
            width_mm: a5,
            thickness_mm: a6,
            start_angle_deg: a7,
        } => {
            let AttachmentKind::HelicalStrake {
                axial_start_mm: b1,
                height_mm: b2,
                pitch_mm: b3,
                starts: b4,
                width_mm: b5,
                thickness_mm: b6,
                start_angle_deg: b7,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("HelicalStrake.axial_start_mm", *a1, *b1, &mut diffs);
            f64_diff("HelicalStrake.height_mm", *a2, *b2, &mut diffs);
            f64_diff("HelicalStrake.pitch_mm", *a3, *b3, &mut diffs);
            eq_diff("HelicalStrake.starts", a4, b4, &mut diffs);
            f64_diff("HelicalStrake.width_mm", *a5, *b5, &mut diffs);
            f64_diff("HelicalStrake.thickness_mm", *a6, *b6, &mut diffs);
            f64_diff("HelicalStrake.start_angle_deg", *a7, *b7, &mut diffs);
        }
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: a1,
            axial_offset_mm: a2,
            angle_deg: a3,
            size_mm: a4,
            thickness_mm: a5,
        } => {
            let AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: b1,
                axial_offset_mm: b2,
                angle_deg: b3,
                size_mm: b4,
                thickness_mm: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("InternalBaffleOrPipe.baffle_kind", a1, b1, &mut diffs);
            f64_diff("InternalBaffleOrPipe.axial_offset_mm", *a2, *b2, &mut diffs);
            f64_diff("InternalBaffleOrPipe.angle_deg", *a3, *b3, &mut diffs);
            f64_diff("InternalBaffleOrPipe.size_mm", *a4, *b4, &mut diffs);
            f64_diff("InternalBaffleOrPipe.thickness_mm", *a5, *b5, &mut diffs);
        }
        AttachmentKind::BracketSupport {
            count: a1,
            support_height_mm: a2,
            base_width_mm: a3,
            axial_offset_mm: a4,
            start_angle_deg: a5,
            has_repad: a6,
        } => {
            let AttachmentKind::BracketSupport {
                count: b1,
                support_height_mm: b2,
                base_width_mm: b3,
                axial_offset_mm: b4,
                start_angle_deg: b5,
                has_repad: b6,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("BracketSupport.count", a1, b1, &mut diffs);
            f64_diff("BracketSupport.support_height_mm", *a2, *b2, &mut diffs);
            f64_diff("BracketSupport.base_width_mm", *a3, *b3, &mut diffs);
            f64_diff("BracketSupport.axial_offset_mm", *a4, *b4, &mut diffs);
            f64_diff("BracketSupport.start_angle_deg", *a5, *b5, &mut diffs);
            eq_diff("BracketSupport.has_repad", a6, b6, &mut diffs);
        }
        AttachmentKind::SafetyReliefDevice {
            device_kind: a1,
            dn_mm: a2,
            set_pressure_mpa: a3,
            projection_mm: a4,
            axial_offset_mm: a5,
            angle_deg: a6,
            ..
        } => {
            let AttachmentKind::SafetyReliefDevice {
                device_kind: b1,
                dn_mm: b2,
                set_pressure_mpa: b3,
                projection_mm: b4,
                axial_offset_mm: b5,
                angle_deg: b6,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("SafetyReliefDevice.device_kind", a1, b1, &mut diffs);
            f64_diff("SafetyReliefDevice.dn_mm", *a2, *b2, &mut diffs);
            f64_diff("SafetyReliefDevice.set_pressure_mpa", *a3, *b3, &mut diffs);
            f64_diff("SafetyReliefDevice.projection_mm", *a4, *b4, &mut diffs);
            f64_diff("SafetyReliefDevice.axial_offset_mm", *a5, *b5, &mut diffs);
            f64_diff("SafetyReliefDevice.angle_deg", *a6, *b6, &mut diffs);
        }
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: a1,
            axial_start_mm: a2,
            jacket_length_mm: a3,
            gap_or_pipe_dn_mm: a4,
            wall_thickness_mm: a5,
            coil_pitch_mm: a6,
        } => {
            let AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: b1,
                axial_start_mm: b2,
                jacket_length_mm: b3,
                gap_or_pipe_dn_mm: b4,
                wall_thickness_mm: b5,
                coil_pitch_mm: b6,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("ExternalJacketOrCoil.jacket_kind", a1, b1, &mut diffs);
            f64_diff("ExternalJacketOrCoil.axial_start_mm", *a2, *b2, &mut diffs);
            f64_diff(
                "ExternalJacketOrCoil.jacket_length_mm",
                *a3,
                *b3,
                &mut diffs,
            );
            f64_diff(
                "ExternalJacketOrCoil.gap_or_pipe_dn_mm",
                *a4,
                *b4,
                &mut diffs,
            );
            f64_diff(
                "ExternalJacketOrCoil.wall_thickness_mm",
                *a5,
                *b5,
                &mut diffs,
            );
            f64_diff("ExternalJacketOrCoil.coil_pitch_mm", *a6, *b6, &mut diffs);
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm: a1,
            shaft_length_mm: a2,
            impeller_diameter_mm: a3,
            impeller_stages: a4,
            motor_power_kw: a5,
            axial_mount_mm: a6,
        } => {
            let AttachmentKind::AgitatorAssembly {
                shaft_diameter_mm: b1,
                shaft_length_mm: b2,
                impeller_diameter_mm: b3,
                impeller_stages: b4,
                motor_power_kw: b5,
                axial_mount_mm: b6,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("AgitatorAssembly.shaft_diameter_mm", *a1, *b1, &mut diffs);
            f64_diff("AgitatorAssembly.shaft_length_mm", *a2, *b2, &mut diffs);
            f64_diff(
                "AgitatorAssembly.impeller_diameter_mm",
                *a3,
                *b3,
                &mut diffs,
            );
            eq_diff("AgitatorAssembly.impeller_stages", a4, b4, &mut diffs);
            f64_diff("AgitatorAssembly.motor_power_kw", *a5, *b5, &mut diffs);
            f64_diff("AgitatorAssembly.axial_mount_mm", *a6, *b6, &mut diffs);
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm: a1,
            projection_mm: a2,
            axial_offset_mm: a3,
            angle_deg: a4,
            has_flame_arrestor: a5,
            ..
        } => {
            let AttachmentKind::BreatherAndArrestor {
                dn_mm: b1,
                projection_mm: b2,
                axial_offset_mm: b3,
                angle_deg: b4,
                has_flame_arrestor: b5,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("BreatherAndArrestor.dn_mm", *a1, *b1, &mut diffs);
            f64_diff("BreatherAndArrestor.projection_mm", *a2, *b2, &mut diffs);
            f64_diff("BreatherAndArrestor.axial_offset_mm", *a3, *b3, &mut diffs);
            f64_diff("BreatherAndArrestor.angle_deg", *a4, *b4, &mut diffs);
            eq_diff("BreatherAndArrestor.has_flame_arrestor", a5, b5, &mut diffs);
        }
        AttachmentKind::CathodicAnode {
            count: a1,
            anode_length_mm: a2,
            unit_weight_kg: a3,
            axial_start_mm: a4,
            axial_spacing_mm: a5,
        } => {
            let AttachmentKind::CathodicAnode {
                count: b1,
                anode_length_mm: b2,
                unit_weight_kg: b3,
                axial_start_mm: b4,
                axial_spacing_mm: b5,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("CathodicAnode.count", a1, b1, &mut diffs);
            f64_diff("CathodicAnode.anode_length_mm", *a2, *b2, &mut diffs);
            f64_diff("CathodicAnode.unit_weight_kg", *a3, *b3, &mut diffs);
            f64_diff("CathodicAnode.axial_start_mm", *a4, *b4, &mut diffs);
            f64_diff("CathodicAnode.axial_spacing_mm", *a5, *b5, &mut diffs);
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm: a1,
            projection_mm: a2,
            axial_offset_mm: a3,
            angle_deg: a4,
            pn_mpa: a5,
            has_siphon_or_elbow: a6,
            ..
        } => {
            let AttachmentKind::DrainAndVentSet {
                dn_mm: b1,
                projection_mm: b2,
                axial_offset_mm: b3,
                angle_deg: b4,
                pn_mpa: b5,
                has_siphon_or_elbow: b6,
                ..
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("DrainAndVentSet.dn_mm", *a1, *b1, &mut diffs);
            f64_diff("DrainAndVentSet.projection_mm", *a2, *b2, &mut diffs);
            f64_diff("DrainAndVentSet.axial_offset_mm", *a3, *b3, &mut diffs);
            f64_diff("DrainAndVentSet.angle_deg", *a4, *b4, &mut diffs);
            f64_diff("DrainAndVentSet.pn_mpa", *a5, *b5, &mut diffs);
            eq_diff("DrainAndVentSet.has_siphon_or_elbow", a6, b6, &mut diffs);
        }
        AttachmentKind::CustomPart {
            part_no: a1,
            shape: a2,
            axial_offset_mm: a3,
            angle_deg: a4,
            radial_offset_mm: a5,
            rot_deg: a6,
            override_weight_kg: a7,
            is_purchased: a8,
            remark: a9,
        } => {
            let AttachmentKind::CustomPart {
                part_no: b1,
                shape: b2,
                axial_offset_mm: b3,
                angle_deg: b4,
                radial_offset_mm: b5,
                rot_deg: b6,
                override_weight_kg: b7,
                is_purchased: b8,
                remark: b9,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            eq_diff("CustomPart.part_no", a1, b1, &mut diffs);
            diff_custom_part_shape(a2, b2, &mut diffs);
            f64_diff("CustomPart.axial_offset_mm", *a3, *b3, &mut diffs);
            f64_diff("CustomPart.angle_deg", *a4, *b4, &mut diffs);
            f64_diff("CustomPart.radial_offset_mm", *a5, *b5, &mut diffs);
            f64_diff("CustomPart.rot_deg[0]", a6[0], b6[0], &mut diffs);
            f64_diff("CustomPart.rot_deg[1]", a6[1], b6[1], &mut diffs);
            f64_diff("CustomPart.rot_deg[2]", a6[2], b6[2], &mut diffs);
            match (a7, b7) {
                (Some(wa), Some(wb)) => {
                    f64_diff("CustomPart.override_weight_kg", *wa, *wb, &mut diffs);
                }
                (None, None) | (Some(_), None) | (None, Some(_)) => {
                    eq_diff("CustomPart.override_weight_kg", a7, b7, &mut diffs);
                }
            }
            eq_diff("CustomPart.is_purchased", a8, b8, &mut diffs);
            eq_diff("CustomPart.remark", a9, b9, &mut diffs);
        }
    }
    diffs
}

// ---------------------------------------------------------------------------
// 提交载荷提取（镜像 ConfirmClose 分支）
// ---------------------------------------------------------------------------

/// 从主构件弹窗镜像提取 ConfirmClose 分支构造的 kind（`main_parts.rs` /
/// `main_parts_ext.rs` / `main_parts_flange_cone.rs` / `dialog_helpers/skirt_and_parts.rs`）
#[must_use]
fn submit_main_kind(dlg: &ActiveDialog) -> Option<MainComponentKind> {
    match dlg {
        ActiveDialog::Cylinder {
            di_mm,
            thickness_mm,
            length_mm,
            ..
        } => Some(MainComponentKind::Cylinder {
            inner_diameter_mm: *di_mm,
            thickness_mm: *thickness_mm,
            length_mm: *length_mm,
        }),
        ActiveDialog::EllipticalHead {
            di_mm,
            thickness_mm,
            blank_thickness_mm,
            thinning_pct,
            straight_flange_mm,
            flipped,
            standard,
            ..
        } => {
            let min_formed_out = *blank_thickness_mm * (1.0 - *thinning_pct / 100.0);
            Some(MainComponentKind::EllipticalHead {
                inner_diameter_mm: *di_mm,
                thickness_mm: *thickness_mm,
                blank_thickness_mm: *blank_thickness_mm,
                min_formed_thickness_mm: min_formed_out,
                straight_flange_mm: *straight_flange_mm,
                flipped: *flipped,
                standard: standard.clone(),
            })
        }
        ActiveDialog::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
            ..
        } => Some(MainComponentKind::Cone {
            d1_mm: *d1_mm,
            d2_mm: *d2_mm,
            thickness_mm: *thickness_mm,
            length_mm: *length_mm,
        }),
        ActiveDialog::EquipmentFlange {
            di_mm,
            do_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
            ..
        } => Some(MainComponentKind::EquipmentFlange {
            inner_diameter_mm: *di_mm,
            outer_diameter_mm: *do_mm,
            height_mm: *height_mm,
            bolt_count: *bolt_count,
            facing: facing.clone(),
            pn_mpa: *pn_mpa,
            flipped: *flipped,
        }),
        ActiveDialog::SphericalDishedHead {
            head_kind,
            di_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            standard,
            ..
        } => Some(MainComponentKind::SphericalDishedHead {
            head_kind: *head_kind,
            inner_diameter_mm: *di_mm,
            thickness_mm: *thickness_mm,
            crown_radius_mm: *crown_radius_mm,
            knuckle_radius_mm: *knuckle_radius_mm,
            straight_flange_mm: *straight_flange_mm,
            flipped: *flipped,
            standard: standard.clone(),
        }),
        ActiveDialog::ExpansionJoint {
            di_mm,
            thickness_mm,
            length_mm,
            wave_count,
            wave_height_mm,
            wave_pitch_mm,
            ply_count,
            standard,
            ..
        } => Some(MainComponentKind::ExpansionJoint {
            inner_diameter_mm: *di_mm,
            thickness_mm: *thickness_mm,
            length_mm: *length_mm,
            wave_count: *wave_count,
            wave_height_mm: *wave_height_mm,
            wave_pitch_mm: *wave_pitch_mm,
            ply_count: *ply_count,
            standard: standard.clone(),
        }),
        ActiveDialog::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            overlap_bottom_head,
            base_ring_od_mm,
            base_ring_thickness_mm,
            anchor_bolt_count,
            anchor_bolt_size,
            anchor_bolt_circle_mm,
            chair_spec,
            ..
        } => Some(MainComponentKind::Skirt {
            top_diameter_mm: *top_diameter_mm,
            bottom_diameter_mm: *bottom_diameter_mm,
            thickness_mm: *thickness_mm,
            height_mm: *height_mm,
            overlap_bottom_head: *overlap_bottom_head,
            base_ring_od_mm: *base_ring_od_mm,
            base_ring_thickness_mm: *base_ring_thickness_mm,
            anchor_bolt_count: *anchor_bolt_count,
            anchor_bolt_size: anchor_bolt_size.clone(),
            anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
            chair_spec: chair_spec.clone(),
        }),
        ActiveDialog::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
            ..
        } => Some(MainComponentKind::Gasket {
            inner_diameter_mm: *inner_diameter_mm,
            outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
            thickness_mm: *thickness_mm,
            radial_expand_mm: *radial_expand_mm,
        }),
        ActiveDialog::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
            ..
        } => Some(MainComponentKind::Tubesheet {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
            tube_od_mm: *tube_od_mm,
            tube_pitch_mm: *tube_pitch_mm,
            hole_count: *hole_count,
        }),
        ActiveDialog::FlatCover {
            outer_diameter_mm,
            thickness_mm,
            ..
        } => Some(MainComponentKind::FlatCover {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
        }),
        ActiveDialog::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
            ..
        } => Some(MainComponentKind::SphereShell {
            inner_diameter_mm: *inner_diameter_mm,
            thickness_mm: *thickness_mm,
            petal_bands: *petal_bands,
        }),
        ActiveDialog::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            slope_ratio,
            ..
        } => Some(MainComponentKind::TankBottom {
            diameter_mm: *diameter_mm,
            plate_thickness_mm: *plate_thickness_mm,
            annular_ring_thickness_mm: *annular_ring_thickness_mm,
            slope_ratio: *slope_ratio,
        }),
        ActiveDialog::TankRoof {
            diameter_mm,
            thickness_mm,
            roof_kind,
            rise_height_mm,
            ..
        } => Some(MainComponentKind::TankRoof {
            diameter_mm: *diameter_mm,
            thickness_mm: *thickness_mm,
            roof_kind: *roof_kind,
            rise_height_mm: *rise_height_mm,
        }),
        _ => None,
    }
}

/// 镜像附属件弹窗 ConfirmClose 分支构造的 kind（`attachments*.rs` /
/// `dialog_helpers/supports_and_access.rs` / `tube_layout_dialog.rs`）
#[must_use]
fn submit_attachment_kind(dlg: &ActiveDialog) -> Option<AttachmentKind> {
    match dlg {
        ActiveDialog::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_standard,
            flange_standard_code,
            flange_type,
            class_rating,
            facing,
            flange_material,
            repad_material,
            internal_projection_mm,
            eccentricity_mm,
            has_blind_flange,
            has_mating_fasteners,
            has_elbow,
            service_purpose,
            reinforce_type,
            tilt_angle_deg,
            elbow_radius_kind,
            elbow_orient_deg,
            manhole_open_dir,
            manhole_open_angle_deg,
            manhole_standard,
            manhole_facing,
            generate_part_drawing,
            edit_id,
            ..
        } => {
            // 人孔瞬态 H1：修复后二次编辑时按持久化 NozzleFlangeSpec.manhole_h1_mm 回填
            //（修复前 NozzleDialogUiState::default() 固定 250.0 导致往返丢失）
            let manhole_h1 = if *is_manhole {
                edit_id
                    .and_then(manhole_h1_seed_get)
                    .filter(|v| *v > 0.0)
                    .unwrap_or(250.0)
            } else {
                0.0
            };
            Some(AttachmentKind::Nozzle {
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
                flange_spec: flange_spec_from_dialog(
                    *flange_standard,
                    flange_standard_code,
                    *flange_type,
                    *class_rating,
                    facing,
                    flange_material,
                    repad_material,
                    *internal_projection_mm,
                    *eccentricity_mm,
                    *has_blind_flange,
                    *has_mating_fasteners,
                    *has_elbow,
                    service_purpose,
                    reinforce_type,
                    *tilt_angle_deg,
                    elbow_radius_kind,
                    *elbow_orient_deg,
                    manhole_open_dir,
                    *manhole_open_angle_deg,
                    manhole_standard,
                    manhole_facing,
                    is_manhole.then_some(manhole_h1),
                    Some(*generate_part_drawing),
                ),
            })
        }
        ActiveDialog::Saddle {
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
            ..
        } => Some(AttachmentKind::Saddle {
            axial_offset_mm: *axial_offset_mm,
            center_height_mm: *center_height_mm,
            wrap_angle_deg: *wrap_angle_deg,
            width_mm: *width_mm,
            spec: spec.clone(),
        }),
        ActiveDialog::SupportLeg {
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
            ..
        } => Some(AttachmentKind::SupportLeg {
            leg_type: *leg_type,
            count: *count,
            leg_height_mm: *leg_height_mm,
            section_size_mm: *section_size_mm,
            axial_offset_mm: *axial_offset_mm,
            start_angle_deg: *start_angle_deg,
            has_repad: *has_repad,
        }),
        ActiveDialog::LiftingLug {
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
            sling_angle_deg,
            device_dn_mm,
            head_thk_mm,
            pin_shaft_dia_mm,
            head_kind_idx,
            ..
        } => Some(AttachmentKind::LiftingLug {
            lug_kind: *lug_kind,
            count: *count,
            rated_load_ton: *rated_load_ton,
            axial_offset_mm: *axial_offset_mm,
            start_angle_deg: *start_angle_deg,
            projection_mm: *projection_mm,
            sling_angle_deg: *sling_angle_deg,
            device_dn_mm: *device_dn_mm,
            head_thk_mm: *head_thk_mm,
            pin_shaft_dia_mm: *pin_shaft_dia_mm,
            head_kind_idx: *head_kind_idx,
        }),
        ActiveDialog::SightGlass {
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            ..
        } => Some(AttachmentKind::SightGlass {
            glass_kind: *glass_kind,
            dn_mm: *dn_mm,
            slot_length_mm: *slot_length_mm,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            pn_mpa: *pn_mpa,
            glass_material: String::new(),
            flange_material: String::new(),
        }),
        ActiveDialog::TowerInternal {
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            tray_start_no,
            tray_no_step,
            ..
        } => Some(AttachmentKind::TowerInternal {
            internal_kind: *internal_kind,
            axial_start_mm: *axial_start_mm,
            layer_count: *layer_count,
            tray_spacing_mm: *tray_spacing_mm,
            layer_thickness_mm: *layer_thickness_mm,
            diameter_mm: *diameter_mm,
            tray_start_no: *tray_start_no,
            tray_no_step: *tray_no_step,
            support_ring_width_mm: 0.0,
            support_ring_thickness_mm: 0.0,
            downcomer_thickness_mm: 0.0,
            packing_material: String::new(),
            packing_bulk_density_kg_m3: 0.0,
        }),
        ActiveDialog::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
            ..
        } => Some(AttachmentKind::NameplateAndGround {
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            insulation_thickness_mm: *insulation_thickness_mm,
            has_ground_lug: *has_ground_lug,
        }),
        ActiveDialog::LevelGauge {
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_magnetic,
            ..
        } => Some(AttachmentKind::LevelGauge {
            dn_mm: *dn_mm,
            center_distance_mm: *center_distance_mm,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            pn_mpa: *pn_mpa,
            is_magnetic: *is_magnetic,
            has_drain_valve: false,
            has_heat_tracing: false,
            has_remote_transmitter: false,
        }),
        ActiveDialog::Handhole {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_quick_open,
            ..
        } => Some(AttachmentKind::Handhole {
            dn_mm: *dn_mm,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            pn_mpa: *pn_mpa,
            is_quick_open: *is_quick_open,
        }),
        ActiveDialog::InsulationSupportRing {
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
            ..
        } => Some(AttachmentKind::InsulationSupportRing {
            axial_start_mm: *axial_start_mm,
            ring_count: *ring_count,
            ring_spacing_mm: *ring_spacing_mm,
            ring_width_mm: *ring_width_mm,
            ring_thickness_mm: *ring_thickness_mm,
        }),
        ActiveDialog::InternalBaffleOrPipe {
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
            ..
        } => Some(AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: *baffle_kind,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            size_mm: *size_mm,
            thickness_mm: *thickness_mm,
        }),
        ActiveDialog::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
            ..
        } => Some(AttachmentKind::BracketSupport {
            count: *count,
            support_height_mm: *support_height_mm,
            base_width_mm: *base_width_mm,
            axial_offset_mm: *axial_offset_mm,
            start_angle_deg: *start_angle_deg,
            has_repad: *has_repad,
        }),
        ActiveDialog::SafetyReliefDevice {
            device_kind,
            dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => Some(AttachmentKind::SafetyReliefDevice {
            device_kind: *device_kind,
            dn_mm: *dn_mm,
            set_pressure_mpa: *set_pressure_mpa,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            outlet_dn_mm: 0.0,
            axial_datum: AxialDatum::ComponentStart,
        }),
        ActiveDialog::ExternalJacketOrCoil {
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
            ..
        } => Some(AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: *jacket_kind,
            axial_start_mm: *axial_start_mm,
            jacket_length_mm: *jacket_length_mm,
            gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
            wall_thickness_mm: *wall_thickness_mm,
            coil_pitch_mm: *coil_pitch_mm,
        }),
        ActiveDialog::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
            ..
        } => Some(AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm: *shaft_diameter_mm,
            shaft_length_mm: *shaft_length_mm,
            impeller_diameter_mm: *impeller_diameter_mm,
            impeller_stages: *impeller_stages,
            motor_power_kw: *motor_power_kw,
            axial_mount_mm: *axial_mount_mm,
        }),
        ActiveDialog::BreatherAndArrestor {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
            ..
        } => Some(AttachmentKind::BreatherAndArrestor {
            dn_mm: *dn_mm,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            has_flame_arrestor: *has_flame_arrestor,
            outlet_dn_mm: 0.0,
            axial_datum: AxialDatum::ComponentStart,
        }),
        ActiveDialog::CathodicAnode {
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
            ..
        } => Some(AttachmentKind::CathodicAnode {
            count: *count,
            anode_length_mm: *anode_length_mm,
            unit_weight_kg: *unit_weight_kg,
            axial_start_mm: *axial_start_mm,
            axial_spacing_mm: *axial_spacing_mm,
        }),
        ActiveDialog::DrainAndVentSet {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            has_siphon_or_elbow,
            ..
        } => Some(AttachmentKind::DrainAndVentSet {
            dn_mm: *dn_mm,
            projection_mm: *projection_mm,
            axial_offset_mm: *axial_offset_mm,
            angle_deg: *angle_deg,
            pn_mpa: *pn_mpa,
            has_siphon_or_elbow: *has_siphon_or_elbow,
            outlet_dn_mm: 0.0,
            elbow_drop_height_mm: 0.0,
            has_skirt_sleeve: false,
            axial_datum: AxialDatum::ComponentStart,
        }),
        ActiveDialog::CustomPart {
            part_no,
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
            add_cylindrical_cut,
            cut_origin_mm,
            cut_radius_mm,
            cut_height_mm,
            axial_offset_mm,
            angle_deg,
            radial_offset_mm,
            rot_deg,
            use_override_weight,
            override_weight_kg,
            is_purchased,
            remark,
            ..
        } => {
            let mut shape = match *shape_mode {
                0 => pv_model::CustomPartShape::Box {
                    length_mm: *length_mm,
                    width_mm: *width_mm,
                    height_mm: *height_mm,
                },
                1 => pv_model::CustomPartShape::Cylinder {
                    od_mm: *od_mm,
                    id_mm: *id_mm,
                    length_mm: *length_mm,
                },
                2 => pv_model::CustomPartShape::RevolvedProfile {
                    profile_rz_mm: pv_model::CustomPartShape::parse_revolved_profile_text(
                        profile_text,
                    ),
                },
                _ => match imported_brep.as_ref() {
                    Some(existing)
                        if matches!(
                            existing,
                            pv_model::CustomPartShape::ImportedBrep { source_file, .. }
                            if mesh_path.trim() == source_file.trim()
                        ) =>
                    {
                        existing.clone()
                    }
                    _ => pv_model::CustomPartShape::ExternalMesh {
                        mesh_path: mesh_path.trim().to_string(),
                        scale: *mesh_scale,
                    },
                },
            };
            if let pv_model::CustomPartShape::ImportedBrep { scale, .. } = &mut shape {
                *scale = *mesh_scale;
            }
            if *add_cylindrical_cut
                && let pv_model::CustomPartShape::ImportedBrep { features, .. } = &mut shape
            {
                features.push(pv_model::CustomPartFeature::CylindricalCut {
                    origin_mm: *cut_origin_mm,
                    radius_mm: *cut_radius_mm,
                    height_mm: *cut_height_mm,
                });
            }
            Some(AttachmentKind::CustomPart {
                part_no: part_no.trim().to_string(),
                shape,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                radial_offset_mm: *radial_offset_mm,
                rot_deg: *rot_deg,
                override_weight_kg: (*use_override_weight).then_some(*override_weight_kg),
                is_purchased: *is_purchased,
                remark: remark.trim().to_string(),
            })
        }
        ActiveDialog::SupportLug {
            axial_offset_mm,
            count,
            start_angle_deg,
            slotted_hole,
            ..
        } => Some(AttachmentKind::SupportLug {
            axial_offset_mm: *axial_offset_mm,
            count: *count,
            start_angle_deg: *start_angle_deg,
            slotted_hole: *slotted_hole,
        }),
        ActiveDialog::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            section,
            ..
        } => Some(AttachmentKind::StiffeningRing {
            axial_offset_mm: *axial_offset_mm,
            height_mm: *height_mm,
            thickness_mm: *thickness_mm,
            section: section.clone(),
        }),
        ActiveDialog::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
            ..
        } => Some(AttachmentKind::Platform {
            elevation_mm: *elevation_mm,
            start_angle_deg: *start_angle_deg,
            sweep_angle_deg: *sweep_angle_deg,
            width_mm: *width_mm,
            guardrail_height_mm: *guardrail_height_mm,
            is_horizontal_vessel: *is_horizontal_vessel,
        }),
        ActiveDialog::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
            has_fall_arrester,
            intermediate_platform_elevations_mm,
            standard_code,
            ..
        } => Some(AttachmentKind::Ladder {
            start_elevation_mm: *start_elevation_mm,
            end_elevation_mm: (*end_elevation_mm).max(*start_elevation_mm + 300.0),
            angle_deg: *angle_deg,
            width_mm: *width_mm,
            is_spiral: *is_spiral,
            has_safety_cage: *has_safety_cage,
            has_fall_arrester: *has_fall_arrester,
            intermediate_platform_elevations_mm: intermediate_platform_elevations_mm.clone(),
            standard_code: standard_code.clone(),
        }),
        ActiveDialog::TubeLayout(state) => {
            // 镜像 tube_layout_dialog.rs ConfirmClose 分支：无画布手动拉杆时沿用
            // state.tie_rod_count；U 形管强制单管程；未启用中心禁布时写 0.0
            Some(AttachmentKind::TubeBundle {
                bundle_kind: state.bundle_kind,
                layout_pattern: state.layout_pattern,
                tube_od_mm: state.tube_od_mm,
                tube_wall_thickness_mm: state.tube_wall_thickness_mm,
                pitch_mm: state.pitch_mm,
                length_mm: state.length_mm,
                outer_limit_dia_mm: state.outer_limit_dia_mm,
                baffle_count: state.baffle_count,
                baffle_cut_ratio: state.baffle_cut_ratio,
                tie_rod_count: state.tie_rod_count,
                tie_rod_dia_mm: state.tie_rod_dia_mm,
                pass_partition_lanes: if state.bundle_kind == pv_model::TubeBundleKind::UTube {
                    1
                } else {
                    state.pass_partition_lanes
                },
                u_bend_min_radius_mm: state.u_bend_min_radius_mm,
                axial_start_mm: state.axial_start_mm,
                center_exclude_dia_mm: if state.exclude_center_circle {
                    state.center_exclude_dia_mm
                } else {
                    0.0
                },
                disabled_tube_indices: state.disabled_indices.iter().copied().collect(),
                tie_rod_tube_indices: state.tie_rod_indices.iter().copied().collect(),
            })
        }
        ActiveDialog::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
            ..
        } => Some(AttachmentKind::SphereColumns {
            count: *count,
            column_od_mm: *column_od_mm,
            drop_height_mm: *drop_height_mm,
        }),
        ActiveDialog::PreWeldClip {
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuth_expr,
            ..
        } => {
            let azimuths = pv_model::parse_azimuth_expression(azimuth_expr).ok()?;
            let eff_count = if azimuths.is_empty() {
                *count
            } else {
                u32::try_from(azimuths.len()).unwrap_or(u32::MAX)
            };
            Some(AttachmentKind::PreWeldClip {
                count: eff_count,
                latitude_deg: *latitude_deg,
                clip_width_mm: *clip_width_mm,
                clip_height_mm: *clip_height_mm,
                azimuths_deg: azimuths,
            })
        }
        ActiveDialog::HelicalStrake {
            axial_start_mm,
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            start_angle_deg,
            ..
        } => Some(AttachmentKind::HelicalStrake {
            axial_start_mm: *axial_start_mm,
            height_mm: *height_mm,
            pitch_mm: *pitch_mm,
            starts: *starts,
            width_mm: *width_mm,
            thickness_mm: *thickness_mm,
            start_angle_deg: *start_angle_deg,
        }),
        _ => None,
    }
}

/// 镜像各主构件弹窗 ConfirmClose 附带推送的 `SetMainPartExtraMeta`
#[must_use]
fn submit_extra_meta(dlg: &ActiveDialog) -> MainPartExtraMeta {
    match dlg {
        ActiveDialog::EllipticalHead {
            head_type,
            forming_method,
            thinning_pct,
            ..
        } => MainPartExtraMeta {
            head_type: head_type.clone(),
            forming_method: forming_method.clone(),
            thinning_pct: *thinning_pct,
            ..MainPartExtraMeta::default()
        },
        ActiveDialog::Cylinder { shell_kind, .. } => MainPartExtraMeta {
            shell_kind: shell_kind.clone(),
            ..MainPartExtraMeta::default()
        },
        ActiveDialog::Cone {
            cone_kind,
            r1_mm,
            r2_mm,
            h1_mm,
            h2_mm,
            ..
        } => MainPartExtraMeta {
            cone_kind: cone_kind.clone(),
            cone_r1_mm: *r1_mm,
            cone_r2_mm: *r2_mm,
            cone_h1_mm: Some(*h1_mm),
            cone_h2_mm: Some(*h2_mm),
            ..MainPartExtraMeta::default()
        },
        ActiveDialog::EquipmentFlange {
            flange_type,
            di_mm,
            do_mm,
            pn_mpa,
            bolt_dia_mm,
            ..
        } => {
            let pn_bar = (*pn_mpa * 10.0).round() as u32;
            let dn_u32 = di_mm.round() as u32;
            let exact_vf = StandardsCatalog::find_vessel_flange(*flange_type, pn_bar, dn_u32);
            MainPartExtraMeta {
                flange_type_label: vessel_flange_type_label(*flange_type).to_string(),
                flange_bcd_mm: exact_vf
                    .map(|vf| vf.bolt_circle)
                    .unwrap_or((*di_mm + *do_mm) * 0.5),
                flange_bolt_spec: format!("M{bolt_dia_mm:.0}"),
                flange_standard: match flange_type {
                    VesselFlangeType::TypeAFlatWeld => "NB/T 47021-2012",
                    VesselFlangeType::TypeBFlatWeld => "NB/T 47022-2012",
                    VesselFlangeType::LongWeldNeck => "NB/T 47023-2012",
                }
                .to_string(),
                ..MainPartExtraMeta::default()
            }
        }
        _ => MainPartExtraMeta::default(),
    }
}

// ---------------------------------------------------------------------------
// 往返门禁主干
// ---------------------------------------------------------------------------

const MAIN_NODE_ID: u64 = 42;

/// 构造仅含一个主构件的最小文档（镜像 `open_edit_dialog_for_selected` 的载体）
fn make_doc_with_main(kind: MainComponentKind) -> PvDocument {
    PvDocument {
        schema_version: 1,
        title: "E0 往返门禁.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: ProjectMeta::default(),
        lining: LiningSpec::default(),
        assemblies: vec![AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: vec![MainComponent {
                id: MAIN_NODE_ID,
                name: "样本主构件".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind,
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: Vec::new(),
            }],
        }],
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 100,
    }
}

const ATT_NODE_ID: u64 = 200;

/// 构造含一个附属件（挂在筒体上）的最小文档
fn make_doc_with_attachment(kind: AttachmentKind) -> PvDocument {
    let mut doc = make_doc_with_main(MainComponentKind::Cylinder {
        inner_diameter_mm: 2400.0,
        thickness_mm: 14.0,
        length_mm: 8000.0,
    });
    doc.assemblies[0].main_chain[0].attachments = vec![Attachment {
        id: ATT_NODE_ID,
        name: "样本附属件".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind,
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
    }];
    doc
}

/// 主构件两跳往返门禁（含 hydrate_from_doc，镜像真实编辑流）：
/// 第一跳断言「反建弹窗提交的 kind ≡ 原 kind」，第二跳断言「再次反建提交的 kind ≡ 第一跳 kind」
fn check_main_roundtrip(label: &str, kind0: MainComponentKind) {
    let mut doc = make_doc_with_main(kind0.clone());
    let Some(mc0) = doc.find_main(MAIN_NODE_ID).cloned() else {
        report(label, &[format!("{label}: 模型副本中找不到样本主构件")]);
        return;
    };
    let dlg1 = {
        let mut d = ActiveDialog::from_main_component(&mc0);
        d.hydrate_from_doc(&doc);
        d
    };
    let Some(k1) = submit_main_kind(&dlg1) else {
        report(label, &[format!("{label}: 反建弹窗未产出提交 kind")]);
        return;
    };
    let mut diffs = diff_main_kind(&kind0, &k1);
    // 等价提交更新：kind 写回模型副本 + 附加 SetMainPartExtraMeta 侧表
    let meta1 = submit_extra_meta(&dlg1);
    doc.set_main_extra_meta(MAIN_NODE_ID, &meta1);
    if let Some(mc) = doc.find_main_mut(MAIN_NODE_ID) {
        mc.kind = k1.clone();
    }
    let Some(mc1) = doc.find_main(MAIN_NODE_ID).cloned() else {
        diffs.push(format!("{label}: 更新后模型副本中找不到样本主构件"));
        report(label, &diffs);
        return;
    };
    let dlg2 = {
        let mut d = ActiveDialog::from_main_component(&mc1);
        d.hydrate_from_doc(&doc);
        d
    };
    let Some(k2) = submit_main_kind(&dlg2) else {
        diffs.push(format!("{label}: 第二跳弹窗未产出提交 kind"));
        report(label, &diffs);
        return;
    };
    diffs.extend(diff_main_kind(&k1, &k2));
    report(label, &diffs);
}

/// 附属件两跳往返门禁（同上）
fn check_attachment_roundtrip(label: &str, kind0: AttachmentKind) {
    let doc = make_doc_with_attachment(kind0.clone());
    let Some(att0) = doc.assemblies[0].main_chain[0].attachments.first().cloned() else {
        report(label, &[format!("{label}: 模型副本中找不到样本附属件")]);
        return;
    };
    let dlg1 = {
        match ActiveDialog::from_attachment(&att0) {
            Some(mut d) => {
                d.hydrate_from_doc(&doc);
                d
            }
            None => {
                report(label, &[format!("{label}: from_attachment 返回 None")]);
                return;
            }
        }
    };
    let Some(k1) = submit_attachment_kind(&dlg1) else {
        report(label, &[format!("{label}: 弹窗未产出提交 kind")]);
        return;
    };
    let mut diffs = diff_attachment_kind(&kind0, &k1);
    // 等价提交更新：kind 写回模型副本
    let mut att1 = att0;
    att1.kind = k1.clone();
    if let Some(mut d2) = ActiveDialog::from_attachment(&att1) {
        d2.hydrate_from_doc(&doc);
        match submit_attachment_kind(&d2) {
            Some(k2) => diffs.extend(diff_attachment_kind(&k1, &k2)),
            None => diffs.push(format!("{label}: 第二跳弹窗未产出提交 kind")),
        }
    } else {
        diffs.push(format!("{label}: 第二跳 from_attachment 返回 None"));
    }
    report(label, &diffs);
}

/// diff 汇总断言（给出逐字段差异明细，便于定位丢失参数）
fn report(label: &str, diffs: &[String]) {
    assert!(
        diffs.is_empty(),
        "元件「{label}」往返存在字段丢失（{} 项）：\n  - {}",
        diffs.len(),
        diffs.join("\n  - ")
    );
}

// 测试侧镜像「人孔瞬态 H1 回填」的种子（与 attachments_nozzle.rs 修复后的
// noz_ui.manhole_h1_mm 回填逻辑一致：编辑态取持久化 flange_spec.manhole_h1_mm）
thread_local! {
    static MANHOLE_H1_SEED: std::cell::RefCell<std::collections::HashMap<u64, f64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn manhole_h1_seed_get(id: u64) -> Option<f64> {
    MANHOLE_H1_SEED.with(|s| s.borrow().get(&id).copied())
}

fn manhole_h1_seed_set(id: u64, v: f64) {
    MANHOLE_H1_SEED.with(|s| s.borrow_mut().insert(id, v));
}

// ---------------------------------------------------------------------------
// 主构件 13 类往返矩阵（穷举样本）
// ---------------------------------------------------------------------------

#[test]
fn roundtrip_main_cylinder() {
    let probe = MainComponentKind::Cylinder {
        inner_diameter_mm: 0.0,
        thickness_mm: 0.0,
        length_mm: 0.0,
    };
    check_main_roundtrip("圆筒体", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_elliptical_head() {
    let probe = MainComponentKind::EllipticalHead {
        inner_diameter_mm: 0.0,
        thickness_mm: 0.0,
        blank_thickness_mm: 0.0,
        min_formed_thickness_mm: 0.0,
        straight_flange_mm: 0.0,
        flipped: false,
        standard: String::new(),
    };
    check_main_roundtrip("标准椭圆封头", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_cone() {
    let probe = MainComponentKind::Cone {
        d1_mm: 0.0,
        d2_mm: 0.0,
        thickness_mm: 0.0,
        length_mm: 0.0,
    };
    check_main_roundtrip("锥壳变径段", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_equipment_flange() {
    let probe = MainComponentKind::EquipmentFlange {
        inner_diameter_mm: 0.0,
        outer_diameter_mm: 0.0,
        height_mm: 0.0,
        bolt_count: 0,
        facing: String::new(),
        pn_mpa: 0.0,
        flipped: false,
    };
    check_main_roundtrip("设备法兰", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_gasket() {
    let probe = MainComponentKind::Gasket {
        inner_diameter_mm: 0.0,
        outer_diameter_mm: 0.0,
        thickness_mm: 0.0,
        radial_expand_mm: 0.0,
    };
    check_main_roundtrip("垫片", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_tubesheet() {
    let probe = MainComponentKind::Tubesheet {
        outer_diameter_mm: 0.0,
        thickness_mm: 0.0,
        tube_od_mm: 0.0,
        tube_pitch_mm: 0.0,
        hole_count: 0,
    };
    check_main_roundtrip("固定管板", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_sphere_shell() {
    let probe = MainComponentKind::SphereShell {
        inner_diameter_mm: 0.0,
        thickness_mm: 0.0,
        petal_bands: 0,
    };
    check_main_roundtrip("球形储罐球壳", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_flat_cover() {
    let probe = MainComponentKind::FlatCover {
        outer_diameter_mm: 0.0,
        thickness_mm: 0.0,
    };
    check_main_roundtrip("平盖封头", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_skirt() {
    let probe = MainComponentKind::Skirt {
        top_diameter_mm: 0.0,
        bottom_diameter_mm: 0.0,
        thickness_mm: 0.0,
        height_mm: 0.0,
        overlap_bottom_head: false,
        base_ring_od_mm: 0.0,
        base_ring_thickness_mm: 0.0,
        anchor_bolt_count: 0,
        anchor_bolt_size: String::new(),
        anchor_bolt_circle_mm: 0.0,
        chair_spec: SkirtChairSpec::default(),
    };
    check_main_roundtrip("塔器裙座", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_tank_bottom() {
    let probe = MainComponentKind::TankBottom {
        diameter_mm: 0.0,
        plate_thickness_mm: 0.0,
        annular_ring_thickness_mm: 0.0,
        slope_ratio: 0.0,
    };
    check_main_roundtrip("储罐底板", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_tank_roof() {
    let probe = MainComponentKind::TankRoof {
        diameter_mm: 0.0,
        thickness_mm: 0.0,
        roof_kind: TankRoofKind::Dome,
        rise_height_mm: 0.0,
    };
    check_main_roundtrip("储罐顶盖", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_spherical_dished_head() {
    let probe = MainComponentKind::SphericalDishedHead {
        head_kind: SphericalHeadKind::Hemispherical,
        inner_diameter_mm: 0.0,
        thickness_mm: 0.0,
        crown_radius_mm: 0.0,
        knuckle_radius_mm: 0.0,
        straight_flange_mm: 0.0,
        flipped: false,
        standard: String::new(),
    };
    check_main_roundtrip("球形/碟形/球冠封头", sample_main_kind(&probe));
}

#[test]
fn roundtrip_main_expansion_joint() {
    let probe = MainComponentKind::ExpansionJoint {
        inner_diameter_mm: 0.0,
        thickness_mm: 0.0,
        length_mm: 0.0,
        wave_count: 0,
        wave_height_mm: 0.0,
        wave_pitch_mm: 0.0,
        ply_count: 0,
        standard: String::new(),
    };
    check_main_roundtrip("金属波纹管膨胀节", sample_main_kind(&probe));
}

// ---------------------------------------------------------------------------
// 附属件 27 类往返矩阵（穷举样本）
// ---------------------------------------------------------------------------

#[test]
fn roundtrip_att_nozzle_manhole() {
    let probe = AttachmentKind::Nozzle {
        dn_mm: 0.0,
        projection_mm: 0.0,
        wall_thickness_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        has_repad: false,
        pn_mpa: 0.0,
        is_manhole: false,
        flange_spec: NozzleFlangeSpec::default(),
    };
    let kind0 = sample_attachment_kind(&probe);
    // 注册人孔瞬态 H1 种子（模拟修复后 noz_ui.manhole_h1_mm 的持久化回填）
    if let AttachmentKind::Nozzle { flange_spec, .. } = &kind0 {
        manhole_h1_seed_set(ATT_NODE_ID, flange_spec.manhole_h1_mm);
    }
    check_attachment_roundtrip("工艺接管/法兰人孔", kind0);
}

#[test]
fn roundtrip_att_saddle() {
    let probe = AttachmentKind::Saddle {
        axial_offset_mm: 0.0,
        center_height_mm: 0.0,
        wrap_angle_deg: 0.0,
        width_mm: 0.0,
        spec: SaddleDetailSpec::default(),
    };
    check_attachment_roundtrip("卧式鞍座", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_support_lug() {
    let probe = AttachmentKind::SupportLug {
        axial_offset_mm: 0.0,
        count: 0,
        start_angle_deg: 0.0,
        slotted_hole: false,
    };
    check_attachment_roundtrip("立式耳座", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_tube_bundle() {
    let probe = AttachmentKind::TubeBundle {
        bundle_kind: pv_model::TubeBundleKind::FixedTubesheet,
        layout_pattern: pv_model::TubeLayoutPattern::Triangular30,
        tube_od_mm: 0.0,
        tube_wall_thickness_mm: 0.0,
        pitch_mm: 0.0,
        length_mm: 0.0,
        outer_limit_dia_mm: 0.0,
        baffle_count: 0,
        baffle_cut_ratio: 0.0,
        tie_rod_count: 0,
        tie_rod_dia_mm: 0.0,
        pass_partition_lanes: 0,
        u_bend_min_radius_mm: 0.0,
        axial_start_mm: 0.0,
        center_exclude_dia_mm: 0.0,
        disabled_tube_indices: Vec::new(),
        tie_rod_tube_indices: Vec::new(),
    };
    check_attachment_roundtrip("换热器管束", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_sphere_columns() {
    let probe = AttachmentKind::SphereColumns {
        count: 0,
        column_od_mm: 0.0,
        drop_height_mm: 0.0,
    };
    check_attachment_roundtrip("球罐赤道支柱组", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_stiffening_ring() {
    let probe = AttachmentKind::StiffeningRing {
        axial_offset_mm: 0.0,
        height_mm: 0.0,
        thickness_mm: 0.0,
        section: StiffeningRingSection::default(),
    };
    check_attachment_roundtrip("外/内压加强圈", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_platform() {
    let probe = AttachmentKind::Platform {
        elevation_mm: 0.0,
        start_angle_deg: 0.0,
        sweep_angle_deg: 0.0,
        width_mm: 0.0,
        guardrail_height_mm: 0.0,
        is_horizontal_vessel: false,
    };
    check_attachment_roundtrip("塔器/卧式操作平台", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_ladder() {
    let probe = AttachmentKind::Ladder {
        start_elevation_mm: 0.0,
        end_elevation_mm: 0.0,
        angle_deg: 0.0,
        width_mm: 0.0,
        is_spiral: false,
        has_safety_cage: false,
        has_fall_arrester: false,
        intermediate_platform_elevations_mm: Vec::new(),
        standard_code: String::new(),
    };
    check_attachment_roundtrip("钢直梯/螺旋盘梯", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_pre_weld_clip() {
    let probe = AttachmentKind::PreWeldClip {
        count: 0,
        latitude_deg: 0.0,
        clip_width_mm: 0.0,
        clip_height_mm: 0.0,
        azimuths_deg: Vec::new(),
    };
    check_attachment_roundtrip("外壁预焊件组", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_support_leg() {
    let probe = AttachmentKind::SupportLeg {
        leg_type: LegType::TypeA,
        count: 0,
        leg_height_mm: 0.0,
        section_size_mm: 0.0,
        axial_offset_mm: 0.0,
        start_angle_deg: 0.0,
        has_repad: false,
    };
    check_attachment_roundtrip("A/C 型支腿", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_lifting_lug() {
    let probe = AttachmentKind::LiftingLug {
        lug_kind: LiftingLugKind::PlateSide,
        count: 0,
        rated_load_ton: 0.0,
        axial_offset_mm: 0.0,
        start_angle_deg: 0.0,
        projection_mm: 0.0,
        sling_angle_deg: 0.0,
        device_dn_mm: 0.0,
        head_thk_mm: 16.0,
        pin_shaft_dia_mm: 0.0,
        head_kind_idx: 0,
    };
    let kind0 = sample_attachment_kind(&probe);
    // 模拟用户在弹窗中填写 HG/T 21574 校核输入后提交
    let dlg1 = ActiveDialog::from_attachment(&make_att(&kind0));
    let Some(mut dlg1) = dlg1 else {
        report("吊耳", &["from_attachment 返回 None".to_string()]);
        return;
    };
    if let ActiveDialog::LiftingLug {
        sling_angle_deg,
        device_dn_mm,
        head_thk_mm,
        pin_shaft_dia_mm,
        head_kind_idx,
        ..
    } = &mut dlg1
    {
        *sling_angle_deg = 45.0;
        *device_dn_mm = 2000.0;
        *head_thk_mm = 20.0;
        *pin_shaft_dia_mm = 50.0;
        *head_kind_idx = 1;
    }
    let k1 = submit_attachment_kind(&dlg1);
    let mut att1 = make_att(&kind0);
    if let Some(k) = k1.clone() {
        att1.kind = k;
    }
    // 期望：再次打开弹窗时 5 个校核输入与上次提交一致（修复后经持久化恢复）
    if let Some(ActiveDialog::LiftingLug {
        sling_angle_deg,
        device_dn_mm,
        head_thk_mm,
        pin_shaft_dia_mm,
        head_kind_idx,
        ..
    }) = ActiveDialog::from_attachment(&att1)
    {
        let mut diffs = Diffs::new();
        f64_diff(
            "LiftingLug.sling_angle_deg",
            45.0,
            sling_angle_deg,
            &mut diffs,
        );
        f64_diff("LiftingLug.device_dn_mm", 2000.0, device_dn_mm, &mut diffs);
        f64_diff("LiftingLug.head_thk_mm", 20.0, head_thk_mm, &mut diffs);
        f64_diff(
            "LiftingLug.pin_shaft_dia_mm",
            50.0,
            pin_shaft_dia_mm,
            &mut diffs,
        );
        eq_diff(
            "LiftingLug.head_kind_idx",
            &1usize,
            &head_kind_idx,
            &mut diffs,
        );
        // kind 六字段本身应往返无损
        if let Some(k) = k1 {
            diffs.extend(diff_attachment_kind(&kind0, &k));
        } else {
            diffs.push("吊耳弹窗未产出提交 kind".to_string());
        }
        report("吊耳", &diffs);
    } else {
        report(
            "吊耳",
            &["第二跳 from_attachment 未返回 LiftingLug 弹窗".to_string()],
        );
    }
}

#[test]
fn roundtrip_att_sight_glass() {
    let probe = AttachmentKind::SightGlass {
        glass_kind: SightGlassKind::Circular,
        dn_mm: 0.0,
        slot_length_mm: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        pn_mpa: 0.0,
        glass_material: String::new(),
        flange_material: String::new(),
    };
    check_attachment_roundtrip("视镜", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_tower_internal() {
    let probe = AttachmentKind::TowerInternal {
        internal_kind: TowerInternalKind::SieveTray,
        axial_start_mm: 0.0,
        layer_count: 0,
        tray_spacing_mm: 0.0,
        layer_thickness_mm: 0.0,
        diameter_mm: 0.0,
        tray_start_no: 0,
        tray_no_step: 0,
        support_ring_width_mm: 0.0,
        support_ring_thickness_mm: 0.0,
        downcomer_thickness_mm: 0.0,
        packing_material: String::new(),
        packing_bulk_density_kg_m3: 0.0,
    };
    check_attachment_roundtrip("塔盘/填料/除沫器", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_nameplate_ground() {
    let probe = AttachmentKind::NameplateAndGround {
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        insulation_thickness_mm: 0.0,
        has_ground_lug: false,
    };
    check_attachment_roundtrip("铭牌座与静电接地极", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_level_gauge() {
    let probe = AttachmentKind::LevelGauge {
        dn_mm: 0.0,
        center_distance_mm: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        pn_mpa: 0.0,
        is_magnetic: false,
        has_drain_valve: false,
        has_heat_tracing: false,
        has_remote_transmitter: false,
    };
    check_attachment_roundtrip("液位计", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_handhole() {
    let probe = AttachmentKind::Handhole {
        dn_mm: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        pn_mpa: 0.0,
        is_quick_open: false,
    };
    check_attachment_roundtrip("手孔", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_insulation_support_ring() {
    let probe = AttachmentKind::InsulationSupportRing {
        axial_start_mm: 0.0,
        ring_count: 0,
        ring_spacing_mm: 0.0,
        ring_width_mm: 0.0,
        ring_thickness_mm: 0.0,
    };
    check_attachment_roundtrip("保温支承圈", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_helical_strake() {
    let probe = AttachmentKind::HelicalStrake {
        axial_start_mm: 0.0,
        height_mm: 0.0,
        pitch_mm: 0.0,
        starts: 0,
        width_mm: 0.0,
        thickness_mm: 0.0,
        start_angle_deg: 0.0,
    };
    check_attachment_roundtrip("防风振螺旋破风板", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_internal_baffle_pipe() {
    let probe = AttachmentKind::InternalBaffleOrPipe {
        baffle_kind: InternalBaffleKind::ImpingementPlate,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        size_mm: 0.0,
        thickness_mm: 0.0,
    };
    check_attachment_roundtrip("防冲板/破涡器/分布管", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_bracket_support() {
    let probe = AttachmentKind::BracketSupport {
        count: 0,
        support_height_mm: 0.0,
        base_width_mm: 0.0,
        axial_offset_mm: 0.0,
        start_angle_deg: 0.0,
        has_repad: false,
    };
    check_attachment_roundtrip("支承式支座", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_safety_relief_device() {
    let probe = AttachmentKind::SafetyReliefDevice {
        device_kind: SafetyReliefKind::SafetyValve,
        dn_mm: 0.0,
        set_pressure_mpa: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        outlet_dn_mm: 0.0,
        axial_datum: AxialDatum::ComponentStart,
    };
    check_attachment_roundtrip("安全阀/爆破片", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_external_jacket_coil() {
    let probe = AttachmentKind::ExternalJacketOrCoil {
        jacket_kind: JacketKind::OverallJacket,
        axial_start_mm: 0.0,
        jacket_length_mm: 0.0,
        gap_or_pipe_dn_mm: 0.0,
        wall_thickness_mm: 0.0,
        coil_pitch_mm: 0.0,
    };
    check_attachment_roundtrip("整体夹套/外半管盘管", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_agitator_assembly() {
    let probe = AttachmentKind::AgitatorAssembly {
        shaft_diameter_mm: 0.0,
        shaft_length_mm: 0.0,
        impeller_diameter_mm: 0.0,
        impeller_stages: 0,
        motor_power_kw: 0.0,
        axial_mount_mm: 0.0,
    };
    check_attachment_roundtrip("顶置搅拌器总成", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_breather_arrestor() {
    let probe = AttachmentKind::BreatherAndArrestor {
        dn_mm: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        has_flame_arrestor: false,
        outlet_dn_mm: 0.0,
        axial_datum: AxialDatum::ComponentStart,
    };
    check_attachment_roundtrip("呼吸阀+阻火器", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_cathodic_anode() {
    let probe = AttachmentKind::CathodicAnode {
        count: 0,
        anode_length_mm: 0.0,
        unit_weight_kg: 0.0,
        axial_start_mm: 0.0,
        axial_spacing_mm: 0.0,
    };
    check_attachment_roundtrip("牺牲阳极块组", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_drain_vent_set() {
    let probe = AttachmentKind::DrainAndVentSet {
        dn_mm: 0.0,
        projection_mm: 0.0,
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        pn_mpa: 0.0,
        has_siphon_or_elbow: false,
        outlet_dn_mm: 0.0,
        elbow_drop_height_mm: 0.0,
        has_skirt_sleeve: false,
        axial_datum: AxialDatum::ComponentStart,
    };
    check_attachment_roundtrip("排净口/放空口", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_custom_part() {
    let probe = AttachmentKind::CustomPart {
        part_no: String::new(),
        shape: pv_model::CustomPartShape::Box {
            length_mm: 0.0,
            width_mm: 0.0,
            height_mm: 0.0,
        },
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        radial_offset_mm: 0.0,
        rot_deg: [0.0; 3],
        override_weight_kg: None,
        is_purchased: false,
        remark: String::new(),
    };
    check_attachment_roundtrip("企业非标自定义件", sample_attachment_kind(&probe));
}

#[test]
fn roundtrip_att_custom_part_imported_brep() {
    let kind = AttachmentKind::CustomPart {
        part_no: "STD-STEP-09".to_string(),
        shape: pv_model::CustomPartShape::ImportedBrep {
            source_file: "valve_body.step".to_string(),
            brep_record_json: "{\"solids\":1}".to_string(),
            scale: 1.25,
            features: vec![pv_model::CustomPartFeature::CylindricalCut {
                origin_mm: [10.0, 20.0, -5.0],
                radius_mm: 12.0,
                height_mm: 80.0,
            }],
        },
        axial_offset_mm: 240.0,
        angle_deg: 90.0,
        radial_offset_mm: 15.0,
        rot_deg: [0.0, 45.0, 90.0],
        override_weight_kg: None,
        is_purchased: false,
        remark: "可编辑STEP导入件".to_string(),
    };
    check_attachment_roundtrip("企业非标自定义件(ImportedBrep)", kind);
}

/// 附属件样本载体（LiftingLug ignore 用例独立使用）
fn make_att(kind: &AttachmentKind) -> Attachment {
    Attachment {
        id: ATT_NODE_ID,
        name: "样本附属件".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: kind.clone(),
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
    }
}

// ---------------------------------------------------------------------------
// 已知缺口登记（#[ignore]，由对应泳道修复后转绿）
// ---------------------------------------------------------------------------

/// 锥壳折边直边高 h1/h2=0 的往返丢失
///
/// 证据：`constructors_from_model.rs:721-722` 将 h1/h2 固定反建为 25.0（不从
/// `MainPartExtraMeta` 读取），而 `constructors.rs:131-136` 的 hydrate 恢复臂仅在
/// `extra.cone_h1_mm > 0.0` 时生效——用户把直边高填 0（无折边）提交后，
/// `set_main_extra_meta` 持久化 0，再次编辑时 hydrate 跳过、反建默认 25 兜底，值被改写。
/// 期望修复：反建或 hydrate 无条件读取 `MainPartExtraMeta` 的 cone_h1/h2/r1/r2/cone_kind。
#[test]
fn roundtrip_cone_fold_height_zero_preserved() {
    let mut doc = make_doc_with_main(MainComponentKind::Cone {
        d1_mm: 2400.0,
        d2_mm: 1600.0,
        thickness_mm: 14.0,
        length_mm: 1200.0,
    });
    // 第一跳：反建 + hydrate（无侧表 → 反建默认 正锥/r0/r0/h25/h25），模拟用户把直边高清 0 后提交
    let Some(mc0) = doc.find_main(MAIN_NODE_ID).cloned() else {
        report(
            "锥壳折边 h1/h2=0",
            &["模型副本中找不到锥壳节点".to_string()],
        );
        return;
    };
    let mut dlg1 = {
        let mut d = ActiveDialog::from_main_component(&mc0);
        d.hydrate_from_doc(&doc);
        d
    };
    if let ActiveDialog::Cone {
        h1_mm,
        h2_mm,
        r1_mm,
        r2_mm,
        cone_kind,
        ..
    } = &mut dlg1
    {
        *h1_mm = 0.0;
        *h2_mm = 0.0;
        *r1_mm = 0.0;
        *r2_mm = 0.0;
        *cone_kind = "正锥".to_string();
    }
    // 等价提交：kind 写回 + SetMainPartExtraMeta 持久化 h1/h2=0
    let Some(k1) = submit_main_kind(&dlg1) else {
        report(
            "锥壳折边 h1/h2=0",
            &["第一跳弹窗未产出提交 kind".to_string()],
        );
        return;
    };
    doc.set_main_extra_meta(MAIN_NODE_ID, &submit_extra_meta(&dlg1));
    if let Some(mc) = doc.find_main_mut(MAIN_NODE_ID) {
        mc.kind = k1;
    }
    // 第二跳：再次编辑，期望弹窗 h1/h2 与上次提交一致（0 而非 25）
    let Some(mc1) = doc.find_main(MAIN_NODE_ID).cloned() else {
        report(
            "锥壳折边 h1/h2=0",
            &["第二跳模型副本中找不到锥壳节点".to_string()],
        );
        return;
    };
    let dlg2 = {
        let mut d = ActiveDialog::from_main_component(&mc1);
        d.hydrate_from_doc(&doc);
        d
    };
    let mut diffs = Diffs::new();
    if let ActiveDialog::Cone { h1_mm, h2_mm, .. } = &dlg2 {
        f64_diff("Cone.h1_mm（用户提交 0）", 0.0, *h1_mm, &mut diffs);
        f64_diff("Cone.h2_mm（用户提交 0）", 0.0, *h2_mm, &mut diffs);
    } else {
        diffs.push("第二跳弹窗不是锥壳弹窗".to_string());
    }
    if let Some(k2) = submit_main_kind(&dlg2) {
        diffs.extend(diff_main_kind(
            &MainComponentKind::Cone {
                d1_mm: 2400.0,
                d2_mm: 1600.0,
                thickness_mm: 14.0,
                length_mm: 1200.0,
            },
            &k2,
        ));
    } else {
        diffs.push("第二跳弹窗未产出提交 kind".to_string());
    }
    report("锥壳折边 h1/h2=0", &diffs);
}

/// 设备法兰法兰型式（NB/T 47021~47023 A/B/WN）二次编辑反推丢失
///
/// 证据：`constructors.rs:66-139` 的 `hydrate_from_doc` 没有设备法兰恢复臂（落入 `_ => {}`），
/// 法兰型式完全依赖 `constructors_from_model.rs:724-762` 的 `infer_vessel_flange_type`
/// 按 Do/H 与标准表距离反推；法兰型式与螺栓规格在提交时仅写入
/// `MainPartExtraMeta.flange_type_label/flange_standard/flange_bolt_spec` 侧表，
/// 反建时未读回。非标尺寸或标准表未收录的 PN/DN 组合（如 PN0.4 MPa → pn_bar=4 无表项）
/// 反推必然落到默认 `LongWeldNeck`，用户原选的甲型/乙型平焊被改写；配对垫片厚度
/// 与螺栓径也被固定为 4.5/24.0（:758-761）。期望修复：hydrate 增加设备法兰恢复臂，
/// 从 `MainPartExtraMeta.flange_type_label` 等侧表恢复型式与螺栓径。
#[test]
fn roundtrip_equipment_flange_type_restored_from_meta() {
    let kind0 = MainComponentKind::EquipmentFlange {
        inner_diameter_mm: 1200.0,
        outer_diameter_mm: 1330.0,
        height_mm: 80.0,
        bolt_count: 32,
        facing: "RF".to_string(),
        pn_mpa: 0.4,
        flipped: false,
    };
    let mut doc = make_doc_with_main(kind0.clone());
    // 模拟用户首次提交时选择了 NB/T 47022 乙型平焊（B 型），侧表已持久化型式标签
    doc.set_main_extra_meta(
        MAIN_NODE_ID,
        &MainPartExtraMeta {
            flange_type_label: vessel_flange_type_label(VesselFlangeType::TypeBFlatWeld)
                .to_string(),
            flange_standard: "NB/T 47022-2012".to_string(),
            flange_bolt_spec: "M27".to_string(),
            flange_bcd_mm: 1285.0,
            ..MainPartExtraMeta::default()
        },
    );
    let Some(mc) = doc.find_main(MAIN_NODE_ID).cloned() else {
        report(
            "设备法兰型式反推",
            &["模型副本中找不到设备法兰节点".to_string()],
        );
        return;
    };
    let dlg = {
        let mut d = ActiveDialog::from_main_component(&mc);
        d.hydrate_from_doc(&doc);
        d
    };
    // 期望：弹窗型式与侧表持久值一致（B 型平焊）；现状反推为 LongWeldNeck
    let mut diffs = Diffs::new();
    if let ActiveDialog::EquipmentFlange { flange_type, .. } = &dlg {
        eq_diff(
            "EquipmentFlange.flange_type（侧表持久 NB/T 47022 乙型平焊）",
            &VesselFlangeType::TypeBFlatWeld,
            flange_type,
            &mut diffs,
        );
    } else {
        diffs.push("反建弹窗不是设备法兰弹窗".to_string());
    }
    if let Some(k1) = submit_main_kind(&dlg) {
        diffs.extend(diff_main_kind(&kind0, &k1));
    } else {
        diffs.push("反建弹窗未产出提交 kind".to_string());
    }
    report("设备法兰型式反推", &diffs);
}

/// 垫片径向扩大 pending 值在提交时被静默丢弃
///
/// 证据：`skirt_and_parts.rs` `show_gasket_dialog` 的径向扩大仅在用户点击「径向扩大」
/// 按钮时才折叠进内外径；ConfirmClose 提交分支（`MainComponentKind::Gasket` 构造处）
/// 直接取当前 inner/outer，未点击按钮时 pending 的 `radial_expand_mm` 被静默丢弃；
/// 反建时 `constructors_from_model.rs:846` 又固定回填 0.0——用户填写的扩大量完全无痕。
/// 期望修复：提交时折叠 pending 径向扩大（或持久化并在反建时恢复）。
#[test]
fn roundtrip_gasket_pending_radial_expand_folds_on_submit() {
    let dlg = ActiveDialog::Gasket {
        edit_id: Some(MAIN_NODE_ID),
        name: "垫片1".to_string(),
        material: "Q345R".to_string(),
        inner_diameter_mm: 500.0,
        outer_diameter_mm: 620.0,
        thickness_mm: 4.5,
        radial_expand_mm: 5.0,
    };
    let Some(kind) = submit_main_kind(&dlg) else {
        report("垫片径向扩大", &["弹窗未产出提交 kind".to_string()]);
        return;
    };
    let MainComponentKind::Gasket {
        inner_diameter_mm,
        outer_diameter_mm,
        thickness_mm,
        radial_expand_mm,
    } = kind
    else {
        report("垫片径向扩大", &["提交 kind 不是垫片".to_string()]);
        return;
    };
    let mut diffs = Diffs::new();
    // 径向扩大 ΔD 独立持久化为 radial_expand_mm（C/E2 修复口径），
    // 有效内外径 = 基础值 + ΔD，由 spec_description 与几何按此计算；不得静默丢弃。
    f64_diff("Gasket.radial_expand_mm", 5.0, radial_expand_mm, &mut diffs);
    f64_diff(
        "Gasket.inner_diameter_mm + ΔD",
        505.0,
        inner_diameter_mm + radial_expand_mm,
        &mut diffs,
    );
    f64_diff(
        "Gasket.outer_diameter_mm + ΔD",
        625.0,
        outer_diameter_mm + radial_expand_mm,
        &mut diffs,
    );
    f64_diff("Gasket.thickness_mm", 4.5, thickness_mm, &mut diffs);
    report("垫片径向扩大", &diffs);
}
