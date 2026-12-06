//! ActiveDialog 各类参数弹窗的构造函数与主材预设继承逻辑

use super::*;

/// 将项目级默认管法兰标准代码解析为 `(标准代码, FlangeStandard, 是否 Class 体系)`
fn resolve_flange_standard_from_code(raw: &str) -> (String, FlangeStandard, bool) {
    let trimmed = raw.trim();
    if let Some((code, _, std_enum, is_cls)) =
        PIPE_FLANGE_STANDARD_OPTIONS.iter().find(|(code, _, _, _)| {
            code.eq_ignore_ascii_case(trimmed)
                || (trimmed.contains("20623") && code.contains("20623A"))
        })
    {
        return ((*code).to_string(), *std_enum, *is_cls);
    }
    if trimmed.contains("3406") {
        let want_cls = trimmed.to_ascii_lowercase().contains("class");
        if let Some((code, _, std_enum, is_cls)) = PIPE_FLANGE_STANDARD_OPTIONS
            .iter()
            .find(|(c, _, _, is_c)| c.contains("3406") && *is_c == want_cls)
        {
            return ((*code).to_string(), *std_enum, *is_cls);
        }
    }
    if trimmed.contains("20615") || trimmed.to_ascii_uppercase().contains("B16.5") {
        let code = if trimmed.is_empty() {
            "HG/T 20615-2009".to_string()
        } else {
            trimmed.to_string()
        };
        return (code, FlangeStandard::Hgt20615_2009, true);
    }
    (
        if trimmed.is_empty() {
            "HG/T 20592-2009".to_string()
        } else {
            trimmed.to_string()
        },
        FlangeStandard::Hgt20592_2009,
        false,
    )
}

