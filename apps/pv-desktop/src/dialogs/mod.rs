//! 三段式参数对话框（左表单 + 右蓝色矢量尺寸示意图 + 底部实时计算查询）
//! 以及交互式快捷命令面板（按 S 呼出）

use crate::PvStudioApp;
use crate::dialog_helpers::{
    DialogAction, DialogSheetPreviewSpec, StandardDrivenHeaderState, active_material_preset,
    clear_dialog_sheet_preview, dialog_footer_buttons_ui, dialog_footer_checked_buttons_ui,
    dialog_sheet_toggle_ui, exact_gb150_material, gh_bottom_summary_bar, gh_form_left_column_width,
    gh_group_box, gh_kv_chip, gh_tab_bar, gh_validation_banner, material_picker_ui,
    next_incremented_tag, primary_shell_material, render_dialog_sheet_preview,
    render_parent_el_banner, render_standard_driven_header, resolve_parent_context,
    sheet_params_hash, show_flat_cover_dialog, show_gasket_dialog, show_ladder_dialog,
    show_platform_dialog, show_skirt_dialog, show_stiffening_ring_dialog, show_support_lug_dialog,
    show_tubesheet_dialog, suggest_next_nozzle_tag,
};
use crate::tube_layout_dialog::{TubeLayoutDialogState, show_tube_layout_window};
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Vec2};
use pv_engine::{
    BatchNozzleSpec, EngineCommand, EquipmentWizardSpec, PvEngine, StrengthEstimator,
    WizardEquipmentType,
    nozzle_schedule::{NozzleScheduleRow, extract_nozzle_schedule},
};
use pv_geom::formulas;
use pv_model::{
    Attachment, AttachmentKind, AxialDatum, CladSpec, ComponentDesignCondition, InternalBaffleKind,
    JacketKind, LegType, LiftingLugKind, MainComponent, MainComponentKind, NodeId,
    NozzleFlangeSpec, Orientation, PartVisual, SaddleDetailSpec, SafetyReliefKind, SightGlassKind,
    SkirtChairSpec, SphericalHeadKind, StiffeningRingSection, TankRoofKind, TowerInternalKind,
    spherical_head_dome_height_mm,
};
use pv_standards::{
    BRACKET_SUPPORT_STANDARDS, FlangeStandard, FlangeType, LEG_SUPPORT_STANDARDS,
    LIFTING_LUG_STANDARDS, MANHOLE_HANDHOLE_STANDARDS, SIGHT_GLASS_STANDARDS, StandardsCatalog,
    VesselFlangeType, find_reinforcing_pad,
};
use pv_ui_kit::{diagrams, theme};
use pv_viewport::{BackgroundConfig, ViewportColorScheme};

mod attachments;
mod attachments_nozzle;
mod attachments_process;
mod attachments_special;
mod command_palette;
mod constructors;
mod constructors_from_model;
pub mod lug_standard_tables;
mod main_parts;
mod main_parts_ext;
mod main_parts_flange_cone;
mod tools;

#[cfg(test)]
#[path = "roundtrip_tests.rs"]
mod roundtrip_tests;

pub use command_palette::show_command_palette;

/// 装配点基准姿态模式（立 / 卧 / 斜三态）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApOrientationMode {
    /// 立式（沿 +Z 竖直向上生长）
    Vertical,
    /// 卧式（沿 +X 水平向右生长）
    Horizontal,
    /// 任意倾角（倾斜冷凝器 / 沉降罐，带方位偏角与仰角）
    Tilted,
}

impl ApOrientationMode {
    /// 从模型姿态解析弹窗模式与斜姿角度
    #[must_use]
    pub fn from_orientation(o: Orientation) -> (Self, f64, f64) {
        match o {
            Orientation::Vertical => (Self::Vertical, 0.0, 90.0),
            Orientation::Horizontal => (Self::Horizontal, 0.0, 0.0),
            Orientation::Tilted { yaw_deg, pitch_deg } => (Self::Tilted, yaw_deg, pitch_deg),
        }
    }

    /// 中文标签
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Vertical => "立式 (+Z)",
            Self::Horizontal => "卧式 (+X)",
            Self::Tilted => "斜式 (倾角)",
        }
    }
}

