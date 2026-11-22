//! 换热器 2D 交互式布管画布弹窗（1:1 复刻高惠手册第 25 页 `Dlg_TubeLayout` + GB/T 151-2014 校核）
//!
//! 功能亮点：
//! - 左栏：管束型式（固定管板/U形管）、4 种布管排列、管径/管心距/限定圆、管程隔板槽、折流板与拉杆、中心圆禁布
//! - 中栏：交互式 2D 管排画布（实时标注每排管数、折流板切口弦线 E1、拉杆红点、单选查坐标 / 单点删管 / 转拉杆）
//! - 右栏：选中管坐标卡 + 一键以选中管 Y 坐标反算折流板切口 E1 + 全部换热管 `(X, Y, R)` 滚动坐标表

use crate::HuyangPvApp;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Grid, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, Vec2, pos2,
};
use pv_engine::EngineCommand;
use pv_kernel::heat_exchanger::{TubeBundleSpec, TubeLayoutResult, solve_tube_layout};
use pv_model::{
    Attachment, AttachmentKind, MainComponentKind, NodeId, PartVisual, TubeBundleKind,
    TubeLayoutPattern,
};
use pv_ui_kit::theme;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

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
    /// 缓存的布管求解结果（仅当几何规格变化时重新求解，避免每帧重算）
    cached_layout: Option<(TubeBundleSpec, Arc<TubeLayoutResult>)>,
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
            cached_layout: None,
        }
    }

    /// 从已有 `AttachmentKind::TubeBundle` 构造编辑状态
    #[must_use]
    pub fn from_attachment(att: &Attachment) -> Option<Self> {
        let AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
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
        } = &att.kind
        else {
            return None;
        };

        Some(Self {
            edit_id: Some(att.id),
            name: att.name.clone(),
            material: att.material.clone(),
            bundle_kind: *bundle_kind,
            layout_pattern: *layout_pattern,
            tube_od_mm: *tube_od_mm,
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
            exclude_center_circle: false,
            center_exclude_dia_mm: 120.0,
            edit_tool: TubeEditTool::Select,
            show_row_counts: true,
            show_baffle_cut_line: true,
            selected_tube_idx: None,
            disabled_indices: BTreeSet::new(),
            tie_rod_indices: BTreeSet::new(),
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

    fn clear_manual_edits(&mut self) {
        self.disabled_indices.clear();
        self.tie_rod_indices.clear();
        self.selected_tube_idx = None;
    }

    fn layout_cached(&mut self) -> Arc<TubeLayoutResult> {
        let spec = self.to_spec();
        if let Some((cached_spec, cached_res)) = &self.cached_layout
            && *cached_spec == spec
        {
            return Arc::clone(cached_res);
        }
        let solved = Arc::new(solve_tube_layout(&spec));
        self.cached_layout = Some((spec, Arc::clone(&solved)));
        solved
    }
}

/// 渲染换热器 2D 交互式布管画布窗口；返回 `(keep_open, submit_cmd)`
pub fn show_tube_layout_window(
    app: &HuyangPvApp,
    ctx: &egui::Context,
    state: &mut TubeLayoutDialogState,
) -> (bool, Option<EngineCommand>) {
    let mut keep_open = true;
    let mut close_clicked = false;
    let mut submit_cmd = None;

    let layout = state.layout_cached();
    let r_limit = (state.outer_limit_dia_mm * 0.5).max(50.0) as f32;
    let tube_r = (state.tube_od_mm * 0.5).max(1.0) as f32;
    let center_excl_r = if state.exclude_center_circle {
        (state.center_exclude_dia_mm * 0.5).max(0.0) as f32
    } else {
        0.0
    };

    // 统计有效换热管、手动拉杆与按 Y 排分组的每排管数
    let mut active_tube_count = 0usize;
    let mut manual_rod_count = 0usize;
    let mut row_counts: BTreeMap<i32, usize> = BTreeMap::new();
    for (idx, tc) in layout.straight_tubes.iter().enumerate() {
        let in_center_excl = center_excl_r > 0.5
            && (tc.x_mm * tc.x_mm + tc.y_mm * tc.y_mm).sqrt() < center_excl_r;
        if in_center_excl || state.disabled_indices.contains(&idx) {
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

    // 折流板切口弦线 Y 坐标（与 pv-kernel make_segmental_baffle 严格一致）
    let baffle_cut_y_mm = r_limit * (1.0 - 2.0 * (state.baffle_cut_ratio as f32).clamp(0.15, 0.45));
    let recommended_shell_len_mm = match state.bundle_kind {
        TubeBundleKind::FixedTubesheet => (state.length_mm - 120.0).max(300.0),
        TubeBundleKind::UTube => state.length_mm + state.outer_limit_dia_mm * 0.5 + 150.0,
    };

    egui::Window::new("换热器 2D 交互式布管画布 — GB/T 151-2014 《热交换器》")
        .open(&mut keep_open)
        .resizable(true)
        .default_size([1060.0, 650.0])
        .min_size([880.0, 540.0])
        .show(ctx, |ui| {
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
                                    egui::TextEdit::singleline(&mut state.name).desired_width(98.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.material)
                                        .desired_width(52.0),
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

                            ui.label("直管长 L(mm):");
                            ui.add(
                                egui::DragValue::new(&mut state.length_mm)
                                    .range(500.0..=12000.0)
                                    .speed(50.0),
                            );
                            ui.end_row();

                            ui.label("管程隔板槽:");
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
                                RichText::new("GB/T 151-2014 实时校核")
                                    .size(11.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!(
                                "有效管数：{active_tube_count} 根（网格 {} 孔）",
                                layout.straight_leg_count
                            ));
                            if manual_rod_count > 0 {
                                ui.label(format!("画布标记拉杆：{manual_rod_count} 根"));
                            }
                            let eff_area = if layout.straight_leg_count > 0 {
                                layout.heat_transfer_area_m2
                                    * (active_tube_count as f64 / layout.straight_leg_count as f64)
                            } else {
                                0.0
                            };
                            ui.label(format!("有效换热面积：{eff_area:.2} m²"));
                            ui.label(format!("折流板切口 E1 ≈ ±{baffle_cut_y_mm:.1} mm"));
                            ui.label(
                                RichText::new(format!(
                                    "推荐两管板间筒体长：{recommended_shell_len_mm:.0} mm"
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );
                            let limit_ok = layout.within_outer_limit_circle;
                            ui.label(
                                RichText::new(if limit_ok {
                                    "✓ 全部管孔位于布管限定圆内"
                                } else {
                                    "⚠ 存在越界管孔，请增大 DL 或减小管径"
                                })
                                .size(11.0)
                                .color(if limit_ok {
                                    theme::WORKSHOP_GREEN
                                } else {
                                    Color32::from_rgb(206, 42, 42)
                                }),
                            );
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
                        if ui.small_button("重置微调").clicked() {
                            state.clear_manual_edits();
                        }
                    });
                    ui.add_space(4.0);

                    let canvas_h = (ui.available_height() - 42.0).max(400.0);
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

                    // 弓形折流板切口弦线 E1
                    if state.show_baffle_cut_line {
                        let y_off = baffle_cut_y_mm.clamp(0.0, r_limit);
                        let half_chord = (r_limit * r_limit - y_off * y_off).max(0.0).sqrt();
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

                    // 命中测试（先将鼠标坐标反算至世界坐标做 AABB 粗筛与平方距离比较，避免逐管屏幕投影和 sqrt）
                    let draw_r = (tube_r * scale).max(1.8);
                    let hit_radius = (draw_r + 3.0).max(5.5);
                    let hit_mm = hit_radius / scale.max(1e-5);
                    let hit_mm_sq = hit_mm * hit_mm;
                    let hover_idx = resp.hover_pos().and_then(|hp| {
                        let wx = (hp.x - center.x) / scale.max(1e-5);
                        let wy = (center.y - hp.y) / scale.max(1e-5);
                        let mut best: Option<(usize, f32)> = None;
                        for (idx, tc) in layout.straight_tubes.iter().enumerate() {
                            let dx = tc.x_mm - wx;
                            if dx.abs() > hit_mm {
                                continue;
                            }
                            let dy = tc.y_mm - wy;
                            if dy.abs() > hit_mm {
                                continue;
                            }
                            let d_sq = dx * dx + dy * dy;
                            if d_sq <= hit_mm_sq && best.is_none_or(|(_, bd)| d_sq < bd) {
                                best = Some((idx, d_sq));
                            }
                        }
                        best.map(|(i, _)| i)
                    });

                    if resp.clicked()
                        && let Some(idx) = hover_idx
                    {
                        match state.edit_tool {
                            TubeEditTool::Select => {
                                state.selected_tube_idx = Some(idx);
                            }
                            TubeEditTool::DeleteTube => {
                                if !state.disabled_indices.remove(&idx) {
                                    state.disabled_indices.insert(idx);
                                    state.tie_rod_indices.remove(&idx);
                                }
                                state.selected_tube_idx = Some(idx);
                            }
                            TubeEditTool::ToggleTieRod => {
                                if !state.tie_rod_indices.remove(&idx) {
                                    state.tie_rod_indices.insert(idx);
                                    state.disabled_indices.remove(&idx);
                                }
                                state.selected_tube_idx = Some(idx);
                            }
                        }
                    }

                    // 绘制所有换热管孔 / 拉杆 / 选中高亮（高密管束自动 LOD 省略极小孔描边以减半 DrawCall）
                    let center_excl_r_sq = center_excl_r * center_excl_r;
                    let draw_normal_stroke = draw_r >= 2.4 && layout.straight_tubes.len() <= 2500;
                    let normal_fill = Color32::from_rgb(206, 222, 238);
                    let normal_stroke = Stroke::new(0.8, Color32::from_rgb(92, 118, 146));
                    for (idx, tc) in layout.straight_tubes.iter().enumerate() {
                        let sp = to_screen(tc.x_mm, tc.y_mm);
                        let in_center_excl = center_excl_r > 0.5
                            && (tc.x_mm * tc.x_mm + tc.y_mm * tc.y_mm) < center_excl_r_sq;
                        let is_deleted = in_center_excl || state.disabled_indices.contains(&idx);
                        let is_rod = !is_deleted && state.tie_rod_indices.contains(&idx);
                        let is_sel = state.selected_tube_idx == Some(idx);
                        let is_hov = hover_idx == Some(idx);

                        if is_deleted {
                            painter.circle_stroke(
                                sp,
                                draw_r,
                                Stroke::new(0.7, Color32::from_rgb(208, 214, 222)),
                            );
                        } else if is_rod {
                            painter.circle_filled(sp, draw_r, Color32::from_rgb(218, 48, 48));
                            if draw_r >= 2.2 {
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
                                normal_fill
                            };
                            painter.circle_filled(sp, draw_r, fill);
                            if is_sel {
                                painter.circle_stroke(
                                    sp,
                                    draw_r,
                                    Stroke::new(1.4, Color32::from_rgb(186, 98, 12)),
                                );
                            } else if draw_normal_stroke || is_hov {
                                painter.circle_stroke(sp, draw_r, normal_stroke);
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
                                    .on_hover_text("按高惠 4.5d 技巧 3 自动反算弓形折流板切口率")
                                    .clicked()
                                {
                                    let ratio = (0.5
                                        * (1.0 - f64::from(tc.y_mm.abs()) / f64::from(r_limit)))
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
                                        let tag = if state.disabled_indices.contains(&idx) {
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
            ui.horizontal(|ui| {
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
                        .add(
                            egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        let kind = AttachmentKind::TubeBundle {
                            bundle_kind: state.bundle_kind,
                            layout_pattern: state.layout_pattern,
                            tube_od_mm: state.tube_od_mm,
                            pitch_mm: state.pitch_mm,
                            length_mm: state.length_mm,
                            outer_limit_dia_mm: state.outer_limit_dia_mm,
                            baffle_count: state.baffle_count,
                            baffle_cut_ratio: state.baffle_cut_ratio,
                            tie_rod_count: state.tie_rod_count,
                            tie_rod_dia_mm: state.tie_rod_dia_mm,
                            pass_partition_lanes: state.pass_partition_lanes,
                            u_bend_min_radius_mm: state.u_bend_min_radius_mm,
                            axial_start_mm: state.axial_start_mm,
                        };
                        if let Some(id) = state.edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: state.name.clone(),
                                material: state.material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = resolve_bundle_parent_id(app) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: state.name.clone(),
                                material: state.material.clone(),
                                kind,
                                visual: PartVisual::rgb(162, 118, 224),
                            });
                        }
                        close_clicked = true;
                    }
                });
            });
        });

    (keep_open && !close_clicked, submit_cmd)
}

fn resolve_bundle_parent_id(app: &HuyangPvApp) -> Option<NodeId> {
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
