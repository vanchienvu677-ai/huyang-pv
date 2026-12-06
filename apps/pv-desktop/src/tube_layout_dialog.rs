//! 换热器 2D 交互式布管画布弹窗（1:1 复刻高惠手册第 25 页 `Dlg_TubeLayout` + GB/T 151-2014 校核）
//!
//! 功能亮点：
//! - 左栏：管束型式（固定管板/U形管）、4 种布管排列、管径/管心距/限定圆、管程隔板槽、折流板与拉杆、中心圆禁布
//! - 中栏：交互式 2D 管排画布（实时标注每排管数、折流板切口弦线 E1、拉杆红点、单选查坐标 / 单点删管 / 转拉杆）
//! - 右栏：选中管坐标卡 + 一键以选中管 Y 坐标反算折流板切口 E1 + 全部换热管 `(X, Y, R)` 滚动坐标表

use crate::PvStudioApp;
use crate::dialogs::resolve_target_main_id;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Grid, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, Vec2, pos2,
};
use pv_engine::EngineCommand;
use pv_export::{TubesheetLayoutSheetParams, build_tubesheet_layout_sheet};
use pv_geom::drafting::DrawingSheet;
use pv_kernel::heat_exchanger::{
    TubeBundleSpec, TubeLayoutResult, baffle_cut_y_mm, baffle_outer_radius_mm, solve_tube_layout,
};
use pv_model::{Attachment, AttachmentKind, NodeId, PartVisual, TubeBundleKind, TubeLayoutPattern};
use pv_ui_kit::canvas_2d::{
    DialogSheetCacheKey, DrawingCanvasOptions, LayerMask, SheetPreviewCache, view_kind,
};
use pv_ui_kit::theme;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LayoutCacheKey {
    bundle_kind: TubeBundleKind,
    layout_pattern: TubeLayoutPattern,
    tube_od_bits: u64,
    pitch_bits: u64,
    length_bits: u64,
    outer_limit_dia_bits: u64,
    pass_partition_lanes: u32,
    u_bend_min_radius_bits: u64,
}

impl LayoutCacheKey {
    fn from_spec(spec: &TubeBundleSpec) -> Self {
        Self {
            bundle_kind: spec.bundle_kind,
            layout_pattern: spec.layout_pattern,
            tube_od_bits: spec.tube_od_mm.to_bits(),
            pitch_bits: spec.pitch_mm.to_bits(),
            length_bits: spec.length_mm.to_bits(),
            outer_limit_dia_bits: spec.outer_limit_dia_mm.to_bits(),
            pass_partition_lanes: spec.pass_partition_lanes,
            u_bend_min_radius_bits: spec.u_bend_min_radius_mm.to_bits(),
        }
    }
}

/// 2D 管排画布交互编辑模式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TubeEditTool {
    /// 单选查坐标（联动右侧坐标表与折流板切口 E1）
    #[default]
    Select,
    /// 单点删除 / 恢复换热管（微调管数）
    DeleteTube,
    /// 管孔转换为拉杆 / 恢复换热管（红点高亮）
    ToggleTieRod,
}

impl TubeEditTool {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Select => "单选查坐标",
            Self::DeleteTube => "单点删/补管",
            Self::ToggleTieRod => "转拉杆",
        }
    }

    pub const ALL: [Self; 3] = [Self::Select, Self::DeleteTube, Self::ToggleTieRod];
}

/// 换热器 2D 交互式布管画布状态
#[derive(Debug, Clone)]
pub struct TubeLayoutDialogState {
    /// 若为编辑已有管束，记录其节点 ID
    pub edit_id: Option<NodeId>,
    /// 构件名称
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 管束型式
    pub bundle_kind: TubeBundleKind,
    /// 排列方式
    pub layout_pattern: TubeLayoutPattern,
    /// 换热管外径（mm）
    pub tube_od_mm: f64,
    /// 换热管壁厚（mm）
    pub tube_wall_thickness_mm: f64,
    /// 管心距（mm）
    pub pitch_mm: f64,
    /// 直管段长度（mm）
    pub length_mm: f64,
    /// 布管限定圆直径（mm）
    pub outer_limit_dia_mm: f64,
    /// 折流板数量
    pub baffle_count: u32,
    /// 弓形折流板切口率（0.15..=0.45）
    pub baffle_cut_ratio: f64,
    /// 拉杆数量
    pub tie_rod_count: u32,
    /// 拉杆直径（mm）
    pub tie_rod_dia_mm: f64,
    /// 管程分程隔板槽道数（0=单程，1=双程，2=四程）
    pub pass_partition_lanes: u32,
    /// U 形管最小弯曲半径（mm）
    pub u_bend_min_radius_mm: f64,
    /// 轴向起点偏移（mm）
    pub axial_start_mm: f64,
    /// 中心圆不布管开关（高惠 4.5d 技巧 2）
    pub exclude_center_circle: bool,
    /// 中心圆禁布直径（mm）
    pub center_exclude_dia_mm: f64,
    /// 当前画布交互工具
    pub edit_tool: TubeEditTool,
    /// 显示画布右侧每排管数标注
    pub show_row_counts: bool,
    /// 显示弓形折流板切口弦线 E1
    pub show_baffle_cut_line: bool,
    /// 当前选中的换热管索引
    pub selected_tube_idx: Option<usize>,
    /// 手动删除的换热管索引集合
    pub disabled_indices: BTreeSet<usize>,
    /// 手动转为拉杆的孔位索引集合
    pub tie_rod_indices: BTreeSet<usize>,
    /// 换热管坐标 CSV 导入/导出文件路径（高惠「换热管导入/导出」）
    pub csv_path: String,
    /// 最近一次 CSV 导入/导出结果提示
    pub csv_msg: String,
    /// 显示国标图纸预览（`build_tubesheet_layout_sheet` 经驻留表图层渲染）
    pub show_std_sheet: bool,
    /// 国标图纸预览缩放
    std_sheet_zoom: f32,
    /// 国标图纸预览平移
    std_sheet_pan: Vec2,
    /// 国标图纸预览缓存（generation_id 防乱序 + 100ms 防抖，Phase 2-3）
    sheet_cache: SheetPreviewCache<DialogSheetCacheKey, DrawingSheet>,
    /// 按几何参数签名缓存的基础网格求解结果（避免 60fps 每帧重算）
    cached_layout: Option<(LayoutCacheKey, Arc<TubeLayoutResult>)>,
}

