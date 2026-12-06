//! 公共型式选择器 TypePickerPopup（左列真源选项 + 右参数化三视图示意图）
//!
//! 设计来源说明（仅注释）：左列表 + 右示意图（正视/俯视/剖视页签）的型式选择器
//! 范式参考「参考底模」，本实现选项集由 pv-standards 标准表真源驱动，示意图全部
//! 由参数实时绘制，严禁引用外部图形文件或拷贝外部几何。

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_standards::StandardsCatalog;
use pv_ui_kit::theme;

// 三视图绘制路由类型再导出（弹窗层统一从本模块取型式选择器 API）
use pv_ui_kit::diagrams::draw_type_picker_diagram;
pub use pv_ui_kit::diagrams::{TypeDiagramKind, TypeDiagramParams, TypePickerView};

/// 单个型式选项（id / 显示名 / 适用范围 / 示意绘制器路由）
#[derive(Debug, Clone, PartialEq)]
pub struct TypeOption {
    /// 选项 id（弹窗选中值语义与既有字段一致：A/BI/BII、TypeA/TypeB/WN、round/oblong）
    pub id: String,
    /// 显示名
    pub label: String,
    /// 适用范围说明（引用原表命中信息，可溯源）
    pub scope: String,
    /// 示意绘制器路由
    pub diagram: TypeDiagramKind,
}

/// 鞍座型式选项（NB/T 47065.1-2018 原表驱动）。
///
/// 按当前包角与 DN 查表过滤：型式未命中原表即不出现（A 型 DN1000~2000 等）；
/// scope 列出该型式在当前 DN 下命中的包角（120°/150°，由表查询结果归纳）。
#[must_use]
pub fn saddle_type_options(wrap_angle_deg: u32, dn_mm: u32) -> Vec<TypeOption> {
    let mut opts = Vec::new();
    for (id, series, label) in [
        ("A", "A", "A型（轻型，120° 带垫板）"),
        ("BI", "BI", "BI型（重型，120° 带垫板）"),
        ("BII", "BII", "BII型（重型，150° 带垫板）"),
    ] {
        let mut hit_angles: Vec<u32> = Vec::new();
        for ang in [120_u32, 150] {
            if StandardsCatalog::find_saddle(series, ang, dn_mm).is_some() {
                hit_angles.push(ang);
            }
        }
        if hit_angles.is_empty() {
            continue;
        }
        let scope = if hit_angles.contains(&wrap_angle_deg) {
            format!(
                "DN{dn_mm} 命中 {}（当前 {}°）",
                hit_angles
                    .iter()
                    .map(|a| format!("{a}°"))
                    .collect::<Vec<_>>()
                    .join("/"),
                wrap_angle_deg
            )
        } else {
            format!(
                "DN{dn_mm} 命中 {}（当前 {}° 未收录，切换将联动包角）",
                hit_angles
                    .iter()
                    .map(|a| format!("{a}°"))
                    .collect::<Vec<_>>()
                    .join("/"),
                wrap_angle_deg
            )
        };
        opts.push(TypeOption {
            id: id.to_string(),
            label: label.to_string(),
            scope,
            diagram: TypeDiagramKind::Saddle {
                series: series.to_string(),
            },
        });
    }
    opts
}

/// 设备法兰型式选项（NB/T 47021~47023-2012 原表驱动，未收录组合返回空集）
#[must_use]
pub fn vessel_flange_type_options(pn_bar: u32, dn_mm: u32) -> Vec<TypeOption> {
    let mut opts = Vec::new();
    for (id, ft, label) in [
        (
            "A",
            pv_standards::VesselFlangeType::TypeAFlatWeld,
            "甲型平焊法兰（NB/T 47021）",
        ),
        (
            "B",
            pv_standards::VesselFlangeType::TypeBFlatWeld,
            "乙型平焊法兰（NB/T 47022）",
        ),
        (
            "WN",
            pv_standards::VesselFlangeType::LongWeldNeck,
            "长颈对焊法兰（NB/T 47023）",
        ),
    ] {
        if let Some(rec) = StandardsCatalog::find_vessel_flange(ft, pn_bar, dn_mm) {
            opts.push(TypeOption {
                id: id.to_string(),
                label: label.to_string(),
                scope: format!(
                    "{} {} D={:.0} C={:.0}",
                    rec.standard,
                    rec.pn_label(),
                    rec.flange_od,
                    rec.thickness_c
                ),
                diagram: TypeDiagramKind::VesselFlange {
                    code: ft.as_code().to_string(),
                },
            });
        }
    }
    opts
}

