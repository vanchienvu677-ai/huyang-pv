use super::*;
use pv_model::{AttachmentKind, AxialDatum};

/// 浮点比较容差（mm/%/°），容忍 `from_* → 提交 → 再反建` 的往返浮点误差
pub(super) const F64_TOL: f64 = 1e-6;

/// 差异清单工具：为空即往返无损
pub(super) type Diffs = Vec<String>;

pub(super) fn feq(a: f64, b: f64) -> bool {
    (a - b).abs() <= F64_TOL.max(a.abs() * F64_TOL)
}

pub(super) fn f64_diff(name: &str, a: f64, b: f64, diffs: &mut Diffs) {
    if !feq(a, b) {
        diffs.push(format!("{name}: {a} ≠ {b}"));
    }
}

pub(super) fn eq_diff<T: PartialEq + std::fmt::Debug>(name: &str, a: &T, b: &T, diffs: &mut Diffs) {
    if a != b {
        diffs.push(format!("{name}: {a:?} ≠ {b:?}"));
    }
}

// —— 穷举样本构造与逐字段比较核（自 roundtrip_tests.rs 拆出，行数棘轮补偿）——

#[must_use]
pub(super) fn sample_attachment_kind(probe: &AttachmentKind) -> AttachmentKind {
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
            hx_assembly_group_id: None,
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
        AttachmentKind::NameplateBracket { .. } => AttachmentKind::NameplateBracket {
            axial_offset_mm: 1450.0,
            angle_deg: 15.0,
            insulation_thickness_mm: 60.0,
            plate_width_mm: 210.0,
            plate_height_mm: 140.0,
            standoff_mm: 100.0,
            axial_datum: AxialDatum::HeadTangent,
        },
        AttachmentKind::GroundLug { .. } => AttachmentKind::GroundLug {
            axial_offset_mm: 1230.0,
            angle_deg: 105.0,
            count: 3,
            effective_length_mm: 110.0,
            plate_width_mm: 55.0,
            plate_thickness_mm: 12.0,
            bolt_spec: "M12×40".to_string(),
            insulation_thickness_mm: 60.0,
            axial_datum: AxialDatum::ComponentStart,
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
            burst_pressure_mpa: None,
            relief_supply_mode: pv_model::ReliefSupplyMode::Unspecified,
        },
        AttachmentKind::ExternalJacketOrCoil { .. } => AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm: 200.0,
            jacket_length_mm: 1600.0,
            gap_or_pipe_dn_mm: 50.0,
            wall_thickness_mm: 8.0,
            coil_pitch_mm: 120.0,
            jacket_radial_gap_mm: None,
            half_pipe_dn_mm: None,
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

#[must_use]
pub(super) fn diff_attachment_kind(a: &AttachmentKind, b: &AttachmentKind) -> Diffs {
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
            ..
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
                ..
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
        AttachmentKind::NameplateBracket {
            axial_offset_mm: a1,
            angle_deg: a2,
            insulation_thickness_mm: a3,
            plate_width_mm: a4,
            plate_height_mm: a5,
            standoff_mm: a6,
            axial_datum: a7,
        } => {
            let AttachmentKind::NameplateBracket {
                axial_offset_mm: b1,
                angle_deg: b2,
                insulation_thickness_mm: b3,
                plate_width_mm: b4,
                plate_height_mm: b5,
                standoff_mm: b6,
                axial_datum: b7,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("NameplateBracket.axial_offset_mm", *a1, *b1, &mut diffs);
            f64_diff("NameplateBracket.angle_deg", *a2, *b2, &mut diffs);
            f64_diff(
                "NameplateBracket.insulation_thickness_mm",
                *a3,
                *b3,
                &mut diffs,
            );
            f64_diff("NameplateBracket.plate_width_mm", *a4, *b4, &mut diffs);
            f64_diff("NameplateBracket.plate_height_mm", *a5, *b5, &mut diffs);
            f64_diff("NameplateBracket.standoff_mm", *a6, *b6, &mut diffs);
            eq_diff("NameplateBracket.axial_datum", a7, b7, &mut diffs);
        }
        AttachmentKind::GroundLug {
            axial_offset_mm: a1,
            angle_deg: a2,
            count: a3,
            effective_length_mm: a4,
            plate_width_mm: a5,
            plate_thickness_mm: a6,
            bolt_spec: a7,
            insulation_thickness_mm: a8,
            axial_datum: a9,
        } => {
            let AttachmentKind::GroundLug {
                axial_offset_mm: b1,
                angle_deg: b2,
                count: b3,
                effective_length_mm: b4,
                plate_width_mm: b5,
                plate_thickness_mm: b6,
                bolt_spec: b7,
                insulation_thickness_mm: b8,
                axial_datum: b9,
            } = b
            else {
                diffs.push(format!("变体不一致: {a:?} ≠ {b:?}"));
                return diffs;
            };
            f64_diff("GroundLug.axial_offset_mm", *a1, *b1, &mut diffs);
            f64_diff("GroundLug.angle_deg", *a2, *b2, &mut diffs);
            eq_diff("GroundLug.count", a3, b3, &mut diffs);
            f64_diff("GroundLug.effective_length_mm", *a4, *b4, &mut diffs);
            f64_diff("GroundLug.plate_width_mm", *a5, *b5, &mut diffs);
            f64_diff("GroundLug.plate_thickness_mm", *a6, *b6, &mut diffs);
            eq_diff("GroundLug.bolt_spec", a7, b7, &mut diffs);
            f64_diff("GroundLug.insulation_thickness_mm", *a8, *b8, &mut diffs);
            eq_diff("GroundLug.axial_datum", a9, b9, &mut diffs);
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
            ..
        } => {
            let AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: b1,
                axial_start_mm: b2,
                jacket_length_mm: b3,
                gap_or_pipe_dn_mm: b4,
                wall_thickness_mm: b5,
                coil_pitch_mm: b6,
                ..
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
/// 逐字段比较自定义件形态（穷举 match，禁止 `_ =>` 通配符）
pub(super) fn diff_custom_part_shape(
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