impl TubeLayoutDialogState {
    /// 以默认参数（或当前主壳体内径）创建新布管弹窗
    #[must_use]
    pub fn new_default(shell_di_mm: f64) -> Self {
        let dl = (shell_di_mm - 40.0).clamp(320.0, 2600.0);
        Self {
            edit_id: None,
            name: "换热管束".to_string(),
            material: "S30408".to_string(),
            bundle_kind: TubeBundleKind::FixedTubesheet,
            layout_pattern: TubeLayoutPattern::Triangular30,
            tube_od_mm: 25.0,
            tube_wall_thickness_mm: 2.0,
            pitch_mm: 32.0,
            length_mm: 4500.0,
            outer_limit_dia_mm: dl,
            baffle_count: 8,
            baffle_cut_ratio: 0.25,
            tie_rod_count: 6,
            tie_rod_dia_mm: 12.0,
            pass_partition_lanes: 1,
            u_bend_min_radius_mm: 50.0,
            axial_start_mm: 0.0,
            exclude_center_circle: false,
            center_exclude_dia_mm: 120.0,
            edit_tool: TubeEditTool::Select,
            show_row_counts: true,
            show_baffle_cut_line: true,
            selected_tube_idx: None,
            disabled_indices: BTreeSet::new(),
            tie_rod_indices: BTreeSet::new(),
            csv_path: crate::default_output_file_path("换热管坐标.csv"),
            csv_msg: String::new(),
            show_std_sheet: false,
            std_sheet_zoom: 1.0,
            std_sheet_pan: Vec2::ZERO,
            sheet_cache: SheetPreviewCache::new(100),
            cached_layout: None,
        }
    }

    /// 从已有 `AttachmentKind::TubeBundle` 构造编辑状态（完整恢复已保存的微调记录）
    #[must_use]
    pub fn from_attachment(att: &Attachment) -> Option<Self> {
        let AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            baffle_cut_ratio,
            tie_rod_count,
            tie_rod_dia_mm,
            pass_partition_lanes,
            u_bend_min_radius_mm,
            axial_start_mm,
            center_exclude_dia_mm,
            disabled_tube_indices,
            tie_rod_tube_indices,
        } = &att.kind
        else {
            return None;
        };

        let excl_on = *center_exclude_dia_mm > 0.5;
        Some(Self {
            edit_id: Some(att.id),
            name: att.name.clone(),
            material: att.material.clone(),
            bundle_kind: *bundle_kind,
            layout_pattern: *layout_pattern,
            tube_od_mm: *tube_od_mm,
            tube_wall_thickness_mm: pv_model::effective_tube_wall_thickness_mm(
                *tube_od_mm,
                *tube_wall_thickness_mm,
            ),
            pitch_mm: *pitch_mm,
            length_mm: *length_mm,
            outer_limit_dia_mm: *outer_limit_dia_mm,
            baffle_count: *baffle_count,
            baffle_cut_ratio: *baffle_cut_ratio,
            tie_rod_count: *tie_rod_count,
            tie_rod_dia_mm: *tie_rod_dia_mm,
            pass_partition_lanes: *pass_partition_lanes,
            u_bend_min_radius_mm: *u_bend_min_radius_mm,
            axial_start_mm: *axial_start_mm,
            exclude_center_circle: excl_on,
            center_exclude_dia_mm: if excl_on {
                *center_exclude_dia_mm
            } else {
                120.0
            },
            edit_tool: TubeEditTool::Select,
            show_row_counts: true,
            show_baffle_cut_line: true,
            selected_tube_idx: None,
            disabled_indices: disabled_tube_indices.iter().copied().collect(),
            tie_rod_indices: tie_rod_tube_indices.iter().copied().collect(),
            csv_path: crate::default_output_file_path(&format!(
                "{}_换热管坐标.csv",
                att.name.trim()
            )),
            csv_msg: String::new(),
            show_std_sheet: false,
            std_sheet_zoom: 1.0,
            std_sheet_pan: Vec2::ZERO,
            sheet_cache: SheetPreviewCache::new(100),
            cached_layout: None,
        })
    }

    /// 组装供 `pv-kernel` 求解的 `TubeBundleSpec`
    #[must_use]
    pub fn to_spec(&self) -> TubeBundleSpec {
        TubeBundleSpec {
            bundle_kind: self.bundle_kind,
            layout_pattern: self.layout_pattern,
            tube_od_mm: self.tube_od_mm,
            tube_wall_thickness_mm: self.tube_wall_thickness_mm,
            pitch_mm: self.pitch_mm,
            length_mm: self.length_mm,
            outer_limit_dia_mm: self.outer_limit_dia_mm,
            baffle_count: self.baffle_count,
            baffle_cut_ratio: self.baffle_cut_ratio,
            tie_rod_count: self.tie_rod_count,
            tie_rod_dia_mm: self.tie_rod_dia_mm,
            pass_partition_lanes: self.pass_partition_lanes,
            u_bend_min_radius_mm: self.u_bend_min_radius_mm,
            axial_start_mm: self.axial_start_mm,
        }
    }

    fn resolve_cached_layout(&mut self) -> Arc<TubeLayoutResult> {
        let spec = self.to_spec();
        let key = LayoutCacheKey::from_spec(&spec);
        if let Some((cached_key, res)) = &self.cached_layout
            && *cached_key == key
        {
            return Arc::clone(res);
        }
        let solved = Arc::new(solve_tube_layout(&spec));
        self.cached_layout = Some((key, Arc::clone(&solved)));
        solved
    }

    fn clear_manual_edits(&mut self) {
        self.disabled_indices.clear();
        self.tie_rod_indices.clear();
        self.selected_tube_idx = None;
    }
}

