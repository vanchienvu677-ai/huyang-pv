//! 高惠三段式参数对话框（左表单 + 右蓝色矢量尺寸示意图 + 底部实时计算查询）
//! 以及 SolidCraft 风格快捷命令面板（按 S 呼出）

use crate::HuyangPvApp;
use crate::dialog_helpers::{
    DialogAction, active_material_preset, dialog_footer_ui, exact_gb150_material,
    material_picker_ui, next_incremented_tag, primary_shell_material, render_parent_el_banner,
    resolve_parent_context, show_flat_cover_dialog, show_gasket_dialog, show_ladder_dialog,
    show_platform_dialog, show_skirt_dialog, show_stiffening_ring_dialog, show_support_lug_dialog,
    show_tubesheet_dialog, suggest_next_nozzle_tag,
};
use crate::tube_layout_dialog::{TubeLayoutDialogState, show_tube_layout_window};
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Vec2};
use pv_engine::{
    BatchNozzleSpec, EngineCommand, EquipmentWizardSpec, PvEngine, StrengthEstimator,
    WizardEquipmentType,
};
use pv_geom::formulas;
use pv_model::{
    Attachment, AttachmentKind, InternalBaffleKind, JacketKind, LegType, LiftingLugKind,
    MainComponent, MainComponentKind, NodeId, Orientation, PartVisual, SafetyReliefKind,
    SightGlassKind, SphericalHeadKind, TowerInternalKind, spherical_head_dome_height_mm,
};
use pv_standards::{StandardsCatalog, VesselFlangeType};
use pv_ui_kit::{diagrams, theme};
use pv_viewport::BackgroundConfig;

/// 当前激活弹窗类型
#[derive(Debug, Clone)]
pub enum ActiveDialog {
    /// 1:1 复刻高惠官方手册第 9 页：椭圆封头三段式参数对话框
    EllipticalHead {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        di_mm: f64,
        straight_flange_mm: f64,
        thickness_mm: f64,
        blank_thickness_mm: f64,
        thinning_pct: f64,
        flipped: bool,
        standard: String,
    },
    /// 筒体三段式参数对话框（支持末尾顺接或指定主构件前插入）
    Cylinder {
        edit_id: Option<NodeId>,
        insert_before: Option<(usize, usize)>,
        name: String,
        material: String,
        di_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
    },
    /// 锥壳变径段对话框
    Cone {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        d1_mm: f64,
        d2_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
    },
    /// 设备法兰对话框（支持配对法兰与螺柱总长/一侧露头自动算长，对齐高惠 4.3 节）
    EquipmentFlange {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        di_mm: f64,
        do_mm: f64,
        height_mm: f64,
        bolt_count: u32,
        facing: String,
        pn_mpa: f64,
        paired_with_gasket: bool,
        gasket_thickness_mm: f64,
        bolt_dia_mm: f64,
    },
    /// 球形 / 碟形 / 球冠形封头三段式参数对话框（GB/T 25198）
    SphericalDishedHead {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        head_kind: SphericalHeadKind,
        di_mm: f64,
        thickness_mm: f64,
        crown_radius_mm: f64,
        knuckle_radius_mm: f64,
        straight_flange_mm: f64,
        flipped: bool,
        standard: String,
    },
    /// 金属波纹管膨胀节三段式参数对话框（GB/T 16749）
    ExpansionJoint {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        di_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
        wave_count: u32,
        wave_height_mm: f64,
        wave_pitch_mm: f64,
        ply_count: u32,
        standard: String,
    },
    /// A/C 型立式支腿参数对话框（NB/T 47065.2）
    SupportLeg {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        leg_type: LegType,
        count: u32,
        leg_height_mm: f64,
        section_size_mm: f64,
        axial_offset_mm: f64,
        start_angle_deg: f64,
        has_repad: bool,
    },
    /// 吊耳 / 轴耳 / 顶板吊耳参数对话框（HG/T 21574）
    LiftingLug {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        lug_kind: LiftingLugKind,
        count: u32,
        rated_load_ton: f64,
        axial_offset_mm: f64,
        start_angle_deg: f64,
        projection_mm: f64,
    },
    /// 圆形 / 长圆形视镜参数对话框（HG/T 21619~21620）
    SightGlass {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        glass_kind: SightGlassKind,
        dn_mm: f64,
        slot_length_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        pn_mpa: f64,
    },
    /// 塔盘 / 填料层 / 丝网除沫器参数对话框
    TowerInternal {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        internal_kind: TowerInternalKind,
        axial_start_mm: f64,
        layer_count: u32,
        tray_spacing_mm: f64,
        layer_thickness_mm: f64,
        diameter_mm: f64,
    },
    /// 铭牌座与静电接地极参数对话框（TSG 21-2016）
    NameplateAndGround {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        angle_deg: f64,
        insulation_thickness_mm: f64,
        has_ground_lug: bool,
    },
    /// 磁翻板 / 玻璃板液位计参数对话框（HG/T 21584-2016）
    LevelGauge {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        center_distance_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        pn_mpa: f64,
        is_magnetic: bool,
    },
    /// 手孔 / 回转盖快开手孔参数对话框（HG/T 21528-2005）
    Handhole {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        pn_mpa: f64,
        is_quick_open: bool,
    },
    /// 保温支承圈参数对话框（HG/T 20583-2020）
    InsulationSupportRing {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_start_mm: f64,
        ring_count: u32,
        ring_spacing_mm: f64,
        ring_width_mm: f64,
        ring_thickness_mm: f64,
    },
    /// 入口防冲板 / 破涡器 / 液体分布管参数对话框（HG/T 20583 / GB/T 151）
    InternalBaffleOrPipe {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        baffle_kind: InternalBaffleKind,
        axial_offset_mm: f64,
        angle_deg: f64,
        size_mm: f64,
        thickness_mm: f64,
    },
    /// 支承式支座参数对话框（NB/T 47065.4-2018）
    BracketSupport {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        count: u32,
        support_height_mm: f64,
        base_width_mm: f64,
        axial_offset_mm: f64,
        start_angle_deg: f64,
        has_repad: bool,
    },
    /// 安全阀 / 爆破片参数对话框（GB/T 12243 / GB/T 567）
    SafetyReliefDevice {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        device_kind: SafetyReliefKind,
        dn_mm: f64,
        set_pressure_mpa: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
    },
    /// 整体夹套 / 外半管盘管 / 蜂窝夹套参数对话框
    ExternalJacketOrCoil {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        jacket_kind: JacketKind,
        axial_start_mm: f64,
        jacket_length_mm: f64,
        gap_or_pipe_dn_mm: f64,
        wall_thickness_mm: f64,
        coil_pitch_mm: f64,
    },
    /// 顶置搅拌器总成参数对话框（HG/T 20569-2013）
    AgitatorAssembly {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        shaft_diameter_mm: f64,
        shaft_length_mm: f64,
        impeller_diameter_mm: f64,
        impeller_stages: u32,
        motor_power_kw: f64,
        axial_mount_mm: f64,
    },
    /// 呼吸阀 + 阻火器组件参数对话框
    BreatherAndArrestor {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        has_flame_arrestor: bool,
    },
    /// 牺牲阳极块组参数对话框（GB/T 4948-2002）
    CathodicAnode {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        count: u32,
        anode_length_mm: f64,
        unit_weight_kg: f64,
        axial_start_mm: f64,
        axial_spacing_mm: f64,
    },
    /// 排净口 / 放空口 / 虹吸弯管组件参数对话框
    DrainAndVentSet {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        pn_mpa: f64,
        has_siphon_or_elbow: bool,
    },
    /// 工艺接管 / 人孔对话框（支持新建挂载与二次编辑）
    Nozzle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        wall_thickness_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        has_repad: bool,
        pn_mpa: f64,
        is_manhole: bool,
    },
    /// 卧式鞍座对话框（支持新建挂载与二次编辑）
    Saddle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        center_height_mm: f64,
        wrap_angle_deg: f64,
        width_mm: f64,
    },
    /// 多装配点精确定位与组合复制弹窗（汽包/液包/重叠式换热器）
    AssemblyPointEditor {
        assembly_index: usize,
        name: String,
        origin_mm: [f64; 3],
        is_vertical: bool,
        dup_offset_mm: [f64; 3],
    },
    /// 1:1 复刻高惠说明书 4.6 节：向导式设备建模弹窗
    EquipmentWizard(EquipmentWizardSpec),
    /// 1:1 复刻高惠说明书 4.6 节：批量管口表编辑与 CSV 一键导入弹窗
    BatchNozzles {
        rows: Vec<BatchNozzleSpec>,
        csv_paste: String,
        csv_file_path: String,
    },
    /// 1:1 复刻高惠手册第 7 页 `Dlg_Config` 视口背景设置弹窗
    ViewportConfig(BackgroundConfig),
    /// 1:1 复刻高惠手册第 8 页：X/Y/Z 独立三向正反向剖视图控制弹窗
    TriClip,
    /// 1:1 复刻高惠手册第 25 页：换热器 2D 交互式布管画布弹窗
    TubeLayout(Box<TubeLayoutDialogState>),
    /// 塔器裙座参数对话框（NB/T 47041，支持圆筒/圆锥与搭接下封头）
    Skirt {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        top_diameter_mm: f64,
        bottom_diameter_mm: f64,
        thickness_mm: f64,
        height_mm: f64,
        overlap_bottom_head: bool,
        base_ring_od_mm: f64,
        base_ring_thickness_mm: f64,
        anchor_bolt_count: u32,
        anchor_bolt_size: String,
        anchor_bolt_circle_mm: f64,
    },
    /// 法兰垫片参数对话框（对齐高惠 4.3e 径向扩大）
    Gasket {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        inner_diameter_mm: f64,
        outer_diameter_mm: f64,
        thickness_mm: f64,
        radial_expand_mm: f64,
    },
    /// 固定管板参数对话框（对齐高惠 4.5a 实心毛重/开孔净重）
    Tubesheet {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        outer_diameter_mm: f64,
        thickness_mm: f64,
        tube_od_mm: f64,
        tube_pitch_mm: f64,
        hole_count: u32,
    },
    /// 平盖封头参数对话框
    FlatCover {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        outer_diameter_mm: f64,
        thickness_mm: f64,
    },
    /// 立式耳座参数对话框（NB/T 47065.3）
    SupportLug {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        count: u32,
        start_angle_deg: f64,
        slotted_hole: bool,
    },
    /// 外压加强圈参数对话框（GB/T 150.3）
    StiffeningRing {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        height_mm: f64,
        thickness_mm: f64,
    },
    /// 塔器/卧式操作平台参数对话框（HG/T 21543）
    Platform {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        elevation_mm: f64,
        start_angle_deg: f64,
        sweep_angle_deg: f64,
        width_mm: f64,
        guardrail_height_mm: f64,
        is_horizontal_vessel: bool,
    },
    /// 钢直梯/螺旋盘梯参数对话框（GB 4053.1 / HG/T 21543）
    Ladder {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        start_elevation_mm: f64,
        end_elevation_mm: f64,
        angle_deg: f64,
        width_mm: f64,
        is_spiral: bool,
        has_safety_cage: bool,
    },
    /// 3D 干涉与 50mm 安全净距检查报告
    ClashReport,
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

    /// 新建设备法兰弹窗（默认支持配对法兰与螺柱自动算长）
    #[must_use]
    pub fn new_flange(di_mm: f64) -> Self {
        Self::EquipmentFlange {
            edit_id: None,
            name: "设备法兰".to_string(),
            material: "16MnII".to_string(),
            di_mm,
            do_mm: di_mm + 200.0,
            height_mm: 130.0,
            bolt_count: 32,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
            paired_with_gasket: false,
            gasket_thickness_mm: 4.5,
            bolt_dia_mm: 24.0,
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
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa: 1.6,
            is_manhole,
        }
    }

    /// 智能上下文新建接管/人孔弹窗（自动递增位号、继承主壳体材料与合理外伸高度）
    #[must_use]
    pub fn new_nozzle_smart(app: &HuyangPvApp, is_manhole: bool) -> Self {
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
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa: 1.6,
            is_manhole,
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
                },
            ],
            csv_paste: "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\nV1,80,950,6,300,0,0,1.6,20#\nD1,100,950,8,1700,180,0,1.6,20#".to_string(),
            csv_file_path: "output/nozzles.csv".to_string(),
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
            | Self::StiffeningRing { edit_id: None, material, .. }
            | Self::LiftingLug { edit_id: None, material, .. }
            | Self::Handhole { edit_id: None, material, .. }
            | Self::ExternalJacketOrCoil { edit_id: None, material, .. } => {
                if !preset.shell_plate.trim().is_empty() {
                    *material = preset.shell_plate.clone();
                }
            }
            Self::Nozzle { edit_id: None, material, .. }
            | Self::DrainAndVentSet { edit_id: None, material, .. } => {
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
            Self::BatchNozzles { rows, .. } => {
                if !preset.nozzle_pipe.trim().is_empty() {
                    for r in rows.iter_mut() {
                        r.material = preset.nozzle_pipe.clone();
                    }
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
            } => Some(Self::Nozzle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
            }),
            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
            } => Some(Self::Saddle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                center_height_mm: *center_height_mm,
                wrap_angle_deg: *wrap_angle_deg,
                width_mm: *width_mm,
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
            } => Some(Self::StiffeningRing {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                height_mm: *height_mm,
                thickness_mm: *thickness_mm,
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
            _ => None,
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
            },
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm,
                straight_flange_mm,
                flipped,
                standard,
                ..
            } => Self::EllipticalHead {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                straight_flange_mm: *straight_flange_mm,
                thickness_mm: *thickness_mm,
                blank_thickness_mm: *blank_thickness_mm,
                thinning_pct: 15.0,
                flipped: *flipped,
                standard: standard.clone(),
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
            } => Self::EquipmentFlange {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                do_mm: *outer_diameter_mm,
                height_mm: *height_mm,
                bolt_count: *bolt_count,
                facing: facing.clone(),
                pn_mpa: *pn_mpa,
                paired_with_gasket: false,
                gasket_thickness_mm: 4.5,
                bolt_dia_mm: 24.0,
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
            _ => Self::new_cylinder(mc.kind.end_diameter_mm()),
        }
    }
}