/// 当前激活弹窗类型
#[derive(Debug, Clone)]
pub enum ActiveDialog {
    /// 1:1 复刻标准手册：椭圆封头三段式参数对话框（含复层、设计条件与成形工艺扩展）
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
        head_type: String,
        forming_method: String,
        clad: CladSpec,
        design_cond: ComponentDesignCondition,
    },
    /// 筒体三段式参数对话框（支持末尾顺接或指定主构件前插入，含复层与设计条件）
    Cylinder {
        edit_id: Option<NodeId>,
        insert_before: Option<(usize, usize)>,
        name: String,
        material: String,
        di_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
        shell_kind: String,
        /// 始端削边长度 L1（mm，0 = 未削边）
        trim_l1_mm: f64,
        /// 始端削边后对接厚度 δ1（mm，0 = 未削边）
        trim_d1_mm: f64,
        /// 末端削边长度 L2（mm，0 = 未削边）
        trim_l2_mm: f64,
        /// 末端削边后对接厚度 δ2（mm，0 = 未削边）
        trim_d2_mm: f64,
        clad: CladSpec,
        design_cond: ComponentDesignCondition,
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
        cone_kind: String,
        r1_mm: f64,
        r2_mm: f64,
        h1_mm: f64,
        h2_mm: f64,
        /// 偏心锥偏心方位角 θ（°）
        eccentric_azimuth_deg: f64,
        /// 锥壳上下/左右翻转标记
        flipped: bool,
    },
    /// 设备法兰对话框（NB/T 47021~47023 标准型式选型 + 细部尺寸 + 配对法兰与螺柱自动算长）
    EquipmentFlange {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        flange_type: VesselFlangeType,
        di_mm: f64,
        do_mm: f64,
        height_mm: f64,
        bolt_count: u32,
        facing: String,
        pn_mpa: f64,
        flipped: bool,
        paired_with_gasket: bool,
        gasket_thickness_mm: f64,
        bolt_dia_mm: f64,
        /// 法兰盘厚度 δ / C（mm）
        ring_thickness_mm: f64,
        /// 锥颈高度 h2（mm）
        neck_height_h2_mm: f64,
        /// 直边/焊接端高度 h1（mm）
        straight_height_h1_mm: f64,
        /// 过渡圆弧半径 R（mm）
        fillet_r_mm: f64,
        /// 密封面外径 d（mm）
        facing_d_mm: f64,
        /// 密封面突台高度 f1（mm）
        facing_f1_mm: f64,
        /// 凹凸/榫槽面凸台/榫高 f2（mm）
        facing_f2_mm: f64,
        /// 凹凸/榫槽面凹槽深 f3（mm）
        facing_f3_mm: f64,
        /// 配对螺柱标准长度 L（mm）
        stud_length_mm: f64,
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
        /// 吊索与铅垂线夹角 θ（度，默认 0° 垂直起吊）
        sling_angle_deg: f64,
        /// 吊装设备公称直径 DN（mm）
        device_dn_mm: f64,
        /// 封头名义厚度 δ（mm）
        head_thk_mm: f64,
        /// 销轴直径 d₁（mm）
        pin_shaft_dia_mm: f64,
        /// 封头型式（0=标准椭圆 1=半球 2=其他）
        head_kind_idx: usize,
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
        glass_material: String,
        flange_material: String,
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
        tray_start_no: u32,
        tray_no_step: i32,
        support_ring_width_mm: f64,
        support_ring_thickness_mm: f64,
        downcomer_thickness_mm: f64,
        packing_material: String,
        packing_bulk_density_kg_m3: f64,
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
        has_drain_valve: bool,
        has_heat_tracing: bool,
        has_remote_transmitter: bool,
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
        outlet_dn_mm: f64,
        set_pressure_mpa: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        axial_datum: AxialDatum,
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
        outlet_dn_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        has_flame_arrestor: bool,
        axial_datum: AxialDatum,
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
        outlet_dn_mm: f64,
        projection_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        pn_mpa: f64,
        has_siphon_or_elbow: bool,
        elbow_drop_height_mm: f64,
        has_skirt_sleeve: bool,
        axial_datum: AxialDatum,
    },
    /// 企业非标自定义部件 / 外购件参数对话框（长方体/圆柱管/2D回转截面/外部STL网格，正式计重进BOM）
    CustomPart {
        edit_id: Option<NodeId>,
        name: String,
        part_no: String,
        material: String,
        /// 0=长方体, 1=圆柱/管, 2=2D回转截面, 3=外部STL/OBJ网格
        shape_mode: usize,
        length_mm: f64,
        width_mm: f64,
        height_mm: f64,
        od_mm: f64,
        id_mm: f64,
        profile_text: String,
        mesh_path: String,
        mesh_scale: f64,
        imported_brep: Option<pv_model::CustomPartShape>,
        add_cylindrical_cut: bool,
        cut_origin_mm: [f64; 3],
        cut_radius_mm: f64,
        cut_height_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        radial_offset_mm: f64,
        rot_deg: [f64; 3],
        use_override_weight: bool,
        override_weight_kg: f64,
        is_purchased: bool,
        remark: String,
    },
    /// 工艺接管 / 人孔对话框（HG/T 20592 / 20615 / 20623 管法兰与人孔/补强圈标准联动）
    Nozzle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        wall_thickness_mm: f64,
        axial_offset_mm: f64,
        from_end: bool,
        angle_deg: f64,
        has_repad: bool,
        pn_mpa: f64,
        is_manhole: bool,
        flange_standard: FlangeStandard,
        /// 完整管法兰标准代号（含 GB/T 9124.1/.2-2019 与 SH/T 3406-2022 等兼容标准）
        flange_standard_code: String,
        flange_type: FlangeType,
        class_rating: u32,
        facing: String,
        flange_material: String,
        repad_material: String,
        internal_projection_mm: f64,
        eccentricity_mm: f64,
        has_blind_flange: bool,
        has_mating_fasteners: bool,
        has_elbow: bool,
        service_purpose: String,
        reinforce_type: String,
        tilt_angle_deg: f64,
        elbow_radius_kind: String,
        elbow_orient_deg: f64,
        manhole_open_dir: String,
        manhole_open_angle_deg: f64,
        manhole_standard: String,
        manhole_facing: String,
        generate_part_drawing: bool,
    },
    /// 卧式鞍座对话框（支持新建挂载与二次编辑，持久化 NB/T 47065.1 细部）
    Saddle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        center_height_mm: f64,
        wrap_angle_deg: f64,
        width_mm: f64,
        spec: SaddleDetailSpec,
    },
    /// 多装配点精确定位与组合复制弹窗（汽包/液包/重叠式换热器）
    AssemblyPointEditor {
        assembly_index: usize,
        name: String,
        origin_mm: [f64; 3],
        /// 基准姿态模式（立 / 卧 / 斜三态，斜姿带方位偏角与仰角参数）
        orientation_mode: ApOrientationMode,
        /// 斜姿方位偏角（度）
        yaw_deg: f64,
        /// 斜姿仰角（度）
        pitch_deg: f64,
        dup_offset_mm: [f64; 3],
    },
    /// 只读参考底模位姿调整弹窗（XYZ 偏移与单位缩放 1×=mm / 1000×=m→mm）
    ReferenceMeshPose {
        /// 当前编辑的参考底模图层索引
        index: usize,
        /// 图层显示名称（索引切换时从引擎回读）
        name: String,
        /// 世界坐标偏移（mm）
        offset_mm: [f32; 3],
        /// 统一缩放倍率（1.0 = mm，1000.0 = m→mm）
        scale: f32,
    },
    /// 1:1 复刻高惠说明书 4.6 节：向导式设备建模弹窗
    EquipmentWizard(EquipmentWizardSpec),
    /// 票 4 泳道 T4-B：统一「管口表管理工作台」（合并原批量管口导入 + 管口表双向联动两弹窗）
    NozzleWorkbench {
        /// 既有管口表（模型实时提取，可编辑后随一键同步按位号回写）
        schedule_rows: Vec<NozzleScheduleRow>,
        /// 本批新增管口行 = 规格 + 解析标注（默认/推断单元格逐格标出）
        new_rows: Vec<pv_engine::BatchNozzleRowParsed>,
        /// CSV 粘贴文本
        csv_paste: String,
        /// 本地 CSV/TSV 文件路径
        csv_file_path: String,
        /// 最近一次导入的结构化预检报告（成功行 + 跳过行明细并列，绝不静默丢行）
        precheck: tools::nozzle_workbench::NozzleCsvPrecheck,
        /// 当前页签（0 = 管口总表 | 1 = CSV 导入与预检）
        tab: usize,
        /// 上次回写/同步的结果摘要
        last_outcome: String,
    },
    /// 1:1 复刻高惠手册 §3.7 & §3.10 `Dlg_Config` 视口背景、字高、显示精度与配色方案弹窗
    ViewportConfig {
        scheme: ViewportColorScheme,
        scheme_path: String,
    },
    /// 换热器 2D 交互式布管画布弹窗
    TubeLayout(Box<TubeLayoutDialogState>),
    /// 塔器裙座参数对话框（NB/T 47041，支持圆筒/圆锥、搭接下封头与螺栓座细部）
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
        chair_spec: SkirtChairSpec,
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
    /// 外/内压加强圈参数对话框（GB/T 150.3，持久化型钢截面与内外侧配置）
    StiffeningRing {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        height_mm: f64,
        thickness_mm: f64,
        section: StiffeningRingSection,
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
        has_fall_arrester: bool,
        intermediate_platform_elevations_mm: Vec<f64>,
        standard_code: String,
    },
    /// 3D 干涉与 50mm 安全净距检查报告
    ClashReport,
    /// 高惠 5 页签料仓专业计算弹窗（主体/仓顶裙座/筒体/料斗/裙座 + 模型一键抓取）
    SiloCalc {
        tab: usize,
        input: pv_engine::SiloDetailedInput,
        synced_from_model: bool,
    },
    /// 票 4 泳道 T4-B：统一「工程计算器」（合并原标准公式计算书与自定义表达式双弹窗）
    EngineeringCalculator {
        /// 0 = 标准公式计算书 | 1 = 自定义表达式与计算书生成
        active_tab: usize,
        /// 标准公式计算书报告（由校核页、自定义求值或模板生成）
        report: Option<pv_engine::FormulaReport>,
        math_mode: bool,
        decimals: usize,
        export_hint: String,
        /// 自定义公式页签状态
        custom_title: String,
        custom_expr: String,
        custom_unit: String,
        custom_vars: Vec<(String, f64)>,
    },
    /// 批量操作：按构件类别一键批量修改材料弹窗
    BatchMaterialEdit {
        /// 0=全部构件, 1=仅主壳体(筒体/封头/锥壳/球壳), 2=仅接管/人孔, 3=仅法兰/管板, 4=仅支座/梯台
        scope: u8,
        target_material: String,
        last_result: String,
    },
    /// 批量液体与批量保温：实时 3D 液位充液核算 + 保温涂装估算弹窗
    BatchLiquidInsulation {
        liquid_ratio: f32,
        insulation_thk_mm: f64,
        insulation_density_kg_m3: f64,
    },
    /// 球形储罐球壳参数对话框（GB/T 12337-2014）
    SphereShell {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        inner_diameter_mm: f64,
        thickness_mm: f64,
        petal_bands: u32,
    },
    /// 立式常压储罐底板参数对话框（GB 50341）
    TankBottom {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        diameter_mm: f64,
        plate_thickness_mm: f64,
        annular_ring_thickness_mm: f64,
        slope_ratio: f64,
    },
    /// 立式常压储罐顶盖参数对话框（GB 50341 自支撑拱顶/锥顶）
    TankRoof {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        diameter_mm: f64,
        thickness_mm: f64,
        roof_kind: TankRoofKind,
        rise_height_mm: f64,
    },
    /// 球罐赤道支柱组参数对话框（GB/T 12337）
    SphereColumns {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        count: u32,
        column_od_mm: f64,
        drop_height_mm: f64,
    },
    /// 球罐/容器外壁预焊件组参数对话框
    PreWeldClip {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        count: u32,
        latitude_deg: f64,
        clip_width_mm: f64,
        clip_height_mm: f64,
        /// 高惠「角度表达式」原文（如 `160*200*240*280`），为空表示按数量均布
        azimuth_expr: String,
    },
    /// 塔器防风振螺旋破风板参数对话框（NB/T 47041）
    HelicalStrake {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_start_mm: f64,
        height_mm: f64,
        pitch_mm: f64,
        starts: u32,
        width_mm: f64,
        thickness_mm: f64,
        start_angle_deg: f64,
    },
    /// 球罐快捷计算预填弹窗（GB/T 12337，票4 X1：瓜瓣尺寸/球罐强度计算共用，输入逐项标注来源）
    QuickSphereCalc {
        /// 0=瓜瓣尺寸计算（默认 5 带）1=球罐强度计算（默认 3 带）
        mode: u8,
        inner_diameter_mm: f64,
        design_pressure_mpa: f64,
        band_count: u32,
        /// 内径是否取自模型实测
        di_from_model: bool,
        /// 设计压力是否取自模型实测
        pressure_from_model: bool,
    },
    /// 绕管换热器缠绕计算预填弹窗（票4 X1：不再写死 Ø1600×6500 直接出数）
    QuickWoundCalc {
        shell_inner_diameter_mm: f64,
        bundle_height_mm: f64,
        /// 壳体内径是否取自模型实测
        di_from_model: bool,
        /// 缠绕高度是否取自模型实测
        height_from_model: bool,
    },
    /// GB 50341 常压储罐计算预填弹窗（票4 X1：罐壁总高不再写死 8000）
    QuickStorageTankCalc {
        diameter_mm: f64,
        total_height_mm: f64,
        /// 罐径是否取自模型实测
        di_from_model: bool,
        /// 罐壁总高是否取自模型实测
        height_from_model: bool,
    },
    /// 塔器批量平台快捷弹窗（票4 X1：层数可改，不再固定 20 层）
    BatchPlatformQuick {
        /// 批量挂载目标主构件 ID（打开弹窗时已定位）
        parent_main_id: NodeId,
        levels: u32,
        start_elevation_mm: f64,
        spacing_mm: f64,
        width_mm: f64,
        standard_code: String,
    },
}