/// 渲染换热器 2D 交互式布管画布窗口；返回 `(keep_open, submit_cmd)`
pub fn show_tube_layout_window(
    app: &mut PvStudioApp,
    ctx: &egui::Context,
    state: &mut TubeLayoutDialogState,
) -> (bool, Option<EngineCommand>) {
    let mut keep_open = true;
    let mut close_clicked = false;
    let mut submit_cmd = None;

    let layout = state.resolve_cached_layout();
    let r_limit = (state.outer_limit_dia_mm * 0.5).max(50.0) as f32;
    let baffle_r = baffle_outer_radius_mm(state.outer_limit_dia_mm);
    let tube_r = (state.tube_od_mm * 0.5).max(1.0) as f32;
    let center_excl_r = if state.exclude_center_circle {
        (state.center_exclude_dia_mm * 0.5).max(0.0) as f32
    } else {
        0.0
    };
    let is_center_excl = |x_mm: f32, y_mm: f32| -> bool {
        center_excl_r > 0.5 && (x_mm * x_mm + y_mm * y_mm).sqrt() < center_excl_r
    };

    // 统计有效换热管、手动拉杆、精确换热面积与按 Y 排分组的每排管数
    let mut active_tube_count = 0usize;
    let mut active_u_tube_count = 0usize;
    let mut manual_rod_count = 0usize;
    let mut active_bend_area_m2 = 0.0_f64;
    let mut row_counts: BTreeMap<i32, usize> = BTreeMap::new();
    let od_m = state.tube_od_mm.max(0.0) / 1000.0;
    let len_m = state.length_mm.max(0.0) / 1000.0;

    match state.bundle_kind {
        TubeBundleKind::UTube => {
            for (pair_idx, bend) in layout.u_bends.iter().enumerate() {
                let idx_a = pair_idx * 2;
                let idx_b = idx_a + 1;
                let (Some(ta), Some(tb)) = (
                    layout.straight_tubes.get(idx_a),
                    layout.straight_tubes.get(idx_b),
                ) else {
                    continue;
                };
                if is_center_excl(ta.x_mm, ta.y_mm)
                    || is_center_excl(tb.x_mm, tb.y_mm)
                    || state.disabled_indices.contains(&idx_a)
                    || state.disabled_indices.contains(&idx_b)
                {
                    continue;
                }
                let rod_a = state.tie_rod_indices.contains(&idx_a);
                let rod_b = state.tie_rod_indices.contains(&idx_b);
                if rod_a || rod_b {
                    manual_rod_count += usize::from(rod_a) + usize::from(rod_b);
                    continue;
                }
                active_u_tube_count += 1;
                active_tube_count += 2;
                active_bend_area_m2 += std::f64::consts::PI
                    * od_m
                    * (std::f64::consts::PI * f64::from(bend.bend_radius_mm) / 1000.0);
                *row_counts
                    .entry((ta.y_mm * 2.0).round() as i32)
                    .or_insert(0) += 1;
                *row_counts
                    .entry((tb.y_mm * 2.0).round() as i32)
                    .or_insert(0) += 1;
            }
        }
        TubeBundleKind::FixedTubesheet => {
            for (idx, tc) in layout.straight_tubes.iter().enumerate() {
                if is_center_excl(tc.x_mm, tc.y_mm) || state.disabled_indices.contains(&idx) {
                    continue;
                }
                if state.tie_rod_indices.contains(&idx) {
                    manual_rod_count += 1;
                    continue;
                }
                active_tube_count += 1;
                let row_key = (tc.y_mm * 2.0).round() as i32;
                *row_counts.entry(row_key).or_insert(0) += 1;
            }
        }
    }
    let eff_area_m2 =
        (active_tube_count as f64) * std::f64::consts::PI * od_m * len_m + active_bend_area_m2;

    // 折流板切口弦线 Y 坐标（直接复用 pv-kernel 单一口径，与 3D 折流板 100% 一致）
    let baffle_cut_y_mm = baffle_cut_y_mm(state.outer_limit_dia_mm, state.baffle_cut_ratio);
    let recommended_shell_len_mm = match state.bundle_kind {
        TubeBundleKind::FixedTubesheet => (state.length_mm - 120.0).max(300.0),
        TubeBundleKind::UTube => state.length_mm + state.outer_limit_dia_mm * 0.5 + 150.0,
    };

    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        keep_open = false;
    }
    crate::dialog_helpers::cad_modal_window_canvas(
        ctx,
        "pv_dlg_tube_layout",
        "换热器 2D 交互式布管画布 — GB/T 151-2026 《热交换器》",
        [1060.0, 650.0],
        &mut keep_open,
        |ui| {
            ui.horizontal(|ui| {
                // 1. 左栏：参数表单 + 实时校核摘要
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.label(
                        RichText::new("一、布管核心参数")
                            .size(12.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.add_space(4.0);

                    let mut geometry_changed = false;
                    Grid::new("tl_params_grid")
                        .num_columns(2)
                        .spacing([8.0, 5.0])
                        .show(ui, |ui| {
                            ui.label("名称 / 材料:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.name).desired_width(82.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.material)
                                        .desired_width(60.0),
                                );
                            });
                            ui.end_row();

                            ui.label("管束型式:");
                            egui::ComboBox::from_id_salt("tl_bundle_kind")
                                .width(142.0)
                                .selected_text(state.bundle_kind.label())
                                .show_ui(ui, |ui| {
                                    for k in [TubeBundleKind::FixedTubesheet, TubeBundleKind::UTube]
                                    {
                                        if ui
                                            .selectable_value(&mut state.bundle_kind, k, k.label())
                                            .clicked()
                                        {
                                            geometry_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();

                            ui.label("排列方式:");
                            egui::ComboBox::from_id_salt("tl_pattern")
                                .width(142.0)
                                .selected_text(state.layout_pattern.label())
                                .show_ui(ui, |ui| {
                                    for p in [
                                        TubeLayoutPattern::Triangular30,
                                        TubeLayoutPattern::RotatedTriangular60,
                                        TubeLayoutPattern::Square90,
                                        TubeLayoutPattern::RotatedSquare45,
                                    ] {
                                        if ui
                                            .selectable_value(
                                                &mut state.layout_pattern,
                                                p,
                                                p.label(),
                                            )
                                            .clicked()
                                        {
                                            geometry_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();

                            ui.label("限定圆 DL(mm):");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut state.outer_limit_dia_mm)
                                        .range(200.0..=3600.0)
                                        .speed(10.0),
                                )
                                .changed()
                            {
                                geometry_changed = true;
                            }
                            ui.end_row();

                            ui.label("管外径 / 管心距:");
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut state.tube_od_mm)
                                            .range(10.0..=57.0)
                                            .speed(0.5),
                                    )
                                    .changed()
                                {
                                    geometry_changed = true;
                                }
                                ui.label("/");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut state.pitch_mm)
                                            .range(14.0..=80.0)
                                            .speed(0.5),
                                    )
                                    .changed()
                                {
                                    geometry_changed = true;
                                }
                            });
                            ui.end_row();

                            ui.label("管壁厚 δ(mm):");
                            ui.horizontal(|ui| {
                                let max_wt = (state.tube_od_mm * 0.4).clamp(0.8, 8.0);
                                state.tube_wall_thickness_mm =
                                    state.tube_wall_thickness_mm.clamp(0.5, max_wt);
                                ui.add(
                                    egui::DragValue::new(&mut state.tube_wall_thickness_mm)
                                        .range(0.5..=max_wt)
                                        .speed(0.1)
                                        .max_decimals(1),
                                );
                                let tube_id = (state.tube_od_mm - 2.0 * state.tube_wall_thickness_mm).max(0.0);
                                ui.label(
                                    RichText::new(format!("内径 {tube_id:.1}"))
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.end_row();

                            ui.label("直管长 L(mm):");
                            ui.add(
                                egui::DragValue::new(&mut state.length_mm)
                                    .range(500.0..=12000.0)
                                    .speed(50.0),
                            );
                            ui.end_row();

                            ui.label("管程隔板槽:");
                            if state.bundle_kind == TubeBundleKind::UTube {
                                state.pass_partition_lanes = 1;
                                ui.label(
                                    RichText::new("双管程 (U形管对称分程)")
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            } else {
                                egui::ComboBox::from_id_salt("tl_passes")
                                    .width(142.0)
                                    .selected_text(match state.pass_partition_lanes {
                                        0 => "单管程 (无隔板槽)",
                                        1 => "双管程 (1道水平槽)",
                                        _ => "四管程 (十字双槽)",
                                    })
                                    .show_ui(ui, |ui| {
                                        for (v, lbl) in [
                                            (0_u32, "单管程 (无隔板槽)"),
                                            (1_u32, "双管程 (1道水平槽)"),
                                            (2_u32, "四管程 (十字双槽)"),
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut state.pass_partition_lanes,
                                                    v,
                                                    lbl,
                                                )
                                                .clicked()
                                            {
                                                geometry_changed = true;
                                            }
                                        }
                                    });
                            }
                            ui.end_row();

                            ui.label("折流板数 / 切口:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut state.baffle_count).range(2..=32),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut state.baffle_cut_ratio)
                                        .range(0.15..=0.45)
                                        .speed(0.01)
                                        .max_decimals(2),
                                );
                            });
                            ui.end_row();

                            ui.label("拉杆数 / 直径:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut state.tie_rod_count).range(4..=16),
                                );
                                ui.label("Φ");
                                ui.add(
                                    egui::DragValue::new(&mut state.tie_rod_dia_mm)
                                        .range(8.0..=24.0)
                                        .speed(1.0),
                                );
                            });
                            ui.end_row();

                            if state.bundle_kind == TubeBundleKind::UTube {
                                ui.label("U弯最小R(mm):");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut state.u_bend_min_radius_mm)
                                            .range(25.0..=250.0)
                                            .speed(2.0),
                                    )
                                    .changed()
                                {
                                    geometry_changed = true;
                                }
                                ui.end_row();
                            }

                            ui.label("中心圆禁布:");
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut state.exclude_center_circle, "启用");
                                if state.exclude_center_circle {
                                    ui.add(
                                        egui::DragValue::new(&mut state.center_exclude_dia_mm)
                                            .range(40.0..=600.0)
                                            .speed(5.0),
                                    );
                                }
                            });
                            ui.end_row();
                        });

                    if geometry_changed {
                        state.clear_manual_edits();
                    }

                    ui.add_space(6.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("GB/T 151-2026 实时校核")
                                    .size(11.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            if state.bundle_kind == TubeBundleKind::UTube {
                                ui.label(format!(
                                    "有效 U 管：{active_u_tube_count} 根（{active_tube_count} 腿 / 网格 {} 孔）",
                                    layout.straight_leg_count
                                ));
                            } else {
                                ui.label(format!(
                                    "有效管数：{active_tube_count} 根（网格 {} 孔）",
                                    layout.straight_leg_count
                                ));
                            }
                            if manual_rod_count > 0 {
                                ui.label(format!("画布指定拉杆：{manual_rod_count} 根（已落盘 3D）"));
                            }
                            ui.label(format!("有效换热面积：{eff_area_m2:.2} m²"));
                            ui.label(format!("折流板切口 E1 = ±{baffle_cut_y_mm:.1} mm"));
                            ui.label(
                                RichText::new(format!(
                                    "推荐两管板间筒体长：{recommended_shell_len_mm:.0} mm"
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );

                            let min_pitch_rec = 1.25 * state.tube_od_mm;
                            let min_u_r = 2.0 * state.tube_od_mm;
                            let pitch_overlap = state.pitch_mm <= state.tube_od_mm;
                            let pitch_tight = !pitch_overlap && state.pitch_mm < min_pitch_rec;
                            let u_bend_tight = state.bundle_kind == TubeBundleKind::UTube
                                && state.u_bend_min_radius_mm < min_u_r;

                            if active_tube_count == 0 {
                                ui.label(
                                    RichText::new("⚠ 当前参数无有效换热管，请增大 DL 或减小禁布圆")
                                        .size(11.0)
                                        .color(Color32::from_rgb(206, 42, 42)),
                                );
                            } else if pitch_overlap {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ 管心距 ≤ 管外径（{:.1} ≤ {:.1} mm），管孔干涉！",
                                        state.pitch_mm, state.tube_od_mm
                                    ))
                                    .size(11.0)
                                    .color(Color32::from_rgb(206, 42, 42)),
                                );
                            } else if !layout.within_outer_limit_circle {
                                ui.label(
                                    RichText::new("⚠ 存在越界管孔，请增大 DL 或减小管径")
                                        .size(11.0)
                                        .color(Color32::from_rgb(206, 42, 42)),
                                );
                            } else if pitch_tight {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ 管心距 < 1.25 d_o（建议 ≥ {min_pitch_rec:.1} mm）"
                                    ))
                                    .size(11.0)
                                    .color(Color32::from_rgb(198, 128, 18)),
                                );
                            } else if u_bend_tight {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ U 弯半径 < 2 d_o，内核已按 ≥ {min_u_r:.0} mm 保护"
                                    ))
                                    .size(11.0)
                                    .color(Color32::from_rgb(198, 128, 18)),
                                );
                            } else {
                                ui.label(
                                    RichText::new("✓ 符合 GB/T 151-2026 管心距与限定圆校核")
                                        .size(11.0)
                                        .color(theme::WORKSHOP_GREEN),
                                );
                            }
                        });
                });

                ui.separator();

                // 2. 中栏：交互式 2D 管排画布（对齐高惠手册第 25 页）
                ui.vertical(|ui| {
                    let canvas_col_w = (ui.available_width() - 255.0).max(380.0);
                    ui.set_width(canvas_col_w);

                    ui.horizontal(|ui| {
                        for tool in TubeEditTool::ALL {
                            ui.selectable_value(&mut state.edit_tool, tool, tool.label());
                        }
                        ui.separator();
                        ui.checkbox(&mut state.show_row_counts, "每排管数");
                        ui.checkbox(&mut state.show_baffle_cut_line, "切口线E1");
                        ui.checkbox(&mut state.show_std_sheet, "国标图纸");
                        if ui.small_button("重置微调").clicked() {
                            state.clear_manual_edits();
                        }
                    });
                    ui.add_space(4.0);

                    let canvas_h = (ui.available_height() - 42.0).max(400.0);
                    if state.show_std_sheet {
                        // 国标图纸预览：build_tubesheet_layout_sheet 纯参数构造 →
                        // SheetPreviewCache（generation_id 防乱序）→ 统一画布渲染
                        let now_ms = (ctx.input(|i| i.time) * 1000.0) as u64;
                        let key = app.engine.current().map(|tab| DialogSheetCacheKey {
                            tab_id: tab.tab_uid,
                            doc_revision: tab.scene.revision,
                            view_kind: view_kind::TUBESHEET_LAYOUT,
                            layer_mask: LayerMask::all(),
                            theme: 1,
                        });
                        if let Some(key) = key.as_ref()
                            && state.sheet_cache.cached(key).is_none()
                            && let Some(generation_id) = state.sheet_cache.begin_regeneration(key, now_ms)
                        {
                            let bundle_label = match state.bundle_kind {
                                TubeBundleKind::FixedTubesheet => "固定管板",
                                TubeBundleKind::UTube => "U形管",
                            };
                            let pattern_label = match state.layout_pattern {
                                TubeLayoutPattern::Triangular30 => "正三角形",
                                TubeLayoutPattern::RotatedTriangular60 => "转角正三角形",
                                TubeLayoutPattern::Square90 => "正方形",
                                TubeLayoutPattern::RotatedSquare45 => "转角正方形",
                            };
                            let tube_centers: Vec<(f64, f64)> = layout
                                .straight_tubes
                                .iter()
                                .enumerate()
                                .filter(|(idx, _)| {
                                    !state.disabled_indices.contains(idx)
                                        && !state.tie_rod_indices.contains(idx)
                                })
                                .map(|(_, c)| (f64::from(c.x_mm), f64::from(c.y_mm)))
                                .collect();
                            let tube_count = u32::try_from(tube_centers.len()).unwrap_or(0);
                            // TODO(溯源): 拉杆中心坐标待内核导出统一布点后接入（当前预览不绘制拉杆，不编造几何）
                            let tie_rod_centers: Vec<(f64, f64)> = Vec::new();
                            let params = TubesheetLayoutSheetParams {
                                name: &state.name,
                                bundle_kind_label: bundle_label,
                                layout_pattern_label: pattern_label,
                                tube_od_mm: state.tube_od_mm,
                                pitch_mm: state.pitch_mm,
                                outer_limit_dia_mm: state.outer_limit_dia_mm,
                                tubesheet_od_mm: (state.outer_limit_dia_mm * 1.12).max(state.outer_limit_dia_mm + 40.0),
                                pass_partition_lanes: state.pass_partition_lanes,
                                tube_centers: &tube_centers,
                                tie_rod_centers: &tie_rod_centers,
                                tie_rod_dia_mm: state.tie_rod_dia_mm,
                                tube_count,
                            };
                            let sheet = build_tubesheet_layout_sheet(&params);
                            state.sheet_cache.publish(key.clone(), generation_id, sheet);
                        }
                        if let (Some(_key), Some(sheet)) =
                            (key.as_ref(), key.as_ref().and_then(|k| state.sheet_cache.cached(k)))
                        {
                            pv_ui_kit::canvas_2d::draw_drawing_sheet_canvas(
                                ui,
                                sheet,
                                &mut state.std_sheet_zoom,
                                &mut state.std_sheet_pan,
                                &DrawingCanvasOptions {
                                    dark_bg: false,
                                    monochrome_print: false,
                                    layer_mask: LayerMask::all(),
                                },
                            );
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(RichText::new("国标图纸生成中…").size(12.0));
                            });
                        }
                    } else {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(canvas_col_w, canvas_h), Sense::click());
                    let painter = ui.painter().with_clip_rect(rect);

                    painter.rect_filled(rect, CornerRadius::same(4), Color32::WHITE);
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0, theme::BORDER_LIGHT),
                        egui::StrokeKind::Inside,
                    );

                    let right_pad = if state.show_row_counts { 44.0 } else { 14.0 };
                    let avail_w = (rect.width() - right_pad - 24.0).max(100.0);
                    let avail_h = (rect.height() - 32.0).max(100.0);
                    let radius_px = avail_w.min(avail_h) * 0.46;
                    let scale = radius_px / r_limit;
                    let center = pos2(rect.left() + 12.0 + avail_w * 0.5, rect.center().y);

                    let to_screen = |x_mm: f32, y_mm: f32| -> Pos2 {
                        pos2(center.x + x_mm * scale, center.y - y_mm * scale)
                    };

                    // 壳体内径参考圈 & 布管限定圆
                    painter.circle_stroke(
                        center,
                        radius_px * 1.045,
                        Stroke::new(1.2, Color32::from_rgb(130, 146, 164)),
                    );
                    painter.circle_stroke(center, radius_px, Stroke::new(1.2, theme::ACCENT_BLUE));

                    // 中心十字轴线
                    painter.line_segment(
                        [
                            pos2(center.x - radius_px * 1.08, center.y),
                            pos2(center.x + radius_px * 1.08, center.y),
                        ],
                        Stroke::new(0.8, Color32::from_rgb(198, 208, 218)),
                    );
                    painter.line_segment(
                        [
                            pos2(center.x, center.y - radius_px * 1.08),
                            pos2(center.x, center.y + radius_px * 1.08),
                        ],
                        Stroke::new(0.8, Color32::from_rgb(198, 208, 218)),
                    );
                    painter.text(
                        pos2(center.x + radius_px * 1.06, center.y - 9.0),
                        Align2::RIGHT_CENTER,
                        "X",
                        FontId::proportional(11.0),
                        theme::TEXT_MUTED,
                    );
                    painter.text(
                        pos2(center.x + 8.0, center.y - radius_px * 1.06),
                        Align2::LEFT_TOP,
                        "Y",
                        FontId::proportional(11.0),
                        theme::TEXT_MUTED,
                    );

                    // 中心禁布圆
                    if center_excl_r > 0.5 {
                        painter.circle_stroke(
                            center,
                            center_excl_r * scale,
                            Stroke::new(1.0, Color32::from_rgb(218, 122, 36)),
                        );
                    }

                    // 弓形折流板切口弦线 E1（与 pv-kernel 折流板半径 baffle_r = 1.02 * r_limit 严格一致）
                    if state.show_baffle_cut_line {
                        let y_off = baffle_cut_y_mm.clamp(0.0, baffle_r);
                        let half_chord = (baffle_r * baffle_r - y_off * y_off).max(0.0).sqrt();
                        for sign in [1.0_f32, -1.0_f32] {
                            let p0 = to_screen(-half_chord, sign * y_off);
                            let p1 = to_screen(half_chord, sign * y_off);
                            painter.line_segment(
                                [p0, p1],
                                Stroke::new(1.4, Color32::from_rgb(214, 62, 62)),
                            );
                        }
                        painter.text(
                            pos2(
                                center.x - half_chord * scale + 4.0,
                                center.y - y_off * scale - 8.0,
                            ),
                            Align2::LEFT_CENTER,
                            format!("E1 = +{baffle_cut_y_mm:.0} mm"),
                            FontId::proportional(10.5),
                            Color32::from_rgb(196, 42, 42),
                        );
                    }

                    // 命中测试
                    let draw_r = (tube_r * scale).max(1.8);
                    let hit_radius = (draw_r + 3.0).max(5.5);
                    let hover_idx = resp.hover_pos().and_then(|hp| {
                        let mut best: Option<(usize, f32)> = None;
                        for (idx, tc) in layout.straight_tubes.iter().enumerate() {
                            let sp = to_screen(tc.x_mm, tc.y_mm);
                            let d = sp.distance(hp);
                            if d <= hit_radius && best.is_none_or(|(_, bd)| d < bd) {
                                best = Some((idx, d));
                            }
                        }
                        best.map(|(i, _)| i)
                    });

                    if resp.clicked()
                        && let Some(idx) = hover_idx
                    {
                        let clicked_in_excl = layout
                            .straight_tubes
                            .get(idx)
                            .is_some_and(|tc| is_center_excl(tc.x_mm, tc.y_mm));
                        // U 形管对称双腿成对联动（2*k 与 2*k+1 共享同一 U 形弯管）
                        let targets: Vec<usize> = if state.bundle_kind == TubeBundleKind::UTube {
                            let partner = idx ^ 1;
                            if partner < layout.straight_tubes.len() {
                                vec![idx, partner]
                            } else {
                                vec![idx]
                            }
                        } else {
                            vec![idx]
                        };
                        match state.edit_tool {
                            TubeEditTool::Select => {
                                state.selected_tube_idx = Some(idx);
                            }
                            TubeEditTool::DeleteTube => {
                                if !clicked_in_excl {
                                    let removing = state.disabled_indices.contains(&idx);
                                    for t_idx in targets {
                                        if removing {
                                            state.disabled_indices.remove(&t_idx);
                                        } else {
                                            state.disabled_indices.insert(t_idx);
                                            state.tie_rod_indices.remove(&t_idx);
                                        }
                                    }
                                }
                                state.selected_tube_idx = Some(idx);
                            }
                            TubeEditTool::ToggleTieRod => {
                                if !clicked_in_excl {
                                    let removing = state.tie_rod_indices.contains(&idx);
                                    for t_idx in targets {
                                        if removing {
                                            state.tie_rod_indices.remove(&t_idx);
                                        } else {
                                            state.tie_rod_indices.insert(t_idx);
                                            state.disabled_indices.remove(&t_idx);
                                        }
                                    }
                                }
                                state.selected_tube_idx = Some(idx);
                            }
                        }
                    }

                    // 绘制所有换热管孔 / 拉杆 / 选中高亮（超 2000 管降级普通描边保 60fps）
                    let fast_draw = layout.straight_tubes.len() > 2000;
                    for (idx, tc) in layout.straight_tubes.iter().enumerate() {
                        let sp = to_screen(tc.x_mm, tc.y_mm);
                        let in_center_excl = is_center_excl(tc.x_mm, tc.y_mm);
                        let is_deleted = in_center_excl || state.disabled_indices.contains(&idx);
                        let is_rod = !is_deleted && state.tie_rod_indices.contains(&idx);
                        let is_sel = state.selected_tube_idx == Some(idx);
                        let is_hov = hover_idx == Some(idx);

                        if is_deleted {
                            if !fast_draw || is_sel || is_hov {
                                painter.circle_stroke(
                                    sp,
                                    draw_r,
                                    Stroke::new(0.7, Color32::from_rgb(208, 214, 222)),
                                );
                            }
                        } else if is_rod {
                            painter.circle_filled(sp, draw_r, Color32::from_rgb(218, 48, 48));
                            if !fast_draw || is_sel || is_hov {
                                painter.circle_stroke(
                                    sp,
                                    draw_r,
                                    Stroke::new(1.0, Color32::from_rgb(132, 18, 18)),
                                );
                            }
                        } else {
                            let fill = if is_sel {
                                Color32::from_rgb(248, 186, 42)
                            } else if is_hov {
                                Color32::from_rgb(138, 198, 248)
                            } else {
                                Color32::from_rgb(206, 222, 238)
                            };
                            painter.circle_filled(sp, draw_r, fill);
                            if !fast_draw || is_sel || is_hov {
                                painter.circle_stroke(
                                    sp,
                                    draw_r,
                                    Stroke::new(
                                        if is_sel { 1.4 } else { 0.8 },
                                        if is_sel {
                                            Color32::from_rgb(186, 98, 12)
                                        } else {
                                            Color32::from_rgb(92, 118, 146)
                                        },
                                    ),
                                );
                            }
                        }
                    }

                    // 左上角汇总角标
                    painter.text(
                        pos2(rect.left() + 10.0, rect.top() + 10.0),
                        Align2::LEFT_TOP,
                        format!(
                            "管数: {active_tube_count} Tubes | 拉杆: {} | DL={:.0}",
                            if manual_rod_count > 0 {
                                manual_rod_count
                            } else {
                                state.tie_rod_count as usize
                            },
                            state.outer_limit_dia_mm
                        ),
                        FontId::proportional(11.5),
                        theme::TEXT_PRIMARY,
                    );

                    // 右侧边缘标注每排有效管数
                    if state.show_row_counts && row_counts.len() <= 46 {
                        let label_x = rect.right() - 8.0;
                        for (row_key, cnt) in row_counts.iter().rev() {
                            let y_mm = (*row_key as f32) * 0.5;
                            let sy = center.y - y_mm * scale;
                            if sy > rect.top() + 16.0 && sy < rect.bottom() - 10.0 {
                                painter.text(
                                    pos2(label_x, sy),
                                    Align2::RIGHT_CENTER,
                                    format!("{cnt}"),
                                    FontId::proportional(9.5),
                                    theme::TEXT_SECONDARY,
                                );
                            }
                        }
                    }

                    if let Some(idx) = hover_idx
                        && let Some(tc) = layout.straight_tubes.get(idx)
                    {
                        let r_mm = (tc.x_mm * tc.x_mm + tc.y_mm * tc.y_mm).sqrt();
                        resp.on_hover_text(format!(
                            "管 #{}\nX = {:.1} mm\nY = {:.1} mm\nR = {:.1} mm",
                            idx + 1,
                            tc.x_mm,
                            tc.y_mm,
                            r_mm
                        ));
                    }
                    } // else：既有手绘交互画布（国标图纸开关闭合）
                });

                ui.separator();

                // 3. 右栏：选中管信息 + E1 联动 + 坐标明细表
                ui.vertical(|ui| {
                    ui.set_width(235.0);
                    ui.label(
                        RichText::new("二、选中管与坐标表")
                            .size(12.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.add_space(4.0);

                    if let Some(sel_idx) = state.selected_tube_idx
                        && let Some(tc) = layout.straight_tubes.get(sel_idx)
                    {
                        let r_mm = (tc.x_mm * tc.x_mm + tc.y_mm * tc.y_mm).sqrt();
                        Frame::new()
                            .fill(Color32::from_rgb(255, 250, 236))
                            .stroke(Stroke::new(0.8, Color32::from_rgb(228, 178, 62)))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("当前选中：管 #{}", sel_idx + 1))
                                        .size(11.5)
                                        .strong(),
                                );
                                ui.label(format!(
                                    "X = {:.2} mm | Y = {:.2} mm",
                                    tc.x_mm, tc.y_mm
                                ));
                                ui.label(format!("距圆心 R = {:.2} mm", r_mm));
                                if ui
                                    .small_button("以此管 |Y| 设为折流板切口 E1")
                                    .on_hover_text("按弓形折流板几何约束自动反算切口率（对齐 3D 折流板半径）")
                                    .clicked()
                                {
                                    let ratio = (0.5
                                        * (1.0 - f64::from(tc.y_mm.abs()) / f64::from(baffle_r)))
                                    .clamp(0.15, 0.45);
                                    state.baffle_cut_ratio = ratio;
                                }
                            });
                    } else {
                        ui.label(
                            RichText::new(
                                "点击画布中任意换热管可查看精确 (X, Y, R) 坐标，并一键反算折流板切口 E1。",
                            )
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                        );
                    }

                    if manual_rod_count > 0
                        && ui
                            .small_button(format!("同步画布拉杆数 ({manual_rod_count} 根)"))
                            .clicked()
                    {
                        state.tie_rod_count = (manual_rod_count as u32).clamp(4, 16);
                    }

                    ui.add_space(4.0);
                    // 高惠「换热管导出 / 换热管导入」：CSV（序号, X, Y, R, 类型），导入按坐标就近匹配孔位
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut state.csv_path).desired_width(150.0))
                            .on_hover_text("CSV 文件路径（相对路径以程序工作目录为基准）");
                        if ui.small_button("导出").on_hover_text("导出全部孔位坐标与类型（管/拉杆/已删/禁布）").clicked() {
                            let csv = tube_layout_to_csv(&layout.straight_tubes, &state.disabled_indices, &state.tie_rod_indices, &is_center_excl);
                            app.request_export_text_file(
                                format!("布管孔位坐标表 (CSV，{} 个孔位)", layout.straight_tubes.len()),
                                state.csv_path.trim().to_string(),
                                csv,
                            );
                            state.csv_msg = "请在确认弹窗中确认导出路径".to_string();
                        }
                        if ui
                            .small_button("导入")
                            .on_hover_text("读取 CSV 中类型为「管」「拉杆」的坐标：就近匹配当前网格孔位，未列出的孔位按删除处理")
                            .clicked()
                        {
                            state.csv_msg = match std::fs::read_to_string(state.csv_path.trim()) {
                                Err(e) => format!("读取失败：{e}"),
                                Ok(text) => match tube_layout_from_csv(&text, &layout.straight_tubes, state.pitch_mm) {
                                    Err(e) => format!("导入失败：{e}"),
                                    Ok(res) => {
                                        let msg = format!(
                                            "已导入：管 {} / 拉杆 {}，删除 {} 个未列出孔位{}",
                                            res.tube_count,
                                            res.tie_rod_indices.len(),
                                            res.disabled_indices.len(),
                                            if res.unmatched_rows > 0 {
                                                format!("；{} 行坐标与当前网格不符已忽略（请先核对管径/管心距/排列方式）", res.unmatched_rows)
                                            } else {
                                                String::new()
                                            }
                                        );
                                        state.disabled_indices = res.disabled_indices;
                                        state.tie_rod_indices = res.tie_rod_indices;
                                        state.selected_tube_idx = None;
                                        msg
                                    }
                                },
                            };
                        }
                    });
                    if !state.csv_msg.is_empty() {
                        ui.label(RichText::new(&state.csv_msg).size(10.4).color(theme::TEXT_SECONDARY));
                    }
                    ui.separator();
                    let list_h = (ui.available_height() - 48.0).max(260.0);
                    ScrollArea::vertical()
                        .id_salt("tl_coord_table_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            Grid::new("tl_coord_grid")
                                .striped(true)
                                .num_columns(4)
                                .spacing([8.0, 3.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("序号").size(11.0).strong());
                                    ui.label(RichText::new("X(mm)").size(11.0).strong());
                                    ui.label(RichText::new("Y(mm)").size(11.0).strong());
                                    ui.label(RichText::new("类型").size(11.0).strong());
                                    ui.end_row();

                                    for (idx, tc) in
                                        layout.straight_tubes.iter().take(400).enumerate()
                                    {
                                        let is_sel = state.selected_tube_idx == Some(idx);
                                        let tag = if is_center_excl(tc.x_mm, tc.y_mm) {
                                            "禁布"
                                        } else if state.disabled_indices.contains(&idx) {
                                            "已删"
                                        } else if state.tie_rod_indices.contains(&idx) {
                                            "拉杆"
                                        } else {
                                            "管"
                                        };
                                        if ui
                                            .selectable_label(is_sel, format!("{}", idx + 1))
                                            .clicked()
                                        {
                                            state.selected_tube_idx = Some(idx);
                                        }
                                        ui.label(format!("{:.1}", tc.x_mm));
                                        ui.label(format!("{:.1}", tc.y_mm));
                                        ui.label(tag);
                                        ui.end_row();
                                    }
                                });
                            if layout.straight_tubes.len() > 400 {
                                ui.label(
                                    RichText::new(format!(
                                        "...共 {} 孔，表中仅展示前 400 行",
                                        layout.straight_tubes.len()
                                    ))
                                    .size(10.5)
                                    .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                });
            });

            ui.separator();
            let target_parent = resolve_target_main_id(app);
            let can_submit = state.edit_id.is_some() || target_parent.is_some();
            ui.horizontal(|ui| {
                if !can_submit {
                    ui.label(
                        RichText::new("⚠ 当前文档尚无主构件，请先添加筒体/设备主体后再挂载管束")
                            .size(11.5)
                            .color(Color32::from_rgb(198, 128, 18)),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "汇总：{} ({}) | 有效管数 {active_tube_count} 根 | 折流板 {} 块 (切口 {:.0}%)",
                            state.bundle_kind.label(),
                            state.layout_pattern.label(),
                            state.baffle_count,
                            state.baffle_cut_ratio * 100.0
                        ))
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        close_clicked = true;
                    }
                    let btn_txt = if state.edit_id.is_some() {
                        "应用修改至三维管束"
                    } else {
                        "生成并挂载三维管束"
                    };
                    if ui
                        .add_enabled(
                            can_submit,
                            egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        let persisted_rod_count = if manual_rod_count > 0 {
                            manual_rod_count as u32
                        } else {
                            state.tie_rod_count
                        };
                        let kind = AttachmentKind::TubeBundle {
                            bundle_kind: state.bundle_kind,
                            layout_pattern: state.layout_pattern,
                            tube_od_mm: state.tube_od_mm,
                            tube_wall_thickness_mm: state.tube_wall_thickness_mm,
                            pitch_mm: state.pitch_mm,
                            length_mm: state.length_mm,
                            outer_limit_dia_mm: state.outer_limit_dia_mm,
                            baffle_count: state.baffle_count,
                            baffle_cut_ratio: state.baffle_cut_ratio,
                            tie_rod_count: persisted_rod_count,
                            tie_rod_dia_mm: state.tie_rod_dia_mm,
                            pass_partition_lanes: if state.bundle_kind == TubeBundleKind::UTube {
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
                        };
                        if let Some(id) = state.edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: state.name.clone(),
                                material: state.material.clone(),
                                kind,
                            });
                            close_clicked = true;
                        } else if let Some(pid) = target_parent {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: state.name.clone(),
                                material: state.material.clone(),
                                kind,
                                visual: PartVisual::rgb(162, 118, 224),
                            });
                            close_clicked = true;
                        }
                    }
                });
            });
        },
    );

    (keep_open && !close_clicked, submit_cmd)
}