/// 按项目默认等效 PN (MPa) 匹配最接近的 ASME / HG/T 20615 Class 等级
fn nearest_class_rating_for_pn(pn_mpa: f64) -> u32 {
    const RATINGS: [u32; 5] = [150, 300, 600, 900, 1500];
    let mut best = 150;
    let mut best_diff = f64::INFINITY;
    for r in RATINGS {
        let diff = (class_to_pn_mpa(r) - pn_mpa).abs();
        if diff < best_diff {
            best_diff = diff;
            best = r;
        }
    }
    best
}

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
            head_type: "EHA".to_string(),
            forming_method: "冷冲压法".to_string(),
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
            shell_kind: "卷制筒体".to_string(),
            trim_l1_mm: 0.0,
            trim_d1_mm: 0.0,
            trim_l2_mm: 0.0,
            trim_d2_mm: 0.0,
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
            shell_kind: "卷制筒体".to_string(),
            trim_l1_mm: 0.0,
            trim_d1_mm: 0.0,
            trim_l2_mm: 0.0,
            trim_d2_mm: 0.0,
            clad: CladSpec::default(),
            design_cond: ComponentDesignCondition::default(),
        }
    }

    /// 从当前文档回填构件复层与单构件设计条件（编辑态读持久值，新建态继承项目总工况并自动生成防重名顺序编号）
    pub fn hydrate_from_doc(&mut self, doc: &pv_model::PvDocument) {
        self.apply_project_defaults(&doc.meta);
        match self {
            Self::EllipticalHead {
                edit_id,
                clad,
                design_cond,
                head_type,
                forming_method,
                thinning_pct,
                ..
            } => {
                if let Some(id) = *edit_id {
                    *clad = doc.get_clad(id);
                    *design_cond = doc.get_design_cond(id);
                    let extra = doc.get_main_extra_meta(id);
                    if !extra.head_type.trim().is_empty() {
                        *head_type = extra.head_type;
                    }
                    if !extra.forming_method.trim().is_empty() {
                        *forming_method = extra.forming_method;
                    }
                    if extra.thinning_pct > 0.0 {
                        *thinning_pct = extra.thinning_pct;
                    }
                } else {
                    *design_cond = ComponentDesignCondition::from_project_meta(&doc.meta);
                }
            }
            Self::SphericalDishedHead {
                edit_id,
                head_kind,
                head_type,
                ..
            } => {
                let default_type = head_kind.code().to_string();
                if let Some(id) = *edit_id {
                    let extra = doc.get_main_extra_meta(id);
                    *head_type = if extra.head_type.trim().is_empty() {
                        default_type
                    } else {
                        extra.head_type
                    };
                } else {
                    *head_type = default_type;
                }
            }
            Self::Cylinder {
                edit_id,
                clad,
                design_cond,
                shell_kind,
                trim_l1_mm,
                trim_d1_mm,
                trim_l2_mm,
                trim_d2_mm,
                ..
            } => {
                if let Some(id) = *edit_id {
                    *clad = doc.get_clad(id);
                    *design_cond = doc.get_design_cond(id);
                    let extra = doc.get_main_extra_meta(id);
                    if !extra.shell_kind.trim().is_empty() {
                        *shell_kind = extra.shell_kind;
                    }
                    // P1①：还原始/末端不等厚对焊削边参数（0 = 未削边）
                    *trim_l1_mm = extra.cyl_trim_start_len_mm.unwrap_or(0.0);
                    *trim_d1_mm = extra.cyl_trim_start_thk_mm.unwrap_or(0.0);
                    *trim_l2_mm = extra.cyl_trim_end_len_mm.unwrap_or(0.0);
                    *trim_d2_mm = extra.cyl_trim_end_thk_mm.unwrap_or(0.0);
                } else {
                    *design_cond = ComponentDesignCondition::from_project_meta(&doc.meta);
                }
            }
            Self::Cone {
                edit_id: Some(id),
                cone_kind,
                r1_mm,
                r2_mm,
                h1_mm,
                h2_mm,
                eccentric_azimuth_deg,
                flipped,
                ..
            } => {
                let extra = doc.get_main_extra_meta(*id);
                if !extra.cone_kind.trim().is_empty() {
                    *cone_kind = extra.cone_kind;
                }
                if extra.cone_r1_mm > 0.0 {
                    *r1_mm = extra.cone_r1_mm;
                }
                if extra.cone_r2_mm > 0.0 {
                    *r2_mm = extra.cone_r2_mm;
                }
                // 直边高度 0 为用户显式选择（无直边），必须与未设置的 None 区分，往返不得漂移为默认 25 mm
                if let Some(v) = extra.cone_h1_mm {
                    *h1_mm = v;
                }
                if let Some(v) = extra.cone_h2_mm {
                    *h2_mm = v;
                }
                if let Some(az) = extra.cone_eccentric_azimuth_deg {
                    *eccentric_azimuth_deg = az;
                }
                if let Some(f) = extra.cone_flipped {
                    *flipped = f;
                }
            }
            Self::EquipmentFlange {
                edit_id: Some(id),
                flange_type,
                paired_with_gasket,
                gasket_thickness_mm,
                bolt_dia_mm,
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
            } => {
                // E5：设备法兰二次编辑须从侧表还原持久化的标准型式与配对垫片参数，
                // 不得退化为按几何反推（反推仅作侧表缺失时的兜底）
                let extra = doc.get_main_extra_meta(*id);
                if let Some(ft) = vessel_flange_type_from_stored_label(
                    &extra.flange_type_label,
                    &extra.flange_standard,
                ) {
                    *flange_type = ft;
                }
                if let Some(v) = extra.flange_bolt_dia_mm
                    && v > 0.0
                {
                    *bolt_dia_mm = v;
                }
                if let Some(v) = extra.flange_gasket_thickness_mm
                    && v > 0.0
                {
                    *gasket_thickness_mm = v;
                }
                if let Some(p) = extra.flange_paired_with_gasket {
                    *paired_with_gasket = p;
                }
                if let Some(v) = extra.flange_ring_thickness_mm
                    && v > 0.0
                {
                    *ring_thickness_mm = v;
                }
                if let Some(v) = extra.flange_neck_height_h2_mm
                    && v >= 0.0
                {
                    *neck_height_h2_mm = v;
                }
                if let Some(v) = extra.flange_straight_height_h1_mm
                    && v >= 0.0
                {
                    *straight_height_h1_mm = v;
                }
                if let Some(v) = extra.flange_fillet_r_mm
                    && v >= 0.0
                {
                    *fillet_r_mm = v;
                }
                if let Some(v) = extra.flange_facing_d_mm
                    && v > 0.0
                {
                    *facing_d_mm = v;
                }
                if let Some(v) = extra.flange_facing_f1_mm
                    && v >= 0.0
                {
                    *facing_f1_mm = v;
                }
                if let Some(v) = extra.flange_facing_f2_mm
                    && v >= 0.0
                {
                    *facing_f2_mm = v;
                }
                if let Some(v) = extra.flange_facing_f3_mm
                    && v >= 0.0
                {
                    *facing_f3_mm = v;
                }
                if let Some(v) = extra.flange_stud_length_mm
                    && v > 0.0
                {
                    *stud_length_mm = v;
                }
            }
            _ => {}
        }

        // 新建态自动按高惠 PV 风格生成唯一递增名称（如 筒体1/筒体2、SG1/SG2、鞍座1/鞍座2）
        let target_name: Option<&mut String> = match self {
            Self::EllipticalHead {
                edit_id: None,
                name,
                ..
            }
            | Self::Cylinder {
                edit_id: None,
                name,
                ..
            }
            | Self::Cone {
                edit_id: None,
                name,
                ..
            }
            | Self::EquipmentFlange {
                edit_id: None,
                name,
                ..
            }
            | Self::SphericalDishedHead {
                edit_id: None,
                name,
                ..
            }
            | Self::ExpansionJoint {
                edit_id: None,
                name,
                ..
            }
            | Self::Gasket {
                edit_id: None,
                name,
                ..
            }
            | Self::Tubesheet {
                edit_id: None,
                name,
                ..
            }
            | Self::FlatCover {
                edit_id: None,
                name,
                ..
            }
            | Self::Skirt {
                edit_id: None,
                name,
                ..
            }
            | Self::Saddle {
                edit_id: None,
                name,
                ..
            }
            | Self::SupportLug {
                edit_id: None,
                name,
                ..
            }
            | Self::SupportLeg {
                edit_id: None,
                name,
                ..
            }
            | Self::BracketSupport {
                edit_id: None,
                name,
                ..
            }
            | Self::StiffeningRing {
                edit_id: None,
                name,
                ..
            }
            | Self::LiftingLug {
                edit_id: None,
                name,
                ..
            }
            | Self::SightGlass {
                edit_id: None,
                name,
                ..
            }
            | Self::TowerInternal {
                edit_id: None,
                name,
                ..
            }
            | Self::NameplateAndGround {
                edit_id: None,
                name,
                ..
            }
            | Self::LevelGauge {
                edit_id: None,
                name,
                ..
            }
            | Self::Handhole {
                edit_id: None,
                name,
                ..
            }
            | Self::InsulationSupportRing {
                edit_id: None,
                name,
                ..
            }
            | Self::InternalBaffleOrPipe {
                edit_id: None,
                name,
                ..
            }
            | Self::SafetyReliefDevice {
                edit_id: None,
                name,
                ..
            }
            | Self::ExternalJacketOrCoil {
                edit_id: None,
                name,
                ..
            }
            | Self::AgitatorAssembly {
                edit_id: None,
                name,
                ..
            }
            | Self::BreatherAndArrestor {
                edit_id: None,
                name,
                ..
            }
            | Self::CathodicAnode {
                edit_id: None,
                name,
                ..
            }
            | Self::DrainAndVentSet {
                edit_id: None,
                name,
                ..
            }
            | Self::CustomPart {
                edit_id: None,
                name,
                ..
            }
            | Self::Platform {
                edit_id: None,
                name,
                ..
            }
            | Self::Ladder {
                edit_id: None,
                name,
                ..
            }
            | Self::SphereShell {
                edit_id: None,
                name,
                ..
            }
            | Self::TankBottom {
                edit_id: None,
                name,
                ..
            }
            | Self::TankRoof {
                edit_id: None,
                name,
                ..
            }
            | Self::SphereColumns {
                edit_id: None,
                name,
                ..
            }
            | Self::PreWeldClip {
                edit_id: None,
                name,
                ..
            }
            | Self::HelicalStrake {
                edit_id: None,
                name,
                ..
            } => Some(name),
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
            cone_kind: "正锥".to_string(),
            r1_mm: 0.0,
            r2_mm: 0.0,
            h1_mm: 25.0,
            h2_mm: 25.0,
            eccentric_azimuth_deg: 0.0,
            flipped: false,
        }
    }

    /// 新建设备法兰弹窗（默认按 NB/T 47023 长颈对焊法兰查表初始化，支持配对法兰与螺柱自动算长）
    #[must_use]
    pub fn new_flange(di_mm: f64) -> Self {
        let pn_mpa = 1.6_f64;
        let pn_bar = (pn_mpa * 10.0).round() as u32;
        let dn_u32 = di_mm.round() as u32;
        let (flange_type, do_mm, height_mm, bolt_count, bolt_dia_mm) =
            StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, pn_bar, dn_u32)
                .or_else(|| {
                    StandardsCatalog::find_vessel_flange(
                        VesselFlangeType::TypeBFlatWeld,
                        pn_bar,
                        dn_u32,
                    )
                })
                .or_else(|| {
                    StandardsCatalog::find_vessel_flange(
                        VesselFlangeType::TypeAFlatWeld,
                        pn_bar,
                        dn_u32,
                    )
                })
                .map(|vf| {
                    (
                        vf.flange_type,
                        vf.flange_od,
                        vf.total_height_h,
                        vf.bolt_count,
                        vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia),
                    )
                })
                .unwrap_or((
                    VesselFlangeType::LongWeldNeck,
                    di_mm + 200.0,
                    130.0,
                    32,
                    24.0,
                ));
        let details = vessel_flange_detail_defaults(
            flange_type,
            di_mm,
            do_mm,
            height_mm,
            "RF",
            pn_mpa,
            4.5,
            bolt_dia_mm,
        );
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
            ring_thickness_mm: details.ring_thickness_mm,
            neck_height_h2_mm: details.neck_height_h2_mm,
            straight_height_h1_mm: details.straight_height_h1_mm,
            fillet_r_mm: details.fillet_r_mm,
            facing_d_mm: details.facing_d_mm,
            facing_f1_mm: details.facing_f1_mm,
            facing_f2_mm: details.facing_f2_mm,
            facing_f3_mm: details.facing_f3_mm,
            stud_length_mm: details.stud_length_mm,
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
            head_type: "THA".to_string(),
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
            section_size_mm: 90.0,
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
            glass_material: "钢化硼硅玻璃".to_string(),
            flange_material: String::new(),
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
            support_ring_width_mm: 50.0,
            support_ring_thickness_mm: 10.0,
            downcomer_thickness_mm: 6.0,
            packing_material: String::new(),
            packing_bulk_density_kg_m3: 0.0,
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
            has_drain_valve: true,
            has_heat_tracing: false,
            has_remote_transmitter: false,
        }
    }

    /// 新建手孔/回转盖快开手孔弹窗（HG/T 21528~21535-2014）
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
            outlet_dn_mm: 0.0,
            set_pressure_mpa: 1.65,
            projection_mm: (di_mm * 0.5 + 220.0).max(520.0),
            axial_offset_mm: 450.0,
            angle_deg: 0.0,
            axial_datum: AxialDatum::default(),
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
            outlet_dn_mm: 0.0,
            projection_mm: (di_mm * 0.5 + 220.0).max(520.0),
            axial_offset_mm: 650.0,
            angle_deg: 0.0,
            has_flame_arrestor: true,
            axial_datum: AxialDatum::default(),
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
            outlet_dn_mm: 0.0,
            projection_mm: (di_mm * 0.5 + 180.0).max(480.0),
            axial_offset_mm: 550.0,
            angle_deg: 180.0,
            pn_mpa: 1.6,
            has_siphon_or_elbow: true,
            elbow_drop_height_mm: 0.0,
            has_skirt_sleeve: false,
            axial_datum: AxialDatum::default(),
        }
    }

    pub fn new_custom_part(di_mm: f64) -> Self {
        Self::CustomPart {
            edit_id: None,
            name: "自定义件1".to_string(),
            part_no: "STD-CUST-01".to_string(),
            material: "Q235B".to_string(),
            shape_mode: 0,
            length_mm: 240.0,
            width_mm: 180.0,
            height_mm: 160.0,
            od_mm: 220.0,
            id_mm: 180.0,
            profile_text: "60,0
110,40
90,140
60,180"
                .to_string(),
            mesh_path: String::new(),
            mesh_scale: 1.0,
            imported_brep: None,
            add_cylindrical_cut: false,
            cut_origin_mm: [0.0, 0.0, -1.0],
            cut_radius_mm: 10.0,
            cut_height_mm: 250.0,
            axial_offset_mm: 800.0,
            angle_deg: 90.0,
            radial_offset_mm: (di_mm * 0.5 + 120.0).max(400.0),
            rot_deg: [0.0, 0.0, 0.0],
            use_override_weight: false,
            override_weight_kg: 15.0,
            is_purchased: false,
            remark: String::new(),
        }
    }

    /// 新建接管或人孔弹窗
    #[must_use]
    pub fn new_nozzle(is_manhole: bool) -> Self {
        Self::Nozzle {
            edit_id: None,
            name: if is_manhole {
                "M1".to_string()
            } else {
                "N4".to_string()
            },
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
            flange_standard_code: "HG/T 20592-2009".to_string(),
            flange_type: FlangeType::WeldNeck,
            flange_type_raw: "WN".to_string(),
            class_rating: 150,
            facing: "RF".to_string(),
            flange_material: "16MnIII".to_string(),
            repad_material: "Q345R".to_string(),
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: is_manhole,
            has_mating_fasteners: false,
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: if is_manhole {
                "补强圈".to_string()
            } else {
                String::new()
            },
            tilt_angle_deg: 90.0,
            elbow_radius_kind: "LR".to_string(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: "垂直左开".to_string(),
            manhole_open_angle_deg: 0.0,
            manhole_standard: if is_manhole {
                "HG/T 21517-2014".to_string()
            } else {
                String::new()
            },
            manhole_facing: "RF".to_string(),
            generate_part_drawing: is_manhole,
        }
    }

    /// 智能上下文新建接管/人孔弹窗（自动递增位号、继承主壳体材料、项目默认法兰标准与公称压力）
    #[must_use]
    pub fn new_nozzle_smart(app: &PvStudioApp, is_manhole: bool) -> Self {
        let di = app.suggested_diameter_mm();
        let meta_opt = app.engine.current().map(|t| &t.doc.meta);
        let pipe_mat = meta_opt
            .map(|m| m.material_preset.nozzle_pipe.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| primary_shell_material(app))
            .unwrap_or_else(|| "Q345R".to_string());
        let repad_mat = meta_opt
            .map(|m| m.material_preset.shell_plate.clone())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| primary_shell_material(app))
            .unwrap_or_else(|| "Q345R".to_string());
        let (std_code, std_enum, is_cls) = meta_opt
            .map(|m| resolve_flange_standard_from_code(&m.default_flange_standard))
            .unwrap_or_else(|| {
                (
                    "HG/T 20592-2009".to_string(),
                    FlangeStandard::Hgt20592_2009,
                    false,
                )
            });
        let pn_mpa = meta_opt
            .map(|m| m.default_pn_mpa)
            .filter(|p| *p > 0.0)
            .unwrap_or(if is_cls { 2.0 } else { 1.6 });
        let class_rating = if is_cls {
            nearest_class_rating_for_pn(pn_mpa)
        } else {
            150
        };
        let tag = suggest_next_nozzle_tag(app, is_manhole);
        let proj = (di * 0.5 + 260.0).max(500.0);
        Self::Nozzle {
            edit_id: None,
            name: tag,
            material: pipe_mat,
            dn_mm: if is_manhole { 450.0 } else { 150.0 },
            projection_mm: proj,
            wall_thickness_mm: if is_manhole { 12.0 } else { 8.0 },
            axial_offset_mm: 600.0,
            from_end: false,
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa,
            is_manhole,
            flange_standard: std_enum,
            flange_standard_code: std_code,
            flange_type: FlangeType::WeldNeck,
            flange_type_raw: "WN".to_string(),
            class_rating,
            facing: "RF".to_string(),
            flange_material: meta_opt
                .map(|m| m.material_preset.flange_forging.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "16MnIII".to_string()),
            repad_material: repad_mat,
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: is_manhole,
            has_mating_fasteners: false,
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: if is_manhole {
                "补强圈".to_string()
            } else {
                String::new()
            },
            tilt_angle_deg: 90.0,
            elbow_radius_kind: "LR".to_string(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: "垂直左开".to_string(),
            manhole_open_angle_deg: 0.0,
            manhole_standard: if is_manhole {
                "HG/T 21517-2014".to_string()
            } else {
                String::new()
            },
            manhole_facing: "RF".to_string(),
            generate_part_drawing: is_manhole,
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
            has_fall_arrester: false,
            intermediate_platform_elevations_mm: Vec::new(),
            standard_code: if is_spiral {
                "GB 4053.2-2009"
            } else {
                "GB 4053.1-2009"
            }
            .to_string(),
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

    /// 新建统一「管口表管理工作台」弹窗（票 4 T4-B：合并批量管口导入 + 管口表双向联动）
    #[must_use]
    pub fn new_nozzle_workbench(doc: &pv_model::PvDocument, di_mm: f64, tab: usize) -> Self {
        /// 预置行包装为解析行（标注全默认 = 全部显式值，不标默认/推断）
        fn preset_row(spec: BatchNozzleSpec) -> pv_engine::BatchNozzleRowParsed {
            pv_engine::BatchNozzleRowParsed {
                spec,
                annotations: pv_engine::BatchNozzleRowAnnotations::default(),
            }
        }
        let proj = (di_mm * 0.5 + 320.0).max(650.0);
        Self::NozzleWorkbench {
            schedule_rows: extract_nozzle_schedule(doc),
            new_rows: vec![
                preset_row(BatchNozzleSpec {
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
                }),
                preset_row(BatchNozzleSpec {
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
                }),
                preset_row(BatchNozzleSpec {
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
                }),
            ],
            csv_paste: "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料,法兰标准,型式,密封面\nV1,80,950,6,300,0,0,1.6,20#,HG/T 20592-2009,WN,RF\nD1,100,950,8,1700,180,0,1.6,20#,HG/T 20592-2009,SO,RF".to_string(),
            csv_file_path: crate::default_output_file_path("nozzles.csv"),
            precheck: tools::nozzle_workbench::NozzleCsvPrecheck::default(),
            tab: tab.min(1),
            last_outcome: String::new(),
        }
    }

    /// 新建统一「工程计算器」弹窗——初始停在「标准公式计算书」页签
    #[must_use]
    pub fn new_formula_calculator(report: pv_engine::FormulaReport, decimals: usize) -> Self {
        Self::EngineeringCalculator {
            active_tab: 0,
            report: Some(report),
            math_mode: true,
            decimals,
            export_hint: String::new(),
            custom_title: "圆筒内压计算厚度".to_string(),
            custom_expr: "P * D / (2 * S * phi - P) + C".to_string(),
            custom_unit: "mm".to_string(),
            custom_vars: vec![
                ("P".to_string(), 1.6),
                ("D".to_string(), 1200.0),
                ("S".to_string(), 170.0),
                ("phi".to_string(), 1.0),
                ("C".to_string(), 2.8),
            ],
        }
    }

    /// 新建统一「工程计算器」弹窗——初始停在「自定义表达式」页签
    #[must_use]
    pub fn new_custom_calculator(
        custom_title: String,
        custom_expr: String,
        custom_unit: String,
        custom_vars: Vec<(String, f64)>,
    ) -> Self {
        Self::EngineeringCalculator {
            active_tab: 1,
            report: None,
            math_mode: true,
            decimals: 3,
            export_hint: String::new(),
            custom_title,
            custom_expr,
            custom_unit,
            custom_vars,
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

    /// 仅新建态自动继承当前项目级默认法兰标准、公称压力与 7 部位主材预设（编辑已有构件时不覆盖）
    pub fn apply_project_defaults(&mut self, meta: &pv_model::ProjectMeta) {
        self.apply_material_preset(&meta.material_preset);
        let (std_code, std_enum, is_cls) =
            resolve_flange_standard_from_code(&meta.default_flange_standard);
        match self {
            Self::Nozzle {
                edit_id: None,
                flange_standard,
                flange_standard_code,
                flange_type,
                flange_type_raw,
                class_rating,
                pn_mpa,
                ..
            } => {
                *flange_standard_code = std_code;
                *flange_standard = std_enum;
                let allowed = flange_types_for_standard(std_enum);
                if !allowed.contains(flange_type) {
                    *flange_type = FlangeType::WeldNeck;
                    *flange_type_raw = "WN".to_string();
                }
                if meta.default_pn_mpa > 0.0 {
                    *pn_mpa = meta.default_pn_mpa;
                }
                if is_cls && *pn_mpa > 0.0 {
                    *class_rating = nearest_class_rating_for_pn(*pn_mpa);
                }
            }
            Self::EquipmentFlange {
                edit_id: None,
                pn_mpa,
                ..
            } if meta.default_pn_mpa > 0.0 => {
                *pn_mpa = meta.default_pn_mpa;
            }
            _ => {}
        }
    }

    /// 按文档「设备主材预设」自动初始化新建弹窗默认材料（借鉴 VCAD `mainmt`，编辑已有构件时不覆盖）
    pub fn apply_material_preset(&mut self, preset: &pv_model::MaterialPreset) {
        match self {
            Self::EllipticalHead {
                edit_id: None,
                material,
                ..
            }
            | Self::Cylinder {
                edit_id: None,
                material,
                ..
            }
            | Self::Cone {
                edit_id: None,
                material,
                ..
            }
            | Self::SphericalDishedHead {
                edit_id: None,
                material,
                ..
            }
            | Self::Skirt {
                edit_id: None,
                material,
                ..
            }
            | Self::FlatCover {
                edit_id: None,
                material,
                ..
            }
            | Self::SphereShell {
                edit_id: None,
                material,
                ..
            }
            | Self::TankBottom {
                edit_id: None,
                material,
                ..
            }
            | Self::TankRoof {
                edit_id: None,
                material,
                ..
            }
            | Self::PreWeldClip {
                edit_id: None,
                material,
                ..
            }
            | Self::StiffeningRing {
                edit_id: None,
                material,
                ..
            }
            | Self::LiftingLug {
                edit_id: None,
                material,
                ..
            }
            | Self::Handhole {
                edit_id: None,
                material,
                ..
            }
            | Self::ExternalJacketOrCoil {
                edit_id: None,
                material,
                ..
            } => {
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
            Self::CustomPart {
                edit_id: None,
                material,
                ..
            } => {
                *material = preset.support_steel.clone();
            }
            Self::DrainAndVentSet {
                edit_id: None,
                material,
                ..
            } => {
                if !preset.nozzle_pipe.trim().is_empty() {
                    *material = preset.nozzle_pipe.clone();
                }
            }
            Self::EquipmentFlange {
                edit_id: None,
                material,
                ..
            }
            | Self::Tubesheet {
                edit_id: None,
                material,
                ..
            } => {
                if !preset.flange_forging.trim().is_empty() {
                    *material = preset.flange_forging.clone();
                }
            }
            Self::Gasket {
                edit_id: None,
                material,
                ..
            } => {
                if !preset.gasket.trim().is_empty() {
                    *material = preset.gasket.clone();
                }
            }
            Self::Saddle {
                edit_id: None,
                material,
                ..
            }
            | Self::SupportLug {
                edit_id: None,
                material,
                ..
            }
            | Self::SupportLeg {
                edit_id: None,
                material,
                ..
            }
            | Self::BracketSupport {
                edit_id: None,
                material,
                ..
            }
            | Self::Platform {
                edit_id: None,
                material,
                ..
            }
            | Self::Ladder {
                edit_id: None,
                material,
                ..
            }
            | Self::SphereColumns {
                edit_id: None,
                material,
                ..
            }
            | Self::HelicalStrake {
                edit_id: None,
                material,
                ..
            }
            | Self::InsulationSupportRing {
                edit_id: None,
                material,
                ..
            } => {
                if !preset.support_steel.trim().is_empty() {
                    *material = preset.support_steel.clone();
                }
            }
            Self::ExpansionJoint {
                edit_id: None,
                material,
                ..
            }
            | Self::SightGlass {
                edit_id: None,
                material,
                ..
            }
            | Self::TowerInternal {
                edit_id: None,
                material,
                ..
            }
            | Self::NameplateAndGround {
                edit_id: None,
                material,
                ..
            }
            | Self::LevelGauge {
                edit_id: None,
                material,
                ..
            }
            | Self::InternalBaffleOrPipe {
                edit_id: None,
                material,
                ..
            }
            | Self::SafetyReliefDevice {
                edit_id: None,
                material,
                ..
            }
            | Self::AgitatorAssembly {
                edit_id: None,
                material,
                ..
            }
            | Self::BreatherAndArrestor {
                edit_id: None,
                material,
                ..
            } => {
                if !preset.internal_part.trim().is_empty() {
                    *material = preset.internal_part.clone();
                }
            }
            Self::NozzleWorkbench { new_rows, .. } if !preset.nozzle_pipe.trim().is_empty() => {
                for r in new_rows.iter_mut() {
                    r.spec.material = preset.nozzle_pipe.clone();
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
}

#[cfg(test)]
#[path = "constructors_tests.rs"]
mod tests;

#[cfg(test)]
mod t2a_defaults_tests {
    use super::*;

    #[test]
    fn test_new_nozzle_and_saddle_inherit_project_defaults() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.default_flange_standard = "HG/T 20615-2009".to_string();
        doc.meta.default_pn_mpa = 5.0;
        doc.meta.material_preset = pv_model::MaterialPreset {
            shell_plate: "S31603".to_string(),
            nozzle_pipe: "S31603".to_string(),
            flange_forging: "S31603(锻)".to_string(),
            fastener_bolt: "35CrMoA".to_string(),
            gasket: "PTFE包覆垫".to_string(),
            support_steel: "Q355B".to_string(),
            internal_part: "S31603".to_string(),
            clad_layer: "S31603".to_string(),
        };

        let mut nozzle = ActiveDialog::new_nozzle(false);
        nozzle.hydrate_from_doc(&doc);
        assert!(matches!(nozzle, ActiveDialog::Nozzle { .. }));
        if let ActiveDialog::Nozzle {
            material,
            flange_material,
            repad_material,
            flange_standard,
            flange_standard_code,
            class_rating,
            pn_mpa,
            ..
        } = nozzle
        {
            assert_eq!(material, "S31603");
            assert_eq!(flange_material, "S31603(锻)");
            assert_eq!(repad_material, "S31603");
            assert_eq!(flange_standard, FlangeStandard::Hgt20615_2009);
            assert_eq!(flange_standard_code, "HG/T 20615-2009");
            assert_eq!(class_rating, 300, "5.0MPa 美标应自动匹配 CL300");
            assert!((pn_mpa - 5.0).abs() < 1e-9);
        }

        // SH/T 3406-2022 必须归一化匹配下拉可选列表代码 "SH/T 3406-2022 (PN)"
        let (sh_code, _, sh_cls) = resolve_flange_standard_from_code("SH/T 3406-2022");
        assert_eq!(sh_code, "SH/T 3406-2022 (PN)");
        assert!(!sh_cls);

        let unknown_standard = "未知标准 123";
        let (unknown_code, _, unknown_is_class) =
            resolve_flange_standard_from_code(unknown_standard);
        assert_eq!(unknown_code, unknown_standard);
        assert!(!unknown_is_class);
        assert_eq!(
            flange_standard_label_by_code(&unknown_code, FlangeStandard::Hgt20592_2009),
            unknown_standard,
            "未知标准应显示原值，不得显示为 HG/T 20592"
        );
        assert!(flange_type_from_code("未知型式").is_none());

        let mut manhole = ActiveDialog::new_nozzle(true);
        manhole.hydrate_from_doc(&doc);
        assert!(matches!(manhole, ActiveDialog::Nozzle { .. }));
        if let ActiveDialog::Nozzle {
            material,
            flange_standard_code,
            ..
        } = manhole
        {
            assert_eq!(material, "S31603");
            assert_eq!(flange_standard_code, "HG/T 20615-2009");
        }

        let mut saddle = ActiveDialog::new_saddle(1600.0);
        saddle.hydrate_from_doc(&doc);
        assert!(matches!(saddle, ActiveDialog::Saddle { .. }));
        if let ActiveDialog::Saddle { material, .. } = saddle {
            assert_eq!(material, "Q355B");
        }

        let mut flange = ActiveDialog::new_flange(1600.0);
        flange.hydrate_from_doc(&doc);
        assert!(matches!(flange, ActiveDialog::EquipmentFlange { .. }));
        if let ActiveDialog::EquipmentFlange {
            material, pn_mpa, ..
        } = flange
        {
            assert_eq!(material, "S31603(锻)");
            assert!((pn_mpa - 5.0).abs() < 1e-9);
        }

        let mut gasket = ActiveDialog::new_gasket(1600.0);
        gasket.hydrate_from_doc(&doc);
        assert!(matches!(gasket, ActiveDialog::Gasket { .. }));
        if let ActiveDialog::Gasket { material, .. } = gasket {
            assert_eq!(material, "PTFE包覆垫");
        }

        for mut sup in [
            ActiveDialog::new_support_leg(),
            ActiveDialog::new_support_lug(),
            ActiveDialog::new_platform(false),
            ActiveDialog::new_ladder(false),
        ] {
            sup.hydrate_from_doc(&doc);
            let mat = match sup {
                ActiveDialog::SupportLeg { material, .. }
                | ActiveDialog::SupportLug { material, .. }
                | ActiveDialog::Platform { material, .. }
                | ActiveDialog::Ladder { material, .. } => material,
                _ => String::new(),
            };
            assert_eq!(mat, "Q355B");
        }
    }
}