/// 视镜型式选项（NB/T 47017-2011 / HG/T 21619~21620 原表驱动）
#[must_use]
pub fn sight_glass_type_options(dn_mm: u32, pn_bar: u32) -> Vec<TypeOption> {
    let mut opts = Vec::new();
    for (id, oblong, label) in [
        ("round", false, "圆形视镜（带颈/平焊）"),
        ("oblong", true, "长圆形视镜（HG/T 21619~21620）"),
    ] {
        if let Some(rec) = StandardsCatalog::find_sight_glass(oblong, dn_mm, pn_bar) {
            opts.push(TypeOption {
                id: id.to_string(),
                label: label.to_string(),
                scope: format!(
                    "{} DN{} PN{} — 外径/宽 {:.0}",
                    rec.standard, rec.dn_mm, rec.pn_bar, rec.outer_dia_or_width_mm
                ),
                diagram: TypeDiagramKind::SightGlass { oblong },
            });
        }
    }
    opts
}

/// 人孔标准系列型式选项（HG/T 21515~21599-2014 原表驱动）。
///
/// 遍历人孔真源表归集系列，仅展示当前 DN/PN 精确收录的系列。
#[must_use]
pub fn manhole_type_options(dn_mm: u32, pn_mpa: f64) -> Vec<TypeOption> {
    let mut opts = vec![TypeOption {
        id: String::new(),
        label: "选择人孔分册".to_string(),
        scope: format!("显示 DN{dn_mm} PN{pn_mpa:.1} 精确收录规格"),
        diagram: TypeDiagramKind::Manhole {
            series: String::new(),
        },
    }];
    let records: Vec<_> = StandardsCatalog::iter_manhole_handhole_records()
        .filter(|r| !r.is_handhole)
        .collect();
    let mut seen: Vec<&'static str> = Vec::new();
    for r in records.iter().copied() {
        if seen.contains(&r.series_code) {
            continue;
        }
        seen.push(r.series_code);
        let mut faces: Vec<&str> = Vec::new();
        for r2 in records.iter().copied().filter(|r2| {
            r2.series_code == r.series_code
                && r2.dn_mm == dn_mm
                && (r2.pn_mpa - pn_mpa).abs() <= 1e-6
        }) {
            if StandardsCatalog::find_manhole_handhole_exact(
                false,
                Some(r.series_code),
                Some(r2.facing),
                dn_mm,
                pn_mpa,
            )
            .is_none()
            {
                continue;
            }
            if !faces.contains(&r2.facing) {
                faces.push(r2.facing);
            }
        }
        let Some(hit) = faces.first().and_then(|face| {
            StandardsCatalog::find_manhole_handhole_exact(
                false,
                Some(r.series_code),
                Some(face),
                dn_mm,
                pn_mpa,
            )
        }) else {
            continue;
        };
        let face_txt = if faces.is_empty() {
            String::new()
        } else {
            format!("（{}）", faces.join("/"))
        };
        opts.push(TypeOption {
            id: r.series_code.to_string(),
            label: format!("{} {}", r.standard, r.kind_label),
            scope: format!("DN{dn_mm} 命中 {}{face_txt}", hit.dn_mm),
            diagram: TypeDiagramKind::Manhole {
                series: r.series_code.to_string(),
            },
        });
    }
    opts
}