/// 孔位类型文字（导出 CSV 与坐标表共用口径）
fn tube_hole_tag(
    idx: usize,
    tc: &pv_kernel::heat_exchanger::TubeCenter,
    disabled: &BTreeSet<usize>,
    tie_rods: &BTreeSet<usize>,
    is_center_excl: &dyn Fn(f32, f32) -> bool,
) -> &'static str {
    if is_center_excl(tc.x_mm, tc.y_mm) {
        "禁布"
    } else if disabled.contains(&idx) {
        "已删"
    } else if tie_rods.contains(&idx) {
        "拉杆"
    } else {
        "管"
    }
}

/// 导出换热管坐标 CSV（UTF-8 BOM，便于 Excel 直接打开）：序号, X(mm), Y(mm), R(mm), 类型
fn tube_layout_to_csv(
    tubes: &[pv_kernel::heat_exchanger::TubeCenter],
    disabled: &BTreeSet<usize>,
    tie_rods: &BTreeSet<usize>,
    is_center_excl: &dyn Fn(f32, f32) -> bool,
) -> String {
    let mut out = String::from("\u{feff}序号,X(mm),Y(mm),R(mm),类型\n");
    for (i, tc) in tubes.iter().enumerate() {
        let r = f64::from(tc.x_mm).hypot(f64::from(tc.y_mm));
        out.push_str(&format!(
            "{},{:.2},{:.2},{:.2},{}\n",
            i + 1,
            tc.x_mm,
            tc.y_mm,
            r,
            tube_hole_tag(i, tc, disabled, tie_rods, is_center_excl)
        ));
    }
    out
}