/// 单帧弹窗渲染共享上下文（供主构件/附属件/工具子模块复用）
pub(super) struct DialogFrameState {
    pub shell_mat: Option<String>,
    pub design_p: f64,
    pub design_t: f64,
    pub corr_a: f64,
    pub weld_phi: f64,
    pub keep_open: bool,
    pub close_clicked: bool,
    pub submit_cmd: Option<EngineCommand>,
    pub extra_cmds: Vec<EngineCommand>,
    pub apply_bg: Option<BackgroundConfig>,
    pub apply_scheme: Option<ViewportColorScheme>,
}

/// 渲染当前打开的三段式参数对话框
/// 视口配置弹窗关闭时，把全局网格精度回滚到当前文档自身的精度
pub fn rollback_mesh_precision(app: &mut PvStudioApp) {
    if let Some(tab) = app.engine.current_mut()
        && pv_engine::set_mesh_precision(tab.viewport.display_precision)
    {
        tab.rebuild_scene();
    }
}

pub fn show_active_dialog(app: &mut PvStudioApp, ctx: &Context, esc_pressed: bool) {
    let Some(mut dlg) = app.dialogs.active_dialog.take() else {
        app.dialogs.active_dialog_dirty = false;
        app.dialogs.active_dialog_was_open = false;
        app.dialogs.confirm_discard_active_dialog = false;
        return;
    };
    // 只把「文本输入/删除」计为脏，避免点页签、拖标题也触发丢弃确认；
    // 打开弹窗的那一次点击所在帧不计，防止刚打开就提示。
    if app.dialogs.active_dialog_was_open {
        let typed = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Key {
                            pressed: true,
                            key: egui::Key::Backspace | egui::Key::Delete,
                            ..
                        }
                )
            })
        });
        if typed {
            app.dialogs.active_dialog_dirty = true;
        }
    } else {
        app.dialogs.active_dialog_dirty = false;
        app.dialogs.confirm_discard_active_dialog = false;
    }
    app.dialogs.active_dialog_was_open = true;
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

    let mut state = DialogFrameState {
        shell_mat,
        design_p,
        design_t,
        corr_a,
        weld_phi,
        keep_open: true,
        close_clicked: esc_pressed,
        submit_cmd: None,
        extra_cmds: Vec::new(),
        apply_bg: None,
        apply_scheme: None,
    };

    if !main_parts::try_show_main_part_dialog(&mut dlg, app, ctx, &mut state)
        && !main_parts_ext::try_show_main_part_ext_dialog(&mut dlg, app, ctx, &mut state)
        && !attachments::try_show_attachment_dialog(&mut dlg, app, ctx, &mut state)
        && !attachments_process::try_show_process_attachment_dialog(&mut dlg, app, ctx, &mut state)
        && !attachments_special::try_show_special_attachment_dialog(&mut dlg, app, ctx, &mut state)
    {
        if app.dialogs.dialog_undo_token.is_some() {
            rollback_pending_dialog_preview(app, Some(ctx));
        }
        let _ = tools::try_show_tool_dialog(&mut dlg, app, ctx, &mut state);
    }

    finalize_active_dialog_frame(app, ctx, dlg, &mut state);
}

/// 结算单帧参数弹窗提交、关闭与脏状态丢弃确认（供主渲染循环与无头单测共用）
pub(crate) fn finalize_active_dialog_frame(
    app: &mut PvStudioApp,
    ctx: &Context,
    dlg: ActiveDialog,
    state: &mut DialogFrameState,
) {
    if let Some(scheme) = state.apply_scheme.take() {
        let precision_changed = pv_engine::set_mesh_precision(scheme.display_precision);
        for tab in &mut app.engine.tabs {
            let tab_prec_changed = tab.viewport.display_precision != scheme.display_precision;
            tab.viewport.apply_color_scheme(&scheme);
            if precision_changed || tab_prec_changed {
                tab.rebuild_scene();
            }
        }
        app.dialogs.active_dialog_dirty = false;
    } else if matches!(dlg, ActiveDialog::ViewportConfig { .. })
        && (!state.keep_open || state.close_clicked)
    {
        rollback_mesh_precision(app);
    } else if let Some(bg) = state.apply_bg.take()
        && let Some(tab) = app.engine.current_mut()
    {
        tab.viewport.background = bg;
        app.dialogs.active_dialog_dirty = false;
    }
    // 轻悬浮实时预览事务结算（票 4 T4-B）：先判定本帧是否产生了提交命令；
    // 结算本身延迟到丢弃确认（Esc / × 的「放弃修改？」）落定之后执行。
    let had_preview_submission = state.submit_cmd.is_some() || !state.extra_cmds.is_empty();
    if let Some(cmd) = state.submit_cmd.take() {
        app.dispatch_core_command(cmd);
        app.dialogs.active_dialog_dirty = false;
    }
    for cmd in state.extra_cmds.drain(..) {
        app.dispatch_core_command(cmd);
    }
    // Esc / × / 取消 遇到已编辑内容时先确认，避免整表单输入被静默丢弃。
    if (state.close_clicked || !state.keep_open)
        && app.dialogs.active_dialog_dirty
        && !app.dialogs.confirm_discard_active_dialog
    {
        state.close_clicked = false;
        state.keep_open = true;
        app.dialogs.confirm_discard_active_dialog = true;
    }
    if app.dialogs.confirm_discard_active_dialog {
        // 确认框打开期间若用户误触发底层窗口关闭或按键，未点「放弃修改」前绝不直接丢弃表单
        state.close_clicked = false;
        state.keep_open = true;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.dialogs.confirm_discard_active_dialog = false;
        } else {
            let mut confirm_open = true;
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_overlay_discard_active_dialog",
                "放弃未保存的修改？",
                [440.0, 176.0],
                &mut confirm_open,
                |ui| {
                    ui.label(
                        RichText::new("当前弹窗有未保存的修改，关闭后将丢失。是否继续？")
                            .size(11.8),
                    );
                },
                |ui| dialog_footer_buttons_ui(ui, false, false, "放弃修改"),
            );
            if !confirm_open {
                // 点确认框右上角 × 等同于取消放弃，回到编辑弹窗。
                app.dialogs.confirm_discard_active_dialog = false;
            } else {
                match act {
                    Some(DialogAction::ConfirmClose) => {
                        state.close_clicked = true;
                        app.dialogs.active_dialog_dirty = false;
                        app.dialogs.confirm_discard_active_dialog = false;
                    }
                    Some(DialogAction::Cancel) => {
                        app.dialogs.confirm_discard_active_dialog = false;
                    }
                    _ => {}
                }
            }
        }
    }
    // 轻悬浮实时预览事务结算（票 4 T4-B）：确定提交 → 整段调参合并为 1 步撤销；
    // 取消 / Esc 关闭（含确认放弃修改）→ 整体回滚零撤销污染；弹窗保持打开且无提交 → 令牌归还续用。
    if let Some(token) = app.dialogs.dialog_undo_token.take() {
        if had_preview_submission {
            app.engine.commit_undo_transaction(token, true);
        } else if state.keep_open && !state.close_clicked {
            app.dialogs.dialog_undo_token = Some(token);
        } else {
            let _ = app.engine.rollback_undo_transaction(token);
            clear_active_live_preview_and_restore_selection(app, Some(ctx));
        }
    }
    if state.keep_open && !state.close_clicked {
        app.dialogs.active_dialog = Some(dlg);
    } else {
        clear_active_live_preview_and_restore_selection(app, Some(ctx));
        app.dialogs.active_dialog_dirty = false;
        app.dialogs.active_dialog_was_open = false;
        app.dialogs.confirm_discard_active_dialog = false;
    }
}

/// 统一回滚任何尚未结算的轻悬浮实时预览事务，复原对应文档标签页选区、销毁临时预建状态并递增防抖代次。
///
/// 供跨弹窗切换、跳转无预览弹窗（如计算器）、切换/关闭文档标签页等场景直接调用。
pub(crate) fn rollback_pending_dialog_preview(app: &mut PvStudioApp, ctx: Option<&Context>) {
    if let Some(token) = app.dialogs.dialog_undo_token.take() {
        let _ = app.engine.rollback_undo_transaction(token);
    }
    clear_active_live_preview_and_restore_selection(app, ctx);
}