/// 读取型式选择浮窗的视图切换状态（页签真源在 ctx，跨帧持久）
#[must_use]
pub fn type_picker_view_load(ctx: &egui::Context, key: egui::Id) -> TypePickerView {
    ctx.data_mut(|d| d.get_temp::<TypePickerView>(key))
        .unwrap_or(TypePickerView::Front)
}

/// 写入型式选择浮窗的视图切换状态
pub fn type_picker_view_save(ctx: &egui::Context, key: egui::Id, view: TypePickerView) {
    ctx.data_mut(|d| d.insert_temp(key, view));
}

/// 渲染型式选择浮窗本体（左列选项列表 + 右参数化三视图）。
///
/// `open_key` 为浮窗开合状态键；选中项变更时写回 `selected` 并返回 true（调用方
/// 据此触发骨架联动刷新等后续逻辑）。
pub fn type_picker_popup_ui(
    ui: &mut Ui,
    open_key: egui::Id,
    options: &[TypeOption],
    selected: &mut String,
    params: &TypeDiagramParams,
) -> bool {
    let mut changed = false;
    let mut keep_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(open_key))
        .unwrap_or(false);
    let mut close_after_pick = false;

    egui::Window::new(
        RichText::new("型式选择（标准真源驱动）")
            .size(12.0)
            .strong(),
    )
    .id(egui::Id::NULL.with(("pv_type_picker_win", open_key)))
    .open(&mut keep_open)
    .resizable(false)
    .collapsible(false)
    .default_width(430.0)
    .default_pos(ui.ctx().content_rect().center() - egui::vec2(215.0, 160.0))
    .show(ui.ctx(), |ui| {
        let view_key = open_key.with("view");
        let mut view = type_picker_view_load(ui.ctx(), view_key);
        // 顶部小页签：正视 / 俯视 / 剖视
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.label(
                RichText::new("视图:")
                    .size(10.5)
                    .color(theme::TEXT_SECONDARY),
            );
            for v in TypePickerView::ALL {
                if ui
                    .selectable_label(view == v, v.label())
                    .on_hover_text(format!("切换{}示意图", v.label()))
                    .clicked()
                {
                    view = v;
                    type_picker_view_save(ui.ctx(), view_key, view);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("示意图按当前参数实时绘制")
                        .size(9.5)
                        .color(theme::TEXT_MUTED),
                );
            });
        });
        ui.separator();

        let cur = options
            .iter()
            .find(|o| o.id == *selected)
            .map(|o| o.id.clone())
            .unwrap_or_default();
        let mut picked: Option<String> = None;
        ui.horizontal(|ui| {
            // 左列：选项列表（id + 显示名 + 适用范围）
            ui.vertical(|ui| {
                ui.set_width(176.0);
                egui::ScrollArea::vertical()
                    .id_salt(("pv_type_picker_list", open_key))
                    .max_height(238.0)
                    .show(ui, |ui| {
                        for o in options {
                            let sel = o.id == cur;
                            let fill = if sel {
                                Color32::from_rgb(232, 240, 254)
                            } else {
                                theme::SURFACE_WHITE
                            };
                            let resp = Frame::new()
                                .fill(fill)
                                .stroke(Stroke::new(
                                    if sel { 1.2 } else { 0.8 },
                                    if sel {
                                        theme::ACCENT_BLUE
                                    } else {
                                        theme::BORDER_LIGHT
                                    },
                                ))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(6, 4))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(RichText::new(&o.label).size(11.0).strong().color(
                                        if sel {
                                            theme::ACCENT_DARK
                                        } else {
                                            theme::TEXT_PRIMARY
                                        },
                                    ));
                                    ui.label(
                                        RichText::new(&o.scope)
                                            .size(9.8)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                picked = Some(o.id.clone());
                            }
                        }
                    });
            });
            ui.separator();
            // 右侧：参数化三视图示意图
            let (rect, _) = pv_ui_kit::diagrams::adaptive_diagram_rect(ui, 232.0, 214.0);
            if let Some(o) = options.iter().find(|o| o.id == cur) {
                draw_type_picker_diagram(ui.painter(), rect, &o.diagram, view, params);
            } else {
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    Stroke::new(0.8, theme::BORDER_LIGHT),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "左侧选择型式查看示意图",
                    egui::FontId::proportional(11.0),
                    theme::TEXT_MUTED,
                );
            }
        });

        if let Some(id) = picked
            && id != *selected
        {
            *selected = id;
            changed = true;
            close_after_pick = true; // 选中后关闭浮窗
        }
    });
    if close_after_pick {
        keep_open = false;
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_key, keep_open));
    changed
}