/// CSV 导入结果
#[derive(Debug, Default, PartialEq, Eq)]
struct TubeCsvImport {
    disabled_indices: BTreeSet<usize>,
    tie_rod_indices: BTreeSet<usize>,
    tube_count: usize,
    unmatched_rows: usize,
}

/// 解析换热管坐标 CSV：按坐标就近（容差 0.25×管心距）匹配当前网格孔位。
///
/// 支持本程序导出格式（序号,X,Y,R,类型）与精简格式（X,Y[,类型]）；分隔符可为逗号/制表符/分号。
/// 类型为「管」或缺省 → 换热管；「拉杆」→ 拉杆；「已删」「禁布」行忽略。未被任何管/拉杆行匹配的孔位记为删除。
fn tube_layout_from_csv(
    text: &str,
    tubes: &[pv_kernel::heat_exchanger::TubeCenter],
    pitch_mm: f64,
) -> Result<TubeCsvImport, String> {
    let tol = (pitch_mm * 0.25).max(0.5);
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut res = TubeCsvImport::default();
    let mut data_rows = 0usize;
    for (line_no, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let cells: Vec<&str> = raw.split([',', '\t', ';']).map(str::trim).collect();
        if cells.iter().all(|c| c.is_empty()) {
            continue;
        }
        let (x_s, y_s, kind_s) = if cells.len() >= 5 {
            (cells[1], cells[2], cells[4])
        } else if cells.len() >= 2 {
            (cells[0], cells[1], cells.get(2).copied().unwrap_or(""))
        } else {
            return Err(format!("第 {} 行列数不足", line_no + 1));
        };
        let (Ok(x), Ok(y)) = (x_s.parse::<f64>(), y_s.parse::<f64>()) else {
            if line_no == 0 {
                continue; // 表头
            }
            return Err(format!("第 {} 行坐标「{x_s}, {y_s}」不是数值", line_no + 1));
        };
        let is_rod = match kind_s {
            "" | "管" => false,
            "拉杆" => true,
            "已删" | "禁布" => continue,
            other => {
                return Err(format!(
                    "第 {} 行类型「{other}」无法识别（应为 管/拉杆/已删/禁布）",
                    line_no + 1
                ));
            }
        };
        data_rows += 1;
        let nearest = tubes
            .iter()
            .enumerate()
            .map(|(i, tc)| (i, (f64::from(tc.x_mm) - x).hypot(f64::from(tc.y_mm) - y)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, d)) = nearest
            && d <= tol
            && !used.contains(&i)
        {
            used.insert(i);
            if is_rod {
                res.tie_rod_indices.insert(i);
            } else {
                res.tube_count += 1;
            }
        } else {
            res.unmatched_rows += 1;
        }
    }
    if data_rows == 0 {
        return Err("文件中没有可导入的坐标行".to_string());
    }
    res.disabled_indices = (0..tubes.len()).filter(|i| !used.contains(i)).collect();
    Ok(res)
}

