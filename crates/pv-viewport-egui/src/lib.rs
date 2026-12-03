//! L5 egui 3D 视口画布与高惠原版交互控制器（兼容鼠标 + macOS/Windows 精密触摸板手势）
//!
//! 1:1 复刻高惠PV操作习惯并扩展触摸板手势：
//! - 鼠标：左键拖动旋转 / 右键上下拖动缩放 / 中键或 Shift+左键平移 / 滚轮缩放
//! - 触摸板：双指捏合缩放 / 双指滑动旋转（或 Option+双指旋转）/ Shift+双指平移 / Cmd(Ctrl)+双指缩放
//! - 单击构件：CPU 射线精确拾取（双向联动左树与右栏）
//! - 测量模式单击：表面两点精准测距（mm 虚线标注）
//! - 右上角可点击 3D 中文 ViewCube（前/后/左/右/上/下）+ 左下角 XYZ 三轴坐标

use egui::{
    Align2, Color32, CornerRadius, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2,
};
use glam::Vec3;
use pv_kernel::{EvaluatedScene, PickFilter, pick_ray_with_filter};
use pv_model::{NodeId, WorkMode};
use pv_ui_kit::theme;
use pv_viewport::{
    IsolateMode, MeasurementPair, NavigationPreset, StandardView, ViewCubeStyle, ViewportState,
};
use pv_viewport_gpu::CadViewportCallback;
use std::sync::Arc;

/// 3D 视口左上角选择面包屑单项（点击直切对应节点；`node_id == None` 表示设备根节点）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewportBreadcrumbSegment {
    /// 显示标签（设备 / 装配点 / 主构件 / 附属件）
    pub label: String,
    /// 对应文档节点 ID（设备根节点为 `None`）
    pub node_id: Option<NodeId>,
}

const VIEWPORT_BREADCRUMB_TEMP_KEY: &str = "pv_viewport_breadcrumb_segments";

/// 由宿主每帧同步当前文档的「设备 > 装配点 > 主构件 > 附属件」面包屑路径至 egui 上下文
pub fn set_viewport_breadcrumbs(ctx: &egui::Context, segments: Vec<ViewportBreadcrumbSegment>) {
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::NULL.with(VIEWPORT_BREADCRUMB_TEMP_KEY), segments);
    });
}

/// 视口本帧产生的交互输出事件
#[derive(Debug, Default)]
pub struct ViewportEvents {
    /// 3D 拾取选中的构件 ID
    pub picked_node: Option<NodeId>,
    /// 非测距模式下左键单击空白区（非拖拽），请求清空当前选中构件
    pub clear_selection: bool,
    /// 3D 左键双击构件（直接打开三段式参数弹窗，对齐高惠手册 4.2 节）
    pub double_clicked_node: Option<NodeId>,
    /// 3D 短右键点击弹出上下文菜单（命中构件 ID + 屏幕坐标）
    pub context_menu: Option<(Option<NodeId>, Pos2)>,
    /// 刚刚完成两点测距的提示文字
    pub measure_toast: Option<String>,
    /// 用户点击了中文 ViewCube 的某一个面
    pub view_cube_clicked: Option<StandardView>,
    /// 用户点击了 ViewCube 主页（小房子）复位按钮
    pub home_clicked: bool,
    /// 用户点击了 GHPV View 浮动胶囊的「适配全机」
    pub fit_clicked: bool,
    /// 用户点击了 GHPV View 浮动胶囊的「三向剖切」
    pub open_tri_clip: bool,
    /// 用户点击了 GHPV View 浮动胶囊的「显示全部」
    pub show_all_clicked: bool,
}

