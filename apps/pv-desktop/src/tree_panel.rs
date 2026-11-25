//! 左侧元件树面板（1:1 复刻 GHPV V2.1 `+ 加装配点` / 按名称搜索 / 多级装配树 / 右键菜单）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStage, NodeId,
    Orientation, WorkMode,
};
use pv_ui_kit::icons::{CadIcon, paint_icon};
use pv_ui_kit::theme;

/// 高惠 PV 风格 4 级细粒度子零件展开清单（不改变模型节点结构，双击任意子件直达父级参数弹窗）
fn attachment_sub_parts(att: &Attachment) -> Vec<(&'static str, String)> {
    match &att.kind {
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } => {
            let mut out = Vec::with_capacity(6);
            let pipe_lbl = if *is_manhole { "人孔筒节" } else { "接管" };
            let mut pipe_desc = format!("Φ{dn_mm:.0}×{wall_thickness_mm:.1} H={projection_mm:.0} {}", att.material);
            if flange_spec.internal_projection_mm > 1.0 {
                pipe_desc.push_str(&format!(" L2={:.0}", flange_spec.internal_projection_mm));
            }
            out.push((pipe_lbl, pipe_desc));
            if *pn_mpa > 0.0 || flange_spec.is_class_series() {
                let p_str = flange_spec.pressure_display(*pn_mpa);
                let fmat = flange_spec.effective_flange_material(&att.material);
                out.push((
                    "管法兰",
                    format!("{} {p_str} {} {fmat}", flange_spec.short_standard_label(), flange_spec.facing),
                ));
                out.push(("垫片", format!("DN{dn_mm:.0} {} 密封垫", flange_spec.facing)));
                let std_enum = if flange_spec.standard.contains("20623A") {
                    pv_standards::FlangeStandard::Hgt20623A_2009
                } else if flange_spec.standard.contains("20623B") {
                    pv_standards::FlangeStandard::Hgt20623B_2009
                } else if flange_spec.standard.contains("20615") {
                    pv_standards::FlangeStandard::Hgt20615_2009
                } else {
                    pv_standards::FlangeStandard::Hgt20592_2009
                };
                let ft_enum = if flange_spec.flange_type.contains("SO") {
                    pv_standards::FlangeType::SlipOn
                } else if flange_spec.flange_type.contains("PL") {
                    pv_standards::FlangeType::PlateWeld
                } else if flange_spec.flange_type.contains("LWN") {
                    pv_standards::FlangeType::LongWeldNeck
                } else {
                    pv_standards::FlangeType::WeldNeck
                };
                let bolt_info = pv_standards::StandardsCatalog::find_flange(
                    std_enum,
                    ft_enum,
                    flange_spec.class_rating.map(f64::from).unwrap_or(*pn_mpa * 10.0),
                    dn_mm.round(),
                )
                .map(|f| format!("×{} {} ({p_str})", f.bolt_count, f.bolt_spec))
                .unwrap_or_else(|| format!("{p_str} 配对紧固件"));
                out.push(("螺柱/螺母组", bolt_info));
            }
            if flange_spec.has_blind_flange || *is_manhole {
                let p_str = flange_spec.pressure_display(*pn_mpa);
                let fmat = flange_spec.effective_flange_material(&att.material);
                out.push(("法兰盖(BL)", format!("DN{dn_mm:.0} {p_str} {fmat}")));
            }
            if *has_repad {
                let rmat = flange_spec.effective_repad_material(&att.material);
                out.push(("补强圈", format!("NB/T 11025 DN{dn_mm:.0} {rmat}")));
            }
            if flange_spec.has_elbow {
                out.push(("90°弯头", format!("GB/T 12459 DN{dn_mm:.0}×{wall_thickness_mm:.1} {}", att.material)));
            }
            out
        }
        AttachmentKind::Saddle {
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            ..
        } => vec![
            ("垫板", format!("有效包角>{:.0}° 鞍座垫板", wrap_angle_deg + 12.0)),
            ("腹板", format!("中心高 H={center_height_mm:.0} mm")),
            ("筋板", format!("×4~6 加强筋板 (包角 {wrap_angle_deg:.0}°)")),
            ("底板", format!("宽 {width_mm:.0} mm {}", att.material)),
        ],
        AttachmentKind::SupportLeg {
            count,
            leg_height_mm,
            section_size_mm,
            has_repad,
            ..
        } => {
            let mut out = vec![
                ("型钢腿柱", format!("×{count} H={leg_height_mm:.0} 规格{section_size_mm:.0} {}", att.material)),
                ("底板/盖板", format!("×{count} 地脚连接底板")),
            ];
            if *has_repad {
                out.push(("垫板", format!("×{count} 壳体补强垫板")));
            }
            out
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            has_repad,
            ..
        } => {
            let mut out = vec![
                ("支座本体", format!("×{count} H={support_height_mm:.0} 底板宽{base_width_mm:.0}")),
                ("筋板/底板", format!("×{count} {}", att.material)),
            ];
            if *has_repad {
                out.push(("垫板", format!("×{count} 壳体补强垫板")));
            }
            out
        }
        AttachmentKind::SupportLug { count, slotted_hole, .. } => vec![
            ("耳座本体", format!("×{count} {}", att.material)),
            ("底板/地脚孔", if *slotted_hole { "长圆孔防热胀".to_string() } else { "标准圆孔".to_string() }),
        ],
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            baffle_count,
            tie_rod_count,
            ..
        } => {
            let wt = pv_model::effective_tube_wall_thickness_mm(
                *tube_od_mm,
                *tube_wall_thickness_mm,
            );
            vec![
                (
                    "换热管组",
                    format!(
                        "Φ{tube_od_mm:.1}×{wt:.1} 管距{pitch_mm:.0} L={length_mm:.0} {}",
                        att.material
                    ),
                ),
                ("折流板组", format!("×{baffle_count} 块弓形折流板")),
                ("拉杆/定距管", format!("×{tie_rod_count} 组拉杆+定距管+螺母")),
            ]
        }
        AttachmentKind::Platform {
            width_mm,
            sweep_angle_deg,
            guardrail_height_mm,
            is_horizontal_vessel,
            ..
        } => {
            let bracket_count = ((sweep_angle_deg / 35.0).ceil() as u32).clamp(2, 16);
            let bracket_code = if *width_mm >= 1200.0 { "CTJ-15-1b" } else { "XTJ-10-2b" };
            vec![
                (
                    "平台格栅/花纹板",
                    format!(
                        "{} 宽 {width_mm:.0} mm",
                        if *is_horizontal_vessel { "卧式钢格栅" } else { "扇形格栅板" }
                    ),
                ),
                (
                    "托架组",
                    format!("×{bracket_count} 副 ({bracket_code} 托架梁+垫板+M16螺栓)"),
                ),
                ("扶手/护栏", format!("护栏高 {guardrail_height_mm:.0} mm + 踢脚板")),
            ]
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            width_mm,
            has_safety_cage,
            ..
        } => {
            let climb_h = (end_elevation_mm - start_elevation_mm).abs().max(300.0);
            let rung_count = (climb_h / 300.0).ceil() as u32;
            let mut out = vec![
                ("梯梁/边梁", format!("×2 宽 {width_mm:.0} mm EL{start_elevation_mm:.0}~{end_elevation_mm:.0}")),
                ("踏棍组", format!("×{rung_count} 根 Φ20 踏棍 @300")),
            ];
            if *has_safety_cage {
                let hoop_count = ((climb_h - 2000.0).max(600.0) / 800.0).ceil() as u32 + 1;
                out.push(("安全护笼", format!("护笼箍×{hoop_count} + 竖杆×6 (HG/T 21543)")));
            }
            out.push(("固定支耳", format!("×{} 对壳体支撑耳", ((climb_h / 2000.0).ceil() as u32).max(2))));
            out
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            pn_mpa,
            is_magnetic,
            ..
        } => vec![
            ("上/下引出管", format!("×2 DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material)),
            ("液位计本体", format!("{} C={center_distance_mm:.0}mm", if *is_magnetic { "磁翻板" } else { "玻璃板" })),
        ],
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            set_pressure_mpa,
            ..
        } => vec![
            ("进口接管/法兰", format!("DN{dn_mm:.0} {}", att.material)),
            (device_kind.label(), format!("整定 Pset={set_pressure_mpa:.2} MPa")),
        ],
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            has_flame_arrestor,
            ..
        } => {
            let mut out = vec![("呼吸阀本体", format!("DN{dn_mm:.0} {}", att.material))];
            if *has_flame_arrestor {
                out.push(("波纹板阻火器", format!("DN{dn_mm:.0} 防爆阻火盘")));
            }
            out
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
        } => vec![
            ("赤道支柱钢管", format!("×{count} Φ{column_od_mm:.0} H={drop_height_mm:.0} {}", att.material)),
            ("底板/地脚螺栓", format!("×{count} 柱脚底板与锚栓")),
            ("柱间拉杆", format!("×{count} 交叉防风抗震拉杆")),
        ],
        AttachmentKind::PreWeldClip {
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuths_deg,
        } => vec![
            ("预焊支耳/卡子", format!("×{count} {clip_width_mm:.0}×{clip_height_mm:.0} {}", att.material)),
            (
                "安装纬带",
                if azimuths_deg.is_empty() {
                    format!("纬度角 {latitude_deg:.1}° 周向均布")
                } else {
                    format!(
                        "纬度角 {latitude_deg:.1}° 方位 {}",
                        pv_model::format_azimuth_expression(azimuths_deg)
                    )
                },
            ),
        ],
        AttachmentKind::HelicalStrake {
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            ..
        } => vec![
            ("螺旋破风板条", format!("{starts}头 宽{width_mm:.0}×厚{thickness_mm:.0} {}", att.material)),
            ("覆罩与螺距", format!("覆罩高 H={height_mm:.0} / 螺距 P={pitch_mm:.0}")),
        ],
        AttachmentKind::Handhole {
            dn_mm,
            pn_mpa,
            is_quick_open,
            ..
        } => vec![
            ("手孔筒节", format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material)),
            ("手孔盖/紧固件", if *is_quick_open { "回转盖快开".to_string() } else { "标准法兰盖".to_string() }),
        ],
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            pn_mpa,
            ..
        } => vec![
            ("视镜法兰/接管", format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material)),
            ("视镜玻璃组件", format!("{} 视窗", glass_kind.label())),
        ],
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            ..
        } => vec![
            (jacket_kind.label(), format!("覆盖长 L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}")),
        ],
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            ..
        } => vec![
            ("驱动电机/机架", format!("{motor_power_kw:.1} kW 顶置驱动")),
            ("搅拌轴", format!("Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} {}", att.material)),
            ("搅拌桨叶", format!("Φ{impeller_diameter_mm:.0} ×{impeller_stages} 层")),
        ],
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            pn_mpa,
            has_siphon_or_elbow,
            ..
        } => {
            let mut out = vec![("接管/法兰", format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material))];
            if *has_siphon_or_elbow {
                out.push(("90°弯头/虹吸管", format!("DN{dn_mm:.0} 引出管")));
            }
            out
        }
        AttachmentKind::InsulationSupportRing {
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
            ..
        } => vec![
            ("保温支承圈组", format!("×{ring_count} 圈 间距{ring_spacing_mm:.0}mm")),
            ("环板截面", format!("{ring_width_mm:.0}×{ring_thickness_mm:.0} mm {}", att.material)),
        ],
        AttachmentKind::StiffeningRing {
            height_mm,
            thickness_mm,
            section,
            ..
        } => {
            let spec = if !section.section_model.is_empty() {
                section.section_model.clone()
            } else {
                format!("{} {height_mm:.0}×{thickness_mm:.0}", section.profile_kind)
            };
            vec![("加强圈截面", format!("{spec} {}", att.material))]
        }
        AttachmentKind::NameplateAndGround {
            insulation_thickness_mm,
            has_ground_lug,
            ..
        } => {
            let mut out = vec![("设备铭牌座", format!("210×140 外伸{:.0}mm", *insulation_thickness_mm + 45.0))];
            if *has_ground_lug {
                out.push(("静电接地极", "M10 成套接地端子".to_string()));
            }
            out
        }
        _ => Vec::new(),
    }
}