/// 选中项 label（供按钮回显；未命中返回空串）
#[must_use]
pub fn type_option_label(options: &[TypeOption], selected: &str) -> String {
    options
        .iter()
        .find(|o| o.id == selected)
        .map(|o| o.label.clone())
        .unwrap_or_default()
}

/// 型式选择按钮：显示当前型式名（或「选择型式」），点击开关浮窗。
///
/// 返回是否切换了型式（选中写回 `selected`）。
pub fn type_picker_button_ui(
    ui: &mut Ui,
    key: egui::Id,
    options: &[TypeOption],
    selected: &mut String,
    params: &TypeDiagramParams,
) -> bool {
    let label = type_option_label(options, selected);
    let open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(key))
        .unwrap_or(false);
    let btn_text = if label.is_empty() {
        "型式: 选择…".to_string()
    } else {
        format!("型式: {label} ▾")
    };
    if ui
        .small_button(btn_text)
        .on_hover_text("打开型式选择器（左列标准真源选项 + 右侧正视/俯视/剖视参数化示意图）")
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(key, !open));
    }
    if ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(key))
        .unwrap_or(false)
    {
        type_picker_popup_ui(ui, key, options, selected, params)
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Rect, Vec2, pos2};

    /// 鞍座型式选项由 NB/T 47065.1 原表驱动：DN1000/120° 三型式齐全，DN500 无 A 型
    #[test]
    fn saddle_type_options_filtered_by_standard_table() -> Result<(), String> {
        let opts = saddle_type_options(120, 1000);
        let ids: Vec<&str> = opts.iter().map(|o| o.id.as_str()).collect();
        assert!(
            ids.contains(&"A") && ids.contains(&"BI") && ids.contains(&"BII"),
            "ids: {ids:?}"
        );
        // A 型 DN1000~2000（120°），DN500 不命中 → 选项被原表过滤
        let opts500 = saddle_type_options(120, 500);
        let ids500: Vec<&str> = opts500.iter().map(|o| o.id.as_str()).collect();
        assert!(!ids500.contains(&"A"), "DN500 不应出现 A 型: {ids500:?}");
        assert!(ids500.contains(&"BI"), "DN500 应命中 BI 型");
        // scope 文案引用原表包角
        for o in &opts {
            assert!(o.scope.contains('°'), "scope 应含包角: {}", o.scope);
            assert!(!o.label.is_empty());
        }
        Ok(())
    }

    /// 设备法兰型式选项由 NB/T 47021~47023 原表过滤（未收录型式不出现）
    #[test]
    fn vessel_flange_type_options_filtered_by_standard_table() -> Result<(), String> {
        let opts = vessel_flange_type_options(16, 1000);
        let ids: Vec<&str> = opts.iter().map(|o| o.id.as_str()).collect();
        if !pv_standards::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
            assert!(ids.is_empty(), "未签核设备法兰表不得提供标准型式选项");
            return Ok(());
        }
        assert!(ids.contains(&"A"), "DN1000/PN16 应含甲型平焊: {ids:?}");
        assert!(
            ids.contains(&"WN") || ids.contains(&"TypeB"),
            "应含乙型或长颈: {ids:?}"
        );
        // 未收录组合 → 空集（不造数）
        let none = vessel_flange_type_options(63, 200);
        assert!(none.is_empty(), "未收录组合应无选项");
        Ok(())
    }

    /// 视镜型式选项：圆形/长圆形按 NB/T 47017 / HG/T 21619~21620 原表命中
    #[test]
    fn sight_glass_type_options_from_standard_table() -> Result<(), String> {
        let opts = sight_glass_type_options(80, 6);
        assert_eq!(opts.len(), 2, "DN80/PN6 圆形与长圆形均应命中");
        assert!(opts.iter().any(|o| o.id == "round"));
        assert!(opts.iter().any(|o| o.id == "oblong"));
        Ok(())
    }

    /// 人孔型式选项由统一目录过滤，每个系列/密封面都可精确命中真源记录。
    /// 手孔系列（21528/21529 等）恒不入选。
    #[test]
    fn manhole_type_options_filtered_by_standard_table() -> Result<(), String> {
        let opts = manhole_type_options(450, 2.5);
        assert!(
            opts.iter().any(|o| o.id == "21518"),
            "DN450 PN2.5 应命中 HG/T 21518 系列: {:?}",
            opts.iter().map(|o| o.id.as_str()).collect::<Vec<_>>()
        );
        assert!(opts.iter().any(|o| o.id.is_empty()), "首项应为分册选择项");
        for o in opts.iter().skip(1) {
            assert!(
                StandardsCatalog::iter_manhole_handhole_records()
                    .filter(|r| !r.is_handhole && r.series_code == o.id)
                    .any(|r| {
                        StandardsCatalog::find_manhole_handhole_exact(
                            false,
                            Some(o.id.as_str()),
                            Some(r.facing),
                            450,
                            2.5,
                        )
                        .is_some()
                    }),
                "入选系列 {} 必须经真源命中过滤",
                o.id
            );
            assert!(!o.label.is_empty());
            assert!(
                o.scope.contains("DN450"),
                "scope 应引用命中 DN: {}",
                o.scope
            );
        }
        let ids: Vec<&str> = opts.iter().map(|o| o.id.as_str()).collect();
        assert!(!ids.contains(&"21528"), "手孔系列不得入选人孔选项");
        assert!(!ids.contains(&"21529"), "手孔系列不得入选人孔选项");
        Ok(())
    }

    /// 型式选择按钮：headless 渲染不 panic，且默认不开浮窗
    #[test]
    fn type_picker_button_renders_without_popup_by_default() -> Result<(), String> {
        let ctx = Context::default();
        let opts = sight_glass_type_options(80, 6);
        let key = egui::Id::NULL.with("pv_type_picker_btn_test");
        let mut selected = "round".to_string();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(900.0, 620.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let changed =
                type_picker_button_ui(ui, key, &opts, &mut selected, &TypeDiagramParams::default());
            assert!(!changed, "无点击时不应切换型式");
        });
        out.textures_delta.clear();
        Ok(())
    }

    /// 型式选择浮窗：状态经 ctx 持久化往返；视图页签状态机真源在 ctx
    #[test]
    fn type_picker_popup_state_roundtrip() -> Result<(), String> {
        let ctx = Context::default();
        let opts = saddle_type_options(120, 1000);
        let key = egui::Id::NULL.with("pv_type_picker_test");
        let mut selected = "BI".to_string();
        for _frame in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(900.0, 620.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let _ = type_picker_popup_ui(
                    ui,
                    key,
                    &opts,
                    &mut selected,
                    &TypeDiagramParams::default(),
                );
            });
            out.textures_delta.clear();
        }
        // 默认视图为正视；程序化切换后读回一致
        assert_eq!(
            type_picker_view_load(&ctx, key.with("view")),
            TypePickerView::Front
        );
        type_picker_view_save(&ctx, key.with("view"), TypePickerView::Section);
        assert_eq!(
            type_picker_view_load(&ctx, key.with("view")),
            TypePickerView::Section
        );
        // 选中回显
        assert_eq!(type_option_label(&opts, "BI"), "BI型（重型，120° 带垫板）");
        assert!(type_option_label(&opts, "missing").is_empty());
        Ok(())
    }
}
