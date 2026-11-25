//! ActiveDialog 各类参数弹窗的构造函数与主材预设继承逻辑

use super::*;

impl ActiveDialog {
    /// 新建椭圆封头弹窗
    #[must_use]
    pub fn new_elliptical_head(di_mm: f64) -> Self {
        Self::EllipticalHead {
            edit_id: None,
            name: "椭圆封头".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            straight_flange_mm: 25.0,
            thickness_mm: 12.0,
            blank_thickness_mm: 12.0,
            thinning_pct: 15.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
            clad: CladSpec::default(),
            design_cond: ComponentDesignCondition::default(),
        }
    }

    /// 新建筒体弹窗
    #[must_use]
    pub fn new_cylinder(di_mm: f64) -> Self {
        Self::Cylinder {
            edit_id: None,
            insert_before: None,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            thickness_mm: 14.0,
            length_mm: 2000.0,
            clad: CladSpec::default(),
            design_cond: ComponentDesignCondition::default(),
        }
    }

    /// 在指定装配点位置之前插入筒体弹窗
    #[must_use]
    pub fn new_cylinder_insert_before(
        di_mm: f64,
        assembly_index: usize,
        insert_index: usize,
    ) -> Self {
        Self::Cylinder {
            edit_id: None,
            insert_before: Some((assembly_index, insert_index)),
            name: "插入筒节".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            thickness_mm: 14.0,
            length_mm: 1200.0,
            clad: CladSpec::default(),
            design_cond: ComponentDesignCondition::default(),
        }
    }

    /// 从当前文档回填构件复层与单构件设计条件（编辑态读持久值，新建态继承项目总工况并自动生成防重名顺序编号）
    pub fn hydrate_from_doc(&mut self, doc: &pv_model::PvDocument) {
        match self {
            Self::EllipticalHead { edit_id, clad, design_cond, .. }
            | Self::Cylinder { edit_id, clad, design_cond, .. } => {
                if let Some(id) = *edit_id {
                    *clad = doc.get_clad(id);
                    *design_cond = doc.get_design_cond(id);
                } else {
                    *design_cond = ComponentDesignCondition::from_project_meta(&doc.meta);
                }
            }
            _ => {}
        }

        // 新建态自动按高惠 PV 风格生成唯一递增名称（如 筒体1/筒体2、SG1/SG2、鞍座1/鞍座2）
        let target_name: Option<&mut String> = match self {
            Self::EllipticalHead { edit_id: None, name, .. }
            | Self::Cylinder { edit_id: None, name, .. }
            | Self::Cone { edit_id: None, name, .. }
            | Self::EquipmentFlange { edit_id: None, name, .. }
            | Self::SphericalDishedHead { edit_id: None, name, .. }
            | Self::ExpansionJoint { edit_id: None, name, .. }
            | Self::Gasket { edit_id: None, name, .. }
            | Self::Tubesheet { edit_id: None, name, .. }
            | Self::FlatCover { edit_id: None, name, .. }
            | Self::Skirt { edit_id: None, name, .. }
            | Self::Saddle { edit_id: None, name, .. }
            | Self::SupportLug { edit_id: None, name, .. }
            | Self::SupportLeg { edit_id: None, name, .. }
            | Self::BracketSupport { edit_id: None, name, .. }
            | Self::StiffeningRing { edit_id: None, name, .. }
            | Self::LiftingLug { edit_id: None, name, .. }
            | Self::SightGlass { edit_id: None, name, .. }
            | Self::TowerInternal { edit_id: None, name, .. }
            | Self::NameplateAndGround { edit_id: None, name, .. }
            | Self::LevelGauge { edit_id: None, name, .. }
            | Self::Handhole { edit_id: None, name, .. }
            | Self::InsulationSupportRing { edit_id: None, name, .. }
            | Self::InternalBaffleOrPipe { edit_id: None, name, .. }
            | Self::SafetyReliefDevice { edit_id: None, name, .. }
            | Self::ExternalJacketOrCoil { edit_id: None, name, .. }
            | Self::AgitatorAssembly { edit_id: None, name, .. }
            | Self::BreatherAndArrestor { edit_id: None, name, .. }
            | Self::CathodicAnode { edit_id: None, name, .. }
            | Self::DrainAndVentSet { edit_id: None, name, .. }
            | Self::Platform { edit_id: None, name, .. }
            | Self::Ladder { edit_id: None, name, .. }
            | Self::SphereShell { edit_id: None, name, .. }
            | Self::TankBottom { edit_id: None, name, .. }
            | Self::TankRoof { edit_id: None, name, .. }
            | Self::SphereColumns { edit_id: None, name, .. }
            | Self::PreWeldClip { edit_id: None, name, .. }
            | Self::HelicalStrake { edit_id: None, name, .. } => Some(name),
            _ => None,
        };

        if let Some(name_ref) = target_name {
            let mut existing = std::collections::HashSet::new();
            for ap in &doc.assemblies {
                for mc in &ap.main_chain {
                    existing.insert(mc.name.as_str());
                    for att in &mc.attachments {
                        existing.insert(att.name.as_str());
                    }
                }
            }
            let base_raw = name_ref.trim().to_string();
            // 若名称末尾已带数字（如 SG1、LG1），保持前缀递增；若含 ×N，则仅当重名时加序号；否则默认从 1 开始编号
            let has_mult = base_raw.contains('×');
            let prefix = base_raw.trim_end_matches(|c: char| c.is_ascii_digit());
            if !has_mult && !prefix.is_empty() {
                let start_idx: u32 = base_raw[prefix.len()..].parse().unwrap_or(1);
                let mut idx = start_idx;
                loop {
                    let cand = format!("{prefix}{idx}");
                    if !existing.contains(cand.as_str()) {
                        *name_ref = cand;
                        break;
                    }
                    idx += 1;
                }
            } else if existing.contains(base_raw.as_str()) {
                let mut idx = 2_u32;
                loop {
                    let cand = format!("{base_raw}#{idx}");
                    if !existing.contains(cand.as_str()) {
                        *name_ref = cand;
                        break;
                    }
                    idx += 1;
                }
            }
        }
    }

    /// 新建锥壳弹窗
    #[must_use]
    pub fn new_cone(d1_mm: f64) -> Self {
        Self::Cone {
            edit_id: None,
            name: "锥壳".to_string(),
            material: "Q345R".to_string(),
            d1_mm,
            d2_mm: (d1_mm * 0.7).max(400.0),
            thickness_mm: 14.0,
            length_mm: 750.0,
        }
    }