/// 对标 GHPV 真实模型树：主构件子零件展开清单（裙座螺栓座/检查孔/引出管/排气管、设备法兰螺柱、管板孔群等）
fn main_component_sub_parts(mc: &MainComponent) -> Vec<(&'static str, String)> {
    match &mc.kind {
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            base_ring_od_mm,
            anchor_bolt_count,
            anchor_bolt_size,
            anchor_bolt_circle_mm,
            ..
        } => {
            let mut out = vec![
                ("裙座筒体", format!("Φ{top_diameter_mm:.0}/{bottom_diameter_mm:.0}×{thickness_mm:.0} H={height_mm:.0} {}", mc.material)),
            ];
            if *base_ring_od_mm > 1.0 || *anchor_bolt_count > 0 {
                out.push((
                    "螺栓座（基础环/筋板/盖板）",
                    format!("Do={base_ring_od_mm:.0} {anchor_bolt_count}-{anchor_bolt_size} BCD={anchor_bolt_circle_mm:.0}"),
                ));
            }
            out
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
        } => vec![
            ("法兰本体", format!("Di={inner_diameter_mm:.0} Do={outer_diameter_mm:.0} H={height_mm:.0} PN{pn_mpa:.1} {facing} ({})", if *flipped { "反向" } else { "正向" })),
            ("螺柱/螺母组", format!("×{bolt_count} 套配对紧固件")),
        ],
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => vec![
            ("管板锻件本体", format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} {}", mc.material)),
            ("换热管孔阵列", format!("{hole_count} 孔 Φ{tube_od_mm:.0} @ P={tube_pitch_mm:.0}")),
        ],
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => vec![
            ("中幅板", format!("Φ{diameter_mm:.0}×{plate_thickness_mm:.0} {}", mc.material)),
            ("边缘弓形板", format!("δ={annular_ring_thickness_mm:.0}mm 环形边缘板")),
        ],
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => vec![
            ("罐顶板组", format!("Φ{diameter_mm:.0}×{thickness_mm:.0} 拱/锥高{rise_height_mm:.0} {}", mc.material)),
        ],
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => vec![
            ("球壳瓜瓣分带", format!("Di={inner_diameter_mm:.0}×{thickness_mm:.0} 共{petal_bands}带 {}", mc.material)),
        ],
        _ => Vec::new(),
    }
}