fn finish_live_preview_session(app: &mut PvStudioApp, ctx: Option<&Context>) {
    let old_epoch = app.dialogs.live_preview_epoch;
    let old_kind = app.dialogs.live_preview_kind.take();
    app.dialogs.live_preview_node = None;
    app.dialogs.live_preview_saved_sel = None;
    app.dialogs.live_preview_tab_idx = None;
    if let (Some(c), Some(kind_key)) = (ctx, old_kind) {
        crate::dialog_helpers::clear_live_preview_debounce(c, kind_key, old_epoch);
    }
    app.dialogs.live_preview_epoch = old_epoch.wrapping_add(1);
}

fn clear_active_live_preview_and_restore_selection(app: &mut PvStudioApp, ctx: Option<&Context>) {
    let saved_sel = app.dialogs.live_preview_saved_sel.take();
    let tab_idx = app.dialogs.live_preview_tab_idx.take();
    if let Some(orig_sel) = saved_sel {
        let target_idx = tab_idx.filter(|&idx| idx < app.engine.tabs.len());
        let tab_opt = match target_idx {
            Some(idx) => app.engine.tabs.get_mut(idx),
            None => app.engine.current_mut(),
        };
        if let Some(tab) = tab_opt {
            tab.selected_node = orig_sel;
        }
    }
    finish_live_preview_session(app, ctx);
}

/// 将 `extra_cmds` 中使用占位符 `node_id: 0`（表示当前选中节点）的扩展命令绑定到实际预建节点 `pid`
pub(super) fn remap_zero_node_id_in_cmds(cmds: &mut [EngineCommand], pid: NodeId) {
    for cmd in cmds {
        match cmd {
            EngineCommand::SetNodeCladAndDesignCond { node_id, .. }
            | EngineCommand::SetMainPartExtraMeta { node_id, .. }
            | EngineCommand::SetMainPlacementOverride { node_id, .. }
            | EngineCommand::SetPlatformDetailSpec { node_id, .. }
                if *node_id == 0 =>
            {
                *node_id = pid;
            }
            _ => {}
        }
    }
}

/// 轻悬浮元件参数弹窗双态（编辑 + 新建）80ms 防抖实时 3D 预览闭环助手：
/// - 若发现之前挂着另一类弹窗未结清的预览事务，立即先回滚再为本弹窗开新事务；
/// - 首次进入弹窗自动开启原子撤销事务并记录初始标签页索引与选区；
/// - 调参停顿满 80ms 且未按下鼠标按键时：编辑态直接刷新 3D，新建态首次预追加并记录临时节点 ID，后续就地刷新；
/// - 点击「确定 / 确定并继续」时：若新建态已预追加，自动把 `submit_cmd` 改写为对应 `Update*(pid)` 防止重复创建，
///   清理会话并递增防抖代次，由 `finalize_active_dialog_frame` 统一合并为单步 Undo；
/// - 点击「取消 / Esc / 切换弹窗 / 切换或关闭 Tab」时：整体回滚零 Undo 污染并复原选区。
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_live_preview_tx(
    app: &mut PvStudioApp,
    ctx: &Context,
    state: &mut DialogFrameState,
    kind_key: &'static str,
    params_hash: u64,
    edit_id: Option<NodeId>,
    make_update: impl FnOnce(NodeId) -> EngineCommand,
    make_create: impl FnOnce() -> EngineCommand,
) {
    if app.dialogs.dialog_undo_token.is_some()
        && app
            .dialogs
            .live_preview_kind
            .is_some_and(|prev| prev != kind_key)
    {
        rollback_pending_dialog_preview(app, Some(ctx));
    }

    if app.dialogs.dialog_undo_token.is_none() {
        app.dialogs.dialog_undo_token = app.engine.begin_undo_transaction();
        let saved_sel = app.engine.current().and_then(|t| t.selected_node);
        app.dialogs.live_preview_kind = Some(kind_key);
        app.dialogs.live_preview_node = None;
        app.dialogs.live_preview_saved_sel = Some(saved_sel);
        app.dialogs.live_preview_tab_idx = Some(app.engine.active_tab);
    } else if app.dialogs.live_preview_kind.is_none() {
        app.dialogs.live_preview_kind = Some(kind_key);
    }

    let spawned_id = app.dialogs.live_preview_node;
    let active_node_id = edit_id.or(spawned_id);
    let submitted_now = state.submit_cmd.is_some();

    if !submitted_now && state.keep_open && !state.close_clicked {
        let epoch = app.dialogs.live_preview_epoch;
        crate::dialog_helpers::live_preview_dispatch(ctx, kind_key, epoch, params_hash, || {
            if let Some(id) = active_node_id {
                let _ = app.try_dispatch_core_command(make_update(id));
            } else {
                let pre_sel = app.engine.current().and_then(|t| t.selected_node);
                let res = app.try_dispatch_core_command(make_create());
                if res.is_ok()
                    && let Some(new_id) = app.engine.current().and_then(|t| t.selected_node)
                    && Some(new_id) != pre_sel
                {
                    app.dialogs.live_preview_node = Some(new_id);
                }
            }
        });
        if let Some(pid) = app.dialogs.live_preview_node {
            remap_zero_node_id_in_cmds(&mut state.extra_cmds, pid);
        }
    } else if submitted_now {
        if edit_id.is_none()
            && let Some(pid) = spawned_id
        {
            if let Some(EngineCommand::BatchTransaction { commands, .. }) = &mut state.submit_cmd {
                if let Some(first) = commands.first_mut() {
                    *first = make_update(pid);
                }
                for cmd in commands.iter_mut().skip(1) {
                    if let EngineCommand::InsertReusableComponent { parent_main_id, .. } = cmd
                        && parent_main_id.is_none()
                    {
                        *parent_main_id = Some(pid);
                    }
                }
            } else {
                state.submit_cmd = Some(make_update(pid));
            }
            remap_zero_node_id_in_cmds(&mut state.extra_cmds, pid);
        }
        finish_live_preview_session(app, Some(ctx));
    }
}

impl ActiveDialog {
    /// 判断新建弹窗是否必须依附于已有主构件（空设备时拦截提示先建筒体/封头）
    #[must_use]
    pub fn requires_parent_main(&self) -> bool {
        matches!(
            self,
            Self::SupportLeg { edit_id: None, .. }
                | Self::LiftingLug { edit_id: None, .. }
                | Self::SightGlass { edit_id: None, .. }
                | Self::TowerInternal { edit_id: None, .. }
                | Self::NameplateAndGround { edit_id: None, .. }
                | Self::LevelGauge { edit_id: None, .. }
                | Self::Handhole { edit_id: None, .. }
                | Self::InsulationSupportRing { edit_id: None, .. }
                | Self::InternalBaffleOrPipe { edit_id: None, .. }
                | Self::BracketSupport { edit_id: None, .. }
                | Self::SafetyReliefDevice { edit_id: None, .. }
                | Self::ExternalJacketOrCoil { edit_id: None, .. }
                | Self::AgitatorAssembly { edit_id: None, .. }
                | Self::BreatherAndArrestor { edit_id: None, .. }
                | Self::CathodicAnode { edit_id: None, .. }
                | Self::DrainAndVentSet { edit_id: None, .. }
                | Self::CustomPart { edit_id: None, .. }
                | Self::Nozzle { edit_id: None, .. }
                | Self::SupportLug { edit_id: None, .. }
                | Self::StiffeningRing { edit_id: None, .. }
                | Self::Platform { edit_id: None, .. }
                | Self::Ladder { edit_id: None, .. }
                | Self::Saddle { edit_id: None, .. }
                | Self::SphereColumns { edit_id: None, .. }
                | Self::PreWeldClip { edit_id: None, .. }
                | Self::HelicalStrake { edit_id: None, .. }
        )
    }
}