    /// 新建设备法兰弹窗（默认按 NB/T 47023 长颈对焊法兰查表初始化，支持配对法兰与螺柱自动算长）
    #[must_use]
    pub fn new_flange(di_mm: f64) -> Self {
        let pn_mpa = 1.6_f64;
        let pn_bar = (pn_mpa * 10.0).round() as u32;
        let dn_u32 = di_mm.round() as u32;
        let (flange_type, do_mm, height_mm, bolt_count, bolt_dia_mm) = StandardsCatalog::find_vessel_flange(
            VesselFlangeType::LongWeldNeck,
            pn_bar,
            dn_u32,
        )
        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, pn_bar, dn_u32))
        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, pn_bar, dn_u32))
        .map(|vf| {
            (
                vf.flange_type,
                vf.flange_od,
                vf.total_height_h,
                vf.bolt_count,
                vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia),
            )
        })
        .unwrap_or((VesselFlangeType::LongWeldNeck, di_mm + 200.0, 130.0, 32, 24.0));
        Self::EquipmentFlange {
            edit_id: None,
            name: "设备法兰".to_string(),
            material: "16MnII".to_string(),
            flange_type,
            di_mm,
            do_mm,
            height_mm,
            bolt_count,
            facing: "RF".to_string(),
            pn_mpa,
            flipped: false,
            paired_with_gasket: false,
            gasket_thickness_mm: 4.5,
            bolt_dia_mm,
        }
    }

    /// 新建球形/碟形/球冠形封头弹窗
    #[must_use]
    pub fn new_spherical_dished_head(di_mm: f64) -> Self {
        Self::SphericalDishedHead {
            edit_id: None,
            name: "碟形封头".to_string(),
            material: "Q345R".to_string(),
            head_kind: SphericalHeadKind::Torispherical,
            di_mm,
            thickness_mm: 14.0,
            crown_radius_mm: di_mm * 0.9,
            knuckle_radius_mm: di_mm * 0.1,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        }
    }

    /// 新建波纹膨胀节弹窗
    #[must_use]
    pub fn new_expansion_joint(di_mm: f64) -> Self {
        Self::ExpansionJoint {
            edit_id: None,
            name: "波纹膨胀节".to_string(),
            material: "S30408".to_string(),
            di_mm,
            thickness_mm: 10.0,
            length_mm: 650.0,
            wave_count: 4,
            wave_height_mm: 55.0,
            wave_pitch_mm: 70.0,
            ply_count: 2,
            standard: "GB/T 16749-2018".to_string(),
        }
    }

    /// 新建 A/C 型支腿弹窗
    #[must_use]
    pub fn new_support_leg() -> Self {
        Self::SupportLeg {
            edit_id: None,
            name: "A型支腿×4".to_string(),
            material: "Q235B".to_string(),
            leg_type: LegType::TypeA,
            count: 4,
            leg_height_mm: 1200.0,
            section_size_mm: 140.0,
            axial_offset_mm: 200.0,
            start_angle_deg: 45.0,
            has_repad: true,
        }
    }

    /// 新建吊耳/轴耳弹窗
    #[must_use]
    pub fn new_lifting_lug() -> Self {
        Self::LiftingLug {
            edit_id: None,
            name: "侧吊耳×2".to_string(),
            material: "Q345R".to_string(),
            lug_kind: LiftingLugKind::PlateSide,
            count: 2,
            rated_load_ton: 10.0,
            axial_offset_mm: 1200.0,
            start_angle_deg: 90.0,
            projection_mm: 220.0,
            sling_angle_deg: 0.0,
            device_dn_mm: 0.0,
            head_thk_mm: 16.0,
            pin_shaft_dia_mm: 0.0,
            head_kind_idx: 0,
        }
    }

    /// 新建视镜弹窗
    #[must_use]
    pub fn new_sight_glass(di_mm: f64) -> Self {
        Self::SightGlass {
            edit_id: None,
            name: "SG1".to_string(),
            material: "S30408".to_string(),
            glass_kind: SightGlassKind::Circular,
            dn_mm: 100.0,
            slot_length_mm: 320.0,
            projection_mm: (di_mm * 0.5 + 160.0).max(520.0),
            axial_offset_mm: 800.0,
            angle_deg: 90.0,
            pn_mpa: 1.6,
        }
    }

    /// 新建预焊件组弹窗（高惠「垫板/预焊件」：按数量周向均布，或用角度表达式指定方位）
    #[must_use]
    pub fn new_pre_weld_clip() -> Self {
        Self::PreWeldClip {
            edit_id: None,
            name: "保温预焊件组".to_string(),
            material: "Q345R".to_string(),
            count: 12,
            latitude_deg: 25.0,
            clip_width_mm: 180.0,
            clip_height_mm: 140.0,
            azimuth_expr: String::new(),
        }
    }

    /// 新建塔盘/填料/除沫器弹窗
    #[must_use]
    pub fn new_tower_internal(di_mm: f64) -> Self {
        Self::TowerInternal {
            edit_id: None,
            name: "塔盘组".to_string(),
            material: "S30408".to_string(),
            internal_kind: TowerInternalKind::SieveTray,
            axial_start_mm: 300.0,
            layer_count: 6,
            tray_spacing_mm: 450.0,
            layer_thickness_mm: 20.0,
            diameter_mm: (di_mm - 20.0).max(300.0),
            tray_start_no: 1,
            tray_no_step: 1,
        }
    }

    /// 新建铭牌座与静电接地极弹窗（TSG 21-2016）
    #[must_use]
    pub fn new_nameplate_and_ground() -> Self {
        Self::NameplateAndGround {
            edit_id: None,
            name: "铭牌座与接地极".to_string(),
            material: "S30408".to_string(),
            axial_offset_mm: 550.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 80.0,
            has_ground_lug: true,
        }
    }

    /// 新建磁翻板/玻璃板液位计弹窗（HG/T 21584-2016）
    #[must_use]
    pub fn new_level_gauge(di_mm: f64) -> Self {
        Self::LevelGauge {
            edit_id: None,
            name: "LG1".to_string(),
            material: "S30408".to_string(),
            dn_mm: 25.0,
            center_distance_mm: 1200.0,
            projection_mm: (di_mm * 0.5 + 240.0).max(520.0),
            axial_offset_mm: 400.0,
            angle_deg: 90.0,
            pn_mpa: 1.6,
            is_magnetic: true,
        }
    }

    /// 新建手孔/回转盖快开手孔弹窗（HG/T 21528-2005）
    #[must_use]
    pub fn new_handhole(di_mm: f64) -> Self {
        Self::Handhole {
            edit_id: None,
            name: "H1".to_string(),
            material: "Q345R".to_string(),
            dn_mm: 200.0,
            projection_mm: (di_mm * 0.5 + 180.0).max(480.0),
            axial_offset_mm: 750.0,
            angle_deg: 0.0,
            pn_mpa: 1.6,
            is_quick_open: true,
        }
    }

    /// 新建保温支承圈弹窗（HG/T 20583-2020）
    #[must_use]
    pub fn new_insulation_support_ring() -> Self {
        Self::InsulationSupportRing {
            edit_id: None,
            name: "保温支承圈×3".to_string(),
            material: "Q235B".to_string(),
            axial_start_mm: 400.0,
            ring_count: 3,
            ring_spacing_mm: 1500.0,
            ring_width_mm: 80.0,
            ring_thickness_mm: 6.0,
        }
    }

    /// 新建入口防冲板/破涡器/液体分布管弹窗
    #[must_use]
    pub fn new_internal_baffle() -> Self {
        Self::InternalBaffleOrPipe {
            edit_id: None,
            name: "入口防冲板".to_string(),
            material: "S30408".to_string(),
            baffle_kind: InternalBaffleKind::ImpingementPlate,
            axial_offset_mm: 600.0,
            angle_deg: 0.0,
            size_mm: 260.0,
            thickness_mm: 8.0,
        }
    }

    /// 新建支承式支座弹窗（NB/T 47065.4-2018）
    #[must_use]
    pub fn new_bracket_support() -> Self {
        Self::BracketSupport {
            edit_id: None,
            name: "支承式支座×4".to_string(),
            material: "Q235B".to_string(),
            count: 4,
            support_height_mm: 550.0,
            base_width_mm: 240.0,
            axial_offset_mm: 250.0,
            start_angle_deg: 45.0,
            has_repad: true,
        }
    }

    /// 新建安全阀 / 爆破片弹窗
    #[must_use]
    pub fn new_safety_relief(di_mm: f64) -> Self {
        Self::SafetyReliefDevice {
            edit_id: None,
            name: "PSV1".to_string(),
            material: "S30408".to_string(),
            device_kind: SafetyReliefKind::SafetyValve,
            dn_mm: 50.0,
            set_pressure_mpa: 1.65,
            projection_mm: (di_mm * 0.5 + 220.0).max(520.0),
            axial_offset_mm: 450.0,
            angle_deg: 0.0,
        }
    }

    /// 新建整体夹套 / 外半管盘管弹窗
    #[must_use]
    pub fn new_external_jacket() -> Self {
        Self::ExternalJacketOrCoil {
            edit_id: None,
            name: "外半管盘管".to_string(),
            material: "Q345R".to_string(),
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm: 250.0,
            jacket_length_mm: 1800.0,
            gap_or_pipe_dn_mm: 80.0,
            wall_thickness_mm: 6.0,
            coil_pitch_mm: 160.0,
        }
    }

    /// 新建顶置搅拌器总成弹窗
    #[must_use]
    pub fn new_agitator(di_mm: f64) -> Self {
        Self::AgitatorAssembly {
            edit_id: None,
            name: "顶置搅拌器".to_string(),
            material: "S30408".to_string(),
            shaft_diameter_mm: 65.0,
            shaft_length_mm: 2200.0,
            impeller_diameter_mm: (di_mm * 0.55).clamp(320.0, 2200.0),
            impeller_stages: 2,
            motor_power_kw: 11.0,
            axial_mount_mm: 2600.0,
        }
    }

    /// 新建呼吸阀 + 阻火器弹窗
    #[must_use]
    pub fn new_breather_arrestor(di_mm: f64) -> Self {
        Self::BreatherAndArrestor {
            edit_id: None,
            name: "BV1".to_string(),
            material: "S30408".to_string(),
            dn_mm: 150.0,
            projection_mm: (di_mm * 0.5 + 220.0).max(520.0),
            axial_offset_mm: 650.0,
            angle_deg: 0.0,
            has_flame_arrestor: true,
        }
    }

    /// 新建牺牲阳极块组弹窗
    #[must_use]
    pub fn new_cathodic_anode() -> Self {
        Self::CathodicAnode {
            edit_id: None,
            name: "牺牲阳极块组×6".to_string(),
            material: "Al-Zn-In".to_string(),
            count: 6,
            anode_length_mm: 500.0,
            unit_weight_kg: 16.0,
            axial_start_mm: 300.0,
            axial_spacing_mm: 400.0,
        }
    }

    /// 新建排净口 / 放空口弹窗
    #[must_use]
    pub fn new_drain_vent(di_mm: f64) -> Self {
        Self::DrainAndVentSet {
            edit_id: None,
            name: "DR1".to_string(),
            material: "S30408".to_string(),
            dn_mm: 40.0,
            projection_mm: (di_mm * 0.5 + 180.0).max(480.0),
            axial_offset_mm: 550.0,
            angle_deg: 180.0,
            pn_mpa: 1.6,
            has_siphon_or_elbow: true,
        }
    }

    /// 新建接管或人孔弹窗
    #[must_use]
    pub fn new_nozzle(is_manhole: bool) -> Self {
        Self::Nozzle {
            edit_id: None,
            name: if is_manhole { "M1".to_string() } else { "N4".to_string() },
            material: "Q345R".to_string(),
            dn_mm: if is_manhole { 450.0 } else { 150.0 },
            projection_mm: 1100.0,
            wall_thickness_mm: if is_manhole { 12.0 } else { 8.0 },
            axial_offset_mm: 600.0,
            from_end: false,
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa: 1.6,
            is_manhole,
            flange_standard: FlangeStandard::Hgt20592_2009,
            flange_type: FlangeType::WeldNeck,
            class_rating: 150,
            facing: "RF".to_string(),
            flange_material: "16MnIII".to_string(),
            repad_material: "Q345R".to_string(),
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: false,
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: if is_manhole { "补强圈".to_string() } else { String::new() },
            tilt_angle_deg: 90.0,
            elbow_radius_kind: "LR".to_string(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: "垂直左开".to_string(),
        }
    }

    /// 智能上下文新建接管/人孔弹窗（自动递增位号、继承主壳体材料与合理外伸高度）
    #[must_use]
    pub fn new_nozzle_smart(app: &PvStudioApp, is_manhole: bool) -> Self {
        let di = app.suggested_diameter_mm();
        let mat = primary_shell_material(app).unwrap_or_else(|| "Q345R".to_string());
        let tag = suggest_next_nozzle_tag(app, is_manhole);
        let proj = (di * 0.5 + 260.0).max(500.0);
        Self::Nozzle {
            edit_id: None,
            name: tag,
            material: mat,
            dn_mm: if is_manhole { 450.0 } else { 150.0 },
            projection_mm: proj,
            wall_thickness_mm: if is_manhole { 12.0 } else { 8.0 },
            axial_offset_mm: 600.0,
            from_end: false,
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa: 1.6,
            is_manhole,
            flange_standard: FlangeStandard::Hgt20592_2009,
            flange_type: FlangeType::WeldNeck,
            class_rating: 150,
            facing: "RF".to_string(),
            flange_material: app.engine.current().map(|t| t.doc.meta.material_preset.flange_forging.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "16MnIII".to_string()),
            repad_material: primary_shell_material(app).unwrap_or_else(|| "Q345R".to_string()),
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: false,
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: if is_manhole { "补强圈".to_string() } else { String::new() },
            tilt_angle_deg: 90.0,
            elbow_radius_kind: "LR".to_string(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: "垂直左开".to_string(),
        }
    }

    /// 新建塔器裙座弹窗
    #[must_use]
    pub fn new_skirt(di_mm: f64) -> Self {
        Self::Skirt {
            edit_id: None,
            name: "裙座".to_string(),
            material: "Q345R".to_string(),
            top_diameter_mm: di_mm,
            bottom_diameter_mm: di_mm + 180.0,
            thickness_mm: 14.0,
            height_mm: 1500.0,
            overlap_bottom_head: true,
            base_ring_od_mm: di_mm + 360.0,
            base_ring_thickness_mm: 24.0,
            anchor_bolt_count: 16,
            anchor_bolt_size: "M36".to_string(),
            anchor_bolt_circle_mm: di_mm + 240.0,
            chair_spec: SkirtChairSpec::default(),
        }
    }

    /// 新建垫片弹窗
    #[must_use]
    pub fn new_gasket(di_mm: f64) -> Self {
        Self::Gasket {
            edit_id: None,
            name: "垫片".to_string(),
            material: "金属缠绕垫".to_string(),
            inner_diameter_mm: di_mm,
            outer_diameter_mm: di_mm + 80.0,
            thickness_mm: 4.5,
            radial_expand_mm: 0.0,
        }
    }

    /// 新建固定管板弹窗
    #[must_use]
    pub fn new_tubesheet(di_mm: f64) -> Self {
        Self::Tubesheet {
            edit_id: None,
            name: "固定管板".to_string(),
            material: "16MnIII".to_string(),
            outer_diameter_mm: di_mm + 160.0,
            thickness_mm: 65.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: ((di_mm / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
        }
    }

    /// 新建平盖封头弹窗
    #[must_use]
    pub fn new_flat_cover(di_mm: f64) -> Self {
        Self::FlatCover {
            edit_id: None,
            name: "平盖封头".to_string(),
            material: "Q345R".to_string(),
            outer_diameter_mm: di_mm + 120.0,
            thickness_mm: (di_mm * 0.025).clamp(16.0, 120.0).round(),
        }
    }

    /// 新建立式耳座弹窗
    #[must_use]
    pub fn new_support_lug() -> Self {
        Self::SupportLug {
            edit_id: None,
            name: "耳座×4".to_string(),
            material: "Q235B".to_string(),
            axial_offset_mm: 900.0,
            count: 4,
            start_angle_deg: 45.0,
            slotted_hole: true,
        }
    }

    /// 新建外压加强圈弹窗
    #[must_use]
    pub fn new_stiffening_ring() -> Self {
        Self::StiffeningRing {
            edit_id: None,
            name: "外加强圈".to_string(),
            material: "Q345R".to_string(),
            axial_offset_mm: 800.0,
            height_mm: 95.0,
            thickness_mm: 14.0,
            section: StiffeningRingSection::default(),
        }
    }

    /// 新建操作平台弹窗
    #[must_use]
    pub fn new_platform(is_horizontal_vessel: bool) -> Self {
        Self::Platform {
            edit_id: None,
            name: if is_horizontal_vessel {
                "卧式顶部平台".to_string()
            } else {
                "塔器操作平台".to_string()
            },
            material: "Q235B".to_string(),
            elevation_mm: if is_horizontal_vessel { 1200.0 } else { 2400.0 },
            start_angle_deg: if is_horizontal_vessel { 330.0 } else { 0.0 },
            sweep_angle_deg: if is_horizontal_vessel { 60.0 } else { 150.0 },
            width_mm: if is_horizontal_vessel { 850.0 } else { 900.0 },
            guardrail_height_mm: 1050.0,
            is_horizontal_vessel,
        }
    }

    /// 新建钢直梯/螺旋盘梯弹窗
    #[must_use]
    pub fn new_ladder(is_spiral: bool) -> Self {
        Self::Ladder {
            edit_id: None,
            name: if is_spiral {
                "外沿螺旋盘梯".to_string()
            } else {
                "钢直梯(带护笼)".to_string()
            },
            material: "Q235B".to_string(),
            start_elevation_mm: 0.0,
            end_elevation_mm: if is_spiral { 6000.0 } else { 4200.0 },
            angle_deg: if is_spiral { 180.0 } else { 45.0 },
            width_mm: if is_spiral { 750.0 } else { 450.0 },
            is_spiral,
            has_safety_cage: !is_spiral,
        }
    }

    /// 新建鞍座弹窗
    #[must_use]
    pub fn new_saddle(di_mm: f64) -> Self {
        Self::Saddle {
            edit_id: None,
            name: "鞍座".to_string(),
            material: "Q235B".to_string(),
            axial_offset_mm: 500.0,
            center_height_mm: di_mm * 0.68 + 200.0,
            wrap_angle_deg: 120.0,
            width_mm: 240.0,
            spec: SaddleDetailSpec::default(),
        }
    }

    /// 新建批量管口表导入/编辑弹窗
    #[must_use]
    pub fn new_batch_nozzles(di_mm: f64) -> Self {
        let proj = (di_mm * 0.5 + 320.0).max(650.0);
        Self::BatchNozzles {
            rows: vec![
                BatchNozzleSpec {
                    name: "N1(进料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 500.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                },
                BatchNozzleSpec {
                    name: "N2(出料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 1400.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                },
                BatchNozzleSpec {
                    name: "L1(液位)".to_string(),
                    dn_mm: 80.0,
                    projection_mm: proj - 40.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 950.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "20#".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                },
            ],
            csv_paste: "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料,法兰标准,型式,密封面\nV1,80,950,6,300,0,0,1.6,20#,HG/T 20592-2009,WN,RF\nD1,100,950,8,1700,180,0,1.6,20#,HG/T 20592-2009,SO,RF".to_string(),
            csv_file_path: "output/nozzles.csv".to_string(),
        }
    }

    /// SEC-21：从当前文档提取管口表，打开双向驱动编辑弹窗
    #[must_use]
    pub fn new_nozzle_schedule_editor(doc: &pv_model::PvDocument) -> Self {
        Self::NozzleScheduleEditor {
            rows: extract_nozzle_schedule(doc),
            last_outcome: String::new(),
        }
    }

    /// 新建球罐球壳弹窗（GB/T 12337-2014）
    #[must_use]
    pub fn new_sphere_shell(di_mm: f64) -> Self {
        Self::SphereShell {
            edit_id: None,
            name: "球壳板".to_string(),
            material: "Q345R".to_string(),
            inner_diameter_mm: di_mm.max(6000.0),
            thickness_mm: 32.0,
            petal_bands: 3,
        }
    }

    /// 新建常压储罐罐底板弹窗（GB 50341-2014）
    #[must_use]
    pub fn new_tank_bottom(di_mm: f64) -> Self {
        let d = di_mm.max(3000.0);
        Self::TankBottom {
            edit_id: None,
            name: "罐底板".to_string(),
            material: "Q235B".to_string(),
            diameter_mm: d + 100.0,
            plate_thickness_mm: 8.0,
            annular_ring_thickness_mm: 10.0,
            slope_ratio: 0.015,
        }
    }

    /// 新建常压储罐顶盖弹窗（GB 50341-2014）
    #[must_use]
    pub fn new_tank_roof(di_mm: f64, roof_kind: TankRoofKind) -> Self {
        let d = di_mm.max(3000.0);
        let rise_height_mm = match roof_kind {
            TankRoofKind::Dome => (d * 0.13).round().max(400.0),
            TankRoofKind::Cone => (d * 0.10).round().max(250.0),
        };
        Self::TankRoof {
            edit_id: None,
            name: format!("自支撑{}", roof_kind.label()),
            material: "Q235B".to_string(),
            diameter_mm: d,
            thickness_mm: 6.0,
            roof_kind,
            rise_height_mm,
        }
    }

    /// 新建球罐赤道支柱组弹窗（GB/T 12337-2014）
    #[must_use]
    pub fn new_sphere_columns(di_mm: f64) -> Self {
        let d = di_mm.max(6000.0);
        Self::SphereColumns {
            edit_id: None,
            name: "赤道支柱×8".to_string(),
            material: "Q345R".to_string(),
            count: 8,
            column_od_mm: 480.0,
            drop_height_mm: (d * 0.64).round().max(3600.0),
        }
    }

    /// 新建塔器防风振螺旋破风板弹窗（NB/T 47041）
    #[must_use]
    pub fn new_helical_strake() -> Self {
        Self::HelicalStrake {
            edit_id: None,
            name: "螺旋破风板".to_string(),
            material: "Q235B".to_string(),
            axial_start_mm: 500.0,
            height_mm: 6000.0,
            pitch_mm: 3000.0,
            starts: 3,
            width_mm: 160.0,
            thickness_mm: 10.0,
            start_angle_deg: 0.0,
        }
    }

    /// 按文档「设备主材预设」自动初始化新建弹窗默认材料（借鉴 VCAD `mainmt`，编辑已有构件时不覆盖）
    pub fn apply_material_preset(&mut self, preset: &pv_model::MaterialPreset) {
        match self {
            Self::EllipticalHead { edit_id: None, material, .. }
            | Self::Cylinder { edit_id: None, material, .. }
            | Self::Cone { edit_id: None, material, .. }
            | Self::SphericalDishedHead { edit_id: None, material, .. }
            | Self::Skirt { edit_id: None, material, .. }
            | Self::FlatCover { edit_id: None, material, .. }
            | Self::SphereShell { edit_id: None, material, .. }
            | Self::TankBottom { edit_id: None, material, .. }
            | Self::TankRoof { edit_id: None, material, .. }
            | Self::PreWeldClip { edit_id: None, material, .. }
            | Self::StiffeningRing { edit_id: None, material, .. }
            | Self::LiftingLug { edit_id: None, material, .. }
            | Self::Handhole { edit_id: None, material, .. }
            | Self::ExternalJacketOrCoil { edit_id: None, material, .. } => {
                if !preset.shell_plate.trim().is_empty() {
                    *material = preset.shell_plate.clone();
                }
            }
            Self::Nozzle {
                edit_id: None,
                material,
                flange_material,
                repad_material,
                ..
            } => {
                if !preset.nozzle_pipe.trim().is_empty() {
                    *material = preset.nozzle_pipe.clone();
                }
                if !preset.flange_forging.trim().is_empty() {
                    *flange_material = preset.flange_forging.clone();
                }
                if !preset.shell_plate.trim().is_empty() {
                    *repad_material = preset.shell_plate.clone();
                }
            }
            Self::DrainAndVentSet { edit_id: None, material, .. } => {
                if !preset.nozzle_pipe.trim().is_empty() {
                    *material = preset.nozzle_pipe.clone();
                }
            }
            Self::EquipmentFlange { edit_id: None, material, .. }
            | Self::Tubesheet { edit_id: None, material, .. } => {
                if !preset.flange_forging.trim().is_empty() {
                    *material = preset.flange_forging.clone();
                }
            }
            Self::Gasket { edit_id: None, material, .. } => {
                if !preset.gasket.trim().is_empty() {
                    *material = preset.gasket.clone();
                }
            }
            Self::Saddle { edit_id: None, material, .. }
            | Self::SupportLug { edit_id: None, material, .. }
            | Self::SupportLeg { edit_id: None, material, .. }
            | Self::BracketSupport { edit_id: None, material, .. }
            | Self::Platform { edit_id: None, material, .. }
            | Self::Ladder { edit_id: None, material, .. }
            | Self::SphereColumns { edit_id: None, material, .. }
            | Self::HelicalStrake { edit_id: None, material, .. }
            | Self::InsulationSupportRing { edit_id: None, material, .. } => {
                if !preset.support_steel.trim().is_empty() {
                    *material = preset.support_steel.clone();
                }
            }
            Self::ExpansionJoint { edit_id: None, material, .. }
            | Self::SightGlass { edit_id: None, material, .. }
            | Self::TowerInternal { edit_id: None, material, .. }
            | Self::NameplateAndGround { edit_id: None, material, .. }
            | Self::LevelGauge { edit_id: None, material, .. }
            | Self::InternalBaffleOrPipe { edit_id: None, material, .. }
            | Self::SafetyReliefDevice { edit_id: None, material, .. }
            | Self::AgitatorAssembly { edit_id: None, material, .. }
            | Self::BreatherAndArrestor { edit_id: None, material, .. } => {
                if !preset.internal_part.trim().is_empty() {
                    *material = preset.internal_part.clone();
                }
            }
            Self::BatchNozzles { rows, .. }
                if !preset.nozzle_pipe.trim().is_empty() =>
            {
                for r in rows.iter_mut() {
                    r.material = preset.nozzle_pipe.clone();
                }
            }
            _ => {}
        }
    }

    /// 新建换热器 2D 交互式布管画布弹窗
    #[must_use]
    pub fn new_tube_layout(shell_di_mm: f64) -> Self {
        Self::TubeLayout(Box::new(TubeLayoutDialogState::new_default(shell_di_mm)))
    }

    /// 从已有附属件打开二次编辑弹窗（支持接管/人孔/鞍座/支腿/吊耳/视镜/塔内件/换热管束）
    #[must_use]
    pub fn from_attachment(att: &Attachment) -> Option<Self> {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                projection_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                is_manhole,
                flange_spec,
            } => Some(Self::Nozzle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                from_end: false,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
                flange_standard: flange_standard_from_code(&flange_spec.standard),
                flange_type: flange_type_from_code(&flange_spec.flange_type),
                class_rating: flange_spec
                    .class_rating
                    .unwrap_or_else(|| pn_mpa_to_nearest_class(*pn_mpa)),
                facing: if flange_spec.facing.trim().is_empty() {
                    "RF".to_string()
                } else {
                    flange_spec.facing.clone()
                },
                flange_material: flange_spec.flange_material.clone(),
                repad_material: flange_spec.repad_material.clone(),
                internal_projection_mm: flange_spec.internal_projection_mm,
                eccentricity_mm: flange_spec.eccentricity_mm,
                has_blind_flange: flange_spec.has_blind_flange,
                has_elbow: flange_spec.has_elbow,
                service_purpose: flange_spec.service_purpose.clone(),
                reinforce_type: flange_spec.reinforce_type.clone(),
                tilt_angle_deg: flange_spec.tilt_angle_deg,
                elbow_radius_kind: flange_spec.elbow_radius_kind.clone(),
                elbow_orient_deg: flange_spec.elbow_orient_deg,
                manhole_open_dir: flange_spec.manhole_open_dir.clone(),
            }),
            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
                spec,
            } => Some(Self::Saddle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                center_height_mm: *center_height_mm,
                wrap_angle_deg: *wrap_angle_deg,
                width_mm: *width_mm,
                spec: spec.clone(),
            }),
            AttachmentKind::SupportLeg {
                leg_type,
                count,
                leg_height_mm,
                section_size_mm,
                axial_offset_mm,
                start_angle_deg,
                has_repad,
            } => Some(Self::SupportLeg {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                leg_type: *leg_type,
                count: *count,
                leg_height_mm: *leg_height_mm,
                section_size_mm: *section_size_mm,
                axial_offset_mm: *axial_offset_mm,
                start_angle_deg: *start_angle_deg,
                has_repad: *has_repad,
            }),
            AttachmentKind::LiftingLug {
                lug_kind,
                count,
                rated_load_ton,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
            } => Some(Self::LiftingLug {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                lug_kind: *lug_kind,
                count: *count,
                rated_load_ton: *rated_load_ton,
                axial_offset_mm: *axial_offset_mm,
                start_angle_deg: *start_angle_deg,
                projection_mm: *projection_mm,
                sling_angle_deg: 0.0,
                device_dn_mm: 0.0,
                head_thk_mm: 16.0,
                pin_shaft_dia_mm: 0.0,
                head_kind_idx: 0,
            }),
            AttachmentKind::SightGlass {
                glass_kind,
                dn_mm,
                slot_length_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
            } => Some(Self::SightGlass {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                glass_kind: *glass_kind,
                dn_mm: *dn_mm,
                slot_length_mm: *slot_length_mm,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                pn_mpa: *pn_mpa,
            }),
            AttachmentKind::TowerInternal {
                internal_kind,
                axial_start_mm,
                layer_count,
                tray_spacing_mm,
                layer_thickness_mm,
                diameter_mm,
                tray_start_no,
                tray_no_step,
            } => Some(Self::TowerInternal {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                internal_kind: *internal_kind,
                axial_start_mm: *axial_start_mm,
                layer_count: *layer_count,
                tray_spacing_mm: *tray_spacing_mm,
                layer_thickness_mm: *layer_thickness_mm,
                diameter_mm: *diameter_mm,
                tray_start_no: *tray_start_no,
                tray_no_step: *tray_no_step,
            }),
            AttachmentKind::NameplateAndGround {
                axial_offset_mm,
                angle_deg,
                insulation_thickness_mm,
                has_ground_lug,
            } => Some(Self::NameplateAndGround {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                insulation_thickness_mm: *insulation_thickness_mm,
                has_ground_lug: *has_ground_lug,
            }),
            AttachmentKind::LevelGauge {
                dn_mm,
                center_distance_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
                is_magnetic,
            } => Some(Self::LevelGauge {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                center_distance_mm: *center_distance_mm,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                pn_mpa: *pn_mpa,
                is_magnetic: *is_magnetic,
            }),
            AttachmentKind::Handhole {
                dn_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
                is_quick_open,
            } => Some(Self::Handhole {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                pn_mpa: *pn_mpa,
                is_quick_open: *is_quick_open,
            }),
            AttachmentKind::InsulationSupportRing {
                axial_start_mm,
                ring_count,
                ring_spacing_mm,
                ring_width_mm,
                ring_thickness_mm,
            } => Some(Self::InsulationSupportRing {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_start_mm: *axial_start_mm,
                ring_count: *ring_count,
                ring_spacing_mm: *ring_spacing_mm,
                ring_width_mm: *ring_width_mm,
                ring_thickness_mm: *ring_thickness_mm,
            }),
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            } => Some(Self::InternalBaffleOrPipe {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                baffle_kind: *baffle_kind,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                size_mm: *size_mm,
                thickness_mm: *thickness_mm,
            }),
            AttachmentKind::BracketSupport {
                count,
                support_height_mm,
                base_width_mm,
                axial_offset_mm,
                start_angle_deg,
                has_repad,
            } => Some(Self::BracketSupport {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                count: *count,
                support_height_mm: *support_height_mm,
                base_width_mm: *base_width_mm,
                axial_offset_mm: *axial_offset_mm,
                start_angle_deg: *start_angle_deg,
                has_repad: *has_repad,
            }),
            AttachmentKind::SafetyReliefDevice {
                device_kind,
                dn_mm,
                set_pressure_mpa,
                projection_mm,
                axial_offset_mm,
                angle_deg,
            } => Some(Self::SafetyReliefDevice {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                device_kind: *device_kind,
                dn_mm: *dn_mm,
                set_pressure_mpa: *set_pressure_mpa,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
            }),
            AttachmentKind::ExternalJacketOrCoil {
                jacket_kind,
                axial_start_mm,
                jacket_length_mm,
                gap_or_pipe_dn_mm,
                wall_thickness_mm,
                coil_pitch_mm,
            } => Some(Self::ExternalJacketOrCoil {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                jacket_kind: *jacket_kind,
                axial_start_mm: *axial_start_mm,
                jacket_length_mm: *jacket_length_mm,
                gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
                wall_thickness_mm: *wall_thickness_mm,
                coil_pitch_mm: *coil_pitch_mm,
            }),
            AttachmentKind::AgitatorAssembly {
                shaft_diameter_mm,
                shaft_length_mm,
                impeller_diameter_mm,
                impeller_stages,
                motor_power_kw,
                axial_mount_mm,
            } => Some(Self::AgitatorAssembly {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                shaft_diameter_mm: *shaft_diameter_mm,
                shaft_length_mm: *shaft_length_mm,
                impeller_diameter_mm: *impeller_diameter_mm,
                impeller_stages: *impeller_stages,
                motor_power_kw: *motor_power_kw,
                axial_mount_mm: *axial_mount_mm,
            }),
            AttachmentKind::BreatherAndArrestor {
                dn_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                has_flame_arrestor,
            } => Some(Self::BreatherAndArrestor {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_flame_arrestor: *has_flame_arrestor,
            }),
            AttachmentKind::CathodicAnode {
                count,
                anode_length_mm,
                unit_weight_kg,
                axial_start_mm,
                axial_spacing_mm,
            } => Some(Self::CathodicAnode {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                count: *count,
                anode_length_mm: *anode_length_mm,
                unit_weight_kg: *unit_weight_kg,
                axial_start_mm: *axial_start_mm,
                axial_spacing_mm: *axial_spacing_mm,
            }),
            AttachmentKind::DrainAndVentSet {
                dn_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
                has_siphon_or_elbow,
            } => Some(Self::DrainAndVentSet {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                pn_mpa: *pn_mpa,
                has_siphon_or_elbow: *has_siphon_or_elbow,
            }),
            AttachmentKind::SupportLug {
                axial_offset_mm,
                count,
                start_angle_deg,
                slotted_hole,
            } => Some(Self::SupportLug {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                count: *count,
                start_angle_deg: *start_angle_deg,
                slotted_hole: *slotted_hole,
            }),
            AttachmentKind::StiffeningRing {
                axial_offset_mm,
                height_mm,
                thickness_mm,
                section,
            } => Some(Self::StiffeningRing {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                height_mm: *height_mm,
                thickness_mm: *thickness_mm,
                section: section.clone(),
            }),
            AttachmentKind::Platform {
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm,
                is_horizontal_vessel,
            } => Some(Self::Platform {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                elevation_mm: *elevation_mm,
                start_angle_deg: *start_angle_deg,
                sweep_angle_deg: *sweep_angle_deg,
                width_mm: *width_mm,
                guardrail_height_mm: *guardrail_height_mm,
                is_horizontal_vessel: *is_horizontal_vessel,
            }),
            AttachmentKind::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral,
                has_safety_cage,
            } => Some(Self::Ladder {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                start_elevation_mm: *start_elevation_mm,
                end_elevation_mm: *end_elevation_mm,
                angle_deg: *angle_deg,
                width_mm: *width_mm,
                is_spiral: *is_spiral,
                has_safety_cage: *has_safety_cage,
            }),
            AttachmentKind::TubeBundle { .. } => {
                TubeLayoutDialogState::from_attachment(att).map(|s| Self::TubeLayout(Box::new(s)))
            }
            AttachmentKind::SphereColumns {
                count,
                column_od_mm,
                drop_height_mm,
            } => Some(Self::SphereColumns {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                count: *count,
                column_od_mm: *column_od_mm,
                drop_height_mm: *drop_height_mm,
            }),
            AttachmentKind::PreWeldClip {
                count,
                latitude_deg,
                clip_width_mm,
                clip_height_mm,
                azimuths_deg,
            } => Some(Self::PreWeldClip {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                count: *count,
                latitude_deg: *latitude_deg,
                clip_width_mm: *clip_width_mm,
                clip_height_mm: *clip_height_mm,
                azimuth_expr: pv_model::format_azimuth_expression(azimuths_deg),
            }),
            AttachmentKind::HelicalStrake {
                axial_start_mm,
                height_mm,
                pitch_mm,
                starts,
                width_mm,
                thickness_mm,
                start_angle_deg,
            } => Some(Self::HelicalStrake {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_start_mm: *axial_start_mm,
                height_mm: *height_mm,
                pitch_mm: *pitch_mm,
                starts: *starts,
                width_mm: *width_mm,
                thickness_mm: *thickness_mm,
                start_angle_deg: *start_angle_deg,
            }),
        }
    }

    /// 从已有主构件打开编辑弹窗
    #[must_use]
    pub fn from_main_component(mc: &MainComponent) -> Self {
        match &mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => Self::Cylinder {
                edit_id: Some(mc.id),
                insert_before: None,
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
                clad: CladSpec::default(),
                design_cond: ComponentDesignCondition::default(),
            },
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm,
                min_formed_thickness_mm,
                straight_flange_mm,
                flipped,
                standard,
            } => {
                let thinning_pct = if *blank_thickness_mm > 0.0 && *min_formed_thickness_mm > 0.0 {
                    ((1.0 - *min_formed_thickness_mm / *blank_thickness_mm) * 100.0)
                        .clamp(5.0, 25.0)
                } else {
                    15.0
                };
                Self::EllipticalHead {
                    edit_id: Some(mc.id),
                    name: mc.name.clone(),
                    material: mc.material.clone(),
                    di_mm: *inner_diameter_mm,
                    straight_flange_mm: *straight_flange_mm,
                    thickness_mm: *thickness_mm,
                    blank_thickness_mm: *blank_thickness_mm,
                    thinning_pct,
                    flipped: *flipped,
                    standard: standard.clone(),
                    clad: CladSpec::default(),
                    design_cond: ComponentDesignCondition::default(),
                }
            },
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => Self::Cone {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                d1_mm: *d1_mm,
                d2_mm: *d2_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
            },
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count,
                facing,
                pn_mpa,
                flipped,
            } => {
                let flange_type = infer_vessel_flange_type(
                    *pn_mpa,
                    *inner_diameter_mm,
                    *outer_diameter_mm,
                    *height_mm,
                );
                let bolt_dia_mm = StandardsCatalog::find_vessel_flange(
                    flange_type,
                    (*pn_mpa * 10.0).round() as u32,
                    inner_diameter_mm.round() as u32,
                )
                .map(|vf| vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia))
                .unwrap_or(24.0);
                Self::EquipmentFlange {
                    edit_id: Some(mc.id),
                    name: mc.name.clone(),
                    material: mc.material.clone(),
                    flange_type,
                    di_mm: *inner_diameter_mm,
                    do_mm: *outer_diameter_mm,
                    height_mm: *height_mm,
                    bolt_count: *bolt_count,
                    facing: facing.clone(),
                    pn_mpa: *pn_mpa,
                    flipped: *flipped,
                    paired_with_gasket: false,
                    gasket_thickness_mm: 4.5,
                    bolt_dia_mm,
                }
            },
            MainComponentKind::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                thickness_mm,
                crown_radius_mm,
                knuckle_radius_mm,
                straight_flange_mm,
                flipped,
                standard,
            } => Self::SphericalDishedHead {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                head_kind: *head_kind,
                di_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                crown_radius_mm: *crown_radius_mm,
                knuckle_radius_mm: *knuckle_radius_mm,
                straight_flange_mm: *straight_flange_mm,
                flipped: *flipped,
                standard: standard.clone(),
            },
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                wave_pitch_mm,
                ply_count,
                standard,
            } => Self::ExpansionJoint {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
                wave_count: *wave_count,
                wave_height_mm: *wave_height_mm,
                wave_pitch_mm: *wave_pitch_mm,
                ply_count: *ply_count,
                standard: standard.clone(),
            },
            MainComponentKind::Skirt {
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
            } => Self::Skirt {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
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
            },
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
            } => Self::Gasket {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                inner_diameter_mm: *inner_diameter_mm,
                outer_diameter_mm: *outer_diameter_mm,
                thickness_mm: *thickness_mm,
                radial_expand_mm: 0.0,
            },
            MainComponentKind::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                tube_od_mm,
                tube_pitch_mm,
                hole_count,
            } => Self::Tubesheet {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                outer_diameter_mm: *outer_diameter_mm,
                thickness_mm: *thickness_mm,
                tube_od_mm: *tube_od_mm,
                tube_pitch_mm: *tube_pitch_mm,
                hole_count: *hole_count,
            },
            MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => Self::FlatCover {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                outer_diameter_mm: *outer_diameter_mm,
                thickness_mm: *thickness_mm,
            },
            MainComponentKind::SphereShell {
                inner_diameter_mm,
                thickness_mm,
                petal_bands,
            } => Self::SphereShell {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                inner_diameter_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                petal_bands: *petal_bands,
            },
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm,
                slope_ratio,
            } => Self::TankBottom {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                diameter_mm: *diameter_mm,
                plate_thickness_mm: *plate_thickness_mm,
                annular_ring_thickness_mm: *annular_ring_thickness_mm,
                slope_ratio: *slope_ratio,
            },
            MainComponentKind::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            } => Self::TankRoof {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                diameter_mm: *diameter_mm,
                thickness_mm: *thickness_mm,
                roof_kind: *roof_kind,
                rise_height_mm: *rise_height_mm,
            },
        }
    }
}