/// 渲染当前打开的三段式参数对话框
pub fn show_active_dialog(app: &mut HuyangPvApp, ctx: &Context) {
    let Some(mut dlg) = app.active_dialog.take() else {
        return;
    };
    let shell_mat = primary_shell_material(app);
    let (design_p, design_t, corr_a, weld_phi) = app
        .engine
        .current()
        .map(|t| {
            (
                t.doc.meta.design_pressure_a_mpa,
                t.doc.meta.design_temp_a_c,
                t.doc.meta.corr_allow_a_mm,
                t.doc.meta.weld_joint_efficiency,
            )
        })
        .unwrap_or((0.6, 100.0, 2.0, 0.85));
    let mut keep_open = true;
    let mut close_clicked = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut submit_cmd: Option<EngineCommand> = None;
    let mut extra_cmds: Vec<EngineCommand> = Vec::new();
    let mut apply_bg: Option<BackgroundConfig> = None;

    match &mut dlg {
        ActiveDialog::EllipticalHead {
            edit_id,
            name,
            material,
            di_mm,
            straight_flange_mm,
            thickness_mm,
            blank_thickness_mm,
            thinning_pct,
            flipped,
            standard,
        } => {
            egui::Window::new("椭圆封头 — 参数设置与规范查询")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([605.0, 425.0])
                .show(ctx, |ui| {
                    let min_formed = *blank_thickness_mm * (1.0 - *thinning_pct / 100.0);
                    let inner_area =
                        formulas::elliptical_head_2to1_surface_area_m2(*di_mm, *straight_flange_mm);
                    let outer_area = formulas::elliptical_head_2to1_surface_area_m2(
                        *di_mm + 2.0 * *thickness_mm,
                        *straight_flange_mm,
                    );
                    let vol_m3 = formulas::elliptical_head_2to1_volume_m3(*di_mm, *straight_flange_mm);
                    let mass_kg = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0) * 7850.0;
                    let blank_d = formulas::elliptical_head_blank_diameter_mm(
                        *di_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let allow_s = mat_q.sigma_t_mpa;
                    let head_calc = StrengthEstimator::estimate_elliptical_head_thickness(
                        design_p,
                        *di_mm,
                        allow_s,
                        weld_phi,
                        corr_a,
                        mat_q.mill_tolerance_mm,
                    );
                    let head_ok = min_formed >= head_calc.design_thickness_mm;

                    ui.horizontal(|ui| {
                        // 左段：参数表单
                        ui.vertical(|ui| {
                            ui.set_width(265.0);
                            Grid::new("eh_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                ui.label("元件名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料牌号:");
                                material_picker_ui(ui, "eh_mat", material, shell_mat.as_deref(), 108.0);
                                ui.end_row();
                                ui.label("上下翻转:");
                                ui.checkbox(flipped, "作为左/下封头");
                                ui.end_row();
                                ui.label("封头标准:");
                                ui.label(RichText::new(standard.as_str()).color(theme::ACCENT_DARK));
                                ui.end_row();
                                ui.label("封头直径 Di(mm):");
                                ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                ui.end_row();
                                ui.label("直边高度 h(mm):");
                                ui.add(egui::DragValue::new(straight_flange_mm).range(15.0..=100.0));
                                ui.end_row();
                                ui.label("名义厚度 δn(mm):");
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5));
                                ui.end_row();
                                ui.label("投料厚度 (mm):");
                                ui.add(egui::DragValue::new(blank_thickness_mm).range(3.0..=160.0).speed(0.5));
                                ui.end_row();
                                ui.label("厚度减薄率 (%):");
                                ui.add(egui::DragValue::new(thinning_pct).range(5.0..=25.0).speed(0.5));
                                ui.end_row();
                                ui.label("最小成形厚度:");
                                ui.label(RichText::new(format!("{min_formed:.1} mm")).strong());
                                ui.end_row();
                            });
                        });

                        // 右段：高惠标志性蓝色矢量工程尺寸图
                        ui.vertical(|ui| {
                            ui.label(RichText::new("图示 (2:1 标准椭圆封头)").size(11.5).color(theme::TEXT_SECONDARY));
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 210.0), egui::Sense::hover());
                            diagrams::draw_elliptical_head_diagram(
                                ui.painter(),
                                rect,
                                *di_mm,
                                *thickness_mm,
                                *straight_flange_mm,
                            );
                        });
                    });

                    ui.add_space(6.0);
                    // 底段：实时规范查询结果栏 + GB/T 150.3 内压初算
                    let std_head = StandardsCatalog::find_head_eha(di_mm.round() as u32);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("查询结果（GB/T 25198-2023 + GB/T 150.3 内压初算）").size(11.0).strong());
                                if let Some(rec) = std_head {
                                    if ui.small_button(format!("套用标准直边 h={:.0}mm", rec.straight_flange_h)).clicked() {
                                        *straight_flange_mm = rec.straight_flange_h;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(format!("容积: {vol_m3:.4} m³"));
                                ui.separator();
                                ui.label(format!("质量: {mass_kg:.2} kg"));
                                ui.separator();
                                ui.label(format!("内面积: {inner_area:.3} m²"));
                                ui.separator();
                                let std_d0 = std_head.map(|r| r.blank_diameter_d0).unwrap_or(blank_d);
                                ui.label(format!("毛坯径: {std_d0:.0} mm"));
                            });
                            ui.horizontal(|ui| {
                                let (tag, col) = if head_ok {
                                    ("合格", Color32::from_rgb(16, 132, 58))
                                } else {
                                    ("成形厚度不足", Color32::from_rgb(206, 42, 42))
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "GB/T 150.2({} {}): [σ]ᵗ={allow_s:.1}MPa → 设计δd={:.1} / 推荐δn={:.0}mm [{tag}]",
                                        mat_q.grade,
                                        mat_q.thickness_range_label,
                                        head_calc.design_thickness_mm,
                                        head_calc.recommended_nominal_mm,
                                    ))
                                    .size(10.6)
                                    .color(col),
                                );
                                if !head_ok && ui.small_button("套用推荐厚").clicked() {
                                    *thickness_mm = head_calc.recommended_nominal_mm;
                                    *blank_thickness_mm = (head_calc.recommended_nominal_mm + 2.0).max(*blank_thickness_mm);
                                }
                            });
                        });

                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::EllipticalHead {
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            blank_thickness_mm: *blank_thickness_mm,
                            min_formed_thickness_mm: min_formed,
                            straight_flange_mm: *straight_flange_mm,
                            flipped: *flipped,
                            standard: standard.clone(),
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
                            EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            }
                        } else {
                            EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(78, 152, 218),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Cylinder {
            edit_id,
            insert_before,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
        } => {
            let title = if insert_before.is_some() {
                "插入主构件（筒节）— 顺推后续构件"
            } else {
                "筒体 — 三段式参数设置"
            };
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([585.0, 358.0])
                .show(ctx, |ui| {
                    let vol = formulas::cylinder_solid_volume_m3(*di_mm, *thickness_mm, *length_mm);
                    let ivol = formulas::cylinder_internal_volume_m3(*di_mm, *length_mm);
                    let weight = vol * 7850.0;
                    let unfold = std::f64::consts::PI * (*di_mm + *thickness_mm);
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let allow_s = mat_q.sigma_t_mpa;
                    let cyl_calc = StrengthEstimator::estimate_cylinder_thickness(
                        design_p,
                        *di_mm,
                        allow_s,
                        weld_phi,
                        corr_a,
                        mat_q.mill_tolerance_mm,
                    );
                    let cyl_ok = *thickness_mm >= cyl_calc.design_thickness_mm;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(265.0);
                            Grid::new("cyl_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.label("元件名:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料:");
                                material_picker_ui(ui, "cyl_mat", material, shell_mat.as_deref(), 108.0);
                                ui.end_row();
                                ui.label("筒体内径 Di(mm):");
                                ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                ui.end_row();
                                ui.label("名义壁厚 δn(mm):");
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=200.0).speed(0.5));
                                ui.end_row();
                                ui.label("筒体长度 L(mm):");
                                ui.add(egui::DragValue::new(length_mm).range(100.0..=30000.0).speed(25.0));
                                ui.end_row();
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(280.0, 170.0), egui::Sense::hover());
                        diagrams::draw_cylinder_diagram(ui.painter(), rect, *di_mm, *thickness_mm, *length_mm);
                    });

                    ui.add_space(6.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("理论单重: {weight:.1} kg"));
                                ui.separator();
                                ui.label(format!("内容积: {ivol:.4} m³"));
                                ui.separator();
                                ui.label(format!("下料展开长: {unfold:.1} mm"));
                            });
                            ui.horizontal(|ui| {
                                let (tag, col) = if cyl_ok {
                                    ("合格", Color32::from_rgb(16, 132, 58))
                                } else {
                                    ("壁厚不足", Color32::from_rgb(206, 42, 42))
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "GB/T 150.2({} {}): [σ]ᵗ={allow_s:.1}MPa, φ={weld_phi:.2} → 计算δ={:.2} / 设计δd={:.2} / 推荐δn={:.0}mm [{tag}]",
                                        mat_q.grade,
                                        mat_q.thickness_range_label,
                                        cyl_calc.calculated_thickness_mm,
                                        cyl_calc.design_thickness_mm,
                                        cyl_calc.recommended_nominal_mm,
                                    ))
                                    .size(10.6)
                                    .color(col),
                                );
                                if !cyl_ok && ui.small_button("套用推荐 δn").clicked() {
                                    *thickness_mm = cyl_calc.recommended_nominal_mm;
                                }
                            });
                        });

                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::Cylinder {
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
                            EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            }
                        } else if let Some((ap_idx, ins_idx)) = *insert_before {
                            EngineCommand::InsertMainComponent {
                                assembly_index: ap_idx,
                                insert_index: ins_idx,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgba(82, 182, 224, 210),
                            }
                        } else {
                            EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgba(82, 182, 224, 210),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Cone {
            edit_id,
            name,
            material,
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            egui::Window::new("锥壳变径段 — GB/T 150.3 参数设置")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([560.0, 325.0])
                .show(ctx, |ui| {
                    let (sv, iv, oa, _) = formulas::cone_props(*d1_mm, *d2_mm, *thickness_mm, *length_mm);
                    let half_apex_deg = (0.5 * (*d1_mm - *d2_mm).abs())
                        .atan2((*length_mm).max(1.0))
                        .to_degrees();
                    ui.horizontal(|ui| {
                        Grid::new("cone_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "cone_mat", material, shell_mat.as_deref(), 115.0);
                            ui.end_row();
                            ui.label("起点内径 D1(mm):");
                            ui.add(egui::DragValue::new(d1_mm).range(150.0..=10000.0).speed(10.0));
                            ui.end_row();
                            ui.label("终点内径 D2(mm):");
                            ui.add(egui::DragValue::new(d2_mm).range(150.0..=10000.0).speed(10.0));
                            ui.end_row();
                            ui.label("壁厚 δn(mm):");
                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5));
                            ui.end_row();
                            ui.label("轴向高度 L(mm):");
                            ui.add(egui::DragValue::new(length_mm).range(100.0..=6000.0).speed(10.0));
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 165.0), egui::Sense::hover());
                        diagrams::draw_cone_diagram(
                            ui.painter(),
                            rect,
                            *d1_mm,
                            *d2_mm,
                            *thickness_mm,
                            *length_mm,
                        );
                    });
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.label(format!(
                                "净重 {:.1} kg | 内容积 {:.3} m³ | 外面积 {:.2} m² | 半顶角 α={half_apex_deg:.1}°",
                                sv * 7850.0, iv, oa
                            ));
                            if half_apex_deg > 30.0 {
                                ui.label(
                                    RichText::new("⚠ 半顶角 α > 30°（GB/T 150.3 建议大端加折边或补强段）")
                                        .size(10.5)
                                        .color(Color32::from_rgb(186, 102, 16)),
                                );
                            }
                        });
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::Cone {
                            d1_mm: *d1_mm,
                            d2_mm: *d2_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
                            EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            }
                        } else {
                            EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgba(198, 92, 205, 175),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::EquipmentFlange {
            edit_id,
            name,
            material,
            di_mm,
            do_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            paired_with_gasket,
            gasket_thickness_mm,
            bolt_dia_mm,
        } => {
            let lining_extra = app
                .engine
                .current()
                .map(|t| {
                    if t.doc.lining.extend_bolts && t.doc.lining.thickness_mm > 0.0 {
                        t.doc.lining.thickness_mm * 2.0
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0);
            egui::Window::new("设备法兰与配对螺柱算长 — NB/T 47021~47023-2012 《压力容器法兰》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([600.0, 430.0])
                .show(ctx, |ui| {
                    let pn_bar = (*pn_mpa * 10.0).round() as u32;
                    let dn_u32 = di_mm.round() as u32;
                    let std_vf = StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, pn_bar, dn_u32)
                        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, pn_bar, dn_u32))
                        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, pn_bar, dn_u32));
                    let ring_t = std_vf
                        .map(|vf| vf.thickness_c)
                        .unwrap_or((*height_mm * 0.45).max(24.0));
                    let stud = StandardsCatalog::calc_nbt47027_stud(
                        *bolt_dia_mm,
                        ring_t,
                        *gasket_thickness_mm,
                        lining_extra,
                    );
                    let grip_mm = stud.grip_length_mm;
                    let std_bolt_len = stud.standard_length_mm;
                    let one_side_protrusion = stud.one_side_protrusion_mm;

                    ui.horizontal(|ui| {
                        Grid::new("flg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "flg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("内径 Di / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0));
                                ui.label("PN:");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=10.0).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("外径 Do / 总高 H:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(do_mm).range(260.0..=6600.0).speed(10.0));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(height_mm).range(40.0..=400.0));
                            });
                            ui.end_row();
                            ui.label("螺栓数 / 螺柱M:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(bolt_count).range(8..=64));
                                ui.label("M");
                                ui.add(egui::DragValue::new(bolt_dia_mm).range(12.0..=56.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("密封面 / 垫片厚:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(facing).desired_width(48.0));
                                ui.label("垫片:");
                                ui.add(egui::DragValue::new(gasket_thickness_mm).range(1.5..=20.0).speed(0.5));
                            });
                            ui.end_row();
                            if edit_id.is_none() {
                                ui.label("配对法兰组合:");
                                ui.checkbox(paired_with_gasket, "一键生成「法兰+垫片+配对法兰」");
                                ui.end_row();
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        diagrams::draw_flange_diagram(
                            ui.painter(),
                            rect,
                            *di_mm,
                            *do_mm,
                            *height_mm,
                            *bolt_count,
                            *bolt_dia_mm,
                            std_bolt_len,
                        );
                    });
                    if let Some(vf) = std_vf {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("匹配 {}: D={:.0} C={:.0} H={:.0} {}孔", vf.full_standard(), vf.flange_od, vf.thickness_c, vf.total_height_h, vf.bolt_count)).size(11.0).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *do_mm = vf.flange_od;
                                *height_mm = vf.total_height_h;
                                *bolt_count = vf.bolt_count;
                            }
                        });
                    }
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("{} — {}（自动联动内衬翻边）", stud.full_standard(), stud.designation)).size(11.0).strong());
                            ui.horizontal(|ui| {
                                ui.label(format!("夹紧总厚: {grip_mm:.1} mm"));
                                ui.separator();
                                ui.label(RichText::new(format!("标准长 L = {std_bolt_len:.0} mm")).strong().color(theme::ACCENT_DARK));
                                ui.separator();
                                ui.label(format!("一侧露头: {one_side_protrusion:.1} mm"));
                                ui.separator();
                                ui.label(format!("单套重: {:.2} kg", stud.unit_assembly_weight_kg));
                            });
                            if lining_extra > 0.0 {
                                ui.label(RichText::new(format!("已自动叠加双侧翻边内衬厚度 +{lining_extra:.1} mm")).size(10.5).color(theme::WORKSHOP_GREEN));
                            }
                        });
                    let btn_text = if edit_id.is_none() && *paired_with_gasket {
                        "生成配对法兰+垫片组合"
                    } else {
                        "确定"
                    };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn_text);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::EquipmentFlange {
                            inner_diameter_mm: *di_mm,
                            outer_diameter_mm: *do_mm,
                            height_mm: *height_mm,
                            bolt_count: *bolt_count,
                            facing: facing.clone(),
                            pn_mpa: *pn_mpa,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else {
                            submit_cmd = Some(EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind: kind.clone(),
                                visual: PartVisual::rgb(132, 66, 206),
                            });
                            if *paired_with_gasket {
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: format!("{name}-垫片"),
                                    material: "金属缠绕垫".to_string(),
                                    kind: MainComponentKind::Gasket {
                                        inner_diameter_mm: *di_mm,
                                        outer_diameter_mm: (*di_mm + (*do_mm - *di_mm) * 0.55).min(*do_mm - 20.0),
                                        thickness_mm: *gasket_thickness_mm,
                                    },
                                    visual: PartVisual::rgb(228, 76, 112),
                                });
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: format!("{name}-配对"),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgb(112, 82, 214),
                                });
                            }
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SphericalDishedHead {
            edit_id,
            name,
            material,
            head_kind,
            di_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => {
            egui::Window::new("球形 / 碟形 / 球冠形封头 — GB/T 25198-2023 《压力容器封头》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([595.0, 415.0])
                .show(ctx, |ui| {
                    let dome_h = spherical_head_dome_height_mm(*head_kind, *di_mm, *crown_radius_mm, *knuckle_radius_mm);
                    let r_m = *di_mm / 2000.0;
                    let h_m = dome_h / 1000.0;
                    let sf_m = *straight_flange_mm / 1000.0;
                    let inner_area = std::f64::consts::PI * (r_m * r_m + h_m * h_m) + 2.0 * std::f64::consts::PI * r_m * sf_m;
                    let vol_m3 = (std::f64::consts::PI * h_m / 6.0) * (3.0 * r_m * r_m + h_m * h_m) + std::f64::consts::PI * r_m * r_m * sf_m;
                    let mass_kg = inner_area * (*thickness_mm / 1000.0) * 7850.0;
                    ui.horizontal(|ui| {
                        Grid::new("sdh_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("封头型式:");
                            egui::ComboBox::from_id_salt("sdh_kind_combo")
                                .width(150.0)
                                .selected_text(head_kind.label())
                                .show_ui(ui, |ui| {
                                    for k in SphericalHeadKind::ALL {
                                        if ui.selectable_value(head_kind, k, k.label()).clicked() {
                                            match k {
                                                SphericalHeadKind::Hemispherical => {
                                                    *crown_radius_mm = *di_mm * 0.5;
                                                    *knuckle_radius_mm = 0.0;
                                                    *straight_flange_mm = 0.0;
                                                }
                                                SphericalHeadKind::Torispherical => {
                                                    *crown_radius_mm = *di_mm * 0.9;
                                                    *knuckle_radius_mm = *di_mm * 0.1;
                                                    *straight_flange_mm = 40.0;
                                                }
                                                SphericalHeadKind::SphericalCap => {
                                                    *crown_radius_mm = *di_mm;
                                                    *knuckle_radius_mm = 0.0;
                                                    *straight_flange_mm = 0.0;
                                                }
                                            }
                                        }
                                    }
                                });
                            ui.end_row();
                            ui.label("名称 / 材料:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(92.0));
                                ui.add(egui::TextEdit::singleline(material).desired_width(68.0));
                            });
                            ui.end_row();
                            ui.label("内径 Di / 壁厚 δn:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(di_mm).range(200.0..=12000.0).speed(10.0));
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=160.0).speed(0.5));
                            });
                            ui.end_row();
                            ui.label("球面半径 Ri(mm):");
                            ui.add(egui::DragValue::new(crown_radius_mm).range(100.0..=15000.0).speed(10.0));
                            ui.end_row();
                            ui.label("转角半径 r(mm):");
                            ui.add(egui::DragValue::new(knuckle_radius_mm).range(0.0..=2000.0).speed(5.0));
                            ui.end_row();
                            ui.label("直边高度 h(mm):");
                            ui.add(egui::DragValue::new(straight_flange_mm).range(0.0..=100.0));
                            ui.end_row();
                            ui.label("朝向翻转:");
                            ui.checkbox(flipped, "作为左/下封头");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(240.0, 185.0), egui::Sense::hover());
                        diagrams::draw_spherical_dished_head_diagram(
                            ui.painter(),
                            rect,
                            head_kind.code(),
                            *di_mm,
                            *thickness_mm,
                            *crown_radius_mm,
                            *knuckle_radius_mm,
                            dome_h,
                            *straight_flange_mm,
                        );
                    });
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("曲面净高: {dome_h:.1} mm"));
                                ui.separator();
                                ui.label(format!("容积: {vol_m3:.3} m³"));
                                ui.separator();
                                ui.label(format!("内表面积: {inner_area:.3} m²"));
                                ui.separator();
                                ui.label(format!("估算单重: {mass_kg:.1} kg"));
                            });
                        });
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::SphericalDishedHead {
                            head_kind: *head_kind,
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            crown_radius_mm: *crown_radius_mm,
                            knuckle_radius_mm: *knuckle_radius_mm,
                            straight_flange_mm: *straight_flange_mm,
                            flipped: *flipped,
                            standard: standard.clone(),
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
                            EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            }
                        } else {
                            EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(78, 158, 224),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::ExpansionJoint {
            edit_id,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
            wave_count,
            wave_height_mm,
            wave_pitch_mm,
            ply_count,
            standard,
        } => {
            egui::Window::new("金属波纹膨胀节 — GB/T 16749-2018 《压力容器波形膨胀节》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([585.0, 380.0])
                .show(ctx, |ui| {
                    let std_ej = StandardsCatalog::find_expansion_joint(di_mm.round() as u32);
                    let bellows_len = f64::from(*wave_count) * *wave_pitch_mm;
                    let developed_len = f64::from(*wave_count) * (std::f64::consts::PI * *wave_height_mm + *wave_pitch_mm * 0.5);
                    if let Some(ej) = std_ej {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} DN{}：推荐波高{:.0}/波距{:.0}/{}层×{}波", ej.full_standard(), ej.dn_mm, ej.wave_height_mm, ej.wave_pitch_mm, ej.recommended_plies, ej.recommended_waves)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *wave_height_mm = ej.wave_height_mm;
                                *wave_pitch_mm = ej.wave_pitch_mm;
                                *ply_count = ej.recommended_plies;
                                *wave_count = ej.recommended_waves;
                                *length_mm = (f64::from(ej.recommended_waves) * ej.wave_pitch_mm + 240.0).max(400.0);
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("exp_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称 / 材料:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(96.0));
                                ui.add(egui::TextEdit::singleline(material).desired_width(68.0));
                            });
                            ui.end_row();
                            ui.label("公称内径 Di(mm):");
                            ui.add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0));
                            ui.end_row();
                            ui.label("接管壁厚 / 总长 L:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(length_mm).range(200.0..=3000.0).speed(10.0));
                            });
                            ui.end_row();
                            ui.label("波数 / 层数:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(wave_count).range(1..=16));
                                ui.label("层数:");
                                ui.add(egui::DragValue::new(ply_count).range(1..=4));
                            });
                            ui.end_row();
                            ui.label("波高 / 波距 (mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(wave_height_mm).range(15.0..=160.0));
                                ui.label("波距:");
                                ui.add(egui::DragValue::new(wave_pitch_mm).range(20.0..=180.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 168.0), egui::Sense::hover());
                        diagrams::draw_expansion_joint_diagram(
                            ui.painter(),
                            rect,
                            *di_mm,
                            *length_mm,
                            *wave_count,
                            *wave_height_mm,
                            *wave_pitch_mm,
                            *ply_count,
                        );
                    });
                    ui.label(RichText::new(format!("依据 {standard}：波段总长 {bellows_len:.0} mm | 波纹展开长 {developed_len:.0} mm")).size(11.0).color(theme::ACCENT_DARK));
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::ExpansionJoint {
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                            wave_count: *wave_count,
                            wave_height_mm: *wave_height_mm,
                            wave_pitch_mm: *wave_pitch_mm,
                            ply_count: *ply_count,
                            standard: standard.clone(),
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
                            EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            }
                        } else {
                            EngineCommand::AppendMainComponent {
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(228, 138, 42),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SupportLeg {
            edit_id,
            name,
            material,
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("立式腿式支座 — NB/T 47065.2-2018 《容器支座 第2部分：腿式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([655.0, 388.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let grp = match leg_type {
                        LegType::TypeA => "A",
                        LegType::TypeC => "C",
                    };
                    if let Some(std_leg) = StandardsCatalog::find_leg_support(grp, *section_size_mm) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {} ({}, Q≤{:.0}kN, 螺栓{})", std_leg.full_standard(), std_leg.model_code, std_leg.section_spec, std_leg.max_load_kn, std_leg.anchor_bolt)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *section_size_mm = std_leg.section_size_mm;
                                *leg_height_mm = std_leg.default_height_mm;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("leg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("支腿型式:");
                            ui.horizontal(|ui| {
                                for lt in LegType::ALL {
                                    ui.radio_value(leg_type, lt, lt.label());
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "leg_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("数量 / 起始角(°):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(2..=8));
                                ui.label("方位:");
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("支腿高度 H(mm):");
                            ui.add(egui::DragValue::new(leg_height_mm).range(300.0..=4500.0).speed(20.0));
                            ui.end_row();
                            ui.label("型材规格(mm):");
                            ui.add(egui::DragValue::new(section_size_mm).range(60.0..=360.0).speed(5.0));
                            ui.end_row();
                            ui.label("轴向安装高(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                            ui.end_row();
                            ui.label("补强垫板:");
                            ui.checkbox(has_repad, "附加支腿壳体补强垫板");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 185.0), egui::Sense::hover());
                        diagrams::draw_support_leg_diagram(
                            ui.painter(),
                            rect,
                            leg_type.label(),
                            *count,
                            *leg_height_mm,
                            *section_size_mm,
                            *has_repad,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::SupportLeg {
                            leg_type: *leg_type,
                            count: *count,
                            leg_height_mm: *leg_height_mm,
                            section_size_mm: *section_size_mm,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            has_repad: *has_repad,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(138, 178, 62),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::LiftingLug {
            edit_id,
            name,
            material,
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("吊耳 / 轴耳 / 顶板吊耳 — HG/T 21574-2018 《化工设备吊耳设计选用规范》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([655.0, 368.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let code = match lug_kind {
                        LiftingLugKind::PlateSide => "SP",
                        LiftingLugKind::TrunnionShaft => "AX",
                        LiftingLugKind::TopPlate => "TP",
                        LiftingLugKind::TailLug => "TL",
                    };
                    if let Some(std_lug) = StandardsCatalog::find_lifting_lug(code, *rated_load_ton) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {}-{:.0}t：外伸{:.0}mm / 单件{:.1}kg", std_lug.full_standard(), std_lug.lug_code, std_lug.rated_load_ton, std_lug.projection_mm, std_lug.unit_weight_kg)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *rated_load_ton = std_lug.rated_load_ton;
                                *projection_mm = std_lug.projection_mm;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("lift_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("吊耳型式:");
                            ui.horizontal(|ui| {
                                for lk in LiftingLugKind::ALL {
                                    ui.radio_value(lug_kind, lk, lk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "lift_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("数量 / 起重量(t):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(1..=4));
                                ui.label("Q(t):");
                                ui.add(egui::DragValue::new(rated_load_ton).range(1.0..=200.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("轴向位置(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("方位角 / 外伸长:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.label("外伸:");
                                ui.add(egui::DragValue::new(projection_mm).range(100.0..=600.0).speed(10.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        diagrams::draw_lifting_lug_diagram(
                            ui.painter(),
                            rect,
                            code,
                            *count,
                            *rated_load_ton,
                            *projection_mm,
                            *start_angle_deg,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::LiftingLug {
                            lug_kind: *lug_kind,
                            count: *count,
                            rated_load_ton: *rated_load_ton,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            projection_mm: *projection_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(232, 162, 42),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SightGlass {
            edit_id,
            name,
            material,
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("压力容器视镜 — HG/T 21619~21620-1986 《压力容器视镜》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([660.0, 385.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let is_ob = *glass_kind == SightGlassKind::Oblong;
                    if let Some(std_sg) = StandardsCatalog::find_sight_glass(is_ob, dn_mm.round() as u32, (*pn_mpa * 10.0).round() as u32) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} DN{} PN{} ({}×{}, {:.1}kg)", std_sg.full_standard(), std_sg.dn_mm, std_sg.pn_bar, std_sg.bolt_count, std_sg.bolt_spec, std_sg.unit_weight_kg)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *dn_mm = f64::from(std_sg.dn_mm);
                                *pn_mpa = f64::from(std_sg.pn_bar) / 10.0;
                                if std_sg.slot_length_mm > 0.0 {
                                    *slot_length_mm = std_sg.slot_length_mm;
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("sg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("视镜型式:");
                            ui.horizontal(|ui| {
                                for gk in SightGlassKind::ALL {
                                    ui.radio_value(glass_kind, gk, gk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(50.0..=300.0).speed(5.0));
                                ui.label("PN:");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=4.0).speed(0.1));
                            });
                            ui.end_row();
                            if *glass_kind == SightGlassKind::Oblong {
                                ui.label("长圆视窗长(mm):");
                                ui.add(egui::DragValue::new(slot_length_mm).range(160.0..=800.0).speed(10.0));
                                ui.end_row();
                            }
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位角:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 180.0), egui::Sense::hover());
                        diagrams::draw_sight_glass_diagram(
                            ui.painter(),
                            rect,
                            is_ob,
                            *dn_mm,
                            *slot_length_mm,
                            *projection_mm,
                            *angle_deg,
                            *pn_mpa,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::SightGlass {
                            glass_kind: *glass_kind,
                            dn_mm: *dn_mm,
                            slot_length_mm: *slot_length_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(52, 186, 212),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::TowerInternal {
            edit_id,
            name,
            material,
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("塔盘 / 填料层 / 丝网除沫器 — HG/T 21618-1998 《丝网除沫器》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([660.0, 385.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    if *internal_kind == TowerInternalKind::MeshDemister
                        && let Some(dem) = StandardsCatalog::find_demister("SP")
                    {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {}型：标准厚{:.0}mm / 堆密度{:.0}kg/m³", dem.full_standard(), dem.mesh_type, dem.thickness_mm, dem.bulk_density_kg_m3)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *layer_thickness_mm = dem.thickness_mm;
                            }
                        });
                    }
                    let ti_code = match internal_kind {
                        TowerInternalKind::SieveTray => "TRAY",
                        TowerInternalKind::StructuredPacking => "PACK",
                        TowerInternalKind::MeshDemister => "DEMISTER",
                    };
                    ui.horizontal(|ui| {
                        Grid::new("ti_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("内件类型:");
                            ui.horizontal(|ui| {
                                for tk in TowerInternalKind::ALL {
                                    if ui.radio_value(internal_kind, tk, tk.label()).clicked() {
                                        match tk {
                                            TowerInternalKind::SieveTray => {
                                                *tray_spacing_mm = 450.0;
                                                *layer_thickness_mm = 20.0;
                                            }
                                            TowerInternalKind::StructuredPacking => {
                                                *tray_spacing_mm = 1200.0;
                                                *layer_thickness_mm = 900.0;
                                            }
                                            TowerInternalKind::MeshDemister => {
                                                *layer_count = 1;
                                                *layer_thickness_mm = 150.0;
                                            }
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "ti_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("起始标高(mm):");
                            ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=25000.0).speed(20.0));
                            ui.end_row();
                            ui.label("层数 / 间距(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(layer_count).range(1..=60));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(tray_spacing_mm).range(120.0..=4000.0).speed(20.0));
                            });
                            ui.end_row();
                            ui.label("单层厚 / 外径(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(layer_thickness_mm).range(10.0..=2500.0).speed(10.0));
                                ui.label("Φ:");
                                ui.add(egui::DragValue::new(diameter_mm).range(200.0..=10000.0).speed(10.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 180.0), egui::Sense::hover());
                        diagrams::draw_tower_internal_diagram(
                            ui.painter(),
                            rect,
                            ti_code,
                            *layer_count,
                            *tray_spacing_mm,
                            *layer_thickness_mm,
                            *diameter_mm,
                        );
                    });
                    ui.label(RichText::new("提示：按 X 切换壳体半透明模式可清晰透视内部塔盘/填料床层分布").size(11.0).color(theme::TEXT_MUTED));
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::TowerInternal {
                            internal_kind: *internal_kind,
                            axial_start_mm: *axial_start_mm,
                            layer_count: *layer_count,
                            tray_spacing_mm: *tray_spacing_mm,
                            layer_thickness_mm: *layer_thickness_mm,
                            diameter_mm: *diameter_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(218, 178, 68),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::NameplateAndGround {
            edit_id,
            name,
            material,
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("铭牌座与静电接地极 — TSG 21-2016 《固定式压力容器安全技术监察规程》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([600.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("np_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "np_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向安装高(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("周向方位角(°):");
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.end_row();
                            ui.label("保温层厚度(mm):");
                            ui.add(egui::DragValue::new(insulation_thickness_mm).range(0.0..=220.0).speed(5.0));
                            ui.end_row();
                            ui.label("静电接地极:");
                            ui.checkbox(has_ground_lug, "成套配置 M10 铜/不锈钢接地端子");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 168.0), egui::Sense::hover());
                        let lines = vec![
                            "标准铭牌幅面: 210×140 mm".to_string(),
                            format!("支架外伸: {:.0} mm (避让保温)", *insulation_thickness_mm + 45.0),
                            format!("安装方位: {angle_deg:.0}°"),
                            format!("静电接地: {}", if *has_ground_lug { "M10 成套接地极" } else { "未配置" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "TSG 21 铭牌座", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::NameplateAndGround {
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            insulation_thickness_mm: *insulation_thickness_mm,
                            has_ground_lug: *has_ground_lug,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(218, 178, 62),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::LevelGauge {
            edit_id,
            name,
            material,
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_magnetic,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("磁翻板 / 玻璃板液位计 — HG/T 21584-2016 《磁性液位计》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([625.0, 360.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("lg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("液位计型式:");
                            ui.horizontal(|ui| {
                                ui.radio_value(is_magnetic, true, "磁翻板液位计");
                                ui.radio_value(is_magnetic, false, "玻璃板液位计");
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "lg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("引出管 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=80.0).speed(1.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.6..=10.0).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("上下中心距 L(mm):");
                            ui.add(egui::DragValue::new(center_distance_mm).range(300.0..=4000.0).speed(50.0));
                            ui.end_row();
                            ui.label("外伸距离 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(300.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("下口标高 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 185.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", if *is_magnetic { "磁翻板液位计" } else { "玻璃板液位计" }),
                            format!("上下口 DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("中心距 C = {center_distance_mm:.0} mm"),
                            format!("外伸 H = {projection_mm:.0} mm @{angle_deg:.0}°"),
                            format!("上口轴向: {:.0} mm", *axial_offset_mm + *center_distance_mm),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 21584 液位计", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::LevelGauge {
                            dn_mm: *dn_mm,
                            center_distance_mm: *center_distance_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            is_magnetic: *is_magnetic,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(216, 74, 68),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += *center_distance_mm;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Handhole {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_quick_open,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("手孔 / 回转盖快开手孔 — HG/T 21528-2005 《回转盖板式平焊法兰手孔》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([620.0, 340.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("hh_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("结构型式:");
                            ui.horizontal(|ui| {
                                ui.radio_value(is_quick_open, true, "回转盖快开手孔");
                                ui.radio_value(is_quick_open, false, "标准法兰手孔");
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "hh_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(100.0..=350.0).speed(10.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=6.4).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("结构: {}", if *is_quick_open { "回转盖快开" } else { "标准法兰手孔" }),
                            format!("规格: DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 21528 手孔", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::Handhole {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            is_quick_open: *is_quick_open,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(78, 176, 132),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::InsulationSupportRing {
            edit_id,
            name,
            material,
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("保温支承圈 — HG/T 20583-2020 《钢制化工容器结构设计规范》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([605.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1400.0);
                    let total_mass = f64::from(*ring_count)
                        * std::f64::consts::PI
                        * ((parent_di + *ring_width_mm) / 1000.0)
                        * (*ring_width_mm / 1000.0)
                        * (*ring_thickness_mm / 1000.0)
                        * 7850.0;
                    ui.horizontal(|ui| {
                        Grid::new("isr_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "isr_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("首圈标高(mm):");
                            ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("圈数 / 圈间距(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(ring_count).range(1..=32));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(ring_spacing_mm).range(400.0..=4500.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("外伸宽 / 圈厚(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(ring_width_mm).range(30.0..=200.0).speed(5.0));
                                ui.label("厚:");
                                ui.add(egui::DragValue::new(ring_thickness_mm).range(4.0..=20.0).speed(1.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 160.0), egui::Sense::hover());
                        let lines = vec![
                            format!("共 {ring_count} 圈  间距 {ring_spacing_mm:.0} mm"),
                            format!("截面: {ring_width_mm:.0}×{ring_thickness_mm:.0} mm"),
                            format!("总估算重: {total_mass:.1} kg"),
                            "间断 E 类角焊缝".to_string(),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 20583 保温圈", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::InsulationSupportRing {
                            axial_start_mm: *axial_start_mm,
                            ring_count: *ring_count,
                            ring_spacing_mm: *ring_spacing_mm,
                            ring_width_mm: *ring_width_mm,
                            ring_thickness_mm: *ring_thickness_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(226, 152, 64),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::InternalBaffleOrPipe {
            edit_id,
            name,
            material,
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("入口防冲板 / 破涡器 / 液体分布管 — HG/T 20583-2020")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([625.0, 340.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("baffle_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("内件型式:");
                            ui.horizontal(|ui| {
                                for bk in InternalBaffleKind::ALL {
                                    if ui.radio_value(baffle_kind, bk, bk.label()).clicked() && edit_id.is_none() {
                                        *name = bk.label().to_string();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "baf_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向位置 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("特征尺寸 / 厚度(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(size_mm).range(80.0..=2500.0).speed(10.0));
                                ui.label("厚:");
                                ui.add(egui::DragValue::new(thickness_mm).range(4.0..=24.0).speed(1.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 165.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", baffle_kind.label()),
                            format!("特征尺寸: {size_mm:.0}×{thickness_mm:.0} mm"),
                            format!("安装方位: {angle_deg:.0}°"),
                            "按 X 透视壳内对位".to_string(),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "壳内防冲/导流件", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::InternalBaffleOrPipe {
                            baffle_kind: *baffle_kind,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            size_mm: *size_mm,
                            thickness_mm: *thickness_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(132, 168, 224),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::BracketSupport {
            edit_id,
            name,
            material,
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("支承式支座 — NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("brk_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "brk_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("数量 / 起始角(°):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(2..=8));
                                ui.label("方位:");
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("支座高度 H(mm):");
                            ui.add(egui::DragValue::new(support_height_mm).range(200.0..=1800.0).speed(20.0));
                            ui.end_row();
                            ui.label("底板宽度 B(mm):");
                            ui.add(egui::DragValue::new(base_width_mm).range(140.0..=480.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向安装基准(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                            ui.end_row();
                            ui.label("弧形补强垫板:");
                            ui.checkbox(has_repad, "附加下封头/壳体弧形补强垫板");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 178.0), egui::Sense::hover());
                        let lines = vec![
                            format!("数量: ×{count} 均布 @{start_angle_deg:.0}°"),
                            format!("支座高 H = {support_height_mm:.0} mm"),
                            format!("底板宽 B = {base_width_mm:.0} mm"),
                            format!("补强垫板: {}", if *has_repad { "带弧形垫板" } else { "无" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47065.4 支座", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::BracketSupport {
                            count: *count,
                            support_height_mm: *support_height_mm,
                            base_width_mm: *base_width_mm,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            has_repad: *has_repad,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(156, 184, 72),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SafetyReliefDevice {
            edit_id,
            name,
            material,
            device_kind,
            dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("安全阀 / 爆破片 — GB/T 12243-2021 / GB/T 567-2012")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([630.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("psv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("装置型式:");
                            ui.horizontal(|ui| {
                                for dk in SafetyReliefKind::ALL {
                                    ui.radio_value(device_kind, dk, dk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "psv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / 整定压力:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(20.0..=250.0).speed(5.0));
                                ui.label("Pset(MPa):");
                                ui.add(egui::DragValue::new(set_pressure_mpa).range(0.05..=35.0).speed(0.05));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4500.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", device_kind.label()),
                            format!("进口 DN{dn_mm:.0}  Pset={set_pressure_mpa:.2} MPa"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "超压安全泄放装置", &lines);
                    });
                    if design_p > 0.0 && *set_pressure_mpa > design_p * 1.05 {
                        ui.label(
                            RichText::new(format!("⚠ 整定压力 {set_pressure_mpa:.2} MPa 高于设计压力 {design_p:.2} MPa（TSG 21 要求 Pset ≤ Pdesign）"))
                                .size(10.8)
                                .color(Color32::from_rgb(206, 42, 42)),
                        );
                    }
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::SafetyReliefDevice {
                            device_kind: *device_kind,
                            dn_mm: *dn_mm,
                            set_pressure_mpa: *set_pressure_mpa,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(228, 66, 62),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *angle_deg = (*angle_deg + 90.0) % 360.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::ExternalJacketOrCoil {
            edit_id,
            name,
            material,
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("整体夹套 / 外半管盘管 — NB/T 47003.1 / HG/T 20583")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([630.0, 355.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let turns = if *jacket_kind == JacketKind::HalfPipeCoil {
                        (*jacket_length_mm / (*coil_pitch_mm).max(40.0)).round() as u32
                    } else {
                        0
                    };
                    ui.horizontal(|ui| {
                        Grid::new("jk_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("夹套型式:");
                            ui.horizontal(|ui| {
                                for jk in JacketKind::ALL {
                                    if ui.radio_value(jacket_kind, jk, jk.label()).clicked() && edit_id.is_none() {
                                        *name = jk.label().to_string();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "jk_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("起始标高 / 覆盖长:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(jacket_length_mm).range(200.0..=20000.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("间隙或半管DN / 壁厚:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(gap_or_pipe_dn_mm).range(25.0..=180.0).speed(5.0));
                                ui.label("δ:");
                                ui.add(egui::DragValue::new(wall_thickness_mm).range(4.0..=30.0).speed(0.5));
                            });
                            ui.end_row();
                            if *jacket_kind == JacketKind::HalfPipeCoil {
                                ui.label("半管螺距(mm):");
                                ui.add(egui::DragValue::new(coil_pitch_mm).range(80.0..=500.0).speed(10.0));
                                ui.end_row();
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 175.0), egui::Sense::hover());
                        let mut lines = vec![
                            format!("型式: {}", jacket_kind.label()),
                            format!("覆盖长 L = {jacket_length_mm:.0} mm"),
                            format!("规格: {gap_or_pipe_dn_mm:.0} × δ{wall_thickness_mm:.1}"),
                        ];
                        if turns > 0 {
                            lines.push(format!("螺旋圈数: 约 {turns} 圈 (P={coil_pitch_mm:.0})"));
                        }
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "夹套/盘管换热", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::ExternalJacketOrCoil {
                            jacket_kind: *jacket_kind,
                            axial_start_mm: *axial_start_mm,
                            jacket_length_mm: *jacket_length_mm,
                            gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
                            wall_thickness_mm: *wall_thickness_mm,
                            coil_pitch_mm: *coil_pitch_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgba(232, 146, 56, 210),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::AgitatorAssembly {
            edit_id,
            name,
            material,
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("顶置搅拌器总成 — HG/T 20569-2013 《机械搅拌设备》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([620.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_mount_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1600.0);
                    let d_ratio = *impeller_diameter_mm / parent_di.max(1.0);
                    ui.horizontal(|ui| {
                        Grid::new("agit_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "agit_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴径 Φ / 插入长 L:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(shaft_diameter_mm).range(25.0..=180.0).speed(5.0));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(shaft_length_mm).range(500.0..=8000.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("桨叶 Φ / 层数:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(impeller_diameter_mm).range(200.0..=3000.0).speed(20.0));
                                ui.label("层:");
                                ui.add(egui::DragValue::new(impeller_stages).range(1..=4));
                            });
                            ui.end_row();
                            ui.label("电机功率 / 安装标高:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(motor_power_kw).range(0.75..=250.0).speed(0.5));
                                ui.label("kW  EL:");
                                ui.add(egui::DragValue::new(axial_mount_mm).range(0.0..=20000.0).speed(50.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                        let lines = vec![
                            format!("驱动功率: {motor_power_kw:.1} kW"),
                            format!("搅拌轴: Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0}"),
                            format!("桨叶: Φ{impeller_diameter_mm:.0} × {impeller_stages} 层"),
                            format!("桨径比 d/Di = {d_ratio:.2}"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 20569 搅拌器", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::AgitatorAssembly {
                            shaft_diameter_mm: *shaft_diameter_mm,
                            shaft_length_mm: *shaft_length_mm,
                            impeller_diameter_mm: *impeller_diameter_mm,
                            impeller_stages: *impeller_stages,
                            motor_power_kw: *motor_power_kw,
                            axial_mount_mm: *axial_mount_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(88, 128, 198),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::BreatherAndArrestor {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("呼吸阀 + 阻火器 — GB/T 13347-2010 / SY/T 0511.1-2010")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("bv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "bv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / 外伸 H:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(50.0..=350.0).speed(10.0));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(projection_mm).range(250.0..=4500.0).speed(10.0));
                            });
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("成套阻火器:");
                            ui.checkbox(has_flame_arrestor, "底部串联波纹板阻火器（易燃介质标配）");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 160.0), egui::Sense::hover());
                        let lines = vec![
                            format!("规格: DN{dn_mm:.0}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                            format!("阻火器: {}", if *has_flame_arrestor { "串联波纹板" } else { "仅呼吸阀" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "呼吸阀/阻火器", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::BreatherAndArrestor {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            has_flame_arrestor: *has_flame_arrestor,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(64, 178, 198),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *angle_deg = (*angle_deg + 180.0) % 360.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::CathodicAnode {
            edit_id,
            name,
            material,
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("牺牲阳极防腐块组 — GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([605.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let total_kg = f64::from(*count) * *unit_weight_kg;
                    ui.horizontal(|ui| {
                        Grid::new("ca_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称 / 合金牌号:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                                ui.add(egui::TextEdit::singleline(material).desired_width(72.0));
                            });
                            ui.end_row();
                            ui.label("数量 / 单块重(kg):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(1..=32));
                                ui.label("单重:");
                                ui.add(egui::DragValue::new(unit_weight_kg).range(2.0..=50.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("单块长度(mm):");
                            ui.add(egui::DragValue::new(anode_length_mm).range(150.0..=1200.0).speed(20.0));
                            ui.end_row();
                            ui.label("起始标高 / 间距:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(axial_spacing_mm).range(100.0..=3000.0).speed(20.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 155.0), egui::Sense::hover());
                        let lines = vec![
                            format!("合金牌号: {material}"),
                            format!("数量: ×{count} 块 (L={anode_length_mm:.0})"),
                            format!("阳极总净重: {total_kg:.1} kg"),
                            format!("布设间距: {axial_spacing_mm:.0} mm"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 4948 牺牲阳极", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::CathodicAnode {
                            count: *count,
                            anode_length_mm: *anode_length_mm,
                            unit_weight_kg: *unit_weight_kg,
                            axial_start_mm: *axial_start_mm,
                            axial_spacing_mm: *axial_spacing_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(176, 186, 198),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::DrainAndVentSet {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            has_siphon_or_elbow,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("排净口 / 放空口 / 虹吸弯管 — HG/T 20583-2020")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 335.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("dv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "dv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=150.0).speed(5.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=16.0).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(200.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("90° 排净弯管:");
                            ui.checkbox(has_siphon_or_elbow, "附加底部 90° 引出弯管 / 虹吸管");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                        let lines = vec![
                            format!("规格: DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                            format!("引出型式: {}", if *has_siphon_or_elbow { "90° 弯管/虹吸" } else { "直管排净" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "排净/放空组件", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::DrainAndVentSet {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            has_siphon_or_elbow: *has_siphon_or_elbow,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(72, 168, 186),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 400.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Nozzle {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
        } => {
            let title = if *is_manhole {
                "法兰人孔 — HG/T 21515~21527 参数设置"
            } else {
                "工艺接管 — HG/T 20592 参数设置"
            };
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([635.0, 425.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let std_flg = if *pn_mpa > 0.0 {
                        StandardsCatalog::find_flange_20592_wn(*pn_mpa * 10.0, *dn_mm)
                    } else {
                        None
                    };
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(370.0);
                            Grid::new("noz_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                ui.label("位号:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(name).desired_width(110.0));
                                    ui.checkbox(is_manhole, "标记为人孔");
                                });
                                ui.end_row();
                                ui.label("材料:");
                                material_picker_ui(ui, "noz_mat", material, shell_mat.as_deref(), 125.0);
                                ui.end_row();
                                ui.label("公称直径 DN:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(dn_mm).range(15.0..=1600.0).speed(10.0));
                                    for d in [50.0, 80.0, 100.0, 150.0, 200.0, 300.0, 450.0, 500.0] {
                                        if ui.small_button(format!("{d:.0}")).clicked() {
                                            *dn_mm = d;
                                            if d >= 450.0 {
                                                *has_repad = true;
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("PN(MPa) / 壁厚:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(pn_mpa).range(0.0..=25.0).speed(0.1));
                                    for (lbl, p) in [("无焊", 0.0), ("0.6", 0.6), ("1.0", 1.0), ("1.6", 1.6), ("2.5", 2.5), ("4.0", 4.0)] {
                                        if ui.small_button(lbl).clicked() {
                                            *pn_mpa = p;
                                        }
                                    }
                                    ui.label("δ:");
                                    ui.add(egui::DragValue::new(wall_thickness_mm).range(3.0..=60.0).speed(0.5));
                                });
                                ui.end_row();
                                ui.label("外伸高度 H(mm):");
                                ui.add(egui::DragValue::new(projection_mm).range(150.0..=5000.0).speed(10.0));
                                ui.end_row();
                                ui.label("轴向距离 (mm):");
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=30000.0).speed(20.0));
                                ui.end_row();
                                ui.label("方位角 (°):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                    for a in [0.0, 90.0, 180.0, 270.0] {
                                        if ui.small_button(format!("{a:.0}°")).clicked() {
                                            *angle_deg = a;
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("开孔补强圈:");
                                ui.checkbox(has_repad, "自动添加补强圈");
                                ui.end_row();
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 190.0), egui::Sense::hover());
                        diagrams::draw_nozzle_diagram(
                            ui.painter(),
                            rect,
                            name,
                            *dn_mm,
                            *projection_mm,
                            *angle_deg,
                            *has_repad,
                            *is_manhole,
                        );
                    });
                    if let Some(flg) = std_flg {
                        let mass_str = flg.mass_kg.map(|m| format!(" | 理论重 {m:.1}kg")).unwrap_or_default();
                        ui.label(
                            RichText::new(format!(
                                "HG/T 20592-2009 WN {}：D={:.0} K={:.0} {}×{} ({}){mass_str}",
                                flg.pressure_str, flg.flange_od, flg.bolt_circle, flg.bolt_count, flg.bolt_spec, flg.pipe_od
                            ))
                            .size(11.0)
                            .color(theme::ACCENT_DARK),
                        );
                    } else if *pn_mpa <= 0.0 {
                        ui.label(
                            RichText::new("无焊法兰直管套管（PN=0，不计管法兰与螺栓）")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                    let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn_lbl);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::Nozzle {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            wall_thickness_mm: *wall_thickness_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            has_repad: *has_repad,
                            pn_mpa: *pn_mpa,
                            is_manhole: *is_manhole,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(46, 198, 92),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 400.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Saddle {
            edit_id,
            name,
            material,
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("卧式容器鞍座 — NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([595.0, 335.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or_else(|| app.suggested_diameter_mm());
                    let angle_u32 = wrap_angle_deg.round() as u32;
                    let std_sad = StandardsCatalog::find_saddle("BI", angle_u32, parent_di.round() as u32)
                        .or_else(|| StandardsCatalog::find_saddle("BII", angle_u32, parent_di.round() as u32))
                        .or_else(|| StandardsCatalog::find_saddle("A", angle_u32, parent_di.round() as u32));
                    ui.horizontal(|ui| {
                        Grid::new("sad_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sad_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向位置 (mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("中心高 H(mm):");
                            ui.add(egui::DragValue::new(center_height_mm).range(400.0..=5000.0).speed(10.0));
                            ui.end_row();
                            ui.label("包角 (°):");
                            ui.add(egui::DragValue::new(wrap_angle_deg).range(120.0..=150.0));
                            ui.end_row();
                            ui.label("底板宽 (mm):");
                            ui.add(egui::DragValue::new(width_mm).range(120.0..=600.0));
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 175.0), egui::Sense::hover());
                        diagrams::draw_saddle_diagram(
                            ui.painter(),
                            rect,
                            parent_di,
                            *center_height_mm,
                            *wrap_angle_deg,
                            *width_mm,
                        );
                    });
                    if let Some(sad) = std_sad {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "NB/T 47065.1-2018 {} DN{}：许用载荷 {:.0}kN | 螺栓 {} | 重 {:.0}kg",
                                    sad.saddle_type.as_str(), sad.dn_mm, sad.allowable_load_kn, sad.bolt_spec, sad.weight_kg
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );
                            if ui.small_button("套用国标").clicked() {
                                *center_height_mm = parent_di * 0.5 + sad.axis_height_h;
                                *width_mm = sad.base_plate_len_b1;
                            }
                        });
                    }
                    let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn_lbl);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::Saddle {
                            axial_offset_mm: *axial_offset_mm,
                            center_height_mm: *center_height_mm,
                            wrap_angle_deg: *wrap_angle_deg,
                            width_mm: *width_mm,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(138, 184, 52),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *axial_offset_mm += 2000.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::AssemblyPointEditor {
            assembly_index,
            name,
            origin_mm,
            is_vertical,
            dup_offset_mm,
        } => {
            egui::Window::new("装配点坐标定位与组合件复制（汽包/重叠换热器）")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([450.0, 290.0])
                .show(ctx, |ui| {
                    Grid::new("ap_edit_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("装配点名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("基准姿态:");
                        ui.horizontal(|ui| {
                            ui.radio_value(is_vertical, true, "立式 (+Z)");
                            ui.radio_value(is_vertical, false, "卧式 (+X)");
                        });
                        ui.end_row();
                        ui.label("原点坐标 X / Y / Z (mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut origin_mm[0]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut origin_mm[1]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut origin_mm[2]).speed(20.0));
                        });
                        ui.end_row();
                        ui.label("组合复制偏移 ΔX/ΔY/ΔZ:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[0]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[1]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[2]).speed(20.0));
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("提示：重叠式换热器可设 ΔZ=2600mm 点击「复制为新装配点」；汽包/液包可设偏移后顺接主构件")
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("复制为新装配点").clicked() {
                            submit_cmd = Some(EngineCommand::DuplicateAssemblyPoint {
                                assembly_index: *assembly_index,
                                offset_mm: *dup_offset_mm,
                            });
                            close_clicked = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("保存定位").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                submit_cmd = Some(EngineCommand::UpdateAssemblyPoint {
                                    assembly_index: *assembly_index,
                                    name: name.clone(),
                                    origin_mm: *origin_mm,
                                    orientation: if *is_vertical {
                                        Orientation::Vertical
                                    } else {
                                        Orientation::Horizontal
                                    },
                                });
                                close_clicked = true;
                            }
                        });
                    });
                });
        }
        ActiveDialog::EquipmentWizard(spec) => {
            egui::Window::new("设备向导式建模（立/卧容器 · 塔器 · 换热器）")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([480.0, 340.0])
                .show(ctx, |ui| {
                    Grid::new("wiz_form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("设备型式:");
                        egui::ComboBox::from_id_salt("wizard_eq_type")
                            .width(210.0)
                            .selected_text(spec.equipment_type.label())
                            .show_ui(ui, |ui| {
                                for t in WizardEquipmentType::ALL {
                                    ui.selectable_value(&mut spec.equipment_type, t, t.label());
                                }
                            });
                        ui.end_row();
                        ui.label("设备位号:");
                        ui.text_edit_singleline(&mut spec.equipment_tag);
                        ui.end_row();
                        ui.label("设备名称:");
                        ui.text_edit_singleline(&mut spec.equipment_name);
                        ui.end_row();
                        ui.label("主体材料:");
                        ui.text_edit_singleline(&mut spec.material);
                        ui.end_row();
                        ui.label("主壳体内径 Di (mm):");
                        ui.add(egui::DragValue::new(&mut spec.inner_diameter_mm).range(300.0..=10000.0).speed(20.0));
                        ui.end_row();
                        ui.label("直筒段长度 L (mm):");
                        ui.add(egui::DragValue::new(&mut spec.shell_length_mm).range(500.0..=30000.0).speed(50.0));
                        ui.end_row();
                        ui.label("壳体名义壁厚 δn (mm):");
                        ui.add(egui::DragValue::new(&mut spec.shell_thickness_mm).range(4.0..=120.0).speed(0.5));
                        ui.end_row();
                        ui.label("设计压力 / 温度:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut spec.design_pressure_mpa).range(0.0..=35.0).speed(0.1));
                            ui.label("MPa  /");
                            ui.add(egui::DragValue::new(&mut spec.design_temp_c).range(-196.0..=600.0).speed(5.0));
                            ui.label("℃");
                        });
                        ui.end_row();
                        ui.label("自动配置支座:");
                        ui.checkbox(&mut spec.include_supports, "自动生成鞍座 / 耳座 / 裙座");
                        ui.end_row();
                    });
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("一键生成设备模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                            .clicked()
                        {
                            submit_cmd = Some(EngineCommand::GenerateFromWizard {
                                spec: spec.clone(),
                            });
                            close_clicked = true;
                        }
                    });
                });
        }
        ActiveDialog::BatchNozzles {
            rows,
            csv_paste,
            csv_file_path,
        } => {
            let preset = active_material_preset(app);
            let default_proj = (app.suggested_diameter_mm() * 0.5 + 320.0).max(650.0);
            egui::Window::new("批量管口表编辑与 CSV/Excel 文件导入（借鉴 VCAD batgbfl）")
                .open(&mut keep_open)
                .resizable(true)
                .default_size([760.0, 475.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("表格行编辑（支持直接修改材料，点击确定一次性挂载至当前主构件）：")
                            .size(11.5)
                            .strong(),
                    );
                    let mut remove_idx = None;
                    egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                        Grid::new("batch_noz_grid").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                            ui.label("位号");
                            ui.label("DN");
                            ui.label("外伸H");
                            ui.label("壁厚");
                            ui.label("轴向距");
                            ui.label("方位°");
                            ui.label("补强");
                            ui.label("PN");
                            ui.label("材料");
                            ui.label("删");
                            ui.end_row();
                            for (i, r) in rows.iter_mut().enumerate() {
                                ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(68.0));
                                ui.add(egui::DragValue::new(&mut r.dn_mm).range(15.0..=1600.0).speed(5.0));
                                ui.add(egui::DragValue::new(&mut r.projection_mm).range(200.0..=5000.0).speed(10.0));
                                ui.add(egui::DragValue::new(&mut r.wall_thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.add(egui::DragValue::new(&mut r.axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                                ui.add(egui::DragValue::new(&mut r.angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.checkbox(&mut r.has_repad, "");
                                ui.add(egui::DragValue::new(&mut r.pn_mpa).range(0.0..=25.0).speed(0.2));
                                ui.add(egui::TextEdit::singleline(&mut r.material).desired_width(64.0));
                                if ui.small_button("×").clicked() {
                                    remove_idx = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                    });
                    if let Some(idx) = remove_idx {
                        rows.remove(idx);
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("＋ 新增一行").clicked() {
                            let next_n = rows.len() + 1;
                            rows.push(BatchNozzleSpec {
                                name: format!("N{next_n}"),
                                dn_mm: 100.0,
                                projection_mm: default_proj,
                                wall_thickness_mm: 8.0,
                                axial_offset_mm: 400.0 * next_n as f64,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                material: preset.nozzle_pipe.clone(),
                            });
                        }
                        if ui.small_button("清空表格").clicked() {
                            rows.clear();
                        }
                        if ui.small_button("导出管口表模板 CSV").clicked() {
                            let tpl = format!(
                                "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\nN1,150,{default_proj:.0},8,500,0,1,1.6,{}\nN2,150,{default_proj:.0},8,1400,180,1,1.6,{}\nM1,450,{default_proj:.0},12,950,90,1,1.6,{}\n",
                                preset.nozzle_pipe, preset.nozzle_pipe, preset.shell_plate
                            );
                            let p = std::path::Path::new(csv_file_path.as_str());
                            if let Some(par) = p.parent() && !par.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(par);
                            }
                            match std::fs::write(p, tpl.as_bytes()) {
                                Ok(()) => app.engine.status_message = format!("已导出管口表模板至 {csv_file_path}"),
                                Err(e) => app.engine.status_message = format!("导出模板失败：{e}"),
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("本地 CSV/TSV 文件:");
                        ui.add(egui::TextEdit::singleline(csv_file_path).desired_width(300.0));
                        if ui.button("读取文件并追加").clicked() {
                            match std::fs::read_to_string(csv_file_path.trim()) {
                                Ok(content) => {
                                    let parsed = pv_engine::parse_nozzle_csv_text(&content, &preset.nozzle_pipe, default_proj);
                                    let cnt = parsed.len();
                                    rows.extend(parsed);
                                    app.engine.status_message = format!("已从 {csv_file_path} 解析并追加 {cnt} 个管口");
                                }
                                Err(e) => {
                                    app.engine.status_message = format!("读取 {csv_file_path} 失败：{e}");
                                }
                            }
                        }
                    });
                    ui.label(
                        RichText::new("直接从 Excel/CSV 粘贴导入（自动跳过表头，列：位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料）：")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(egui::TextEdit::multiline(csv_paste).desired_rows(3).desired_width(ui.available_width()));
                    ui.horizontal(|ui| {
                        if ui.button("解析粘贴内容并追加至上表").clicked() {
                            let parsed = pv_engine::parse_nozzle_csv_text(csv_paste, &preset.nozzle_pipe, default_proj);
                            let cnt = parsed.len();
                            rows.extend(parsed);
                            app.engine.status_message = format!("已从粘贴文本解析并追加 {cnt} 个管口");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new(format!("批量挂载 ({}个)", rows.len())).color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                let parent_id = resolve_target_main_id(app);
                                if let Some(pid) = parent_id {
                                    submit_cmd = Some(EngineCommand::BatchAttachNozzles {
                                        parent_main_id: pid,
                                        nozzles: rows.clone(),
                                    });
                                }
                                close_clicked = true;
                            }
                        });
                    });
                });
        }
        ActiveDialog::ViewportConfig(cfg) => {
            // 1:1 复刻高惠官方手册第 7 页 `Dlg_Config`
            egui::Window::new("Dlg_Config — 视口背景设置")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([320.0, 175.0])
                .show(ctx, |ui| {
                    ui.label(RichText::new("视口背景模式").strong());
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut cfg.gradient, false, "纯色");
                        ui.radio_value(&mut cfg.gradient, true, "渐变（高惠经典）");
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("顶部颜色:");
                        ui.color_edit_button_srgb(&mut cfg.top_rgb);
                        ui.label("底部颜色:");
                        ui.color_edit_button_srgb(&mut cfg.bottom_rgb);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("恢复原版 #FFFFFF → #38C8CD").clicked() {
                            *cfg = BackgroundConfig::default();
                        }
                        if ui.button("应用").clicked() {
                            apply_bg = Some(*cfg);
                            close_clicked = true;
                        }
                    });
                    apply_bg = Some(*cfg);
                });
        }
        ActiveDialog::TriClip => {
            egui::Window::new("剖视图 — X/Y/Z 独立三向正反向剖切（高惠手册第 8 页）")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([430.0, 260.0])
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current_mut() {
                        let aabb = tab.scene.total_aabb;
                        let tri = &mut tab.viewport.tri_clip;
                        Grid::new("tri_clip_grid")
                            .num_columns(4)
                            .spacing([8.0, 8.0])
                            .show(ui, |ui| {
                                let rows: [(&str, usize, &mut pv_viewport::AxisClipPlane); 3] = [
                                    ("X 平面", 0, &mut tri.x),
                                    ("Y 平面", 1, &mut tri.y),
                                    ("Z 平面", 2, &mut tri.z),
                                ];
                                for (label, axis, plane) in rows {
                                    ui.checkbox(&mut plane.enabled, label);
                                    let lo = if aabb.is_valid() { aabb.min[axis] } else { 0.0 };
                                    let hi = if aabb.is_valid() { aabb.max[axis] } else { 1000.0 };
                                    let world_mm = lo + (hi - lo) * plane.ratio.clamp(0.0, 1.0);
                                    ui.add_enabled(
                                        plane.enabled,
                                        egui::Slider::new(&mut plane.ratio, 0.02..=0.98)
                                            .show_value(false),
                                    );
                                    ui.label(
                                        RichText::new(format!("{world_mm:.0} mm"))
                                            .size(11.0)
                                            .color(if plane.enabled {
                                                theme::ACCENT_DARK
                                            } else {
                                                theme::TEXT_MUTED
                                            }),
                                    );
                                    ui.add_enabled(
                                        plane.enabled,
                                        egui::Checkbox::new(&mut plane.invert, "反向"),
                                    );
                                    ui.end_row();
                                }
                            });
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut tab.viewport.show_clip_planes,
                            "显示半透明剖切参考平面与位置读数（截图时可取消勾选）",
                        );
                        ui.label(
                            RichText::new("支持 X/Y/Z 任意组合同时剖切（GPU 实时 60fps 裁剪 + 射线拾取同步过滤）")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.small_button("1/4 经典剖切 (X+Y)").clicked() {
                                tab.viewport.tri_clip.x = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                                tab.viewport.tri_clip.z.enabled = false;
                            }
                            if ui.small_button("纵剖半剖 (Y=50%)").clicked() {
                                tab.viewport.tri_clip.reset();
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                            }
                            if ui.small_button("全部复位").clicked() {
                                tab.viewport.tri_clip.reset();
                                tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                            }
                        });
                    }
                });
        }
        ActiveDialog::TubeLayout(state) => {
            let (still_open, cmd) = show_tube_layout_window(app, ctx, state);
            if !still_open {
                close_clicked = true;
            }
            submit_cmd = cmd;
        }
        ActiveDialog::Skirt {
            edit_id,
            name,
            material,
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
        } => {
            let (act, cmd) = show_skirt_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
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
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Gasket {
            edit_id,
            name,
            material,
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            let (act, cmd) = show_gasket_dialog(
                ctx,
                &mut keep_open,
                *edit_id,
                name,
                material,
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
                radial_expand_mm,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Tubesheet {
            edit_id,
            name,
            material,
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => {
            let (act, cmd) = show_tubesheet_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
                outer_diameter_mm,
                thickness_mm,
                tube_od_mm,
                tube_pitch_mm,
                hole_count,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::FlatCover {
            edit_id,
            name,
            material,
            outer_diameter_mm,
            thickness_mm,
        } => {
            let (act, cmd) = show_flat_cover_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
                outer_diameter_mm,
                thickness_mm,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::SupportLug {
            edit_id,
            name,
            material,
            axial_offset_mm,
            count,
            start_angle_deg,
            slotted_hole,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_support_lug_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                axial_offset_mm,
                count,
                start_angle_deg,
                slotted_hole,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::StiffeningRing {
            edit_id,
            name,
            material,
            axial_offset_mm,
            height_mm,
            thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_stiffening_ring_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                axial_offset_mm,
                height_mm,
                thickness_mm,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Platform {
            edit_id,
            name,
            material,
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_platform_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm,
                is_horizontal_vessel,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Ladder {
            edit_id,
            name,
            material,
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_ladder_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral,
                has_safety_cage,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::ClashReport => {
            egui::Window::new("3D 干涉与 50mm 安全净距检查报告")
                .open(&mut keep_open)
                .fixed_size([460.0, 260.0])
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current() {
                        if tab.scene.clash_alerts.is_empty() {
                            ui.label(
                                RichText::new("✅ 全机未检测到硬碰撞或小于 50mm 的安全净距告警。")
                                    .color(theme::WORKSHOP_GREEN)
                                    .strong(),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "共发现 {} 处干涉 / 净距提醒：",
                                    tab.scene.clash_alerts.len()
                                ))
                                .strong(),
                            );
                            ui.add_space(4.0);
                            for alert in &tab.scene.clash_alerts {
                                let col = if alert.is_hard_clash {
                                    Color32::from_rgb(208, 42, 42)
                                } else {
                                    Color32::from_rgb(198, 128, 18)
                                };
                                let prefix = if alert.is_hard_clash { "[红线干涉]" } else { "[净距预警]" };
                                ui.label(RichText::new(format!("{prefix} {}", alert.message)).color(col));
                            }
                        }
                    }
                });
        }
    }

    if let Some(bg) = apply_bg
        && let Some(tab) = app.engine.current_mut()
    {
        tab.viewport.background = bg;
    }
    if let Some(cmd) = submit_cmd {
        app.engine.dispatch(cmd);
    }
    for cmd in extra_cmds {
        app.engine.dispatch(cmd);
    }
    if keep_open && !close_clicked {
        app.active_dialog = Some(dlg);
    }
}

fn resolve_target_main_id(app: &HuyangPvApp) -> Option<NodeId> {
    app.engine.current().and_then(|t| {
        t.selected_node
            .filter(|id| t.doc.find_main(*id).is_some())
            .or_else(|| {
                t.doc
                    .assemblies
                    .first()
                    .and_then(|a| {
                        a.main_chain
                            .iter()
                            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                    })
                    .or_else(|| t.doc.assemblies.first().and_then(|a| a.main_chain.first()))
                    .map(|m| m.id)
            })
    })
}

/// SolidCraft 风格快捷命令搜索面板（按 `S` 呼出，模糊搜索所有注册命令）
pub fn show_command_palette(app: &mut HuyangPvApp, ctx: &Context) {
    if !app.show_palette {
        return;
    }
    let mut triggered: Option<&'static str> = None;
    let mut open = app.show_palette;

    egui::Window::new("快捷命令面板 (按 S 呼出 / Esc 关闭)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 120.0])
        .fixed_size([460.0, 340.0])
        .show(ctx, |ui| {
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.palette_query)
                    .hint_text("输入中文关键词或命令 ID，例如：筒体、封头、万管、报工、快照...")
                    .desired_width(ui.available_width()),
            );
            te.request_focus();

            ui.separator();
            let q = app.palette_query.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(265.0).show(ui, |ui| {
                for cmd in PvEngine::registered_commands() {
                    if !q.is_empty()
                        && !cmd.title.to_lowercase().contains(&q)
                        && !cmd.id.to_lowercase().contains(&q)
                        && !cmd.category.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let resp = ui.add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(
                            RichText::new(format!("[{}] {}  —  {}", cmd.category, cmd.title, cmd.id))
                                .size(12.0),
                        )
                        .fill(theme::SURFACE_WHITE),
                    );
                    if resp.clicked() {
                        triggered = Some(cmd.id);
                    }
                }
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    app.show_palette = open;

    if let Some(id) = triggered {
        app.show_palette = false;
        app.trigger_registered_command(id);
    }
}