pub(crate) fn resolve_target_main_id(app: &PvStudioApp) -> Option<NodeId> {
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

/// 根据 NB/T 47021~47023 螺栓孔直径 L (mm) 反推标准螺柱规格 M (mm)
pub(super) fn vessel_flange_bolt_dia_from_hole(hole_dia_mm: f64) -> f64 {
    match hole_dia_mm.round() as u32 {
        0..=15 => 12.0,
        16..=19 => 16.0,
        20..=23 => 20.0,
        24..=27 => 24.0,
        28..=31 => 27.0,
        32..=34 => 30.0,
        35..=37 => 33.0,
        38..=40 => 36.0,
        41..=43 => 39.0,
        44..=46 => 42.0,
        47..=50 => 45.0,
        51..=54 => 48.0,
        55..=59 => 52.0,
        60..=64 => 56.0,
        65..=68 => 60.0,
        _ => 64.0,
    }
}

/// 二次编辑设备法兰时，根据现有 Do/H/PN/Di 自动推断最接近的 NB/T 47021~47023 型式
pub(super) fn infer_vessel_flange_type(
    pn_mpa: f64,
    di_mm: f64,
    do_mm: f64,
    height_mm: f64,
) -> VesselFlangeType {
    let pn_bar = (pn_mpa * 10.0).round() as u32;
    let dn_u32 = di_mm.round() as u32;
    let mut best = (VesselFlangeType::LongWeldNeck, f64::INFINITY);
    for ft in [
        VesselFlangeType::LongWeldNeck,
        VesselFlangeType::TypeBFlatWeld,
        VesselFlangeType::TypeAFlatWeld,
    ] {
        if let Some(vf) = StandardsCatalog::find_vessel_flange(ft, pn_bar, dn_u32) {
            let err = (vf.flange_od - do_mm).abs() + (vf.total_height_h - height_mm).abs();
            if err < best.1 {
                best = (ft, err);
            }
        }
    }
    best.0
}

pub(super) fn vessel_flange_type_label(ft: VesselFlangeType) -> &'static str {
    match ft {
        VesselFlangeType::TypeAFlatWeld => "NB/T 47021 甲型平焊 (A)",
        VesselFlangeType::TypeBFlatWeld => "NB/T 47022 乙型平焊 (B)",
        VesselFlangeType::LongWeldNeck => "NB/T 47023 长颈对焊 (WN)",
    }
}

/// 由持久化的设备法兰型式标签 / 执行标准代号反查 NB/T 47021~47023 型式
/// （E5 二次编辑反建还原用，命中优先级：标准代号 > 中文型式名）
#[must_use]
pub(super) fn vessel_flange_type_from_stored_label(
    type_label: &str,
    standard: &str,
) -> Option<VesselFlangeType> {
    let combined = format!("{type_label} {standard}");
    if combined.contains("47021") {
        Some(VesselFlangeType::TypeAFlatWeld)
    } else if combined.contains("47022") {
        Some(VesselFlangeType::TypeBFlatWeld)
    } else if combined.contains("47023") || combined.contains("长颈") || combined.contains("WN") {
        Some(VesselFlangeType::LongWeldNeck)
    } else if combined.contains("甲型") || combined.contains("(A)") {
        Some(VesselFlangeType::TypeAFlatWeld)
    } else if combined.contains("乙型") || combined.contains("(B)") {
        Some(VesselFlangeType::TypeBFlatWeld)
    } else {
        None
    }
}

/// 设备法兰细部尺寸默认值集合（由 NB/T 47021~47023 标准表与几何参数联合派生）
pub(super) struct VesselFlangeDetailDefaults {
    pub ring_thickness_mm: f64,
    pub neck_height_h2_mm: f64,
    pub straight_height_h1_mm: f64,
    pub fillet_r_mm: f64,
    pub facing_d_mm: f64,
    pub facing_f1_mm: f64,
    pub facing_f2_mm: f64,
    pub facing_f3_mm: f64,
    pub stud_length_mm: f64,
}

/// 计算设备法兰细部尺寸与配对螺柱默认标准长度（用于新建初始化、反建兜底与按国标同步）
#[allow(clippy::too_many_arguments)]
pub(super) fn vessel_flange_detail_defaults(
    flange_type: VesselFlangeType,
    di_mm: f64,
    do_mm: f64,
    height_mm: f64,
    facing: &str,
    pn_mpa: f64,
    gasket_thickness_mm: f64,
    bolt_dia_mm: f64,
) -> VesselFlangeDetailDefaults {
    let pn_bar = (pn_mpa * 10.0).round() as u32;
    let dn_u32 = di_mm.round() as u32;
    let std_vf = StandardsCatalog::find_vessel_flange(flange_type, pn_bar, dn_u32);
    let ring_thickness_mm = std_vf
        .map(|vf| vf.thickness_c)
        .unwrap_or((height_mm * 0.45).max(20.0));
    let rem_h = (height_mm - ring_thickness_mm).max(0.0);
    let straight_height_h1_mm = match flange_type {
        VesselFlangeType::LongWeldNeck if rem_h > 10.0 => (rem_h * 0.25).clamp(8.0, 25.0).round(),
        _ => 0.0,
    };
    let neck_height_h2_mm = (rem_h - straight_height_h1_mm).max(0.0).round();
    let fillet_r_mm = match flange_type {
        VesselFlangeType::LongWeldNeck => 8.0,
        VesselFlangeType::TypeBFlatWeld => 6.0,
        VesselFlangeType::TypeAFlatWeld => 4.0,
    };
    let facing_d_mm = std_vf
        .map(|vf| vf.rf_dia_d)
        .unwrap_or_else(|| (di_mm + (do_mm - di_mm) * 0.48).round());
    let facing_f1_mm = std_vf.map(|vf| vf.rf_height_f1).unwrap_or(2.0);
    let (facing_f2_mm, facing_f3_mm) = std_vf
        .map(|vf| {
            let (_, _, _, _, f2, f3) = vf.mfm_tg_interface_dims();
            (f2, f3)
        })
        .unwrap_or((5.0, 4.0));
    let stud_length_mm = std_vf
        .map(|vf| {
            vf.recommended_stud(facing, gasket_thickness_mm)
                .standard_length_mm
        })
        .unwrap_or_else(|| {
            StandardsCatalog::calc_nbt47027_stud(
                bolt_dia_mm,
                ring_thickness_mm,
                gasket_thickness_mm,
                0.0,
            )
            .standard_length_mm
        });
    VesselFlangeDetailDefaults {
        ring_thickness_mm,
        neck_height_h2_mm,
        straight_height_h1_mm,
        fillet_r_mm,
        facing_d_mm,
        facing_f1_mm,
        facing_f2_mm,
        facing_f3_mm,
        stud_length_mm,
    }
}

/// 全套 8 种管法兰标准清单 `(持久化代号, 显示标签, 底层真源枚举, 是否 Class 体系)`
pub(super) const PIPE_FLANGE_STANDARD_OPTIONS: [(&str, &str, FlangeStandard, bool); 8] = [
    (
        "HG/T 20592-2009",
        "HG/T 20592-2009 (PN)",
        FlangeStandard::Hgt20592_2009,
        false,
    ),
    (
        "HG/T 20615-2009",
        "HG/T 20615-2009 (Class)",
        FlangeStandard::Hgt20615_2009,
        true,
    ),
    (
        "HG/T 20623A-2009",
        "HG/T 20623A (大口径A)",
        FlangeStandard::Hgt20623A_2009,
        true,
    ),
    (
        "HG/T 20623B-2009",
        "HG/T 20623B (大口径B)",
        FlangeStandard::Hgt20623B_2009,
        true,
    ),
    (
        "GB/T 9124.1-2019",
        "GB/T 9124.1-2019 (PN)",
        FlangeStandard::Hgt20592_2009,
        false,
    ),
    (
        "GB/T 9124.2-2019",
        "GB/T 9124.2-2019 (Class)",
        FlangeStandard::Hgt20615_2009,
        true,
    ),
    (
        "SH/T 3406-2022 (PN)",
        "SH/T 3406-2022 (PN)",
        FlangeStandard::Hgt20592_2009,
        false,
    ),
    (
        "SH/T 3406-2022 (Class)",
        "SH/T 3406-2022 (Class)",
        FlangeStandard::Hgt20615_2009,
        true,
    ),
];

pub(super) fn is_class_flange_standard_code(code: &str, fallback: FlangeStandard) -> bool {
    let trimmed = code.trim();
    if let Some((_, _, _, is_class)) = PIPE_FLANGE_STANDARD_OPTIONS
        .iter()
        .find(|(c, _, _, _)| c.eq_ignore_ascii_case(trimmed))
    {
        return *is_class;
    }
    let up = trimmed.to_ascii_uppercase();
    if up.contains("9124.2") || up.contains("CLASS") || up.contains("20615") || up.contains("20623")
    {
        true
    } else if up.contains("9124.1") || up.contains("20592") || up.contains("3406") {
        false
    } else {
        !matches!(fallback, FlangeStandard::Hgt20592_2009)
    }
}

pub(super) fn flange_standard_label_by_code(code: &str, fallback: FlangeStandard) -> &str {
    let trimmed = code.trim();
    for (c, lbl, _, _) in PIPE_FLANGE_STANDARD_OPTIONS {
        if c.eq_ignore_ascii_case(trimmed) {
            return lbl;
        }
    }
    if trimmed.contains("3406") {
        if trimmed.to_ascii_lowercase().contains("class") {
            "SH/T 3406-2022 (Class)"
        } else {
            "SH/T 3406-2022 (PN)"
        }
    } else {
        flange_standard_label(fallback)
    }
}

