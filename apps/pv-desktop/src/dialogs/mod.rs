//! 高惠三段式参数对话框（左表单 + 右蓝色矢量尺寸示意图 + 底部实时计算查询）
//! 以及 SolidCraft 风格快捷命令面板（按 S 呼出）

use crate::PvStudioApp;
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
    nozzle_schedule::{NozzleScheduleRow, extract_nozzle_schedule},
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


mod command_palette;
mod attachments;
mod main_parts;
mod tools;
mod constructors;

pub use command_palette::show_command_palette;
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
    /// SEC-21：既有管口表双向驱动弹窗（从模型提取 → 编辑 → 回写，按位号匹配）
    NozzleScheduleEditor {
        /// 从当前文档提取的管口表行（可编辑）
        rows: Vec<NozzleScheduleRow>,
        /// 上次回写的结果摘要（供用户确认）
        last_outcome: String,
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
}

/// 渲染当前打开的三段式参数对话框
pub fn show_active_dialog(app: &mut PvStudioApp, ctx: &Context) {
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

    let mut state = DialogFrameState {
        shell_mat,
        design_p,
        design_t,
        corr_a,
        weld_phi,
        keep_open: true,
        close_clicked: ctx.input(|i| i.key_pressed(egui::Key::Escape)),
        submit_cmd: None,
        extra_cmds: Vec::new(),
        apply_bg: None,
    };

    if !main_parts::try_show_main_part_dialog(&mut dlg, app, ctx, &mut state)
        && !attachments::try_show_attachment_dialog(&mut dlg, app, ctx, &mut state)
    {
        let _ = tools::try_show_tool_dialog(&mut dlg, app, ctx, &mut state);
    }

    if let Some(bg) = state.apply_bg
        && let Some(tab) = app.engine.current_mut()
    {
        tab.viewport.background = bg;
    }
    if let Some(cmd) = state.submit_cmd {
        app.engine.dispatch(cmd);
    }
    for cmd in state.extra_cmds {
        app.engine.dispatch(cmd);
    }
    if state.keep_open && !state.close_clicked {
        app.active_dialog = Some(dlg);
    }
}

pub(super) fn resolve_target_main_id(app: &PvStudioApp) -> Option<NodeId> {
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