/// 绘制左侧元件树面板
pub fn show_tree_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let prev_item_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    // 面板标题栏（固定 28px 高度，与中央文档页签栏和右侧属性标题栏平齐）
    let hdr_frame = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(28.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("元件树")
                        .size(12.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                let node_cnt = app.engine.current().map(|t| t.doc.total_node_count());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").size(13.0).color(theme::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("收起元件树")
                        .clicked()
                    {
                        app.show_tree_panel = false;
                    }
                    if small_svg_btn(ui, CadIcon::TreeCollapseAll, "全部收起元件树").clicked() {
                        app.tree_expand_override = Some(false);
                    }
                    if small_svg_btn(ui, CadIcon::TreeExpandAll, "全部展开元件树").clicked() {
                        app.tree_expand_override = Some(true);
                    }
                    if let Some(cnt) = node_cnt {
                        ui.label(
                            RichText::new(format!("{cnt} 项"))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });
            });
        });
    ui.painter().line_segment(
        [hdr_frame.response.rect.left_bottom(), hdr_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // `+ 加装配点` 原版白底圆角按钮 + 独占整行的搜索框（消除裁切）
    let action_frame = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical(|ui| {
                let btn_w = ui.available_width();
                let (add_rect, add_resp) =
                    ui.allocate_exact_size(egui::vec2(btn_w, 26.0), egui::Sense::click());
                if ui.is_rect_visible(add_rect) {
                    let bg = if add_resp.hovered() {
                        theme::HOVER_FILL
                    } else {
                        theme::SURFACE_WHITE
                    };
                    let stroke = Stroke::new(
                        1.0,
                        if add_resp.hovered() {
                            theme::HOVER_BORDER
                        } else {
                            theme::BORDER_LIGHT
                        },
                    );
                    ui.painter().rect(
                        add_rect,
                        CornerRadius::same(4),
                        bg,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    let icon_sz = 15.0;
                    let text_galley = ui.painter().layout_no_wrap(
                        "加装配点".to_string(),
                        egui::FontId::proportional(12.0),
                        theme::TEXT_PRIMARY,
                    );
                    let total_w = icon_sz + 6.0 + text_galley.size().x;
                    let start_x = add_rect.center().x - total_w * 0.5;
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(start_x + icon_sz * 0.5, add_rect.center().y),
                        egui::vec2(icon_sz, icon_sz),
                    );
                    paint_icon(ui.painter(), icon_rect, CadIcon::AddAssembly, false);
                    ui.painter().galley(
                        egui::pos2(
                            start_x + icon_sz + 6.0,
                            add_rect.center().y - text_galley.size().y * 0.5,
                        ),
                        text_galley,
                        theme::TEXT_PRIMARY,
                    );
                }
                if add_resp.clicked() {
                    let count = app
                        .engine
                        .current()
                        .map(|t| t.doc.assemblies.len())
                        .unwrap_or(0);
                    app.engine.dispatch(EngineCommand::AddAssemblyPoint {
                        origin_mm: [0.0, (count as f64) * 2600.0, 0.0],
                        orientation: Orientation::Horizontal,
                    });
                }

                ui.add_space(5.0);
                let has_hidden = app
                    .engine
                    .current()
                    .is_some_and(|t| t.doc.has_any_hidden());
                ui.horizontal(|ui| {
                    let clear_w = if app.tree_search.is_empty() { 0.0 } else { 22.0 };
                    let show_all_w = if has_hidden { 44.0 } else { 0.0 };
                    ui.add(
                        egui::TextEdit::singleline(&mut app.tree_search)
                            .hint_text("按名称/规格/材料搜索...")
                            .desired_width((ui.available_width() - clear_w - show_all_w).max(90.0)),
                    );
                    if !app.tree_search.is_empty() && ui.small_button("×").clicked() {
                        app.tree_search.clear();
                    }
                    if has_hidden
                        && ui
                            .small_button("全显")
                            .on_hover_text("恢复全部构件及子零件显示")
                            .clicked()
                    {
                        app.engine.dispatch(EngineCommand::ShowAllParts);
                    }
                });
            });
        });
    ui.painter().line_segment(
        [action_frame.response.rect.left_bottom(), action_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 树状滚动区
    let mut pending_cmds: Vec<EngineCommand> = Vec::new();
    let mut pending_select: Option<NodeId> = None;
    let mut open_edit_node: Option<NodeId> = None;
    let mut open_insert_before: Option<(usize, usize, f64)> = None;
    let mut open_attach_dialog: Option<(NodeId, crate::dialogs::ActiveDialog)> = None;
    let mut open_ap_editor: Option<usize> = None;
    let mut copy_visual_node: Option<NodeId> = None;
    let mut paste_visual_node: Option<NodeId> = None;

    let query = app.tree_search.trim().to_lowercase();
    let copied_available = app.engine.copied_visual.is_some();
    let expand_override = app.tree_expand_override.take();

    ScrollArea::vertical()
        .id_salt("ghpv_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let _ = prev_item_y;
            let Some(tab) = app.engine.current() else {
                return;
            };
            let selected = tab.selected_node;
            let work_mode = tab.doc.work_mode;

            // 根节点：HuyangPV Document（使用 SVG 矢量徽章替代脆弱符号字符）
            let mut root_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.make_persistent_id("ghpv_tree_root"),
                true,
            );
            if let Some(open) = expand_override {
                root_state.set_open(open);
            }
            root_state
                .show_header(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (ir, _) =
                            ui.allocate_exact_size(egui::vec2(15.0, 15.0), egui::Sense::hover());
                        paint_icon(ui.painter(), ir, CadIcon::TreeDoc, false);
                        ui.label(
                            RichText::new(format!("PVStudio Document ({})", tab.doc.meta.equipment_tag))
                                .size(12.0)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                    });
                })
                .body(|ui| {
                    for (ap_idx, ap) in tab.doc.assemblies.iter().enumerate() {
                        let ap_title = ap.display_title();
                        let mut ap_state =
                            egui::collapsing_header::CollapsingState::load_with_default_open(
                                ui.ctx(),
                                ui.make_persistent_id(("ap", ap.id)),
                                true,
                            );
                        if let Some(open) = expand_override {
                            ap_state.set_open(open);
                        }
                        let (_, ap_hdr, _) = ap_state
                            .show_header(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (ir, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(ui.painter(), ir, CadIcon::TreeAssembly, false);
                                    ui.label(
                                        RichText::new(ap_title)
                                            .size(12.0)
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                })
                                .response
                            })
                            .body(|ui| {
                        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
                            let mc_sub_parts = main_component_sub_parts(mc);
                            if !main_component_matches_query(mc, &mc_sub_parts, &query) {
                                continue;
                            }

                            let is_sel = selected == Some(mc.id);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let swatch = if work_mode == WorkMode::Workshop
                                    && mc.mfg.stage == MfgStage::Completed
                                {
                                    theme::WORKSHOP_GREEN
                                } else {
                                    Color32::from_rgb(mc.visual.r, mc.visual.g, mc.visual.b)
                                };
                                // 精简二合一色块显隐开关（实心=显示，空心边框=隐藏，去除冗余圆点噪声）
                                let (sw_r, sw_resp) =
                                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::click());
                                if mc.visual.visible {
                                    ui.painter().rect_filled(sw_r, 2.0, swatch);
                                } else {
                                    ui.painter().rect_stroke(
                                        sw_r,
                                        2.0,
                                        Stroke::new(1.2, theme::TEXT_MUTED),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if sw_resp.on_hover_text("点击切换显示/隐藏该构件").clicked() {
                                    let mut vis = mc.visual;
                                    vis.visible = !vis.visible;
                                    pending_cmds.push(EngineCommand::SetPartVisual {
                                        node_id: mc.id,
                                        visual: vis,
                                    });
                                }

                                let mc_rt = RichText::new(&mc.name).size(11.8).color(if is_sel {
                                    theme::ACCENT_DARK
                                } else if mc.visual.visible {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_MUTED
                                });
                                let resp = ui
                                    .selectable_label(
                                        is_sel,
                                        if is_sel { mc_rt.strong() } else { mc_rt },
                                    )
                                    .on_hover_text(format!("{} | {}", mc.kind.spec_description(), mc.material));
                                if resp.clicked() {
                                    pending_select = Some(mc.id);
                                }
                                if resp.double_clicked() {
                                    pending_select = Some(mc.id);
                                    open_edit_node = Some(mc.id);
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("独")
                                                .size(9.8)
                                                .color(theme::TEXT_MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("一键单独显示此主构件")
                                    .clicked()
                                {
                                    pending_select = Some(mc.id);
                                    pending_cmds.push(EngineCommand::IsolatePart {
                                        node_id: mc.id,
                                    });
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("编辑详细参数...").clicked() {
                                        pending_select = Some(mc.id);
                                        open_edit_node = Some(mc.id);
                                        ui.close();
                                    }
                                    let mc_di = mc.kind.end_diameter_mm().max(300.0);
                                    ui.menu_button("在此构件上添加附属件", |ui| {
                                        if ui.button("工艺接管...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_nozzle(false)));
                                            ui.close();
                                        }
                                        if ui.button("法兰人孔...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_nozzle(true)));
                                            ui.close();
                                        }
                                        if ui.button("批量管口表...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_batch_nozzles(mc_di)));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("卧式鞍座...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_saddle(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("A/C 型支腿...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_support_leg()));
                                            ui.close();
                                        }
                                        if ui.button("吊耳/轴耳...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_lifting_lug()));
                                            ui.close();
                                        }
                                        if ui.button("视镜...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_sight_glass(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("塔盘/填料...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_tower_internal(mc_di)));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("立式耳座...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_support_lug()));
                                            ui.close();
                                        }
                                        if ui.button("支承式支座...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_bracket_support()));
                                            ui.close();
                                        }
                                        if ui.button("外压加强圈...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_stiffening_ring()));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("快开手孔...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_handhole(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("磁翻板/玻璃板液位计...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_level_gauge(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("安全阀/爆破片...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_safety_relief(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("排净/放空口...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_drain_vent(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("整体夹套/外半管...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_external_jacket()));
                                            ui.close();
                                        }
                                        if ui.button("顶置搅拌器...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_agitator(mc_di)));
                                            ui.close();
                                        }
                                    });
                                    if ui.button("在此之前插入筒节...").clicked() {
                                        open_insert_before = Some((
                                            ap_idx,
                                            mc_idx,
                                            mc.kind.end_diameter_mm(),
                                        ));
                                        ui.close();
                                    }
                                    if mc_idx > 0 && ui.button("前移一位 (↑)").clicked() {
                                        pending_cmds.push(EngineCommand::MoveMainComponent {
                                            node_id: mc.id,
                                            move_up: true,
                                        });
                                        ui.close();
                                    }
                                    if mc_idx + 1 < ap.main_chain.len() && ui.button("后移一位 (↓)").clicked() {
                                        pending_cmds.push(EngineCommand::MoveMainComponent {
                                            node_id: mc.id,
                                            move_up: false,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("复制主构件").clicked() {
                                        pending_cmds.push(EngineCommand::DuplicateNode {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    if mc.kind.is_flippable_head() && ui.button("翻转封头朝向").clicked() {
                                        if matches!(mc.kind, MainComponentKind::EllipticalHead { .. }) {
                                            pending_cmds.push(EngineCommand::FlipEllipticalHead {
                                                node_id: mc.id,
                                            });
                                        } else if let Some(flipped_kind) = mc.kind.with_flipped_head() {
                                            pending_cmds.push(EngineCommand::UpdateMainComponent {
                                                node_id: mc.id,
                                                name: mc.name.clone(),
                                                material: mc.material.clone(),
                                                kind: flipped_kind,
                                            });
                                        }
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("隔离仅显示此构件").clicked() {
                                        pending_cmds.push(EngineCommand::IsolatePart {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("恢复全部显示").clicked() {
                                        pending_cmds.push(EngineCommand::ShowAllParts);
                                        ui.close();
                                    }
                                    if ui.button("复制外观颜色 (格式刷)").clicked() {
                                        copy_visual_node = Some(mc.id);
                                        ui.close();
                                    }
                                    if copied_available && ui.button("粘贴外观颜色").clicked() {
                                        paste_visual_node = Some(mc.id);
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("标记制造完工（变绿）").clicked() {
                                        pending_cmds.push(EngineCommand::SetMfgStage {
                                            node_id: mc.id,
                                            stage: MfgStage::Completed,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("删除该构件").clicked() {
                                        pending_cmds.push(EngineCommand::DeleteNode {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                });
                            });

                            // 高惠 PV 风格主构件内部构成子件展开（裙座螺栓座、设备法兰螺柱、管板孔群等）
                            if !mc_sub_parts.is_empty() {
                                let mut mc_sub_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                    ui.ctx(),
                                    ui.make_persistent_id(("mc_sub_fold", mc.id)),
                                    false,
                                );
                                if let Some(open) = expand_override {
                                    mc_sub_state.set_open(open);
                                }
                                mc_sub_state
                                    .show_header(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("构造子件 ({})", mc_sub_parts.len()))
                                                .size(10.6)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    })
                                    .body(|ui| {
                                        let all_keys: Vec<String> = mc_sub_parts
                                            .iter()
                                            .filter(|(k, _)| {
                                                tab.scene.parts.iter().any(|p| {
                                                    p.node_id == mc.id
                                                        && p.sub_part_key.as_deref() == Some(*k)
                                                })
                                            })
                                            .map(|(k, _)| (*k).to_string())
                                            .collect();
                                        for (sub_name, sub_spec) in &mc_sub_parts {
                                            let has_3d_subpart = all_keys.iter().any(|k| k == sub_name);
                                            let sub_vis = mc.visual.visible
                                                && (!has_3d_subpart
                                                    || tab.doc.is_subpart_visible(mc.id, sub_name));
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if has_3d_subpart {
                                                    let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                        egui::vec2(8.0, 8.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if sub_vis {
                                                        ui.painter().circle_filled(
                                                            sw_r.center(),
                                                            3.2,
                                                            theme::ACCENT_BLUE,
                                                        );
                                                    } else {
                                                        ui.painter().circle_stroke(
                                                            sw_r.center(),
                                                            3.0,
                                                            Stroke::new(1.0, theme::TEXT_MUTED),
                                                        );
                                                    }
                                                    if sw_resp
                                                        .on_hover_text("点击切换此子零件显示/隐藏")
                                                        .clicked()
                                                    {
                                                        pending_cmds.push(
                                                            EngineCommand::ToggleSubPartVisible {
                                                                node_id: mc.id,
                                                                sub_key: (*sub_name).to_string(),
                                                            },
                                                        );
                                                    }
                                                }
                                                let lbl_text = if has_3d_subpart {
                                                    format!("{sub_name}  {sub_spec}")
                                                } else {
                                                    format!("· {sub_name}  {sub_spec}")
                                                };
                                                let sresp = ui
                                                    .selectable_label(
                                                        false,
                                                        RichText::new(lbl_text)
                                                            .size(10.6)
                                                            .color(if sub_vis {
                                                                theme::TEXT_SECONDARY
                                                            } else {
                                                                theme::TEXT_MUTED
                                                            }),
                                                    )
                                                    .on_hover_text(if has_3d_subpart {
                                                        "左键选中 | 双击编辑 | 右键单独显示此子件"
                                                    } else {
                                                        "与父构件共用整体验算网格，请通过父构件开关显隐 | 双击编辑参数"
                                                    });
                                                if sresp.clicked() {
                                                    pending_select = Some(mc.id);
                                                }
                                                if sresp.double_clicked() {
                                                    pending_select = Some(mc.id);
                                                    open_edit_node = Some(mc.id);
                                                }
                                                if has_3d_subpart {
                                                    sresp.context_menu(|ui| {
                                                        if ui
                                                            .button(if sub_vis {
                                                                "隐藏此子零件"
                                                            } else {
                                                                "显示此子零件"
                                                            })
                                                            .clicked()
                                                        {
                                                            pending_cmds.push(
                                                                EngineCommand::ToggleSubPartVisible {
                                                                    node_id: mc.id,
                                                                    sub_key: (*sub_name).to_string(),
                                                                },
                                                            );
                                                            ui.close();
                                                        }
                                                        if ui.button("单独显示此子零件").clicked() {
                                                            pending_cmds.push(
                                                                EngineCommand::IsolateSubPart {
                                                                    node_id: mc.id,
                                                                    sub_key: (*sub_name).to_string(),
                                                                    all_sub_keys: all_keys.clone(),
                                                                },
                                                            );
                                                            ui.close();
                                                        }
                                                        if ui.button("恢复全部显示").clicked() {
                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                            ui.close();
                                                        }
                                                    });
                                                }
                                            });
                                        }
                                    });
                            }

                            // 挂载在此主构件下的附属件（支持折叠及高惠 PV 风格 4 级细粒度子零件展开）
                            if !mc.attachments.is_empty() {
                                let mut mc_att_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                    ui.ctx(),
                                    ui.make_persistent_id(("mc_att_fold", mc.id)),
                                    mc.attachments.len() <= 10 || !query.is_empty(),
                                );
                                if let Some(open) = expand_override {
                                    mc_att_state.set_open(open);
                                }
                                mc_att_state
                                    .show_header(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("附属件 ({})", mc.attachments.len()))
                                                .size(10.8)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    })
                                    .body(|ui| {
                                        for att in &mc.attachments {
                                            let sub_parts = attachment_sub_parts(att);
                                            let att_matches = query.is_empty()
                                                || att.name.to_lowercase().contains(&query)
                                                || att.material.to_lowercase().contains(&query)
                                                || att.kind.spec_description().to_lowercase().contains(&query)
                                                || sub_parts.iter().any(|(k, v)| {
                                                    k.to_lowercase().contains(&query)
                                                        || v.to_lowercase().contains(&query)
                                                });
                                            if !att_matches {
                                                continue;
                                            }
                                            let att_sel = selected == Some(att.id);
                                            let render_att_row = |ui: &mut Ui,
                                                                  pending_cmds: &mut Vec<EngineCommand>,
                                                                  pending_select: &mut Option<NodeId>,
                                                                  open_edit_node: &mut Option<NodeId>,
                                                                  copy_visual_node: &mut Option<NodeId>,
                                                                  paste_visual_node: &mut Option<NodeId>| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.0;
                                                    let swatch = if work_mode == WorkMode::Workshop
                                                        && att.mfg.stage == MfgStage::Completed
                                                    {
                                                        theme::WORKSHOP_GREEN
                                                    } else {
                                                        Color32::from_rgb(att.visual.r, att.visual.g, att.visual.b)
                                                    };
                                                    let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                        egui::vec2(9.0, 9.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if att.visual.visible {
                                                        ui.painter().circle_filled(sw_r.center(), 4.0, swatch);
                                                    } else {
                                                        ui.painter().circle_stroke(
                                                            sw_r.center(),
                                                            3.8,
                                                            Stroke::new(1.1, theme::TEXT_MUTED),
                                                        );
                                                    }
                                                    if sw_resp.on_hover_text("点击切换显示/隐藏该附属件").clicked() {
                                                        let mut vis = att.visual;
                                                        vis.visible = !vis.visible;
                                                        pending_cmds.push(EngineCommand::SetPartVisual {
                                                            node_id: att.id,
                                                            visual: vis,
                                                        });
                                                    }

                                                    let aresp = ui
                                                        .selectable_label(
                                                            att_sel,
                                                            RichText::new(&att.name).size(11.5).color(
                                                                if att.visual.visible {
                                                                    theme::TEXT_SECONDARY
                                                                } else {
                                                                    theme::TEXT_MUTED
                                                                },
                                                            ),
                                                        )
                                                        .on_hover_text(format!("{} | {}", att.kind.spec_description(), att.material));
                                                    if aresp.clicked() {
                                                        *pending_select = Some(att.id);
                                                    }
                                                    if aresp.double_clicked() {
                                                        *pending_select = Some(att.id);
                                                        *open_edit_node = Some(att.id);
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("独")
                                                                    .size(9.8)
                                                                    .color(theme::TEXT_MUTED),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .on_hover_text("一键单独显示此附属件")
                                                        .clicked()
                                                    {
                                                        *pending_select = Some(att.id);
                                                        pending_cmds.push(EngineCommand::IsolatePart {
                                                            node_id: att.id,
                                                        });
                                                    }
                                                    aresp.context_menu(|ui| {
                                                        if ui.button("编辑详细参数...").clicked() {
                                                            *pending_select = Some(att.id);
                                                            *open_edit_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        if ui.button("复制附属件").clicked() {
                                                            pending_cmds.push(EngineCommand::DuplicateNode {
                                                                node_id: att.id,
                                                            });
                                                            ui.close();
                                                        }
                                                        if ui.button("仅显示（隔离）").clicked() {
                                                            pending_cmds.push(EngineCommand::IsolatePart {
                                                                node_id: att.id,
                                                            });
                                                            ui.close();
                                                        }
                                                        if ui.button("恢复全部显示").clicked() {
                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                            ui.close();
                                                        }
                                                        if ui.button("复制外观颜色 (格式刷)").clicked() {
                                                            *copy_visual_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        if copied_available && ui.button("粘贴外观颜色").clicked() {
                                                            *paste_visual_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        ui.separator();
                                                        if ui.button("标记制造完工（变绿）").clicked() {
                                                            pending_cmds.push(EngineCommand::SetMfgStage {
                                                                node_id: att.id,
                                                                stage: MfgStage::Completed,
                                                            });
                                                            ui.close();
                                                        }
                                                        if ui.button("删除附属件").clicked() {
                                                            pending_cmds.push(EngineCommand::DeleteNode {
                                                                node_id: att.id,
                                                            });
                                                            ui.close();
                                                        }
                                                    });
                                                });
                                            };

                                            if sub_parts.is_empty() {
                                                render_att_row(ui, &mut pending_cmds, &mut pending_select, &mut open_edit_node, &mut copy_visual_node, &mut paste_visual_node);
                                            } else {
                                                let sub_hit = !query.is_empty()
                                                    && sub_parts.iter().any(|(k, v)| {
                                                        k.to_lowercase().contains(&query)
                                                            || v.to_lowercase().contains(&query)
                                                    });
                                                let mut sub_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                                    ui.ctx(),
                                                    ui.make_persistent_id(("att_sub", att.id)),
                                                    sub_hit,
                                                );
                                                if let Some(open) = expand_override {
                                                    sub_state.set_open(open);
                                                } else if sub_hit {
                                                    sub_state.set_open(true);
                                                }
                                                sub_state
                                                    .show_header(ui, |ui| {
                                                        render_att_row(ui, &mut pending_cmds, &mut pending_select, &mut open_edit_node, &mut copy_visual_node, &mut paste_visual_node);
                                                    })
                                                    .body(|ui| {
                                                        let all_keys: Vec<String> = sub_parts
                                                            .iter()
                                                            .filter(|(k, _)| {
                                                                tab.scene.parts.iter().any(|p| {
                                                                    p.node_id == att.id
                                                                        && p.sub_part_key.as_deref() == Some(*k)
                                                                })
                                                            })
                                                            .map(|(k, _)| (*k).to_string())
                                                            .collect();
                                                        for (sub_name, sub_spec) in &sub_parts {
                                                            let has_3d_subpart = all_keys.iter().any(|k| k == sub_name);
                                                            let sub_vis = att.visual.visible
                                                                && (!has_3d_subpart
                                                                    || tab.doc.is_subpart_visible(att.id, sub_name));
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                                if has_3d_subpart {
                                                                    let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                                        egui::vec2(8.0, 8.0),
                                                                        egui::Sense::click(),
                                                                    );
                                                                    if sub_vis {
                                                                        ui.painter().circle_filled(
                                                                            sw_r.center(),
                                                                            3.2,
                                                                            theme::ACCENT_BLUE,
                                                                        );
                                                                    } else {
                                                                        ui.painter().circle_stroke(
                                                                            sw_r.center(),
                                                                            3.0,
                                                                            Stroke::new(1.0, theme::TEXT_MUTED),
                                                                        );
                                                                    }
                                                                    if sw_resp
                                                                        .on_hover_text("点击切换此子零件显示/隐藏")
                                                                        .clicked()
                                                                    {
                                                                        pending_cmds.push(
                                                                            EngineCommand::ToggleSubPartVisible {
                                                                                node_id: att.id,
                                                                                sub_key: (*sub_name).to_string(),
                                                                            },
                                                                        );
                                                                    }
                                                                }
                                                                let lbl_text = if has_3d_subpart {
                                                                    format!("{sub_name}  {sub_spec}")
                                                                } else {
                                                                    format!("· {sub_name}  {sub_spec}")
                                                                };
                                                                let sresp = ui
                                                                    .selectable_label(
                                                                        false,
                                                                        RichText::new(lbl_text)
                                                                            .size(10.6)
                                                                            .color(if sub_vis {
                                                                                theme::TEXT_SECONDARY
                                                                            } else {
                                                                                theme::TEXT_MUTED
                                                                            }),
                                                                    )
                                                                    .on_hover_text(if has_3d_subpart {
                                                                        "左键选中 | 双击编辑 | 右键单独显示此子件"
                                                                    } else {
                                                                        "与父构件共用整体验算网格，请通过父构件开关显隐 | 双击编辑参数"
                                                                    });
                                                                if sresp.clicked() {
                                                                    pending_select = Some(att.id);
                                                                }
                                                                if sresp.double_clicked() {
                                                                    pending_select = Some(att.id);
                                                                    open_edit_node = Some(att.id);
                                                                }
                                                                if has_3d_subpart {
                                                                    sresp.context_menu(|ui| {
                                                                        if ui
                                                                            .button(if sub_vis {
                                                                                "隐藏此子零件"
                                                                            } else {
                                                                                "显示此子零件"
                                                                            })
                                                                            .clicked()
                                                                        {
                                                                            pending_cmds.push(
                                                                                EngineCommand::ToggleSubPartVisible {
                                                                                    node_id: att.id,
                                                                                    sub_key: (*sub_name).to_string(),
                                                                                },
                                                                            );
                                                                            ui.close();
                                                                        }
                                                                        if ui.button("单独显示此子零件").clicked() {
                                                                            pending_cmds.push(
                                                                                EngineCommand::IsolateSubPart {
                                                                                    node_id: att.id,
                                                                                    sub_key: (*sub_name).to_string(),
                                                                                    all_sub_keys: all_keys.clone(),
                                                                                },
                                                                            );
                                                                            ui.close();
                                                                        }
                                                                        if ui.button("恢复全部显示").clicked() {
                                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                                            ui.close();
                                                                        }
                                                                    });
                                                                }
                                                            });
                                                        }
                                                    });
                                            }
                                        }
                                    });
                            }
                        }

                        if ap.main_chain.is_empty() {
                            ui.label(
                                RichText::new("（空装配点，点上方主构件开始搭积木）")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    });
                    ap_hdr.response.context_menu(|ui| {
                        if ui.button("编辑装配点坐标/姿态...").clicked() {
                            open_ap_editor = Some(ap_idx);
                            ui.close();
                        }
                        if ui.button("一键切换立/卧姿态").clicked() {
                            pending_cmds.push(EngineCommand::ToggleOrientation {
                                assembly_index: ap_idx,
                            });
                            ui.close();
                        }
                        if ui.button("复制整条装配点（重叠式机组）").clicked() {
                            pending_cmds.push(EngineCommand::DuplicateAssemblyPoint {
                                assembly_index: ap_idx,
                                offset_mm: [0.0, 0.0, 2600.0],
                            });
                            ui.close();
                        }
                        if tab.doc.assemblies.len() > 1 && ui.button("删除装配点").clicked() {
                            pending_cmds.push(EngineCommand::DeleteAssemblyPoint {
                                assembly_index: ap_idx,
                            });
                            ui.close();
                        }
                    });
                }
            });
        });

    // 执行本帧收集的树操作命令
    if let Some(id) = pending_select
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(id);
    }
    if let Some(id) = copy_visual_node
        && let Some(vis) = app.engine.current().and_then(|t| t.doc.get_visual(id))
    {
        app.engine.copied_visual = Some(vis);
        app.engine.status_message = "已吸取选中构件颜色与透明度（外观格式刷）".to_string();
    }
    if let Some(id) = paste_visual_node
        && let Some(vis) = app.engine.copied_visual
    {
        pending_cmds.push(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    for cmd in pending_cmds {
        match cmd {
            EngineCommand::DeleteNode { node_id } => app.request_delete_node(node_id),
            EngineCommand::DeleteAssemblyPoint { assembly_index } => {
                app.request_delete_assembly(assembly_index);
            }
            other => app.engine.dispatch(other),
        }
    }
    if let Some((parent_id, dlg)) = open_attach_dialog {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(parent_id);
        }
        app.open_new_dialog(dlg);
    } else if let Some((ap_idx, ins_idx, di)) = open_insert_before {
        app.open_new_dialog(crate::dialogs::ActiveDialog::new_cylinder_insert_before(
            di, ap_idx, ins_idx,
        ));
    } else if let Some(ap_idx) = open_ap_editor {
        if let Some(ap) = app.engine.current().and_then(|t| t.doc.assemblies.get(ap_idx)) {
            app.active_dialog = Some(crate::dialogs::ActiveDialog::AssemblyPointEditor {
                assembly_index: ap_idx,
                name: ap.name.clone(),
                origin_mm: ap.origin_mm,
                is_vertical: matches!(ap.orientation, Orientation::Vertical),
                dup_offset_mm: [0.0, 0.0, 2600.0],
            });
        }
    } else if open_edit_node.is_some() {
        app.open_edit_dialog_for_selected();
    }
}

/// 在元件树标题栏渲染紧凑 20×20 SVG 图标按钮
fn small_svg_btn(ui: &mut Ui, icon: CadIcon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            theme::HOVER_FILL
        } else {
            Color32::TRANSPARENT
        };
        let border = if resp.hovered() {
            Stroke::new(1.0, theme::HOVER_BORDER)
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, CornerRadius::same(3), bg, border, egui::StrokeKind::Inside);
        paint_icon(ui.painter(), rect.shrink(2.5), icon, false);
    }
    resp.on_hover_text(tooltip)
}

/// 判断主构件节点在左侧元件树搜索过滤中是否应保留（含主构件子件与附属件 4 级细粒度子零件）
fn main_component_matches_query(
    mc: &MainComponent,
    mc_sub_parts: &[(&'static str, String)],
    query_lower: &str,
) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    mc.name.to_lowercase().contains(query_lower)
        || mc.material.to_lowercase().contains(query_lower)
        || mc.kind.spec_description().to_lowercase().contains(query_lower)
        || mc_sub_parts.iter().any(|(k, v)| {
            k.to_lowercase().contains(query_lower) || v.to_lowercase().contains(query_lower)
        })
        || mc.attachments.iter().any(|a| {
            a.name.to_lowercase().contains(query_lower)
                || a.material.to_lowercase().contains(query_lower)
                || a.kind.spec_description().to_lowercase().contains(query_lower)
                || attachment_sub_parts(a).iter().any(|(k, v)| {
                    k.to_lowercase().contains(query_lower) || v.to_lowercase().contains(query_lower)
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_search_matches_attachment_sub_parts() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let shell_with_att = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| {
                mc.attachments
                    .iter()
                    .any(|a| matches!(a.kind, AttachmentKind::Saddle { .. }))
            })
            .ok_or("preset 3E-128 should have a main component with saddles")?;
        let mc_subs = main_component_sub_parts(shell_with_att);

        assert!(
            main_component_matches_query(shell_with_att, &mc_subs, "垫板"),
            "搜索鞍座子零件「垫板」应命中父主构件"
        );
        assert!(
            main_component_matches_query(shell_with_att, &mc_subs, "腹板"),
            "搜索鞍座子零件「腹板」应命中父主构件"
        );
        assert!(
            !main_component_matches_query(shell_with_att, &mc_subs, "__不存在的关键字__"),
            "不相关关键字不应误命中"
        );
        Ok(())
    }
}