pub(super) fn flange_standard_label(std: FlangeStandard) -> &'static str {
    match std {
        FlangeStandard::Hgt20592_2009 => "HG/T 20592-2009 (PN)",
        FlangeStandard::Hgt20615_2009 => "HG/T 20615-2009 (Class)",
        FlangeStandard::Hgt20623A_2009 => "HG/T 20623A (大口径A)",
        FlangeStandard::Hgt20623B_2009 => "HG/T 20623B (大口径B)",
    }
}

pub(super) fn flange_type_label(ft: FlangeType) -> &'static str {
    match ft {
        FlangeType::WeldNeck => "WN 带颈对焊",
        FlangeType::SlipOn => "SO 带颈平焊",
        FlangeType::PlateWeld => "PL 板式平焊",
        FlangeType::Blind => "BL 法兰盖",
        FlangeType::Integral => "IF 整体法兰",
        FlangeType::SocketWeld => "SW 承插焊",
        FlangeType::Threaded => "Th 螺纹法兰",
        FlangeType::LooseRingWelded => "LFSE 对焊环松套",
        FlangeType::LooseRingFlat => "PJ/SE 平焊环松套",
        FlangeType::LongWeldNeck => "LWN 长高颈",
    }
}

pub(super) fn flange_types_for_standard(std: FlangeStandard) -> &'static [FlangeType] {
    match std {
        FlangeStandard::Hgt20592_2009 => &[
            FlangeType::WeldNeck,
            FlangeType::SlipOn,
            FlangeType::PlateWeld,
            FlangeType::Blind,
            FlangeType::Integral,
        ],
        FlangeStandard::Hgt20615_2009 => &[
            FlangeType::WeldNeck,
            FlangeType::SlipOn,
            FlangeType::LongWeldNeck,
            FlangeType::Blind,
            FlangeType::SocketWeld,
            FlangeType::Threaded,
        ],
        FlangeStandard::Hgt20623A_2009 | FlangeStandard::Hgt20623B_2009 => {
            &[FlangeType::WeldNeck, FlangeType::Blind]
        }
    }
}

pub(super) fn flange_facing_label(code: &str) -> &'static str {
    match code.trim().to_ascii_uppercase().as_str() {
        "RF" => "RF 突面",
        "FM" => "FM 凹面",
        "M" => "M 凸面",
        "MFM" => "MFM 凹凸面",
        "TG" => "TG 榫槽面",
        "RJ" => "RJ 环连接面",
        "FF" => "FF 全平面",
        _ => "RF 突面",
    }
}

pub(super) fn class_to_pn_mpa(class: u32) -> f64 {
    match class {
        150 => 2.0,
        300 => 5.0,
        600 => 11.0,
        900 => 15.0,
        1500 => 26.0,
        2500 => 42.0,
        _ => 2.0,
    }
}

pub(super) fn pn_mpa_to_nearest_class(pn_mpa: f64) -> u32 {
    if pn_mpa <= 3.0 {
        150
    } else if pn_mpa <= 7.5 {
        300
    } else if pn_mpa <= 13.0 {
        600
    } else if pn_mpa <= 20.0 {
        900
    } else {
        1500
    }
}

pub(super) fn recommended_nozzle_wall_mm(dn_mm: f64) -> f64 {
    if dn_mm <= 40.0 {
        4.0
    } else if dn_mm <= 80.0 {
        5.0
    } else if dn_mm <= 150.0 {
        6.0
    } else if dn_mm <= 250.0 {
        8.0
    } else if dn_mm <= 400.0 {
        10.0
    } else {
        12.0
    }
}

pub(super) fn flange_standard_code(std: FlangeStandard) -> &'static str {
    match std {
        FlangeStandard::Hgt20592_2009 => "HG/T 20592-2009",
        FlangeStandard::Hgt20615_2009 => "HG/T 20615-2009",
        FlangeStandard::Hgt20623A_2009 => "HG/T 20623A-2009",
        FlangeStandard::Hgt20623B_2009 => "HG/T 20623B-2009",
    }
}

pub(super) fn flange_standard_from_code(code: &str) -> FlangeStandard {
    if code.contains("20623A") {
        FlangeStandard::Hgt20623A_2009
    } else if code.contains("20623B") {
        FlangeStandard::Hgt20623B_2009
    } else if code.contains("20615")
        || code.contains("9124.2")
        || (code.contains("3406") && code.to_ascii_lowercase().contains("class"))
    {
        FlangeStandard::Hgt20615_2009
    } else {
        FlangeStandard::Hgt20592_2009
    }
}

pub(super) fn flange_type_code(ft: FlangeType) -> &'static str {
    match ft {
        FlangeType::WeldNeck => "WN",
        FlangeType::SlipOn => "SO",
        FlangeType::PlateWeld => "PL",
        FlangeType::Blind => "BL",
        FlangeType::Integral => "IF",
        FlangeType::SocketWeld => "SW",
        FlangeType::Threaded => "Th",
        FlangeType::LooseRingWelded => "LFSE",
        FlangeType::LooseRingFlat => "PJ/SE",
        FlangeType::LongWeldNeck => "LWN",
    }
}