#[cfg(test)]
mod tests {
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
                (ActiveDialog::Cylinder { edit_id: Some(eid), .. }, "Cylinder") => *eid == id,
                (ActiveDialog::EllipticalHead { edit_id: Some(eid), .. }, "EllipticalHead") => *eid == id,
                (ActiveDialog::Cone { edit_id: Some(eid), .. }, "Cone") => *eid == id,
                (ActiveDialog::EquipmentFlange { edit_id: Some(eid), .. }, "EquipmentFlange") => *eid == id,
                (ActiveDialog::Gasket { edit_id: Some(eid), .. }, "Gasket") => *eid == id,
                (ActiveDialog::Tubesheet { edit_id: Some(eid), .. }, "Tubesheet") => *eid == id,
                (ActiveDialog::SphereShell { edit_id: Some(eid), .. }, "SphereShell") => *eid == id,
                (ActiveDialog::FlatCover { edit_id: Some(eid), .. }, "FlatCover") => *eid == id,
                (ActiveDialog::Skirt { edit_id: Some(eid), .. }, "Skirt") => *eid == id,
                (ActiveDialog::TankBottom { edit_id: Some(eid), .. }, "TankBottom") => *eid == id,
                (ActiveDialog::TankRoof { edit_id: Some(eid), .. }, "TankRoof") => *eid == id,
                (ActiveDialog::SphericalDishedHead { edit_id: Some(eid), .. }, "SphericalDishedHead") => *eid == id,
                (ActiveDialog::ExpansionJoint { edit_id: Some(eid), .. }, "ExpansionJoint") => *eid == id,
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
                    set_pressure_mpa: 1.76,
                    projection_mm: 900.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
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
                    projection_mm: 900.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
                    has_flame_arrestor: true,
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
                    projection_mm: 850.0,
                    axial_offset_mm: 200.0,
                    angle_deg: 180.0,
                    pn_mpa: 1.6,
                    has_siphon_or_elbow: true,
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
            assert!(dlg.is_some(), "附属件 {label} 的 from_attachment 返回了 None");
        }
    }
}