#[cfg(test)]
mod csv_tests {
    use super::*;
    use pv_kernel::heat_exchanger::TubeCenter;

    fn grid() -> Vec<TubeCenter> {
        vec![
            TubeCenter {
                x_mm: 0.0,
                y_mm: 0.0,
            },
            TubeCenter {
                x_mm: 32.0,
                y_mm: 0.0,
            },
            TubeCenter {
                x_mm: 16.0,
                y_mm: 27.71,
            },
        ]
    }

    #[test]
    fn export_then_import_round_trips_manual_edits() -> Result<(), String> {
        let tubes = grid();
        let disabled: BTreeSet<usize> = [2].into_iter().collect();
        let rods: BTreeSet<usize> = [1].into_iter().collect();
        let csv = tube_layout_to_csv(&tubes, &disabled, &rods, &|_, _| false);
        let back = tube_layout_from_csv(&csv, &tubes, 32.0)?;
        assert_eq!(back.disabled_indices, disabled);
        assert_eq!(back.tie_rod_indices, rods);
        assert_eq!((back.tube_count, back.unmatched_rows), (1, 0));
        Ok(())
    }

    #[test]
    fn import_accepts_short_format_and_reports_off_grid_rows() -> Result<(), String> {
        let tubes = grid();
        let back = tube_layout_from_csv("X,Y\n0.3,-0.2\n500,500\n", &tubes, 32.0)?;
        assert_eq!(back.tube_count, 1);
        assert_eq!(back.unmatched_rows, 1);
        assert_eq!(
            back.disabled_indices,
            [1, 2].into_iter().collect::<BTreeSet<usize>>()
        );
        assert!(tube_layout_from_csv("X,Y\n1,abc\n", &tubes, 32.0).is_err());
        assert!(tube_layout_from_csv("1,2,3,4,未知\n", &tubes, 32.0).is_err());
        Ok(())
    }
}