pub(super) fn flange_type_from_code(code: &str) -> FlangeType {
    match code.trim().to_ascii_uppercase().as_str() {
        "SO" => FlangeType::SlipOn,
        "PL" => FlangeType::PlateWeld,
        "BL" => FlangeType::Blind,
        "IF" => FlangeType::Integral,
        "SW" => FlangeType::SocketWeld,
        "TH" => FlangeType::Threaded,
        "LFSE" => FlangeType::LooseRingWelded,
        "PJ/SE" => FlangeType::LooseRingFlat,
        "LWN" => FlangeType::LongWeldNeck,
        _ => FlangeType::WeldNeck,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn flange_spec_from_dialog(
    std: FlangeStandard,
    std_code: &str,
    ft: FlangeType,
    class_rating: u32,
    facing: &str,
    flange_material: &str,
    repad_material: &str,
    internal_projection_mm: f64,
    eccentricity_mm: f64,
    has_blind_flange: bool,
    has_mating_fasteners: bool,
    has_elbow: bool,
    service_purpose: &str,
    reinforce_type: &str,
    tilt_angle_deg: f64,
    elbow_radius_kind: &str,
    elbow_orient_deg: f64,
    manhole_open_dir: &str,
    manhole_open_angle_deg: f64,
    manhole_standard: &str,
    manhole_facing: &str,
    manhole_h1_mm: Option<f64>,
    generate_part_drawing: Option<bool>,
) -> NozzleFlangeSpec {
    let is_class = is_class_flange_standard_code(std_code, std);
    let persisted_std = if std_code.trim().is_empty() {
        flange_standard_code(std).to_string()
    } else {
        std_code.trim().to_string()
    };
    NozzleFlangeSpec {
        standard: persisted_std,
        flange_type: flange_type_code(ft).to_string(),
        facing: if facing.trim().is_empty() {
            "RF".to_string()
        } else {
            facing.trim().to_string()
        },
        class_rating: is_class.then_some(class_rating),
        flange_material: flange_material.trim().to_string(),
        repad_material: repad_material.trim().to_string(),
        internal_projection_mm: internal_projection_mm.max(0.0),
        eccentricity_mm,
        has_blind_flange,
        has_mating_fasteners,
        has_elbow,
        service_purpose: service_purpose.trim().to_string(),
        reinforce_type: reinforce_type.trim().to_string(),
        tilt_angle_deg,
        elbow_radius_kind: if elbow_radius_kind.trim().is_empty() {
            "LR".to_string()
        } else {
            elbow_radius_kind.trim().to_string()
        },
        elbow_orient_deg,
        manhole_open_dir: manhole_open_dir.trim().to_string(),
        manhole_open_angle_deg: manhole_open_angle_deg.clamp(0.0, 120.0),
        manhole_standard: manhole_standard.trim().to_string(),
        manhole_facing: manhole_facing.trim().to_string(),
        manhole_h1_mm: manhole_h1_mm.filter(|v| *v > 0.0).unwrap_or(0.0),
        generate_part_drawing,
        ..Default::default()
    }
}

/// 解析当前选中节点所属的装配点索引（多装配点设备添加主构件时挂载到正确装配点，默认 0）
pub(crate) fn resolve_active_assembly_index(app: &PvStudioApp) -> usize {
    let Some(tab) = app.engine.current() else {
        return 0;
    };
    let Some(sel) = tab.selected_node else {
        return app
            .ui
            .selected_assembly_idx
            .filter(|&idx| idx < tab.doc.assemblies.len())
            .unwrap_or(0);
    };
    for (ap_idx, ap) in tab.doc.assemblies.iter().enumerate() {
        if ap.id == sel
            || ap
                .main_chain
                .iter()
                .any(|mc| mc.id == sel || mc.attachments.iter().any(|a| a.id == sel))
        {
            return ap_idx;
        }
    }
    app.ui
        .selected_assembly_idx
        .filter(|&idx| idx < tab.doc.assemblies.len())
        .unwrap_or(0)
}

#[cfg(test)]
mod t4b_live_preview_tx_tests {
    use super::*;

    fn raw_input_at(time_s: f64) -> egui::RawInput {
        egui::RawInput {
            time: Some(time_s),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        }
    }

    fn base_frame_state(keep_open: bool, close_clicked: bool) -> DialogFrameState {
        DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open,
            close_clicked,
            submit_cmd: None,
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        }
    }

    #[test]
    fn edit_mode_live_preview_cancel_rollbacks_with_zero_undo_and_confirm_commits_single_undo()
    -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let tab = app
            .engine
            .current()
            .ok_or_else(|| "测试初始化应有默认文档".to_string())?;
        let first_mc = tab.doc.assemblies[0]
            .main_chain
            .first()
            .ok_or_else(|| "默认文档应有至少 1 个主构件".to_string())?
            .clone();
        let target_id = first_mc.id;
        let orig_name = first_mc.name.clone();
        let orig_undo_len = tab.undo_depth();

        let ctx = Context::default();
        let dlg = ActiveDialog::new_cylinder(1200.0);
        let create_called = std::cell::Cell::new(false);

        // 1) 编辑态两帧走过 80ms 防抖：触发实时更新但只记在撤销事务内部
        for (t, preview_name) in [(0.0, "预览临时改名"), (0.15, "预览临时改名")] {
            let mut st = base_frame_state(true, false);
            let h = sheet_params_hash(|hs| {
                use std::hash::Hash;
                preview_name.hash(hs);
            });
            let kind = first_mc.kind.clone();
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_edit_cyl",
                    h,
                    Some(target_id),
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: preview_name.to_string(),
                        material: first_mc.material.clone(),
                        kind: kind.clone(),
                    },
                    || {
                        create_called.set(true);
                        EngineCommand::ShowAllParts
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        assert!(!create_called.get(), "编辑态不应执行新建命令");
        let mid_name = app
            .engine
            .current()
            .and_then(|t| t.doc.find_main(target_id))
            .map(|m| m.name.clone())
            .ok_or_else(|| "目标节点应存在".to_string())?;
        assert_eq!(mid_name, "预览临时改名", "超过 80ms 后应即时刷新模型名称");

        // 2) 取消关闭：回滚事务，名称恢复，Undo 栈长度绝对不变
        let mut cancel_st = base_frame_state(false, true);
        let mut out_cancel = ctx.run_ui(raw_input_at(0.25), |ui| {
            finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut cancel_st);
        });
        out_cancel.textures_delta.clear();
        let after_cancel = app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?;
        assert_eq!(
            after_cancel
                .doc
                .find_main(target_id)
                .map(|m| m.name.as_str()),
            Some(orig_name.as_str()),
            "取消后必须彻底回滚预览修改"
        );
        assert_eq!(
            after_cancel.undo_depth(),
            orig_undo_len,
            "取消回滚绝不能向 Undo 栈写入任何污染记录"
        );

        // 3) 再次编辑 + 预览 + 点击确定：整段仅记 1 步 Undo
        for (t, preview_name) in [
            (0.40, "二次预览A"),
            (0.55, "二次预览A"),
            (0.70, "二次预览B"),
            (0.85, "二次预览B"),
        ] {
            let mut st = base_frame_state(true, false);
            let h = sheet_params_hash(|hs| {
                use std::hash::Hash;
                preview_name.hash(hs);
            });
            let kind = first_mc.kind.clone();
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_edit_cyl",
                    h,
                    Some(target_id),
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: preview_name.to_string(),
                        material: first_mc.material.clone(),
                        kind: kind.clone(),
                    },
                    || {
                        create_called.set(true);
                        EngineCommand::ShowAllParts
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        let mut ok_st = base_frame_state(true, true);
        ok_st.submit_cmd = Some(EngineCommand::UpdateMainComponent {
            node_id: target_id,
            name: "最终落库名称".to_string(),
            material: first_mc.material.clone(),
            kind: first_mc.kind.clone(),
        });
        let h_ok = sheet_params_hash(|hs| {
            use std::hash::Hash;
            "最终落库名称".hash(hs);
        });
        let mut out_ok = ctx.run_ui(raw_input_at(0.95), |ui| {
            sync_live_preview_tx(
                &mut app,
                ui.ctx(),
                &mut ok_st,
                "test_edit_cyl",
                h_ok,
                Some(target_id),
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: "最终落库名称".to_string(),
                    material: first_mc.material.clone(),
                    kind: first_mc.kind.clone(),
                },
                || {
                    create_called.set(true);
                    EngineCommand::ShowAllParts
                },
            );
            finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut ok_st);
        });
        out_ok.textures_delta.clear();
        assert!(!create_called.get(), "编辑态提交也不应触发新建命令");

        let after_ok = app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?;
        assert_eq!(
            after_ok.doc.find_main(target_id).map(|m| m.name.as_str()),
            Some("最终落库名称")
        );
        assert_eq!(
            after_ok.undo_depth(),
            orig_undo_len + 1,
            "多次 80ms 实时预览 + 确认提交必须合并为单步 Undo"
        );

        app.dispatch_core_command(EngineCommand::Undo);
        let after_undo = app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?;
        assert_eq!(
            after_undo.doc.find_main(target_id).map(|m| m.name.as_str()),
            Some(orig_name.as_str()),
            "按一次 Undo 必须整段还原至打开弹窗前名称"
        );
        Ok(())
    }

    #[test]
    fn new_mode_live_preview_cancel_removes_spawned_node_and_confirm_avoids_duplicate()
    -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let tab = app
            .engine
            .current()
            .ok_or_else(|| "测试初始化应有默认文档".to_string())?;
        let orig_count = tab.doc.assemblies[0].main_chain.len();
        let orig_undo_len = tab.undo_depth();

        let ctx = Context::default();
        let dlg = ActiveDialog::new_cylinder(1400.0);

        let make_cyl = |di: f64| MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: 14.0,
            length_mm: 2000.0,
        };

        // 1) 新建态经 80ms 防抖首次预追加，再调整内径触发就地刷新
        for (t, di) in [
            (0.0, 1400.0_f64),
            (0.15, 1400.0_f64),
            (0.30, 1800.0_f64),
            (0.45, 1800.0_f64),
        ] {
            let mut st = base_frame_state(true, false);
            let h = sheet_params_hash(|hs| {
                use std::hash::Hash;
                di.to_bits().hash(hs);
            });
            let k = make_cyl(di);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_new_cyl",
                    h,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "新建预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "新建预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        let mid_chain = &app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?
            .doc
            .assemblies[0]
            .main_chain;
        assert_eq!(
            mid_chain.len(),
            orig_count + 1,
            "新建态预览期应只追加 1 个临时主构件"
        );
        assert!(
            matches!(
                mid_chain.last().map(|m| &m.kind),
                Some(MainComponentKind::Cylinder { inner_diameter_mm, .. }) if (*inner_diameter_mm - 1800.0).abs() < 1e-6
            ),
            "调参 80ms 后临时新增构件应原地更新至新直径"
        );

        // 2) 取消关闭：预追加的临时节点必须回滚销毁，Undo 栈零污染
        let mut cancel_st = base_frame_state(false, true);
        let mut out_cancel = ctx.run_ui(raw_input_at(0.55), |ui| {
            finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut cancel_st);
        });
        out_cancel.textures_delta.clear();
        let after_cancel = app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?;
        assert_eq!(
            after_cancel.doc.assemblies[0].main_chain.len(),
            orig_count,
            "新建态取消后预追加临时构件必须完全移除"
        );
        assert_eq!(
            after_cancel.undo_depth(),
            orig_undo_len,
            "新建态取消绝不污染 Undo 栈"
        );

        // 3) 再次新建预追加 + 点确定提交：绝不能重复追加第 2 个，且仅记 1 步 Undo
        for (t, di) in [(0.70, 1500.0_f64), (0.85, 1500.0_f64)] {
            let mut st = base_frame_state(true, false);
            let h = sheet_params_hash(|hs| {
                use std::hash::Hash;
                di.to_bits().hash(hs);
            });
            let k = make_cyl(di);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_new_cyl",
                    h,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "正式筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "正式筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        let mut ok_st = base_frame_state(true, true);
        let k_final = make_cyl(1650.0);
        ok_st.submit_cmd = Some(EngineCommand::AppendMainComponent {
            assembly_index: 0,
            name: "正式筒体".to_string(),
            material: "Q345R".to_string(),
            kind: k_final.clone(),
            visual: PartVisual::default(),
        });
        let h_final = sheet_params_hash(|hs| {
            use std::hash::Hash;
            1650.0_f64.to_bits().hash(hs);
        });
        let mut out_ok = ctx.run_ui(raw_input_at(1.0), |ui| {
            sync_live_preview_tx(
                &mut app,
                ui.ctx(),
                &mut ok_st,
                "test_new_cyl",
                h_final,
                None,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: "正式筒体".to_string(),
                    material: "Q345R".to_string(),
                    kind: k_final.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: 0,
                    name: "正式筒体".to_string(),
                    material: "Q345R".to_string(),
                    kind: k_final.clone(),
                    visual: PartVisual::default(),
                },
            );
            finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut ok_st);
        });
        out_ok.textures_delta.clear();

        let after_ok = app
            .engine
            .current()
            .ok_or_else(|| "当前文档应存在".to_string())?;
        assert_eq!(
            after_ok.doc.assemblies[0].main_chain.len(),
            orig_count + 1,
            "新建态预览转确认提交绝不可重复插入 2 个构件"
        );
        assert_eq!(after_ok.undo_depth(), orig_undo_len + 1);
        app.dispatch_core_command(EngineCommand::Undo);
        assert_eq!(
            app.engine
                .current()
                .ok_or_else(|| "当前文档应存在".to_string())?
                .doc
                .assemblies[0]
                .main_chain
                .len(),
            orig_count,
            "一次 Undo 必须整件撤回新建构件"
        );
        Ok(())
    }

    #[test]
    fn cancel_then_reopen_same_params_still_dispatches_live_preview() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let tab = app
            .engine
            .current()
            .ok_or_else(|| "测试初始化应有默认文档".to_string())?;
        let orig_count = tab.doc.assemblies[0].main_chain.len();
        let orig_undo_len = tab.undo_depth();

        let ctx = Context::default();
        let dlg = ActiveDialog::new_cylinder(1400.0);
        let k = MainComponentKind::Cylinder {
            inner_diameter_mm: 1400.0,
            thickness_mm: 14.0,
            length_mm: 2000.0,
        };
        let same_hash = sheet_params_hash(|hs| {
            use std::hash::Hash;
            1400.0_f64.to_bits().hash(hs);
        });

        // 1) 首轮新建：走过 80ms 防抖预追加 1 个节点后取消
        for t in [0.0, 0.15] {
            let mut st = base_frame_state(true, false);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_reopen_cyl",
                    same_hash,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "同参重开筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "同参重开筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        assert_eq!(
            app.engine
                .current()
                .ok_or_else(|| "应有文档".to_string())?
                .doc
                .assemblies[0]
                .main_chain
                .len(),
            orig_count + 1
        );

        let mut cancel_st = base_frame_state(false, true);
        let mut out_cancel = ctx.run_ui(raw_input_at(0.25), |ui| {
            finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut cancel_st);
        });
        out_cancel.textures_delta.clear();
        assert_eq!(
            app.engine
                .current()
                .ok_or_else(|| "应有文档".to_string())?
                .doc
                .assemblies[0]
                .main_chain
                .len(),
            orig_count
        );

        // 2) 以完全相同参数签名 same_hash 再次新建并经过 80ms：绝不可被旧防抖 last_dispatched 拦截
        for t in [0.40, 0.55] {
            let mut st = base_frame_state(true, false);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_reopen_cyl",
                    same_hash,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "同参重开筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "同参重开筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        let after_reopen = app.engine.current().ok_or_else(|| "应有文档".to_string())?;
        assert_eq!(
            after_reopen.doc.assemblies[0].main_chain.len(),
            orig_count + 1,
            "取消后以完全相同参数重开必须重新触发 80ms 实时预追加"
        );
        rollback_pending_dialog_preview(&mut app, Some(&ctx));
        let cleaned = app.engine.current().ok_or_else(|| "应有文档".to_string())?;
        assert_eq!(cleaned.undo_depth(), orig_undo_len);
        Ok(())
    }

    #[test]
    fn open_new_dialog_or_switch_tab_rollbacks_pending_preview_and_preserves_undo_stack()
    -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        // 先在 Tab 0 产生 1 条真实历史记录，再开第 2 个 Tab 并切回 Tab 0
        let first_id = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies[0].main_chain.first().map(|m| m.id))
            .ok_or_else(|| "默认文档应有主构件".to_string())?;
        app.dispatch_core_command(EngineCommand::UpdateMainComponent {
            node_id: first_id,
            name: "历史基线筒体".to_string(),
            material: "Q345R".to_string(),
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 1200.0,
                thickness_mm: 12.0,
                length_mm: 1500.0,
            },
        });
        let tab0_undo_before = app
            .engine
            .tabs
            .first()
            .map(pv_engine::DocumentTab::undo_depth)
            .unwrap_or(0);
        assert_eq!(tab0_undo_before, 1);

        // 打开第二个空标签页并切回 Tab 0
        let tabs_before = app.engine.tabs.len();
        app.dispatch_core_command(EngineCommand::NewEmptyDocument);
        assert_eq!(app.engine.tabs.len(), tabs_before + 1);
        app.engine.active_tab = 0;

        let tab0_count_before = app.engine.tabs[0].doc.assemblies[0].main_chain.len();
        app.engine.tabs[0].selected_node = Some(first_id);

        let ctx = Context::default();
        let dlg = ActiveDialog::new_cylinder(1500.0);
        let k = MainComponentKind::Cylinder {
            inner_diameter_mm: 1500.0,
            thickness_mm: 14.0,
            length_mm: 2000.0,
        };
        let h = sheet_params_hash(|hs| {
            use std::hash::Hash;
            1500.0_f64.to_bits().hash(hs);
        });

        // 场景 A：Tab 0 新建态实时预览出临时节点 -> 未取消直接打开干涉报告弹窗（切换弹窗）
        for t in [0.0, 0.15] {
            let mut st = base_frame_state(true, false);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_switch_dlg",
                    h,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "切换打断预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "切换打断预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        assert_eq!(
            app.engine.tabs[0].doc.assemblies[0].main_chain.len(),
            tab0_count_before + 1
        );
        app.open_clash_check_dialog();
        assert!(
            app.dialogs.dialog_undo_token.is_none(),
            "切换弹窗必须回滚旧事务"
        );
        assert!(app.dialogs.live_preview_node.is_none());
        assert_eq!(
            app.engine.tabs[0].doc.assemblies[0].main_chain.len(),
            tab0_count_before,
            "直接打开新弹窗必须彻底回滚未确认的新增预览节点"
        );
        assert_eq!(
            app.engine.tabs[0].selected_node,
            Some(first_id),
            "直接打开新弹窗回滚后应复原开窗前选区"
        );
        assert_eq!(app.engine.tabs[0].undo_depth(), tab0_undo_before);

        // 场景 B：再次在 Tab 0 触发预览 -> 不关窗直接点击 SwitchTab(1) 切换文档标签页
        app.dialogs.active_dialog = None;
        for t in [0.30, 0.45] {
            let mut st = base_frame_state(true, false);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_switch_tab",
                    h,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "切页打断预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "切页打断预览筒体".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        assert!(app.dialogs.dialog_undo_token.is_some());
        assert_eq!(
            app.engine.tabs[0].doc.assemblies[0].main_chain.len(),
            tab0_count_before + 1
        );

        app.clear_document_dialogs_and_rollback();
        app.engine.active_tab = 1;
        assert_eq!(
            app.engine.tabs[0].doc.assemblies[0].main_chain.len(),
            tab0_count_before,
            "预览期切换 Tab 必须回滚原 Tab 临时预览节点"
        );
        assert_eq!(
            app.engine.tabs[0].undo_depth(),
            tab0_undo_before,
            "预览期切换 Tab 绝不能丢失原 Tab 的已有 Undo 历史栈"
        );
        assert_eq!(app.engine.tabs[0].selected_node, Some(first_id));

        // 场景 C：验证 rollback_pending_dialog_preview (供 LiftingLug 跳转计算书使用) 一并清除选区与节点状态
        app.engine.active_tab = 0;
        for t in [0.60, 0.75] {
            let mut st = base_frame_state(true, false);
            let mut out = ctx.run_ui(raw_input_at(t), |ui| {
                sync_live_preview_tx(
                    &mut app,
                    ui.ctx(),
                    &mut st,
                    "test_calc_jump",
                    h,
                    None,
                    |id| EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: "跳转计算书前预览".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                    },
                    || EngineCommand::AppendMainComponent {
                        assembly_index: 0,
                        name: "跳转计算书前预览".to_string(),
                        material: "Q345R".to_string(),
                        kind: k.clone(),
                        visual: PartVisual::default(),
                    },
                );
                finalize_active_dialog_frame(&mut app, ui.ctx(), dlg.clone(), &mut st);
            });
            out.textures_delta.clear();
        }
        rollback_pending_dialog_preview(&mut app, Some(&ctx));
        assert!(app.dialogs.live_preview_node.is_none());
        assert!(app.dialogs.dialog_undo_token.is_none());
        assert_eq!(app.engine.tabs[0].selected_node, Some(first_id));
        assert_eq!(
            app.engine.tabs[0].doc.assemblies[0].main_chain.len(),
            tab0_count_before
        );
        Ok(())
    }
}