/// 在 `egui::Ui` 中绘制完整 3D CAD 视口及全部叠层标注
pub fn show_cad_viewport(
    ui: &mut Ui,
    scene: Arc<EvaluatedScene>,
    vp_state: &mut ViewportState,
    work_mode: WorkMode,
    selected: Option<NodeId>,
    workshop_progress: (usize, usize),
    notes: &[pv_model::ReviewNote],
) -> ViewportEvents {
    let mut events = ViewportEvents::default();
    let avail = ui.available_size().max(Vec2::new(240.0, 200.0));
    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());

    // 1. 排定右上角 3D 中文 ViewCube 与主页按钮区域，避免点击时触发底图射线拾取
    let cube_rect = Rect::from_min_size(
        pos2(rect.right() - 104.0, rect.top() + 12.0),
        Vec2::splat(88.0),
    );
    let home_rect = Rect::from_min_size(
        pos2(cube_rect.left() - 22.0, cube_rect.top() + 4.0),
        Vec2::splat(20.0),
    );
    let view_dock_rect = if work_mode == WorkMode::Workshop {
        let w = 548.0_f32.min((rect.width() - 24.0).max(200.0));
        Some(Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 26.0),
            Vec2::new(w, 30.0),
        ))
    } else {
        None
    };
    // 设计模式左上角先排布轻量「选择面包屑」，再在其下方排布状态 HUD 胶囊（零重叠、不穿透 3D 拾取）
    let (breadcrumb_chips, hud_start_y) = if work_mode == WorkMode::Design {
        let mut raw_segs = ui
            .ctx()
            .data_mut(|d| {
                d.get_temp::<Vec<ViewportBreadcrumbSegment>>(
                    egui::Id::NULL.with(VIEWPORT_BREADCRUMB_TEMP_KEY),
                )
            })
            .unwrap_or_default();
        if raw_segs.is_empty() && !scene.parts.is_empty() {
            raw_segs = fallback_breadcrumbs_from_scene(&scene, selected);
        }
        layout_design_breadcrumbs(ui.painter(), rect, &raw_segs)
    } else {
        (Vec::new(), rect.top() + 10.0)
    };
    let hud_chips = if work_mode == WorkMode::Design {
        layout_design_hud_chips(ui.painter(), rect, &scene, vp_state, hud_start_y)
    } else {
        Vec::new()
    };
    let iso_pill_rect = view_cube_iso_pill_rect(cube_rect);
    let pointer_in_cube = response.hover_pos().is_some_and(|p| {
        cube_rect.expand(4.0).contains(p)
            || iso_pill_rect.contains(p)
            || home_rect.contains(p)
            || view_dock_rect.is_some_and(|dr| dr.contains(p))
            || breadcrumb_chips.iter().any(|b| b.rect.contains(p))
            || hud_chips.iter().any(|c| c.rect.contains(p))
    });

    // 2. 鼠标导航（支持 Classic / SolidWorks / AutoCAD 预设）+ 触摸板手势控制
    let (zoom_delta, scroll, modifiers) =
        ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers));
    let mut live_measure_hover: Option<(Option<Vec3>, Pos2)> = None;
    if !pointer_in_cube {
        let delta = response.drag_delta();
        match vp_state.nav_preset {
            NavigationPreset::Classic => {
                if response.dragged_by(PointerButton::Primary) {
                    if modifiers.shift {
                        vp_state.camera.pan(delta.x, delta.y, rect.height());
                    } else {
                        vp_state.camera.orbit(delta.x, delta.y);
                    }
                } else if response.dragged_by(PointerButton::Middle) {
                    vp_state.camera.pan(delta.x, delta.y, rect.height());
                } else if response.dragged_by(PointerButton::Secondary) {
                    let zoom_factor = (1.0 + delta.y * 0.006).clamp(0.85, 1.18);
                    vp_state.camera.zoom(zoom_factor);
                }
            }
            NavigationPreset::SolidWorks => {
                if response.dragged_by(PointerButton::Middle) {
                    if modifiers.ctrl || modifiers.command {
                        vp_state.camera.pan(delta.x, delta.y, rect.height());
                    } else if modifiers.shift {
                        let zoom_factor = (1.0 + delta.y * 0.006).clamp(0.85, 1.18);
                        vp_state.camera.zoom(zoom_factor);
                    } else {
                        vp_state.camera.orbit(delta.x, delta.y);
                    }
                } else if response.dragged_by(PointerButton::Primary) {
                    if modifiers.shift {
                        vp_state.camera.pan(delta.x, delta.y, rect.height());
                    } else if modifiers.alt {
                        vp_state.camera.orbit(delta.x, delta.y);
                    }
                }
            }
            NavigationPreset::AutoCad => {
                if response.dragged_by(PointerButton::Middle) {
                    if modifiers.shift {
                        vp_state.camera.orbit(delta.x, delta.y);
                    } else {
                        vp_state.camera.pan(delta.x, delta.y, rect.height());
                    }
                } else if response.dragged_by(PointerButton::Primary) {
                    if modifiers.alt {
                        vp_state.camera.orbit(delta.x, delta.y);
                    } else if modifiers.shift {
                        vp_state.camera.pan(delta.x, delta.y, rect.height());
                    }
                }
            }
        }

        if response.hovered() {
            // 2.1 双指捏合/张开（macOS/Windows 精密触摸板 PinchGesture）
            if (zoom_delta - 1.0).abs() > 1e-4 {
                let factor = (1.0 / zoom_delta).clamp(0.65, 1.50);
                vp_state.camera.zoom(factor);
            } else if scroll.length_sq() > 0.01 {
                // 2.2 双指滑动 / 滚轮组合手势
                if modifiers.shift {
                    // Shift + 双指滑动：屏幕空间平移
                    vp_state.camera.pan(scroll.x, scroll.y, rect.height());
                } else if modifiers.command || modifiers.ctrl {
                    // Cmd/Ctrl + 双指上下滑：精准缩放
                    if scroll.y.abs() > 0.1 {
                        let factor = (1.0 - scroll.y * 0.0022).clamp(0.72, 1.35);
                        vp_state.camera.zoom(factor);
                    }
                } else if modifiers.alt {
                    // Option/Alt + 双指滑动：强制环绕旋转
                    vp_state.camera.orbit(scroll.x * 0.85, scroll.y * 0.85);
                } else if vp_state.trackpad_two_finger_orbit || scroll.x.abs() > 0.35 {
                    // 触摸板双指环绕旋转（macOS 默认开启；非 macOS 在检测到横向双指位移时自动启用）
                    vp_state.camera.orbit(scroll.x * 0.78, scroll.y * 0.78);
                } else if scroll.y.abs() > 0.1 {
                    // 传统鼠标滚轮竖向缩放
                    let factor = (1.0 - scroll.y * 0.0018).clamp(0.72, 1.35);
                    vp_state.camera.zoom(factor);
                }
            }
        }

        let pick_camera = vp_state.camera;
        let pick_clip_eqs = vp_state.active_clip_equations(&scene.total_aabb);
        let stage_explode_factors = {
            let f = build_pick_filter(vp_state);
            (f.explode_factors_by_stage, f.bundle_pull_factor)
        };

        let pick_at = |vp: &ViewportState, pos: Pos2| {
            let ndc_x = ((pos.x - rect.left()) / rect.width().max(1.0)) * 2.0 - 1.0;
            let ndc_y = 1.0 - ((pos.y - rect.top()) / rect.height().max(1.0)) * 2.0;
            let aspect = rect.width() / rect.height().max(1.0);
            let (ray_o, ray_d) = pick_camera.screen_ray(ndc_x, ndc_y, aspect);
            let filter = build_pick_filter(vp);
            pick_ray_with_filter(&scene, ray_o, ray_d, &pick_clip_eqs, &filter)
        };

        // 左键单击：测量模式记录表面点，常规模式执行 CPU 射线精确拾取（点空白区清空选中）
        if response.clicked_by(PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            if let Some(hit) = pick_at(vp_state, pos) {
                if vp_state.measure_mode {
                    if let Some(start) = vp_state.pending_measure_start.take() {
                        let pair = MeasurementPair {
                            start,
                            end: hit.point_mm,
                        };
                        let dist = pair.distance_mm();
                        let d = pair.delta_mm();
                        if vp_state.measurements.len() >= 6 {
                            vp_state.measurements.remove(0);
                        }
                        vp_state.measurements.push(pair);
                        events.measure_toast = Some(format!(
                            "两点实测：L={dist:.1} mm（ΔX={:.1} ΔY={:.1} ΔZ={:.1}）",
                            d.x.abs(),
                            d.y.abs(),
                            d.z.abs()
                        ));
                    } else {
                        vp_state.pending_measure_start = Some(hit.point_mm);
                        events.measure_toast =
                            Some("已拾取测量起点，移动光标实时预览并点击第二点".to_string());
                    }
                } else {
                    events.picked_node = Some(hit.node_id);
                }
            } else if !vp_state.measure_mode {
                events.clear_selection = true;
            }
        }

        // 左键双击：直接打开命中构件的参数设置弹窗（对齐高惠手册 4.2 节）
        if response.double_clicked_by(PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(hit) = pick_at(vp_state, pos)
        {
            events.picked_node = Some(hit.node_id);
            events.double_clicked_node = Some(hit.node_id);
        }

        // 短右键单击（非拖拽缩放）：弹出 3D 视口上下文菜单
        if response.clicked_by(PointerButton::Secondary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            let hit_id = pick_at(vp_state, pos).map(|h| h.node_id);
            if let Some(id) = hit_id {
                events.picked_node = Some(id);
            }
            events.context_menu = Some((hit_id, pos));
        }

        // 测量模式悬停实时射线预览：带相机/场景/光标位置缓存，且拖拽缩放期间跳过悬停拾取
        let camera_moving =
            response.dragged() || (zoom_delta - 1.0).abs() > 1e-4 || scroll.length_sq() > 0.01;
        if vp_state.measure_mode
            && vp_state.pending_measure_start.is_some()
            && !camera_moving
            && let Some(hpos) = response.hover_pos()
        {
            #[derive(Clone, Copy)]
            struct MeasureHoverCache {
                key: u64,
                hpos_bits: [u32; 2],
                hit_pt: Option<Vec3>,
            }
            use std::hash::{Hash, Hasher};
            let aspect = rect.width() / rect.height().max(1.0);
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            scene.revision.hash(&mut hasher);
            for factor in stage_explode_factors.0 {
                factor.to_bits().hash(&mut hasher);
            }
            stage_explode_factors.1.to_bits().hash(&mut hasher);
            rect.left().to_bits().hash(&mut hasher);
            rect.top().to_bits().hash(&mut hasher);
            rect.width().to_bits().hash(&mut hasher);
            rect.height().to_bits().hash(&mut hasher);
            for eq in &pick_clip_eqs {
                for &v in eq {
                    v.to_bits().hash(&mut hasher);
                }
            }
            for &m in &pick_camera.view_proj(aspect).to_cols_array() {
                m.to_bits().hash(&mut hasher);
            }
            let key = hasher.finish();
            let hpos_bits = [hpos.x.to_bits(), hpos.y.to_bits()];
            let cache_id = response.id.with("measure_hover_cache");
            let cached = ui.data_mut(|d| d.get_temp::<MeasureHoverCache>(cache_id));
            let hit_pt = match cached {
                Some(c) if c.key == key && c.hpos_bits == hpos_bits => c.hit_pt,
                _ => {
                    let pt = pick_at(vp_state, hpos).map(|h| h.point_mm);
                    ui.data_mut(|d| {
                        d.insert_temp(
                            cache_id,
                            MeasureHoverCache {
                                key,
                                hpos_bits,
                                hit_pt: pt,
                            },
                        );
                    });
                    pt
                }
            };
            live_measure_hover = Some((hit_pt, hpos));
        }
    }

    // 3. 挂载原生 wgpu 离屏 3D 渲染回调
    let ppp = ui.ctx().pixels_per_point();
    let px_w = (rect.width() * ppp).round().max(2.0) as u32;
    let px_h = (rect.height() * ppp).round().max(2.0) as u32;
    let cb = egui_wgpu::Callback::new_paint_callback(
        rect,
        CadViewportCallback {
            scene: Arc::clone(&scene),
            viewport_state: vp_state.clone(),
            work_mode,
            selected,
            pixel_size: [px_w, px_h],
            pixels_per_point: ppp,
        },
    );
    ui.painter().add(cb);

    let painter = ui.painter().with_clip_rect(rect);
    let vp_origin = [rect.left(), rect.top()];
    let vp_size = [rect.width(), rect.height()];

    // 3.5 绘制 3D 空间贯穿三轴基准线与起始原点标记（对齐高惠手册第 8 页 & V2.1 截图）
    if vp_state.show_world_axes {
        draw_world_axes_overlay(&painter, &scene, vp_state, vp_origin, vp_size, rect);
    }

    // 3.6 绘制三向剖切半透明参考平面与毫米坐标读数（启用剖切时自动可视化）
    if vp_state.show_clip_planes {
        draw_clip_planes_overlay(&painter, &scene, vp_state, vp_origin, vp_size, rect);
    }

    // 3.7 绘制整机外形包络三维工程尺寸标尺（L × W × H，单位 mm）
    if vp_state.show_overall_dims {
        draw_overall_dims_overlay(&painter, &scene, vp_state, vp_origin, vp_size, rect);
    }

    // 4. 绘制 3D 管口位号浮标（默认高惠 V2.1 无框黑字描边，可选胶囊标牌；支持单击反选与双击编辑）
    if vp_state.show_nozzle_labels {
        for part in &scene.parts {
            if !part.visual.visible {
                continue;
            }
            if let Some((base_pos, label)) = &part.nozzle_label {
                let stage = pv_viewport::part_assembly_stage(&part.type_label, part.is_shell);
                let world_pos = *base_pos
                    + part.explode_offset_mm * vp_state.effective_explode_for_stage(stage)
                    + part.bundle_pull_offset_mm * vp_state.effective_bundle_pull();
                if let Some([sx, sy]) = vp_state
                    .camera
                    .project_to_screen(world_pos, vp_origin, vp_size)
                    && rect.contains(pos2(sx, sy))
                {
                    let base_font = vp_state.nozzle_label_font_size.clamp(8.0, 24.0);
                    let is_sel = selected == Some(part.node_id);
                    let pill_font_size = (base_font - 1.5).clamp(8.0, 24.0);
                    let default_pill = vp_state.nozzle_label_pill || is_sel;

                    // 测距模式下跳过标签交互探测；否则先按目标样式单次排版并复用至后续绘制，消去 2× 重复排版
                    let (pre_galley, tag_rect_opt) = if vp_state.measure_mode && !default_pill {
                        (None, None)
                    } else {
                        let pre_font = if default_pill {
                            pill_font_size
                        } else {
                            base_font
                        };
                        let pre_col = if is_sel {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(32, 38, 48)
                        };
                        let g = painter.layout_no_wrap(
                            label.clone(),
                            FontId::proportional(pre_font),
                            pre_col,
                        );
                        let r =
                            Rect::from_center_size(pos2(sx, sy), g.size() + Vec2::new(10.0, 4.0));
                        (Some(g), Some(r))
                    };

                    // 非测距模式下支持点击管口浮标直接选中、双击打开参数弹窗
                    let mut is_hovered = false;
                    if !vp_state.measure_mode
                        && let Some(tag_rect) = tag_rect_opt
                    {
                        let tag_resp = ui
                            .interact(
                                tag_rect,
                                ui.scope_id().with(("nozzle_tag", part.node_id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("点击选中管口 {label}（双击编辑参数）"));
                        is_hovered = tag_resp.hovered();
                        if tag_resp.double_clicked() {
                            events.picked_node = Some(part.node_id);
                            events.double_clicked_node = Some(part.node_id);
                            events.clear_selection = false;
                        } else if tag_resp.clicked() {
                            events.picked_node = Some(part.node_id);
                            events.clear_selection = false;
                        }
                    }

                    if default_pill || is_hovered {
                        // 仅当未选中的标签被实时悬停时才需重排版以切换 ACCENT_DARK 字体色，其余 100% 复用 pre_galley
                        let (galley, draw_rect) = if !is_hovered
                            && default_pill
                            && let (Some(g), Some(r)) = (pre_galley, tag_rect_opt)
                        {
                            (g, r)
                        } else {
                            let text_col = if is_sel {
                                Color32::WHITE
                            } else if is_hovered {
                                theme::ACCENT_DARK
                            } else {
                                Color32::from_rgb(32, 38, 48)
                            };
                            let g = painter.layout_no_wrap(
                                label.clone(),
                                FontId::proportional(pill_font_size),
                                text_col,
                            );
                            let r = Rect::from_center_size(
                                pos2(sx, sy),
                                g.size() + Vec2::new(10.0, 4.0),
                            );
                            (g, r)
                        };
                        let fill = if is_sel {
                            theme::ACCENT_BLUE
                        } else if is_hovered {
                            theme::HOVER_FILL
                        } else {
                            // 对标 GHPV View 清晰浅白半透明圆角位号标牌（叠加彩色模型前高对比不粘连）
                            Color32::from_rgba_unmultiplied(255, 255, 255, 232)
                        };
                        let stroke = Stroke::new(
                            0.9,
                            if is_sel {
                                theme::ACCENT_DARK
                            } else if is_hovered {
                                theme::ACCENT_BLUE
                            } else {
                                Color32::from_rgba_unmultiplied(168, 184, 202, 220)
                            },
                        );
                        painter.rect(
                            draw_rect,
                            CornerRadius::same(3),
                            fill,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                        painter.galley(
                            pos2(draw_rect.left() + 5.0, draw_rect.top() + 2.0),
                            galley,
                            Color32::BLACK,
                        );
                    } else {
                        // 高惠 V2.1 无框粗体位号：四向浅白描边防背景干扰 + 深黑主体字
                        let center = pos2(sx, sy);
                        let font = FontId::proportional(base_font);
                        let halo = Color32::from_rgba_unmultiplied(255, 255, 255, 220);
                        for (ox, oy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                            painter.text(
                                pos2(center.x + ox, center.y + oy),
                                Align2::CENTER_CENTER,
                                label,
                                font.clone(),
                                halo,
                            );
                        }
                        painter.text(
                            center,
                            Align2::CENTER_CENTER,
                            label,
                            font,
                            Color32::from_rgb(16, 22, 30),
                        );
                    }
                }
            }
        }
    }

    // 5. 绘制整机重心坐标球（高惠 V1.9 设备重心显示）
    if vp_state.show_cg_marker {
        let cg = Vec3::new(
            scene.summary.cg_world_mm[0] as f32,
            scene.summary.cg_world_mm[1] as f32,
            scene.summary.cg_world_mm[2] as f32,
        );
        if let Some([sx, sy]) = vp_state.camera.project_to_screen(cg, vp_origin, vp_size) {
            let p = pos2(sx, sy);
            painter.circle_filled(p, 7.0, Color32::from_rgb(245, 166, 35));
            painter.circle_stroke(p, 7.0, Stroke::new(2.0, Color32::from_rgb(185, 32, 32)));
            painter.line_segment(
                [pos2(p.x - 11.0, p.y), pos2(p.x + 11.0, p.y)],
                Stroke::new(1.5, Color32::BLACK),
            );
            painter.line_segment(
                [pos2(p.x, p.y - 11.0), pos2(p.x, p.y + 11.0)],
                Stroke::new(1.5, Color32::BLACK),
            );
            painter.text(
                pos2(p.x + 12.0, p.y - 10.0),
                Align2::LEFT_CENTER,
                format!("CG ({:.0}, {:.0}, {:.0})", cg.x, cg.y, cg.z),
                FontId::proportional(11.0),
                Color32::from_rgb(152, 24, 24),
            );
        }
    }

    // 6. 绘制两点表面测量线段与 L / ΔX / ΔY / ΔZ 分量读数（含悬停实时预览线）
    for m in &vp_state.measurements {
        if let (Some([x0, y0]), Some([x1, y1])) = (
            vp_state
                .camera
                .project_to_screen(m.start, vp_origin, vp_size),
            vp_state.camera.project_to_screen(m.end, vp_origin, vp_size),
        ) {
            let p0 = pos2(x0, y0);
            let p1 = pos2(x1, y1);
            let red = Color32::from_rgb(220, 48, 48);
            painter.line_segment([p0, p1], Stroke::new(2.0, red));
            painter.circle_filled(p0, 4.0, red);
            painter.circle_filled(p1, 4.0, red);
            let mid = pos2((x0 + x1) * 0.5, (y0 + y1) * 0.5 - 14.0);
            let d = m.delta_mm();
            let txt = format!(
                "L={:.1} mm  (ΔX {:.0}  ΔY {:.0}  ΔZ {:.0})",
                m.distance_mm(),
                d.x.abs(),
                d.y.abs(),
                d.z.abs()
            );
            let galley = painter.layout_no_wrap(
                txt,
                FontId::proportional(10.5),
                Color32::from_rgb(175, 24, 24),
            );
            let box_r = Rect::from_center_size(mid, galley.size() + Vec2::new(10.0, 4.0));
            painter.rect(
                box_r,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(255, 248, 220, 240),
                Stroke::new(1.0, red),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                pos2(box_r.left() + 5.0, box_r.top() + 2.0),
                galley,
                Color32::BLACK,
            );
        }
    }
    if let Some(start) = vp_state.pending_measure_start
        && let Some([x0, y0]) = vp_state.camera.project_to_screen(start, vp_origin, vp_size)
    {
        let p0 = pos2(x0, y0);
        let orange = Color32::from_rgb(232, 126, 24);
        painter.circle_filled(p0, 5.0, orange);
        if let Some((hit_3d, hover_screen)) = live_measure_hover {
            let p1 = hit_3d
                .and_then(|pt| vp_state.camera.project_to_screen(pt, vp_origin, vp_size))
                .map_or(hover_screen, |[hx, hy]| pos2(hx, hy));
            // 分段绘制实时橙色预览虚线
            let seg_vec = p1 - p0;
            let total_px = seg_vec.length();
            if total_px > 4.0 {
                let dir = seg_vec / total_px;
                let mut cur = 0.0_f32;
                while cur < total_px {
                    let a = p0 + dir * cur;
                    let b = p0 + dir * (cur + 6.0).min(total_px);
                    painter.line_segment([a, b], Stroke::new(1.6, orange));
                    cur += 10.0;
                }
            }
            painter.circle_stroke(p1, 4.5, Stroke::new(1.5, orange));
            if let Some(end_pt) = hit_3d {
                let preview = MeasurementPair { start, end: end_pt };
                let d = preview.delta_mm();
                let txt = format!(
                    "预览 L={:.1} mm  (ΔX {:.0}  ΔY {:.0}  ΔZ {:.0})",
                    preview.distance_mm(),
                    d.x.abs(),
                    d.y.abs(),
                    d.z.abs()
                );
                let galley = painter.layout_no_wrap(
                    txt,
                    FontId::proportional(10.5),
                    Color32::from_rgb(164, 78, 8),
                );
                let badge_center = pos2((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5 - 14.0);
                let box_r =
                    Rect::from_center_size(badge_center, galley.size() + Vec2::new(10.0, 4.0));
                painter.rect(
                    box_r,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(255, 250, 232, 238),
                    Stroke::new(1.0, orange),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    pos2(box_r.left() + 5.0, box_r.top() + 2.0),
                    galley,
                    Color32::BLACK,
                );
            }
        }
    }

    // 6.5 绘制 3D 空间审图批注气泡标牌（仅在显式开启时显示，默认关闭以免遮挡主模型）
    if vp_state.show_review_notes {
        let mut placed_pins: Vec<Pos2> = Vec::new();
        for note in notes {
            let anchor_world = if let Some(tid) = note.target_node {
                scene
                    .parts
                    .iter()
                    .find(|p| p.node_id == tid && p.visual.visible)
                    .map(|p| {
                        let stage = pv_viewport::part_assembly_stage(&p.type_label, p.is_shell);
                        p.aabb.center()
                            + p.explode_offset_mm * vp_state.effective_explode_for_stage(stage)
                            + p.bundle_pull_offset_mm * vp_state.effective_bundle_pull()
                    })
            } else if scene.total_aabb.is_valid() {
                Some(scene.total_aabb.center())
            } else {
                None
            };
            if let Some(world_pos) = anchor_world
                && let Some([sx, sy]) = vp_state
                    .camera
                    .project_to_screen(world_pos, vp_origin, vp_size)
                && rect.contains(pos2(sx, sy))
            {
                let mut pin_y = sy - 22.0;
                for prev in &placed_pins {
                    if (prev.x - sx).abs() < 110.0 && (prev.y - pin_y).abs() < 24.0 {
                        pin_y = prev.y - 26.0;
                    }
                }
                placed_pins.push(pos2(sx, pin_y));

                let short_txt: String = note.content.chars().take(12).collect();
                let badge_txt = if note.resolved {
                    format!("√ #{} {}", note.id, short_txt)
                } else {
                    format!("[#{}] {}", note.id, short_txt)
                };
                let galley = painter.layout_no_wrap(
                    badge_txt,
                    FontId::proportional(10.5),
                    if note.resolved {
                        Color32::from_rgb(16, 122, 54)
                    } else {
                        Color32::from_rgb(148, 76, 8)
                    },
                );
                let pin_rect =
                    Rect::from_center_size(pos2(sx, pin_y), galley.size() + Vec2::new(10.0, 5.0));
                let fill = if note.resolved {
                    Color32::from_rgba_unmultiplied(238, 250, 242, 236)
                } else {
                    Color32::from_rgba_unmultiplied(255, 248, 224, 242)
                };
                let stroke = Stroke::new(
                    1.0,
                    if note.resolved {
                        theme::WORKSHOP_GREEN
                    } else {
                        Color32::from_rgb(224, 152, 32)
                    },
                );
                painter.line_segment([pos2(sx, sy), pos2(sx, pin_rect.bottom())], stroke);
                painter.rect(
                    pin_rect,
                    CornerRadius::same(4),
                    fill,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    pos2(pin_rect.left() + 5.0, pin_rect.top() + 2.5),
                    galley,
                    Color32::BLACK,
                );
                let pin_resp = ui
                    .interact(
                        pin_rect,
                        ui.scope_id().with(("note_pin", note.id)),
                        Sense::click(),
                    )
                    .on_hover_text(format!("[{}] {}", note.author, note.content));
                if pin_resp.clicked() {
                    if let Some(tid) = note.target_node {
                        events.picked_node = Some(tid);
                    }
                    events.clear_selection = false;
                }
            }
        }
    }

    // 7. 制造看板模式顶部绿色进度悬浮条 / 设计模式左上角轻量化状态 HUD 胶囊
    if work_mode == WorkMode::Workshop {
        let (done, total) = workshop_progress;
        let pct = if total > 0 {
            (done as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        let banner = Rect::from_min_size(
            pos2(rect.left() + 14.0, rect.top() + 12.0),
            Vec2::new(340.0, 32.0),
        );
        painter.rect_filled(
            banner,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(255, 255, 255, 235),
        );
        painter.rect_stroke(
            banner,
            CornerRadius::same(5),
            Stroke::new(1.2, theme::WORKSHOP_GREEN),
            egui::StrokeKind::Inside,
        );
        painter.text(
            pos2(banner.left() + 12.0, banner.center().y),
            Align2::LEFT_CENTER,
            format!("智能车间制造模式 · 已完工 {done}/{total} 件 ({pct:.1}%) — 绿=完工"),
            FontId::proportional(11.5),
            Color32::from_rgb(18, 122, 56),
        );
    } else {
        draw_and_handle_design_breadcrumbs(ui, &painter, &breadcrumb_chips, selected, &mut events);
        draw_and_handle_design_hud(ui, &painter, &hud_chips, vp_state, &mut events);
    }

    // 8. 右上角可点击 3D 中文 ViewCube（顶/底/前/后/左/右 + 紧贴三轴 + 主页复位按钮）
    if let Some(view) = draw_interactive_view_cube(ui, &painter, cube_rect, vp_state) {
        events.view_cube_clicked = Some(view);
    }
    let home_resp = ui
        .interact(
            home_rect,
            ui.scope_id().with("view_cube_home"),
            Sense::click(),
        )
        .on_hover_text("主页视角：重置为等轴测并缩放适配全机");
    let home_fill = if home_resp.hovered() {
        Color32::from_rgb(208, 232, 252)
    } else {
        Color32::from_rgba_unmultiplied(244, 248, 252, 230)
    };
    painter.rect(
        home_rect,
        CornerRadius::same(3),
        home_fill,
        Stroke::new(1.0, Color32::from_rgb(122, 148, 178)),
        egui::StrokeKind::Inside,
    );
    pv_ui_kit::icons::paint_icon(
        &painter,
        home_rect.shrink(2.0),
        pv_ui_kit::icons::CadIcon::HomeView,
        false,
    );
    if home_resp.clicked() {
        events.home_clicked = true;
    }

    // 9. 左下角 XYZ 三轴坐标指示器（对齐 GHPV V2.1 & View）
    if vp_state.show_origin_axis {
        draw_origin_triad(
            &painter,
            pos2(rect.left() + 42.0, rect.bottom() - 40.0),
            vp_state,
            26.0,
        );
    }

    // 10. GHPV View 模式底部居中轻量化浮动工具胶囊（对齐高惠 View 数字化交付浏览体验）
    if let Some(dock_rect) = view_dock_rect {
        painter.rect(
            dock_rect,
            CornerRadius::same(15),
            Color32::from_rgba_unmultiplied(255, 255, 255, 238),
            Stroke::new(1.0, theme::BORDER_LIGHT),
            egui::StrokeKind::Inside,
        );
        let mut dock_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(dock_rect.shrink2(Vec2::new(10.0, 3.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        dock_ui.spacing_mut().item_spacing.x = 6.0;
        if dock_ui.small_button("适配全机").clicked() {
            events.fit_clicked = true;
        }
        if dock_ui.small_button("轴测").clicked() {
            events.view_cube_clicked = Some(StandardView::Isometric);
        }
        let is_xray = vp_state.display_mode == pv_viewport::DisplayMode::XrayShell;
        if dock_ui.selectable_label(is_xray, "透视").clicked() {
            vp_state.display_mode = if is_xray {
                pv_viewport::DisplayMode::ShadedWithEdges
            } else {
                pv_viewport::DisplayMode::XrayShell
            };
        }
        let is_exp = vp_state.explode_factor > 0.05;
        if dock_ui.selectable_label(is_exp, "爆炸图").clicked() {
            vp_state.explode_factor = if is_exp { 0.0 } else { 0.45 };
        }
        let tri_active = vp_state.has_any_clip();
        if dock_ui.selectable_label(tri_active, "剖切").clicked() {
            events.open_tri_clip = true;
        }
        if dock_ui
            .selectable_label(vp_state.measure_mode, "测距")
            .clicked()
        {
            vp_state.measure_mode = !vp_state.measure_mode;
            vp_state.pending_measure_start = None;
        }
        if dock_ui
            .selectable_label(vp_state.show_overall_dims, "尺寸")
            .clicked()
        {
            vp_state.show_overall_dims = !vp_state.show_overall_dims;
        }
        if dock_ui
            .selectable_label(vp_state.show_cg_marker, "重心")
            .clicked()
        {
            vp_state.show_cg_marker = !vp_state.show_cg_marker;
        }
        if !scene.clash_alerts.is_empty()
            && dock_ui
                .selectable_label(
                    vp_state.highlight_clashes,
                    format!("警示({})", scene.clash_alerts.len()),
                )
                .clicked()
        {
            vp_state.highlight_clashes = !vp_state.highlight_clashes;
        }
        if dock_ui
            .selectable_label(
                vp_state.show_nozzle_labels && vp_state.nozzle_label_pill,
                "管口标牌",
            )
            .clicked()
        {
            if vp_state.show_nozzle_labels && vp_state.nozzle_label_pill {
                vp_state.show_nozzle_labels = false;
            } else {
                vp_state.show_nozzle_labels = true;
                vp_state.nozzle_label_pill = true;
            }
        }
        if dock_ui.small_button("显示全部").clicked() {
            events.show_all_clicked = true;
        }
    }

    events
}

/// 在 3D 视口内绘制贯穿空间红/绿/蓝三轴基准线与起始原点标记（含近平面裁剪防飞线）
fn draw_world_axes_overlay(
    painter: &egui::Painter,
    scene: &EvaluatedScene,
    vp_state: &ViewportState,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
    clip_rect: Rect,
) {
    let extent = if scene.total_aabb.is_valid() {
        let min = Vec3::from(scene.total_aabb.min);
        let max = Vec3::from(scene.total_aabb.max);
        (max.distance(min) * 1.35).max(3200.0)
    } else {
        4000.0
    };

    let axes = [
        (
            Vec3::X,
            Color32::from_rgb(218, 52, 52),
            Color32::from_rgba_unmultiplied(218, 52, 52, 110),
        ),
        (
            Vec3::Y,
            Color32::from_rgb(38, 168, 72),
            Color32::from_rgba_unmultiplied(38, 168, 72, 110),
        ),
        (
            Vec3::Z,
            Color32::from_rgb(36, 118, 224),
            Color32::from_rgba_unmultiplied(36, 118, 224, 110),
        ),
    ];

    for (dir, pos_col, neg_col) in axes {
        if let Some((p0, p1)) = project_clipped_segment_3d(
            -dir * extent,
            Vec3::ZERO,
            &vp_state.camera,
            vp_origin,
            vp_size,
        ) {
            painter.line_segment([p0, p1], Stroke::new(1.0, neg_col));
        }
        if let Some((p0, p1)) = project_clipped_segment_3d(
            Vec3::ZERO,
            dir * extent,
            &vp_state.camera,
            vp_origin,
            vp_size,
        ) {
            painter.line_segment([p0, p1], Stroke::new(1.4, pos_col));
        }
    }

    if let Some([ox, oy]) = vp_state
        .camera
        .project_to_screen(Vec3::ZERO, vp_origin, vp_size)
        && clip_rect.contains(pos2(ox, oy))
    {
        let op = pos2(ox, oy);
        painter.circle_filled(op, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
        painter.circle_stroke(op, 4.0, Stroke::new(1.5, theme::ACCENT_DARK));
    }
}

/// 绘制当前已启用的 X/Y/Z 剖切半透明参考平面与剖切位置毫米读数
fn draw_clip_planes_overlay(
    painter: &egui::Painter,
    scene: &EvaluatedScene,
    vp_state: &ViewportState,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
    clip_rect: Rect,
) {
    let aabb = &scene.total_aabb;
    if !aabb.is_valid() {
        return;
    }
    let planes = vp_state.active_clip_planes(aabb);
    let has_custom = vp_state
        .custom_clip_planes
        .iter()
        .any(|p| p.plane_equation().is_some());
    if planes.iter().all(Option::is_none) && !has_custom {
        return;
    }
    let pad = (aabb.diagonal() * 0.05).max(80.0);
    let min = Vec3::from(aabb.min) - Vec3::splat(pad);
    let max = Vec3::from(aabb.max) + Vec3::splat(pad);

    let styles = [
        (
            "X",
            Color32::from_rgb(218, 52, 52),
            Color32::from_rgba_unmultiplied(218, 52, 52, 28),
        ),
        (
            "Y",
            Color32::from_rgb(32, 162, 68),
            Color32::from_rgba_unmultiplied(32, 162, 68, 28),
        ),
        (
            "Z",
            Color32::from_rgb(32, 114, 218),
            Color32::from_rgba_unmultiplied(32, 114, 218, 28),
        ),
    ];

    for (axis, plane) in planes.iter().enumerate() {
        let Some((cut_val, invert)) = *plane else {
            continue;
        };
        let (axis_lbl, border_col, fill_col) = styles[axis];
        let corners: [Vec3; 4] = match axis {
            0 => [
                Vec3::new(cut_val, min.y, min.z),
                Vec3::new(cut_val, max.y, min.z),
                Vec3::new(cut_val, max.y, max.z),
                Vec3::new(cut_val, min.y, max.z),
            ],
            1 => [
                Vec3::new(min.x, cut_val, min.z),
                Vec3::new(max.x, cut_val, min.z),
                Vec3::new(max.x, cut_val, max.z),
                Vec3::new(min.x, cut_val, max.z),
            ],
            _ => [
                Vec3::new(min.x, min.y, cut_val),
                Vec3::new(max.x, min.y, cut_val),
                Vec3::new(max.x, max.y, cut_val),
                Vec3::new(min.x, max.y, cut_val),
            ],
        };

        // 若四角均可投影且投影面积未退化为共面细线，填充半透明剖切面色块
        let mut proj_pts = Vec::with_capacity(4);
        for c in corners {
            if let Some([sx, sy]) = vp_state.camera.project_to_screen(c, vp_origin, vp_size) {
                proj_pts.push(pos2(sx, sy));
            }
        }
        if proj_pts.len() == 4 {
            let area2 = (proj_pts[1].x - proj_pts[0].x) * (proj_pts[2].y - proj_pts[0].y)
                - (proj_pts[1].y - proj_pts[0].y) * (proj_pts[2].x - proj_pts[0].x)
                + (proj_pts[2].x - proj_pts[0].x) * (proj_pts[3].y - proj_pts[0].y)
                - (proj_pts[2].y - proj_pts[0].y) * (proj_pts[3].x - proj_pts[0].x);
            if area2.abs() > 32.0 {
                if area2 < 0.0 {
                    proj_pts.reverse();
                }
                painter.add(egui::Shape::convex_polygon(
                    proj_pts,
                    fill_col,
                    Stroke::NONE,
                ));
            }
        }

        // 四条边框使用近平面裁剪投影，防止相机穿过剖切面时飞线
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            if let Some((p0, p1)) =
                project_clipped_segment_3d(a, b, &vp_state.camera, vp_origin, vp_size)
            {
                painter.line_segment([p0, p1], Stroke::new(1.5, border_col));
            }
        }

        // 在剖切面顶边中点标注剖切轴向与毫米位置
        let label_world = (corners[2] + corners[3]) * 0.5;
        if let Some([lx, ly]) = vp_state
            .camera
            .project_to_screen(label_world, vp_origin, vp_size)
            && clip_rect.contains(pos2(lx, ly))
        {
            let dir_txt = if invert { "反向" } else { "正向" };
            let txt = format!("{axis_lbl} 剖切: {cut_val:.0} mm ({dir_txt})");
            let galley = painter.layout_no_wrap(txt, FontId::proportional(10.5), border_col);
            let tag_r =
                Rect::from_center_size(pos2(lx, ly - 10.0), galley.size() + Vec2::new(10.0, 4.0));
            painter.rect(
                tag_r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(255, 255, 255, 232),
                Stroke::new(1.0, border_col),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                pos2(tag_r.left() + 5.0, tag_r.top() + 2.0),
                galley,
                Color32::BLACK,
            );
        }
    }

    // 额外绘制用户启用的自定义斜剖平面参考框与名称角标
    let half_span = (aabb.diagonal() * 0.42).max(200.0);
    let custom_border = Color32::from_rgb(139, 92, 246);
    let custom_fill = Color32::from_rgba_unmultiplied(139, 92, 246, 28);
    for cp in &vp_state.custom_clip_planes {
        let Some(eq) = cp.plane_equation() else {
            continue;
        };
        let n = Vec3::new(eq[0], eq[1], eq[2]);
        let origin = Vec3::from(cp.origin);
        let ref_up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
        let u = n.cross(ref_up).normalize_or_zero();
        let v = n.cross(u).normalize_or_zero();
        if u.length_squared() < 0.5 || v.length_squared() < 0.5 {
            continue;
        }
        let corners = [
            origin - u * half_span - v * half_span,
            origin + u * half_span - v * half_span,
            origin + u * half_span + v * half_span,
            origin - u * half_span + v * half_span,
        ];
        if let Some(proj_pts) = corners
            .iter()
            .map(|c| {
                vp_state
                    .camera
                    .project_to_screen(*c, vp_origin, vp_size)
                    .map(|p| pos2(p[0], p[1]))
            })
            .collect::<Option<Vec<_>>>()
            && proj_pts.iter().any(|p| clip_rect.contains(*p))
        {
            painter.add(egui::Shape::convex_polygon(
                proj_pts,
                custom_fill,
                Stroke::NONE,
            ));
        }
        for i in 0..4 {
            if let Some((p0, p1)) = project_clipped_segment_3d(
                corners[i],
                corners[(i + 1) % 4],
                &vp_state.camera,
                vp_origin,
                vp_size,
            ) {
                painter.line_segment([p0, p1], Stroke::new(1.5, custom_border));
            }
        }
        let label_world = (corners[2] + corners[3]) * 0.5;
        if let Some([lx, ly]) = vp_state
            .camera
            .project_to_screen(label_world, vp_origin, vp_size)
            && clip_rect.contains(pos2(lx, ly))
        {
            let txt = format!("斜剖: {}", cp.name);
            let galley = painter.layout_no_wrap(txt, FontId::proportional(10.5), custom_border);
            let tag_r =
                Rect::from_center_size(pos2(lx, ly - 10.0), galley.size() + Vec2::new(10.0, 4.0));
            painter.rect(
                tag_r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(255, 255, 255, 232),
                Stroke::new(1.0, custom_border),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                pos2(tag_r.left() + 5.0, tag_r.top() + 2.0),
                galley,
                Color32::BLACK,
            );
        }
    }
}

/// 在 3D 视口叠加绘制整机包络外形三维工程尺寸标尺（L / W / H，单位 mm）
fn draw_overall_dims_overlay(
    painter: &egui::Painter,
    scene: &EvaluatedScene,
    vp_state: &ViewportState,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
    clip_rect: Rect,
) {
    let aabb = &scene.total_aabb;
    if !aabb.is_valid() {
        return;
    }
    let min = Vec3::from(aabb.min);
    let max = Vec3::from(aabb.max);
    let size = max - min;
    let off = (aabb.diagonal() * 0.08).clamp(120.0, 900.0);

    let dims = [
        (
            format!("X 总长 {:.0} mm", size.x),
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(min.x, min.y - off, min.z),
            Vec3::new(max.x, min.y - off, min.z),
            Color32::from_rgb(24, 96, 178),
        ),
        (
            format!("Y 总宽 {:.0} mm", size.y),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x + off, min.y, min.z),
            Vec3::new(max.x + off, max.y, min.z),
            Color32::from_rgb(22, 134, 68),
        ),
        (
            format!("Z 总高 {:.0} mm", size.z),
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(min.x - off, min.y, min.z),
            Vec3::new(min.x - off, min.y, max.z),
            Color32::from_rgb(168, 76, 18),
        ),
    ];

    let ext_col = Color32::from_rgba_unmultiplied(64, 82, 106, 150);
    for (label, a_base, b_base, a_dim, b_dim, col) in dims {
        // 两侧引出线
        if let Some((p0, p1)) =
            project_clipped_segment_3d(a_base, a_dim, &vp_state.camera, vp_origin, vp_size)
        {
            painter.line_segment([p0, p1], Stroke::new(1.0, ext_col));
        }
        if let Some((p0, p1)) =
            project_clipped_segment_3d(b_base, b_dim, &vp_state.camera, vp_origin, vp_size)
        {
            painter.line_segment([p0, p1], Stroke::new(1.0, ext_col));
        }
        // 尺寸主线与端点圆点
        if let Some((p0, p1)) =
            project_clipped_segment_3d(a_dim, b_dim, &vp_state.camera, vp_origin, vp_size)
        {
            painter.line_segment([p0, p1], Stroke::new(1.6, col));
            painter.circle_filled(p0, 3.0, col);
            painter.circle_filled(p1, 3.0, col);
        }
        // 中点尺寸读数胶囊
        let mid_world = (a_dim + b_dim) * 0.5;
        if let Some([mx, my]) = vp_state
            .camera
            .project_to_screen(mid_world, vp_origin, vp_size)
            && clip_rect.contains(pos2(mx, my))
        {
            let galley = painter.layout_no_wrap(label, FontId::proportional(10.5), col);
            let r = Rect::from_center_size(pos2(mx, my), galley.size() + Vec2::new(10.0, 4.0));
            painter.rect(
                r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(255, 255, 255, 238),
                Stroke::new(1.0, col),
                egui::StrokeKind::Inside,
            );
            painter.galley(pos2(r.left() + 5.0, r.top() + 2.0), galley, Color32::BLACK);
        }
    }
}

/// 相机观察空间近平面裁剪后投影 3D 线段至屏幕坐标，彻底杜绝相机身后顶点引起的反向飞线
fn project_clipped_segment_3d(
    p0: Vec3,
    p1: Vec3,
    camera: &pv_viewport::OrbitCamera,
    vp_origin: [f32; 2],
    vp_size: [f32; 2],
) -> Option<(Pos2, Pos2)> {
    let view = camera.view_matrix();
    let aspect = vp_size[0] / vp_size[1].max(1.0);
    let proj = camera.proj_matrix(aspect);

    let mut v0 = view.transform_point3(p0);
    let mut v1 = view.transform_point3(p1);

    if !camera.orthographic {
        let near = (camera.distance * 0.01).max(10.0);
        let z_cut = -near;
        if v0.z > z_cut && v1.z > z_cut {
            return None;
        }
        if v0.z > z_cut {
            let t = (z_cut - v0.z) / (v1.z - v0.z);
            v0 = v0.lerp(v1, t);
        } else if v1.z > z_cut {
            let t = (z_cut - v1.z) / (v0.z - v1.z);
            v1 = v1.lerp(v0, t);
        }
    }

    let c0 = proj * v0.extend(1.0);
    let c1 = proj * v1.extend(1.0);
    if c0.w.abs() < 1e-4 || c1.w.abs() < 1e-4 {
        return None;
    }
    let n0 = c0.truncate() / c0.w;
    let n1 = c1.truncate() / c1.w;

    let to_screen = |ndc: Vec3| {
        pos2(
            vp_origin[0] + (ndc.x * 0.5 + 0.5) * vp_size[0],
            vp_origin[1] + (0.5 - ndc.y * 0.5) * vp_size[1],
        )
    };
    Some((to_screen(n0), to_screen(n1)))
}

/// 绘制右上角 3D ViewCube（支持 6 种可切换风格；左键切视角、双击等轴测、右键循环切换风格）
fn draw_interactive_view_cube(
    ui: &mut Ui,
    painter: &egui::Painter,
    cube_rect: Rect,
    vp_state: &mut ViewportState,
) -> Option<StandardView> {
    let center = cube_rect.center();
    let view = vp_state.camera.view_matrix();
    let style = vp_state.view_cube_style;
    let resp = ui
        .interact(cube_rect, ui.scope_id().with("view_cube"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "ViewCube ({}) · 左键切视角 · 双击等轴测 · 右键切换样式",
            style.label()
        ));
    if resp.secondary_clicked() {
        vp_state.view_cube_style = style.next();
        return None;
    }
    let hover_pos = resp.hover_pos();
    let mut clicked_view = None;

    // 4. 极简三轴彩球（Blender 风格，无立方体遮挡）
    if style == ViewCubeStyle::AxisGizmo {
        let radius = 36.0_f32;
        painter.circle(
            center,
            radius,
            Color32::from_rgba_unmultiplied(248, 251, 255, 205),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(166, 184, 204, 210)),
        );
        let rot_dir = |v: Vec3| view.transform_vector3(v);
        let mut handles: Vec<(f32, Pos2, f32, Color32, bool, &str, StandardView)> = [
            (
                Vec3::X,
                Color32::from_rgb(225, 62, 62),
                true,
                "X",
                StandardView::Right,
            ),
            (
                -Vec3::X,
                Color32::from_rgb(225, 62, 62),
                false,
                "-X",
                StandardView::Left,
            ),
            (
                Vec3::Y,
                Color32::from_rgb(46, 174, 82),
                true,
                "Y",
                StandardView::Back,
            ),
            (
                -Vec3::Y,
                Color32::from_rgb(46, 174, 82),
                false,
                "-Y",
                StandardView::Front,
            ),
            (
                Vec3::Z,
                Color32::from_rgb(42, 122, 232),
                true,
                "Z",
                StandardView::Top,
            ),
            (
                -Vec3::Z,
                Color32::from_rgb(42, 122, 232),
                false,
                "-Z",
                StandardView::Bottom,
            ),
        ]
        .into_iter()
        .map(|(dir, col, is_pos, lbl, sv)| {
            let d = rot_dir(dir);
            let tip = pos2(center.x + d.x * 26.0, center.y - d.y * 26.0);
            let r = if is_pos { 7.5 } else { 5.5 };
            (d.z, tip, r, col, is_pos, lbl, sv)
        })
        .collect();
        handles.sort_by(|a, b| a.0.total_cmp(&b.0));

        for (_, tip, r, col, is_pos, lbl, sv) in &handles {
            let is_hover = hover_pos.is_some_and(|hp| hp.distance(*tip) <= *r + 2.5);
            if *is_pos {
                painter.line_segment([center, *tip], Stroke::new(2.0, *col));
            }
            let fill = if is_hover {
                Color32::WHITE
            } else if *is_pos {
                *col
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 95)
            };
            painter.circle(*tip, *r, fill, Stroke::new(1.2, *col));
            if *is_pos || is_hover {
                painter.text(
                    *tip,
                    Align2::CENTER_CENTER,
                    *lbl,
                    FontId::proportional(if *is_pos { 9.5 } else { 8.5 }),
                    if is_hover { *col } else { Color32::WHITE },
                );
            }
            if is_hover && resp.clicked() {
                clicked_view = Some(*sv);
            }
        }
        if resp.double_clicked() {
            return Some(StandardView::Isometric);
        }
        return clicked_view;
    }

    // 2. 毛玻璃底部椭圆光环 / 6. 管口方位罗盘刻度环（压力容器 0°/90°/180°/270°）
    if style == ViewCubeStyle::FrostedGlass {
        painter.circle_stroke(
            pos2(center.x, center.y + 18.0),
            27.0,
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(148, 172, 198, 150)),
        );
    } else if style == ViewCubeStyle::VesselCompass {
        let ring_r = 41.0_f32;
        painter.circle(
            center,
            ring_r,
            Color32::from_rgba_unmultiplied(245, 249, 253, 210),
            Stroke::new(1.1, Color32::from_rgb(138, 162, 188)),
        );
        painter.circle_stroke(
            center,
            ring_r - 9.0,
            Stroke::new(0.7, Color32::from_rgba_unmultiplied(166, 184, 204, 160)),
        );
        let yaw = vp_state.camera.yaw;
        for i in 0..12 {
            let a = (i as f32) * (std::f32::consts::TAU / 12.0) - yaw;
            let dir = Vec2::new(a.cos(), -a.sin());
            let inner = if i % 3 == 0 {
                ring_r - 7.0
            } else {
                ring_r - 4.0
            };
            painter.line_segment(
                [center + dir * inner, center + dir * (ring_r - 1.0)],
                Stroke::new(
                    if i % 3 == 0 { 1.2 } else { 0.7 },
                    Color32::from_rgb(110, 134, 160),
                ),
            );
        }
        for (deg, lbl, sv) in [
            (0.0_f32, "0°", StandardView::Right),
            (90.0_f32, "90°", StandardView::Back),
            (180.0_f32, "180°", StandardView::Left),
            (270.0_f32, "270°", StandardView::Front),
        ] {
            let a = deg.to_radians() - yaw;
            let lp = center + Vec2::new(a.cos(), -a.sin()) * (ring_r - 4.5);
            let hit = hover_pos.is_some_and(|hp| hp.distance(lp) <= 8.5);
            painter.text(
                lp,
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional(8.2),
                if hit {
                    theme::ACCENT_BLUE
                } else {
                    Color32::from_rgb(56, 76, 98)
                },
            );
            if hit && resp.clicked() {
                clicked_view = Some(sv);
            }
        }
    }

    let scale = match style {
        ViewCubeStyle::VesselCompass => 19.5_f32,
        ViewCubeStyle::Chamfered26 => 24.0_f32,
        _ => 25.0_f32,
    };

    // ViewCube 6 个面（世界坐标法线 + 4 角点 + 中文面名 + 对应标准视角）
    let faces: [([Vec3; 4], Vec3, &str, StandardView); 6] = [
        (
            [
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(-1.0, -1.0, 1.0),
            ],
            -Vec3::Y,
            "前",
            StandardView::Front,
        ),
        (
            [
                Vec3::new(1.0, 1.0, -1.0),
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(-1.0, 1.0, 1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ],
            Vec3::Y,
            "后",
            StandardView::Back,
        ),
        (
            [
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(-1.0, 1.0, 1.0),
            ],
            -Vec3::X,
            "左",
            StandardView::Left,
        ),
        (
            [
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(1.0, -1.0, 1.0),
            ],
            Vec3::X,
            "右",
            StandardView::Right,
        ),
        (
            [
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(-1.0, 1.0, 1.0),
            ],
            Vec3::Z,
            "顶",
            StandardView::Top,
        ),
        (
            [
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, -1.0),
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, -1.0),
            ],
            -Vec3::Z,
            "底",
            StandardView::Bottom,
        ),
    ];

    let rot_dir = |v: Vec3| view.transform_vector3(v);
    let mut visible_faces: Vec<(f32, Vec<Pos2>, Pos2, &str, StandardView)> = Vec::new();
    for (corners, normal, label, sv) in faces {
        let vn = rot_dir(normal);
        if vn.z > 0.05 {
            let raw_pts: Vec<Pos2> = corners
                .iter()
                .map(|c| {
                    let p = rot_dir(*c);
                    pos2(center.x + p.x * scale, center.y - p.y * scale)
                })
                .collect();
            let sum = raw_pts.iter().fold(Vec2::ZERO, |acc, p| acc + p.to_vec2());
            let fc = (sum / 4.0).to_pos2();
            let poly_pts = if style == ViewCubeStyle::Chamfered26 {
                // 八边形切角面（每条边两端各内缩 20%）
                let mut oct = Vec::with_capacity(8);
                for i in 0..4 {
                    let a = raw_pts[i];
                    let b = raw_pts[(i + 1) % 4];
                    oct.push(pos2(a.x + (b.x - a.x) * 0.20, a.y + (b.y - a.y) * 0.20));
                    oct.push(pos2(a.x + (b.x - a.x) * 0.80, a.y + (b.y - a.y) * 0.80));
                }
                oct
            } else {
                raw_pts
            };
            visible_faces.push((vn.z, poly_pts, fc, label, sv));
        }
    }
    visible_faces.sort_by(|a, b| a.0.total_cmp(&b.0));

    // 5. 26 向切角精密体：先检测 8 个可点角点（点击直接切到对应方向等轴测）
    let mut corner_hit = false;
    if style == ViewCubeStyle::Chamfered26 {
        let mut corners_3d: Vec<(f32, Pos2, Vec3)> = Vec::with_capacity(8);
        for sx in [-1.0_f32, 1.0] {
            for sy in [-1.0_f32, 1.0] {
                for sz in [-1.0_f32, 1.0] {
                    let v = Vec3::new(sx, sy, sz);
                    let rv = rot_dir(v);
                    if rv.z > 0.15 {
                        let sp = pos2(center.x + rv.x * scale, center.y - rv.y * scale);
                        corners_3d.push((rv.z, sp, v));
                    }
                }
            }
        }
        corners_3d.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, sp, dir_v) in &corners_3d {
            if hover_pos.is_some_and(|hp| hp.distance(*sp) <= 5.5) {
                corner_hit = true;
                if resp.clicked() {
                    vp_state.camera.yaw = dir_v.y.atan2(dir_v.x);
                    vp_state.camera.pitch = (dir_v.z / 3.0_f32.sqrt()).asin();
                }
            }
        }
    }

    let (border_col, text_col, hover_fill) = match style {
        ViewCubeStyle::IceBlueClassic => (
            Color32::from_rgb(116, 146, 178),
            Color32::from_rgb(42, 68, 98),
            Color32::from_rgba_unmultiplied(184, 220, 252, 248),
        ),
        ViewCubeStyle::FrostedGlass => (
            Color32::from_rgb(164, 178, 194),
            Color32::from_rgb(51, 65, 85),
            Color32::from_rgba_unmultiplied(147, 197, 253, 230),
        ),
        ViewCubeStyle::DarkIndustrial => (
            Color32::from_rgb(71, 85, 105),
            Color32::from_rgb(241, 245, 249),
            Color32::from_rgba_unmultiplied(37, 99, 235, 242),
        ),
        ViewCubeStyle::Chamfered26 => (
            Color32::from_rgb(94, 114, 138),
            Color32::from_rgb(38, 52, 72),
            Color32::from_rgba_unmultiplied(191, 219, 254, 246),
        ),
        ViewCubeStyle::VesselCompass | ViewCubeStyle::AxisGizmo => (
            Color32::from_rgb(130, 152, 176),
            Color32::from_rgb(38, 58, 82),
            Color32::from_rgba_unmultiplied(191, 219, 254, 245),
        ),
    };

    for (depth_z, pts, fc, label, sv) in &visible_faces {
        let is_hover = !corner_hit && hover_pos.is_some_and(|hp| point_in_convex_poly(hp, pts));
        let fill = if is_hover {
            hover_fill
        } else {
            match style {
                ViewCubeStyle::DarkIndustrial => match *sv {
                    StandardView::Top => Color32::from_rgba_unmultiplied(54, 65, 82, 244),
                    StandardView::Front | StandardView::Back => {
                        Color32::from_rgba_unmultiplied(40, 49, 64, 242)
                    }
                    _ => Color32::from_rgba_unmultiplied(30, 38, 50, 240),
                },
                ViewCubeStyle::FrostedGlass => match *sv {
                    StandardView::Top => Color32::from_rgba_unmultiplied(255, 255, 255, 224),
                    StandardView::Front | StandardView::Back => {
                        Color32::from_rgba_unmultiplied(244, 248, 252, 208)
                    }
                    _ => Color32::from_rgba_unmultiplied(232, 240, 248, 198),
                },
                ViewCubeStyle::Chamfered26 => match *sv {
                    StandardView::Top => Color32::from_rgba_unmultiplied(236, 241, 247, 240),
                    StandardView::Front | StandardView::Back => {
                        Color32::from_rgba_unmultiplied(218, 226, 236, 236)
                    }
                    _ => Color32::from_rgba_unmultiplied(198, 210, 224, 232),
                },
                _ => match *sv {
                    StandardView::Top => Color32::from_rgba_unmultiplied(247, 251, 255, 236),
                    StandardView::Front | StandardView::Back => {
                        Color32::from_rgba_unmultiplied(233, 243, 253, 230)
                    }
                    _ if *depth_z > 0.55 => Color32::from_rgba_unmultiplied(236, 245, 254, 232),
                    _ => Color32::from_rgba_unmultiplied(217, 232, 248, 224),
                },
            }
        };
        painter.add(egui::Shape::convex_polygon(
            pts.clone(),
            fill,
            Stroke::new(1.05, border_col),
        ));
        painter.text(
            *fc,
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(if style == ViewCubeStyle::VesselCompass {
                10.8
            } else {
                12.2
            }),
            text_col,
        );
        if is_hover && resp.clicked() {
            clicked_view = Some(*sv);
        }
    }

    // 5. 26 向切角精密体：绘制前景 8 角点蓝色切角圆片
    if style == ViewCubeStyle::Chamfered26 {
        for sx in [-1.0_f32, 1.0] {
            for sy in [-1.0_f32, 1.0] {
                for sz in [-1.0_f32, 1.0] {
                    let rv = rot_dir(Vec3::new(sx, sy, sz));
                    if rv.z > 0.15 {
                        let sp = pos2(center.x + rv.x * scale, center.y - rv.y * scale);
                        let is_h = hover_pos.is_some_and(|hp| hp.distance(sp) <= 5.5);
                        painter.circle(
                            sp,
                            if is_h { 4.8 } else { 3.5 },
                            if is_h {
                                Color32::from_rgb(37, 99, 235)
                            } else {
                                Color32::from_rgb(96, 165, 250)
                            },
                            Stroke::new(0.9, Color32::WHITE),
                        );
                    }
                }
            }
        }
    }

    // 非罗盘模式下在 ViewCube 左下角紧贴迷你三轴指示器（红 X / 绿 Y / 蓝 Z）
    if style != ViewCubeStyle::VesselCompass {
        draw_origin_triad(
            painter,
            pos2(cube_rect.left() + 8.0, cube_rect.bottom() - 8.0),
            vp_state,
            18.0,
        );
    }

    // ViewCube 顶部药丸按钮：一键切换至经典等轴测视角 (ISO)
    let iso_pill_rect = view_cube_iso_pill_rect(cube_rect);
    let iso_resp = ui
        .interact(
            iso_pill_rect,
            ui.scope_id().with("vc_iso_btn"),
            Sense::click(),
        )
        .on_hover_text("快速切换到标准西南等轴测视角（双击立方体亦可）");
    let iso_fill = if iso_resp.hovered() {
        Color32::from_rgb(180, 220, 254)
    } else if style == ViewCubeStyle::DarkIndustrial {
        Color32::from_rgba_unmultiplied(40, 49, 64, 235)
    } else {
        Color32::from_rgba_unmultiplied(240, 246, 252, 235)
    };
    painter.rect(
        iso_pill_rect,
        CornerRadius::same(3),
        iso_fill,
        Stroke::new(1.0, border_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        iso_pill_rect.center(),
        Align2::CENTER_CENTER,
        "ISO 轴测",
        FontId::proportional(10.0),
        if style == ViewCubeStyle::DarkIndustrial && !iso_resp.hovered() {
            Color32::from_rgb(241, 245, 249)
        } else {
            Color32::from_rgb(32, 60, 92)
        },
    );
    if iso_resp.clicked() {
        clicked_view = Some(StandardView::Isometric);
    }

    if resp.double_clicked() {
        return Some(StandardView::Isometric);
    }

    clicked_view
}

fn point_in_convex_poly(p: Pos2, pts: &[Pos2]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let mut pos = 0;
    let mut neg = 0;
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross > 0.0 {
            pos += 1;
        } else if cross < 0.0 {
            neg += 1;
        }
    }
    pos == 0 || neg == 0
}

/// 三轴坐标系指示器（红 X / 绿 Y / 蓝 Z）
fn draw_origin_triad(painter: &egui::Painter, origin: Pos2, vp_state: &ViewportState, len: f32) {
    let view = vp_state.camera.view_matrix();
    let axes = [
        (Vec3::X, Color32::from_rgb(218, 52, 52), "X"),
        (Vec3::Y, Color32::from_rgb(38, 168, 72), "Y"),
        (Vec3::Z, Color32::from_rgb(36, 118, 224), "Z"),
    ];
    for (dir, col, label) in axes {
        let d = view.transform_vector3(dir);
        let tip = pos2(origin.x + d.x * len, origin.y - d.y * len);
        painter.line_segment(
            [origin, tip],
            Stroke::new(if len < 22.0 { 1.6 } else { 2.0 }, col),
        );
        painter.text(
            pos2(tip.x + d.x * 7.0, tip.y - d.y * 7.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if len < 22.0 { 10.0 } else { 11.0 }),
            col,
        );
    }
}

/// 设计模式左上角轻量化状态 HUD 胶囊操作
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ViewportHudAction {
    ToggleOrtho,
    ClearClip,
    ResetExplode,
    ResetBundlePull,
    ExitXray,
    ExitMeasure,
    ShowAllParts,
}

struct DesignHudChip {
    action: ViewportHudAction,
    rect: Rect,
    label: String,
    tooltip: &'static str,
    fill: Color32,
    border: Color32,
    text_col: Color32,
}

struct BreadcrumbChip {
    index: usize,
    row: usize,
    rect: Rect,
    sep_pos: Option<Pos2>,
    label: String,
    full_label: String,
    node_id: Option<NodeId>,
    is_last: bool,
}

/// 安全按字符数截断过长的面包屑标签，避免左右溢出遮挡分隔符
fn truncate_breadcrumb_label(s: &str, max_chars: usize) -> String {
    let char_count = s.chars().count();
    if char_count <= max_chars {
        s.to_string()
    } else {
        let prefix: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}

fn fallback_breadcrumbs_from_scene(
    scene: &EvaluatedScene,
    selected: Option<NodeId>,
) -> Vec<ViewportBreadcrumbSegment> {
    let mut segs = vec![ViewportBreadcrumbSegment {
        label: "整机设备".to_string(),
        node_id: None,
    }];
    if let Some(sel) = selected
        && let Some(part) = scene.parts.iter().find(|p| p.node_id == sel)
    {
        if !part.type_label.trim().is_empty() && part.type_label != part.name {
            segs.push(ViewportBreadcrumbSegment {
                label: part.type_label.clone(),
                node_id: Some(part.node_id),
            });
        }
        segs.push(ViewportBreadcrumbSegment {
            label: part.name.clone(),
            node_id: Some(part.node_id),
        });
    }
    segs
}

/// 排布设计模式左上角轻量选择面包屑条，并返回下一个叠加层（状态 HUD）可用的安全起点 Y 坐标
fn layout_design_breadcrumbs(
    painter: &egui::Painter,
    vp_rect: Rect,
    segments: &[ViewportBreadcrumbSegment],
) -> (Vec<BreadcrumbChip>, f32) {
    if segments.is_empty() {
        return (Vec::new(), vp_rect.top() + 10.0);
    }
    let font = FontId::proportional(11.0);
    let max_x = (vp_rect.right() - 136.0).max(vp_rect.left() + 140.0);
    let mut x = vp_rect.left() + 12.0;
    let mut y = vp_rect.top() + 10.0;
    let mut row = 0usize;
    let chip_h = 21.0_f32;
    let mut chips = Vec::with_capacity(segments.len());

    for (idx, seg) in segments.iter().enumerate() {
        let sep_w = if idx == 0 { 0.0 } else { 12.0 };
        let display_label = truncate_breadcrumb_label(&seg.label, 18);
        let galley =
            painter.layout_no_wrap(display_label.clone(), font.clone(), theme::TEXT_PRIMARY);
        let w = (galley.size().x + 12.0).clamp(30.0, 176.0);
        if x + sep_w + w > max_x && x > vp_rect.left() + 14.0 {
            x = vp_rect.left() + 12.0;
            y += chip_h + 4.0;
            row += 1;
        }
        let sep_pos = if idx > 0 {
            let p = pos2(x + sep_w * 0.5, y + chip_h * 0.5);
            x += sep_w;
            Some(p)
        } else {
            None
        };
        let r = Rect::from_min_size(pos2(x, y), Vec2::new(w, chip_h));
        chips.push(BreadcrumbChip {
            index: idx,
            row,
            rect: r,
            sep_pos,
            label: display_label,
            full_label: seg.label.clone(),
            node_id: seg.node_id,
            is_last: idx + 1 == segments.len(),
        });
        x += w + 2.0;
    }
    (chips, y + chip_h + 5.0)
}

fn draw_and_handle_design_breadcrumbs(
    ui: &mut Ui,
    painter: &egui::Painter,
    chips: &[BreadcrumbChip],
    selected: Option<NodeId>,
    events: &mut ViewportEvents,
) {
    if chips.is_empty() {
        return;
    }
    // 逐行铺设浅白半透明圆角条带底托，无论单行还是窄屏折行均清晰衬托文字不粘模型
    let max_row = chips.iter().map(|c| c.row).max().unwrap_or(0);
    for r in 0..=max_row {
        let row_chips: Vec<&BreadcrumbChip> = chips.iter().filter(|c| c.row == r).collect();
        if let (Some(first), Some(last)) = (row_chips.first(), row_chips.last()) {
            let min_x = first.sep_pos.map_or(first.rect.left() - 3.0, |sp| {
                (sp.x - 6.0).min(first.rect.left() - 3.0)
            });
            let bg_rect = Rect::from_min_max(
                pos2(min_x, first.rect.top() - 2.0),
                pos2(last.rect.right() + 3.0, last.rect.bottom() + 2.0),
            );
            painter.rect(
                bg_rect,
                CornerRadius::same(11),
                Color32::from_rgba_unmultiplied(255, 255, 255, 224),
                Stroke::new(0.8, Color32::from_rgba_unmultiplied(190, 204, 220, 220)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let font = FontId::proportional(11.0);
    for chip in chips {
        if let Some(sp) = chip.sep_pos {
            painter.text(
                sp,
                Align2::CENTER_CENTER,
                "›",
                font.clone(),
                theme::TEXT_MUTED,
            );
        }
        let clickable = chip.node_id.is_some() || selected.is_some();
        let resp = ui.interact(
            chip.rect,
            ui.scope_id().with(("vp_breadcrumb", chip.index)),
            if clickable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let resp = if clickable {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if chip.node_id.is_some() {
                    format!("点击直切选中「{}」", chip.full_label)
                } else {
                    format!("{} · 点击取消构件子选中，返回整机视图", chip.full_label)
                })
        } else {
            resp
        };
        let hovered = clickable && resp.hovered();
        if hovered || chip.is_last {
            painter.rect(
                chip.rect,
                CornerRadius::same(9),
                if hovered {
                    theme::HOVER_FILL
                } else {
                    Color32::from_rgba_unmultiplied(235, 244, 255, 210)
                },
                Stroke::new(
                    0.8,
                    if hovered {
                        theme::ACCENT_BLUE
                    } else {
                        Color32::from_rgba_unmultiplied(186, 210, 238, 180)
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
        let text_col = if hovered || chip.is_last {
            theme::ACCENT_DARK
        } else {
            theme::TEXT_SECONDARY
        };
        let clipped = painter.with_clip_rect(chip.rect.shrink2(Vec2::new(3.0, 0.0)));
        clipped.text(
            chip.rect.center(),
            Align2::CENTER_CENTER,
            &chip.label,
            font.clone(),
            text_col,
        );
        if resp.clicked() {
            if let Some(nid) = chip.node_id {
                events.picked_node = Some(nid);
                events.clear_selection = false;
            } else if selected.is_some() {
                events.picked_node = None;
                events.clear_selection = true;
            }
        }
    }
}

/// 计算设计模式左上角状态胶囊（仅在视图修正激活时出现对应可点击复位标签）
fn layout_design_hud_chips(
    painter: &egui::Painter,
    vp_rect: Rect,
    scene: &EvaluatedScene,
    vp_state: &ViewportState,
    start_y: f32,
) -> Vec<DesignHudChip> {
    let mut specs: Vec<(
        ViewportHudAction,
        String,
        &'static str,
        Color32,
        Color32,
        Color32,
    )> = Vec::new();

    // 1. 投影模式（常驻轻量胶囊，单击切换正交/透视）
    if vp_state.camera.orthographic {
        specs.push((
            ViewportHudAction::ToggleOrtho,
            "正交投影".to_string(),
            "当前为无透视正交投影，点击切回透视投影",
            Color32::from_rgba_unmultiplied(239, 246, 255, 232),
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(29, 78, 216),
        ));
    } else {
        specs.push((
            ViewportHudAction::ToggleOrtho,
            "透视投影".to_string(),
            "当前为透视投影，点击切换正交投影",
            Color32::from_rgba_unmultiplied(255, 255, 255, 218),
            Color32::from_rgba_unmultiplied(186, 198, 212, 220),
            theme::TEXT_SECONDARY,
        ));
    }

    // 2. 剖切激活提示（一键关闭全部剖切面）
    let clip_cnt = vp_state.active_clip_equations(&scene.total_aabb).len();
    if clip_cnt > 0 || vp_state.has_any_clip() {
        let lbl = if clip_cnt > 0 {
            format!("剖切({clip_cnt}) ×")
        } else {
            "剖切中 ×".to_string()
        };
        specs.push((
            ViewportHudAction::ClearClip,
            lbl,
            "点击一键关闭当前全部剖切面",
            Color32::from_rgba_unmultiplied(255, 251, 235, 238),
            Color32::from_rgb(245, 158, 11),
            Color32::from_rgb(180, 83, 9),
        ));
    }

    // 3. 爆炸视图提示
    if vp_state.explode_factor > 0.01 {
        specs.push((
            ViewportHudAction::ResetExplode,
            format!("爆炸 {:.0}% ×", vp_state.explode_factor * 100.0),
            "点击一键复位爆炸视图",
            Color32::from_rgba_unmultiplied(239, 246, 255, 238),
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(29, 78, 216),
        ));
    }

    // 4. 换热器抽芯提示
    if vp_state.bundle_pull_factor > 0.01 {
        specs.push((
            ViewportHudAction::ResetBundlePull,
            format!("抽芯 {:.0}% ×", vp_state.bundle_pull_factor * 100.0),
            "点击一键复位管束抽芯",
            Color32::from_rgba_unmultiplied(239, 246, 255, 238),
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(29, 78, 216),
        ));
    }

    // 5. 壳体半透明透视提示
    if vp_state.display_mode == pv_viewport::DisplayMode::XrayShell {
        specs.push((
            ViewportHudAction::ExitXray,
            "壳体透视 ×".to_string(),
            "点击恢复实体边线着色模式",
            Color32::from_rgba_unmultiplied(238, 242, 255, 238),
            Color32::from_rgb(129, 140, 248),
            Color32::from_rgb(67, 56, 202),
        ));
    }

    // 6. 测距模式提示
    if vp_state.measure_mode {
        specs.push((
            ViewportHudAction::ExitMeasure,
            "测距模式 ×".to_string(),
            "点击退出两点表面测距模式",
            Color32::from_rgba_unmultiplied(254, 242, 242, 240),
            Color32::from_rgb(248, 113, 113),
            Color32::from_rgb(185, 28, 28),
        ));
    }

    // 7. 存在隐藏构件时提示一键全显
    if scene.parts.iter().any(|p| !p.visual.visible) {
        specs.push((
            ViewportHudAction::ShowAllParts,
            "有隐藏件 · 全显".to_string(),
            "当前存在已隐藏或独显过滤的构件，点击一键恢复全部显示",
            Color32::from_rgba_unmultiplied(240, 253, 244, 238),
            Color32::from_rgb(74, 222, 128),
            Color32::from_rgb(21, 128, 61),
        ));
    }

    let mut chips = Vec::with_capacity(specs.len());
    let max_x = (vp_rect.right() - 136.0).max(vp_rect.left() + 120.0);
    let mut x = vp_rect.left() + 12.0;
    let mut y = start_y;
    let chip_h = 22.0_f32;
    let font = FontId::proportional(10.8);

    for (action, label, tooltip, fill, border, text_col) in specs {
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), text_col);
        let w = galley.size().x + 14.0;
        if x + w > max_x && x > vp_rect.left() + 14.0 {
            x = vp_rect.left() + 12.0;
            y += chip_h + 5.0;
        }
        let r = Rect::from_min_size(pos2(x, y), Vec2::new(w, chip_h));
        chips.push(DesignHudChip {
            action,
            rect: r,
            label,
            tooltip,
            fill,
            border,
            text_col,
        });
        x += w + 6.0;
    }
    chips
}

/// 绘制并响应设计模式左上角状态 HUD 胶囊点击
fn draw_and_handle_design_hud(
    ui: &mut Ui,
    painter: &egui::Painter,
    chips: &[DesignHudChip],
    vp_state: &mut ViewportState,
    events: &mut ViewportEvents,
) {
    let font = FontId::proportional(10.8);
    for chip in chips {
        let resp = ui
            .interact(
                chip.rect,
                ui.scope_id().with(("vp_hud_chip", chip.action)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(chip.tooltip);
        let fill = if resp.hovered() {
            theme::HOVER_FILL
        } else {
            chip.fill
        };
        painter.rect(
            chip.rect,
            CornerRadius::same(11),
            fill,
            Stroke::new(0.9, chip.border),
            egui::StrokeKind::Inside,
        );
        painter.text(
            chip.rect.center(),
            Align2::CENTER_CENTER,
            &chip.label,
            font.clone(),
            chip.text_col,
        );
        if resp.clicked() {
            match chip.action {
                ViewportHudAction::ToggleOrtho => {
                    vp_state.camera.orthographic = !vp_state.camera.orthographic;
                }
                ViewportHudAction::ClearClip => {
                    vp_state.reset_all_clips();
                }
                ViewportHudAction::ResetExplode => {
                    vp_state.explode_factor = 0.0;
                }
                ViewportHudAction::ResetBundlePull => {
                    vp_state.bundle_pull_factor = 0.0;
                }
                ViewportHudAction::ExitXray => {
                    vp_state.display_mode = pv_viewport::DisplayMode::ShadedWithEdges;
                }
                ViewportHudAction::ExitMeasure => {
                    vp_state.measure_mode = false;
                    vp_state.pending_measure_start = None;
                }
                ViewportHudAction::ShowAllParts => {
                    events.show_all_clicked = true;
                }
            }
        }
    }
}

/// ViewCube 顶部 ISO 轴测药丸按钮的精确屏幕命中框
#[inline]
fn view_cube_iso_pill_rect(cube_rect: Rect) -> Rect {
    Rect::from_center_size(
        pos2(cube_rect.center().x, cube_rect.top() - 1.0),
        Vec2::new(54.0, 16.0),
    )
}

/// 由 `ViewportState` 构造与 GPU 渲染管线同源的 CPU 拾取过滤器
fn build_pick_filter(vp_state: &ViewportState) -> PickFilter<'_> {
    let isolate_visible_nodes =
        if vp_state.isolate.active && vp_state.isolate.mode == IsolateMode::Hidden {
            Some(vp_state.isolate.targets.as_slice())
        } else {
            None
        };
    PickFilter {
        isolate_visible_nodes,
        show_fasteners_gaskets: vp_state.show_fasteners_gaskets,
        explode_factors_by_stage: [
            vp_state.effective_explode_for_stage(0),
            vp_state.effective_explode_for_stage(1),
            vp_state.effective_explode_for_stage(2),
            vp_state.effective_explode_for_stage(3),
            vp_state.effective_explode_for_stage(4),
        ],
        bundle_pull_factor: vp_state.effective_bundle_pull(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_geom::PhysicalProps;
    use pv_kernel::RenderPart;
    use pv_model::{MfgStage, PartVisual, ReviewNote};
    use pv_viewport::AssemblyAnimMode;

    fn make_unit_box_scene(node_id: NodeId) -> Arc<EvaluatedScene> {
        let mesh = pv_geom::CadMesh::default();
        let mut scene = EvaluatedScene::default();
        scene.parts.push(RenderPart {
            node_id,
            sub_part_key: None,
            name: "测试筒体".to_string(),
            type_label: "筒体".to_string(),
            spec: String::new(),
            is_shell: true,
            visual: PartVisual::default(),
            mfg_stage: MfgStage::NotStarted,
            explode_offset_mm: Vec3::ZERO,
            bundle_pull_offset_mm: Vec3::ZERO,
            mesh: mesh.into(),
            aabb: pv_geom::Aabb {
                min: [-100.0, -100.0, -100.0],
                max: [100.0, 100.0, 100.0],
            },
            props: PhysicalProps::default(),
            nozzle_label: None,
        });
        scene.total_aabb = pv_geom::Aabb {
            min: [-100.0, -100.0, -100.0],
            max: [100.0, 100.0, 100.0],
        };
        Arc::new(scene)
    }

    fn run_headless_click(
        vp_state: &mut ViewportState,
        scene: Arc<EvaluatedScene>,
        notes: &[ReviewNote],
        click_pos: Option<Pos2>,
    ) -> ViewportEvents {
        let ctx = egui::Context::default();
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let mut run_frame = |events: Vec<egui::Event>| -> ViewportEvents {
            let mut out = ViewportEvents::default();
            let input = egui::RawInput {
                screen_rect,
                events,
                ..Default::default()
            };
            let mut full_output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    out = show_cad_viewport(
                        ui,
                        Arc::clone(&scene),
                        vp_state,
                        WorkMode::Design,
                        None,
                        (0, 0),
                        notes,
                    );
                });
            });
            full_output.textures_delta.clear();
            out
        };

        // 第一帧预热控件布局与 HitTest 树，使后续帧交互坐标生效
        let warmup = run_frame(Vec::new());
        let Some(pos) = click_pos else {
            return warmup;
        };
        let _ = run_frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        run_frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ])
    }

    #[test]
    fn test_iso_pill_rect_is_above_cube_and_non_empty() {
        let cube_rect = Rect::from_min_size(pos2(680.0, 32.0), Vec2::new(84.0, 84.0));
        let pill = view_cube_iso_pill_rect(cube_rect);
        assert!(pill.width() >= 50.0 && pill.height() >= 14.0);
        // 药丸顶部突出 cube_rect.expand(4.0) 之外，必须由独立命中区覆盖
        assert!(pill.top() < cube_rect.expand(4.0).top());
    }

    #[test]
    fn test_build_pick_filter_respects_isolate_hidden_and_fasteners() {
        let mut vp = ViewportState::default();
        vp.isolate.active = true;
        vp.isolate.mode = IsolateMode::Hidden;
        vp.isolate.targets = vec![42, 99];
        vp.show_fasteners_gaskets = false;

        let filter = build_pick_filter(&vp);
        assert_eq!(filter.isolate_visible_nodes, Some([42_u64, 99].as_slice()));
        assert!(!filter.show_fasteners_gaskets);
    }

    #[test]
    fn test_build_pick_filter_ghost_isolate_keeps_all_pickable() {
        let mut vp = ViewportState::default();
        vp.isolate.active = true;
        vp.isolate.mode = IsolateMode::GhostTransparent;
        vp.isolate.targets = vec![42];

        let filter = build_pick_filter(&vp);
        assert_eq!(filter.isolate_visible_nodes, None);
    }

    #[test]
    fn test_build_pick_filter_staged_assembly_explode_and_bundle_pull() {
        let mut vp = ViewportState::default();
        vp.assembly_anim.mode = AssemblyAnimMode::StagedAssembly;
        vp.assembly_anim.progress = 0.5;
        vp.bundle_pull_factor = 0.25;

        let filter = build_pick_filter(&vp);
        assert_eq!(
            filter.explode_factors_by_stage[0],
            vp.effective_explode_for_stage(0)
        );
        assert_eq!(
            filter.explode_factors_by_stage[4],
            vp.effective_explode_for_stage(4)
        );
        assert!((filter.bundle_pull_factor - vp.effective_bundle_pull()).abs() < 1e-6);
    }

    #[test]
    fn test_headless_viewport_empty_click_sets_clear_selection() {
        let mut vp = ViewportState::default();
        let scene = Arc::new(EvaluatedScene::default());
        let events = run_headless_click(&mut vp, scene, &[], Some(pos2(200.0, 300.0)));
        assert!(events.clear_selection, "空白区域单击应触发清空选中");
        assert_eq!(events.picked_node, None);
    }

    #[test]
    fn test_headless_viewport_iso_pill_click_does_not_clear_selection() {
        let mut vp = ViewportState::default();
        let scene = Arc::new(EvaluatedScene::default());
        // 在 CentralPanel 默认 8px margin 下，rect=[8..792, 8..592]
        // view_cube_rect=(w=96,h=96, right=792-18=774, top=8+24=32) => x=678..774, y=32..128
        // iso_pill_rect 位于 [x=698..766, y=10..26]，其中 y=14 完全在 cube_rect.expand(4) (top=28) 之上
        let iso_top_pos = pos2(732.0, 14.0);
        let events = run_headless_click(&mut vp, scene, &[], Some(iso_top_pos));
        assert_eq!(
            events.view_cube_clicked,
            Some(StandardView::Isometric),
            "点击 ISO 药丸顶部突出区应真实触发等轴测视角切换"
        );
        assert!(
            !events.clear_selection,
            "点击 ISO 轴测药丸顶部越界区不得穿透触发 clear_selection"
        );
    }

    #[test]
    fn test_headless_viewport_home_button_does_not_clear_selection() {
        let mut vp = ViewportState::default();
        let scene = Arc::new(EvaluatedScene::default());
        // home_rect 中心大约在 cube_rect.left() - 12 = 682 - 12 = 670, top + 12 = 44
        let home_pos = pos2(670.0, 44.0);
        let events = run_headless_click(&mut vp, scene, &[], Some(home_pos));
        assert!(
            !events.clear_selection,
            "点击 ViewCube 主页按钮不得穿透触发 clear_selection"
        );
    }

    #[test]
    fn test_headless_viewport_note_pin_click_clears_clear_selection_flag() {
        let mut vp = ViewportState {
            show_review_notes: true,
            ..Default::default()
        };
        vp.camera.target = Vec3::ZERO;
        let scene = make_unit_box_scene(777);
        let note = ReviewNote {
            id: 1,
            author: "校核".to_string(),
            content: "检查焊缝".to_string(),
            target_node: Some(777),
            resolved: false,
        };
        // 先跑一帧让布局稳定
        let _ = run_headless_click(
            &mut vp,
            Arc::clone(&scene),
            std::slice::from_ref(&note),
            None,
        );
        // target=(0,0,0) 投影在画面中心 (400, 300)，pin_rect 以 pos2(sx, sy - 22.0) 为中心
        let pin_pos = pos2(400.0, 278.0);
        let events = run_headless_click(&mut vp, Arc::clone(&scene), &[note], Some(pin_pos));
        assert_eq!(events.picked_node, Some(777), "点击批注图钉应选中目标节点");
        assert!(
            !events.clear_selection,
            "点击批注图钉时必须强制置 clear_selection = false"
        );

        // 全局无绑定节点（target_node == None）图钉点击同样不得误触发 clear_selection
        let global_note = ReviewNote {
            id: 2,
            author: "工艺".to_string(),
            content: "整机核对".to_string(),
            target_node: None,
            resolved: false,
        };
        let events_global = run_headless_click(&mut vp, scene, &[global_note], Some(pin_pos));
        assert_eq!(events_global.picked_node, None);
        assert!(
            !events_global.clear_selection,
            "点击无目标节点批注图钉也不得穿透触发 clear_selection"
        );
    }

    #[test]
    fn test_headless_viewport_hud_chips_layout_without_overlap() {
        let ctx = egui::Context::default();
        let mut vp = ViewportState::default();
        vp.camera.orthographic = true;
        vp.explode_factor = 0.5;
        vp.bundle_pull_factor = 0.4;
        let scene = make_unit_box_scene(1);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let mut full_output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let vp_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
                let segs = vec![
                    ViewportBreadcrumbSegment {
                        label: "固定管板换热器".to_string(),
                        node_id: None,
                    },
                    ViewportBreadcrumbSegment {
                        label: "立式装配点1".to_string(),
                        node_id: Some(1),
                    },
                    ViewportBreadcrumbSegment {
                        label: "筒体1".to_string(),
                        node_id: Some(2),
                    },
                ];
                let (crumbs, next_y) = layout_design_breadcrumbs(ui.painter(), vp_rect, &segs);
                let chips = layout_design_hud_chips(ui.painter(), vp_rect, &scene, &vp, next_y);
                assert!(
                    chips.len() >= 3,
                    "开启正交/爆炸/抽芯时应排布至少 3 个 HUD 胶囊"
                );
                for crumb in &crumbs {
                    for chip in &chips {
                        assert!(
                            !crumb.rect.intersects(chip.rect),
                            "左上角面包屑与 HUD 胶囊不得重叠: {:?} vs {:?}",
                            crumb.rect,
                            chip.rect
                        );
                    }
                }
                for pair in chips.windows(2) {
                    assert!(
                        !pair[0].rect.intersects(pair[1].rect),
                        "相邻 HUD 胶囊不得重叠: {:?} vs {:?}",
                        pair[0].rect,
                        pair[1].rect
                    );
                }
            });
        });
        full_output.textures_delta.clear();
    }

    #[test]
    fn test_headless_viewport_breadcrumb_click_selects_node_without_clear() {
        let ctx = egui::Context::default();
        let mut vp = ViewportState::default();
        vp.camera.target = Vec3::ZERO;
        let scene = make_unit_box_scene(10);
        set_viewport_breadcrumbs(
            &ctx,
            vec![
                ViewportBreadcrumbSegment {
                    label: "设备1".to_string(),
                    node_id: None,
                },
                ViewportBreadcrumbSegment {
                    label: "装配点1".to_string(),
                    node_id: Some(42),
                },
                ViewportBreadcrumbSegment {
                    label: "筒体1".to_string(),
                    node_id: Some(88),
                },
            ],
        );
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let mut target_pos = Pos2::ZERO;
        // 预热帧计算第二个面包屑中心坐标
        let mut out1 = ctx.run_ui(
            egui::RawInput {
                screen_rect,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let vp_rect = ui.available_rect_before_wrap();
                    let segs = vec![
                        ViewportBreadcrumbSegment {
                            label: "设备1".to_string(),
                            node_id: None,
                        },
                        ViewportBreadcrumbSegment {
                            label: "装配点1".to_string(),
                            node_id: Some(42),
                        },
                        ViewportBreadcrumbSegment {
                            label: "筒体1".to_string(),
                            node_id: Some(88),
                        },
                    ];
                    let (crumbs, _) = layout_design_breadcrumbs(ui.painter(), vp_rect, &segs);
                    target_pos = crumbs[1].rect.center();
                    let _ = show_cad_viewport(
                        ui,
                        Arc::clone(&scene),
                        &mut vp,
                        WorkMode::Design,
                        Some(88),
                        (0, 0),
                        &[],
                    );
                });
            },
        );
        out1.textures_delta.clear();

        let mut click_events = ViewportEvents::default();
        for pressed in [true, false] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect,
                    events: vec![
                        egui::Event::PointerMoved(target_pos),
                        egui::Event::PointerButton {
                            pos: target_pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        click_events = show_cad_viewport(
                            ui,
                            Arc::clone(&scene),
                            &mut vp,
                            WorkMode::Design,
                            Some(88),
                            (0, 0),
                            &[],
                        );
                    });
                },
            );
            out.textures_delta.clear();
        }
        assert_eq!(
            click_events.picked_node,
            Some(42),
            "点击面包屑「装配点1」应触发切选对应节点 ID=42"
        );
        assert!(
            !click_events.clear_selection,
            "点击面包屑不得穿透触发 clear_selection"
        );
    }
}
