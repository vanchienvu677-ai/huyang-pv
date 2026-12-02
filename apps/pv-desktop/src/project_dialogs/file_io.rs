//! 工程交付包 / DXF / STEP 导出默认偏好、工作区目录扫描与系统原生文件交互

use super::{ProjectDialog, ProjectDialogFrameState};
use crate::PvStudioApp;
use crate::dialog_helpers::{cad_modal_dialog, gh_group_box};
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    AppCommand, DxfExportOptions, DxfTextEncoding, EngineCommand, ExportCommand, PaperSize,
    StepExportMode, StepExportOptions, StepUpAxis,
};
use pv_ui_kit::theme;
use std::sync::Arc;

/// 全局持久化的导出默认目录与预设（保存于 AppPaths 标准配置目录 `export_prefs.json`）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExportPreferences {
    /// 默认导出根目录（AppPaths 标准导出目录或用户选择的工程交付目录）
    pub output_dir: String,
    /// 默认按第一组高危介质处理（可在弹窗中按设备临时覆写）
    pub high_hazard_medium: bool,
    /// 是否默认按全真空工况附加外压校核
    pub check_full_vacuum: bool,
    /// 默认 2D DXF 出图选项
    pub dxf_opts: DxfExportOptions,
    /// 默认 STEP AP214 装配选项
    pub step_opts: StepExportOptions,
}

impl Default for ExportPreferences {
    fn default() -> Self {
        let env_dir = std::env::var("PVSTUDIO_EXPORT_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            output_dir: env_dir.unwrap_or_else(|| crate::default_output_file_path("")),
            high_hazard_medium: false,
            check_full_vacuum: false,
            dxf_opts: DxfExportOptions::default(),
            step_opts: StepExportOptions::default(),
        }
    }
}

/// 规范化导出根目录：空值或旧版相对默认值 `output` 一律映射到 AppPaths 标准导出目录
/// （打包 .app 从启动器打开时 cwd=`/`，旧持久化配置里的相对 `output` 会静默失败）
fn normalize_export_root(output_dir: &str) -> String {
    let trimmed = output_dir.trim();
    if trimmed.is_empty() || trimmed == "output" {
        crate::default_output_file_path("")
    } else {
        trimmed.to_string()
    }
}

/// 从 AppPaths 标准配置目录 `export_prefs.json` 读取全局导出默认设置
pub fn load_export_preferences() -> ExportPreferences {
    let prefs_path = crate::default_config_file_path("export_prefs.json");
    let mut prefs = std::fs::read_to_string(&prefs_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ExportPreferences>(&raw).ok())
        .unwrap_or_default();
    prefs.output_dir = normalize_export_root(&prefs.output_dir);
    prefs
}

/// 保存全局导出默认设置到 AppPaths 标准配置目录 `export_prefs.json`
pub fn save_export_preferences(prefs: &ExportPreferences) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(prefs).map_err(|e| format!("序列化导出预设失败: {e}"))?;
    let prefs_path = crate::default_config_file_path("export_prefs.json");
    if let Some(parent) = std::path::Path::new(&prefs_path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    std::fs::write(&prefs_path, json.as_bytes())
        .map_err(|e| format!("写入 export_prefs.json 失败: {e}"))
}

/// 导出中心多格式卡片元数据
struct ExportFormatCard<'a> {
    ext_badge: &'a str,
    badge_color: Color32,
    title: &'a str,
    recommended: bool,
    description: &'a str,
    compatible_hint: &'a str,
}

/// 渲染导出中心单张多格式卡片（左侧后缀徽章 + 中间标题/说明/适用软件 + 右侧一键导出按钮）
fn render_export_format_card(
    ui: &mut egui::Ui,
    card: &ExportFormatCard<'_>,
    actions: impl FnOnce(&mut egui::Ui),
) {
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                Frame::new()
                    .fill(card.badge_color)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(card.ext_badge)
                                .size(11.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                    });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(card.title)
                                .size(12.2)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        if card.recommended {
                            Frame::new()
                                .fill(Color32::from_rgb(220, 252, 231))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("推荐")
                                            .size(9.8)
                                            .strong()
                                            .color(Color32::from_rgb(21, 128, 61)),
                                    );
                                });
                        }
                    });
                    ui.label(
                        RichText::new(card.description)
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(card.compatible_hint)
                            .size(10.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
            });
        });
    ui.add_space(5.0);
}

pub(super) fn try_show_export_and_file_io(
    dlg: &mut ProjectDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    frame: &mut ProjectDialogFrameState,
) -> bool {
    let keep_open = &mut frame.keep_open;
    let close_clicked = &mut frame.close_clicked;
    let cmds = &mut frame.cmds;
    let toast_msg = &mut frame.toast_msg;
    let rescan_local_files = &mut frame.rescan_local_files;

    match dlg {
        ProjectDialog::ExportConfig {
            bundle_dir,
            output_dir,
            high_hazard_medium,
            check_full_vacuum,
            dxf_path,
            dxf_opts,
            step_path,
            step_opts,
        } => {
            #[derive(Clone, Copy)]
            enum ExportFooterAction {
                None,
                Close,
                SavePrefs,
                ExportBundle,
            }
            enum PendingAppExport {
                PickDir,
                OpenDir(String),
                StepSlim,
                NativeDwg,
                PartDrawings,
                FabDxf,
                HlrIsoDxf,
                Ghpv(String),
                Html,
                FeaInp,
                PdmsMac,
                MeshExport(pv_engine::MeshExportFormat, pv_engine::MeshExportQuality),
            }
            let (eq_tag, eq_name, part_count, tri_count, dry_wt_kg, env_label) = app
                .engine
                .current()
                .map(|t| {
                    let aabb = t.scene.total_aabb;
                    let env = if aabb.is_valid() {
                        format!(
                            "{:.0}×{:.0}×{:.0} mm",
                            (aabb.max[0] - aabb.min[0]).max(0.0),
                            (aabb.max[1] - aabb.min[1]).max(0.0),
                            (aabb.max[2] - aabb.min[2]).max(0.0),
                        )
                    } else {
                        "—".to_string()
                    };
                    (
                        t.doc.meta.equipment_tag.clone(),
                        t.doc.meta.equipment_name.clone(),
                        t.scene.parts.len(),
                        t.scene.summary.triangle_count,
                        t.scene.summary.dry_weight_kg,
                        env,
                    )
                })
                .unwrap_or_else(|| {
                    (
                        "vessel".to_string(),
                        "未命名设备".to_string(),
                        0,
                        0,
                        0.0,
                        "—".to_string(),
                    )
                });

            let picker_busy = app.io.native_picker.is_busy();
            let tab_id = egui::Id::NULL.with("pv_export_center_tab");
            let mut active_tab = ctx.data_mut(|d| d.get_temp::<u8>(tab_id).unwrap_or(0));
            let mut app_actions: Vec<PendingAppExport> = Vec::new();

            let footer_action = cad_modal_dialog(
                ctx,
                "pv_dlg_file_io_1",
                "工程模型与全套交付导出中心",
                [780.0, 610.0],
                keep_open,
                |ui| {
                    // 顶部当前模型摘要条（位号 / 名称 / 构件数 / 三角面 / 包络尺寸 / 净重）
                    Frame::new()
                        .fill(Color32::from_rgb(248, 250, 252))
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("{eq_tag}  {eq_name}"))
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                ui.separator();
                                ui.label(
                                    RichText::new(format!("构件 {part_count} 项"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 三角面 {tri_count}"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 包络 {env_label}"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 金属净重 {dry_wt_kg:.1} kg"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut active_tab, 0, "快捷导出中心（多格式卡片）");
                        ui.selectable_value(&mut active_tab, 1, "默认目录、出图与 STEP 高级配置");
                    });
                    ui.separator();

                    if active_tab == 0 {
                        // 置顶主推卡片：一键全套工程与商务交付包（8 合 1）
                        Frame::new()
                            .fill(Color32::from_rgb(238, 245, 254))
                            .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    Frame::new()
                                        .fill(theme::ACCENT_BLUE)
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("8合1")
                                                    .size(10.5)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                        });
                                    ui.label(
                                        RichText::new("全套工程与商务交付包（含离线目录索引 index.html）")
                                            .size(12.5)
                                            .strong()
                                            .color(theme::ACCENT_DARK),
                                    );
                                    Frame::new()
                                        .fill(Color32::from_rgb(219, 234, 254))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("推荐")
                                                    .size(10.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(29, 78, 216)),
                                            );
                                        });
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("同步输出：2D DXF 施工图、STEP 三维装配、GB/T 150 强度计算书、14 列报价单、BOM 明细表、CAPP 工艺卡、离线 3D 看图包与 .pvdoc 源文档。")
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(
                                        high_hazard_medium,
                                        "第一组高危介质（剧毒/高度危害/易爆，已按当前介质自动推断）",
                                    );
                                    ui.checkbox(check_full_vacuum, "附加全真空工况校核");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("交付目录:");
                                    ui.add(egui::TextEdit::singleline(bundle_dir).desired_width(400.0));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("一键导出全套交付包").color(Color32::WHITE),
                                                )
                                                .fill(theme::ACCENT_BLUE),
                                            )
                                            .clicked()
                                        {
                                            let dir = bundle_dir.trim();
                                            if dir.is_empty() {
                                                *toast_msg = Some("请先输入有效的交付包输出目录。".to_string());
                                            } else {
                                                cmds.push(
                                                    ExportCommand::ExportDeliveryBundle {
                                                        output_dir: dir.to_string(),
                                                        dxf_opts: dxf_opts.clone(),
                                                        step_opts: step_opts.clone(),
                                                        high_hazard_medium: *high_hazard_medium,
                                                        check_full_vacuum: *check_full_vacuum,
                                                    }
                                                    .into(),
                                                );
                                            }
                                        }
                                    });
                                });
                            });

                        ui.add_space(6.0);

                        // 卡片 1：STEP AP214 (.stp)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".stp",
                                badge_color: Color32::from_rgb(29, 78, 216),
                                title: "ISO 10303-21 STEP AP214 / AP242 三维装配模型",
                                recommended: true,
                                description: "保留完整装配树、图层颜色与解析回转体 B-Rep；可在「高级配置」开启 SolidCore 布尔裁剪与 Z/Y 向上。",
                                compatible_hint: "适用：SolidWorks · Inventor · UG/NX · AutoCAD · PDMS",
                            },
                            |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("导出 STEP").color(Color32::WHITE),
                                        )
                                        .fill(theme::ACCENT_BLUE),
                                    )
                                    .clicked()
                                {
                                    let p = step_path.trim();
                                    if p.is_empty() {
                                        *toast_msg = Some(
                                            "请先在高级配置中输入有效的 STEP 输出路径。"
                                                .to_string(),
                                        );
                                    } else {
                                        cmds.push(
                                            ExportCommand::ExportStep {
                                                path: p.to_string(),
                                                options: step_opts.clone(),
                                            }
                                            .into(),
                                        );
                                    }
                                }
                                if ui
                                    .button("精简提资版")
                                    .on_hover_text("使用配管提资精简模式 (<2MB) 快速导出轻量 STEP")
                                    .clicked()
                                {
                                    app_actions.push(PendingAppExport::StepSlim);
                                }
                            },
                        );

                        // 卡片 2：AutoCAD R12 2D DXF (.dxf)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".dxf",
                                badge_color: Color32::from_rgb(15, 118, 110),
                                title: "AutoCAD R12 (AC1009) 2D 工程施工图",
                                recommended: true,
                                description: "GB/T 14689 标准图框，含三视图、管口方位图、技术特性表、BOM 明细及可选展开排板图。",
                                compatible_hint: "适用：AutoCAD · 中望 CAD · 浩辰 CAD",
                            },
                            |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("导出施工图").color(Color32::WHITE),
                                        )
                                        .fill(theme::ACCENT_BLUE),
                                    )
                                    .clicked()
                                {
                                    let p = dxf_path.trim();
                                    if p.is_empty() {
                                        *toast_msg = Some(
                                            "请先在高级配置中输入有效的 DXF 输出路径。".to_string(),
                                        );
                                    } else {
                                        cmds.push(
                                            ExportCommand::ExportDxf {
                                                path: p.to_string(),
                                                options: dxf_opts.clone(),
                                            }
                                            .into(),
                                        );
                                    }
                                }
                                if ui.button("焊缝展开图").clicked() {
                                    app_actions.push(PendingAppExport::FabDxf);
                                }
                                if ui.button("HLR 轴测消隐图").clicked() {
                                    app_actions.push(PendingAppExport::HlrIsoDxf);
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("导出原生 DWG").color(Color32::WHITE),
                                        )
                                        .fill(Color32::from_rgb(24, 128, 72)),
                                    )
                                    .clicked()
                                {
                                    app_actions.push(PendingAppExport::NativeDwg);
                                }
                                if ui.button("部件图集(DXF+DWG)").clicked() {
                                    app_actions.push(PendingAppExport::PartDrawings);
                                }
                            },
                        );

                        // 卡片 3：高惠兼容包 (.ghpv)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".ghpv",
                                badge_color: Color32::from_rgb(124, 58, 237),
                                title: "第三方兼容工程模型包 (.ghpv)",
                                recommended: false,
                                description: "标准 ZIP 归档结构，包含整机技术特性表、装配点、主构件与附属件全量参数，支持跨软件互导。",
                                compatible_hint: "适用：支持 .ghpv 格式的第三方工程软件",
                            },
                            |ui| {
                                if ui.button("导出 .ghpv").clicked() {
                                    app_actions
                                        .push(PendingAppExport::Ghpv(step_path.trim().to_string()));
                                }
                            },
                        );

                        // 卡片 4：离线 3D HTML 交互交付包 (.html)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".html",
                                badge_color: Color32::from_rgb(217, 119, 6),
                                title: "离线 3D 交互看图与商务交付页",
                                recommended: false,
                                description: "单文件零插件离线浏览，附带设备参数、BOM 汇总与交互 3D 旋转剖切，方便客户评审。",
                                compatible_hint: "适用：Chrome · Edge · Safari（免安装 CAD 软件）",
                            },
                            |ui| {
                                if ui.button("导出 HTML").clicked() {
                                    app_actions.push(PendingAppExport::Html);
                                }
                            },
                        );

                        // 卡片 5：有限元壳单元网格 (.inp)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".inp",
                                badge_color: Color32::from_rgb(190, 24, 93),
                                title: "有限元分析壳单元网格 (CalculiX / Abaqus)",
                                recommended: false,
                                description: "自动导出承压壳体中面节点、壳单元、支座边界约束与设计内压载荷，直接进入应力分析。",
                                compatible_hint: "适用：CalculiX · Abaqus · ANSYS 导入",
                            },
                            |ui| {
                                if ui.button("导出 .inp").clicked() {
                                    app_actions.push(PendingAppExport::FeaInp);
                                }
                            },
                        );

                        // 卡片 6：PDMS / E3D 配管接口宏 (.mac)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".mac",
                                badge_color: Color32::from_rgb(71, 85, 105),
                                title: "PDMS / E3D 化工厂区三维配管接口宏",
                                recommended: false,
                                description: "输出设备基本体几何与全部管口世界坐标/法兰连接点 (P-Point)，用于工厂总图布置与管道碰撞检查。",
                                compatible_hint: "适用：AVEVA PDMS · AVEVA E3D",
                            },
                            |ui| {
                                if ui.button("导出 .mac").clicked() {
                                    app_actions.push(PendingAppExport::PdmsMac);
                                }
                            },
                        );

                        // 卡片 7：三维网格与数字样机导出 (.stl / .3mf / .glb)
                        render_export_format_card(
                            ui,
                            &ExportFormatCard {
                                ext_badge: ".glb/.3mf",
                                badge_color: Color32::from_rgb(2, 132, 199),
                                title: "高保真三维网格与可视化模型 (.stl / .3mf / .glb)",
                                recommended: false,
                                description: "支持按 B-Rep 参数化弦高分档重离散：提供标准 3D 打印 STL、含材料信息的 3MF 以及含金属/漆面 PBR 材质的 glTF 2.0 二进制 GLB。",
                                compatible_hint: "适用：Blender · Bambu Studio · WebGL 数字孪生 · 3D 打印",
                            },
                            |ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("GLB 精细").clicked() {
                                            app_actions.push(PendingAppExport::MeshExport(
                                                pv_engine::MeshExportFormat::Glb,
                                                pv_engine::MeshExportQuality::Fine,
                                            ));
                                        }
                                        if ui.small_button("3MF 精细").clicked() {
                                            app_actions.push(PendingAppExport::MeshExport(
                                                pv_engine::MeshExportFormat::ThreeMf,
                                                pv_engine::MeshExportQuality::Fine,
                                            ));
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        if ui.small_button("STL 标准").clicked() {
                                            app_actions.push(PendingAppExport::MeshExport(
                                                pv_engine::MeshExportFormat::StlBinary,
                                                pv_engine::MeshExportQuality::Standard,
                                            ));
                                        }
                                        if ui.small_button("STL 超精").clicked() {
                                            app_actions.push(PendingAppExport::MeshExport(
                                                pv_engine::MeshExportFormat::StlBinary,
                                                pv_engine::MeshExportQuality::Finest,
                                            ));
                                        }
                                    });
                                });
                            },
                        );
                    } else {
                        gh_group_box(ui, "默认导出目录与全局交付规则", |ui| {
                            ui.label(
                                RichText::new("设置新建或一键导出 12 合 1 全套交付包（含 DXF+DWG 施工图、独立部件图集、STEP、计算书、报价/BOM 与工艺卡）时的默认输出文件夹及公共预设。")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("默认导出目录:");
                                ui.add(egui::TextEdit::singleline(output_dir).desired_width(360.0));
                                let pick_lbl = if picker_busy {
                                    "选择中…"
                                } else {
                                    "浏览目录…"
                                };
                                if ui
                                    .add_enabled(!picker_busy, egui::Button::new(pick_lbl))
                                    .clicked()
                                {
                                    app_actions.push(PendingAppExport::PickDir);
                                }
                                if ui.button("打开目录").clicked() {
                                    app_actions.push(PendingAppExport::OpenDir(
                                        output_dir.trim().to_string(),
                                    ));
                                }
                            });
                            ui.add_space(3.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.checkbox(
                                    high_hazard_medium,
                                    "第一组高危介质（剧毒/高度危害/易爆，已按当前设备自动推断，可人工覆写）",
                                );
                                ui.checkbox(check_full_vacuum, "附加全真空工况校核");
                            });
                            ui.horizontal(|ui| {
                                ui.label("本次交付包目录:");
                                ui.add(egui::TextEdit::singleline(bundle_dir).desired_width(450.0));
                            });
                        });

                        ui.add_space(6.0);

                        gh_group_box(
                            ui,
                            "一、AutoCAD R12 (AC1009) 2D DXF 施工图默认配置（GB/T 14689-2008）",
                            |ui| {
                                Grid::new("dxf_cfg_grid")
                                    .num_columns(2)
                                    .spacing([10.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("输出文件路径:");
                                        ui.add(
                                            egui::TextEdit::singleline(dxf_path)
                                                .desired_width(450.0),
                                        );
                                        ui.end_row();

                                        ui.label("标准图幅:");
                                        ui.horizontal(|ui| {
                                            ui.selectable_value(
                                                &mut dxf_opts.paper_size,
                                                None,
                                                "自动匹配",
                                            );
                                            ui.selectable_value(
                                                &mut dxf_opts.paper_size,
                                                Some(PaperSize::A0),
                                                "A0",
                                            );
                                            ui.selectable_value(
                                                &mut dxf_opts.paper_size,
                                                Some(PaperSize::A1),
                                                "A1",
                                            );
                                            ui.selectable_value(
                                                &mut dxf_opts.paper_size,
                                                Some(PaperSize::A2),
                                                "A2",
                                            );
                                            ui.selectable_value(
                                                &mut dxf_opts.paper_size,
                                                Some(PaperSize::A3),
                                                "A3",
                                            );
                                        });
                                        ui.end_row();

                                        ui.label("出图比例:");
                                        ui.horizontal(|ui| {
                                            ui.selectable_value(
                                                &mut dxf_opts.forced_scale,
                                                None,
                                                "自动匹配",
                                            );
                                            for s in [10.0, 20.0, 25.0, 50.0] {
                                                ui.selectable_value(
                                                    &mut dxf_opts.forced_scale,
                                                    Some(s),
                                                    format!("1:{s:.0}"),
                                                );
                                            }
                                        });
                                        ui.end_row();

                                        ui.label("字符编码:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                &mut dxf_opts.encoding,
                                                DxfTextEncoding::Utf8,
                                                "UTF-8 中文工程字符",
                                            );
                                            ui.radio_value(
                                                &mut dxf_opts.encoding,
                                                DxfTextEncoding::AutoCadUnicode,
                                                "AutoCAD/中望/浩辰 (\\U+XXXX)",
                                            );
                                            ui.radio_value(
                                                &mut dxf_opts.encoding,
                                                DxfTextEncoding::AsciiSafe,
                                                "纯 ASCII 回退",
                                            );
                                        });
                                        ui.end_row();

                                        ui.label("图纸语言:");
                                        ui.horizontal(|ui| {
                                            for lang in pv_engine::DrawingLanguage::ALL {
                                                ui.selectable_value(
                                                    &mut dxf_opts.language,
                                                    lang,
                                                    lang.label(),
                                                );
                                            }
                                        });
                                        ui.end_row();
                                    });
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(
                                        &mut dxf_opts.include_nozzle_orientation_view,
                                        "输出管口方位图",
                                    );
                                    ui.checkbox(
                                        &mut dxf_opts.include_unfold_sheet,
                                        "附加筒节展开排板与封头下料圆",
                                    );
                                    ui.checkbox(
                                        &mut dxf_opts.separate_nozzle_bom,
                                        "主体/管口明细表分离",
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("导出 2D DXF").clicked() {
                                                let p = dxf_path.trim();
                                                if p.is_empty() {
                                                    *toast_msg = Some(
                                                        "请先输入有效的 DXF 输出文件路径。"
                                                            .to_string(),
                                                    );
                                                } else {
                                                    cmds.push(
                                                        ExportCommand::ExportDxf {
                                                            path: p.to_string(),
                                                            options: dxf_opts.clone(),
                                                        }
                                                        .into(),
                                                    );
                                                }
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("导出原生 DWG")
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(Color32::from_rgb(24, 128, 72)),
                                                )
                                                .clicked()
                                            {
                                                app_actions.push(PendingAppExport::NativeDwg);
                                            }
                                            if ui.button("导出部件图集(DXF+DWG)").clicked() {
                                                app_actions.push(PendingAppExport::PartDrawings);
                                            }
                                            if ui.button("导出环纵焊缝展开图 DXF").clicked()
                                            {
                                                app_actions.push(PendingAppExport::FabDxf);
                                            }
                                        },
                                    );
                                });
                            },
                        );

                        ui.add_space(6.0);

                        gh_group_box(
                            ui,
                            "二、ISO 10303-21 STEP AP214 / AP242 三维装配默认配置",
                            |ui| {
                                Grid::new("step_cfg_grid")
                                    .num_columns(2)
                                    .spacing([10.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("输出文件路径:");
                                        ui.add(
                                            egui::TextEdit::singleline(step_path)
                                                .desired_width(450.0),
                                        );
                                        ui.end_row();

                                        ui.label("管束导出策略:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                &mut step_opts.mode,
                                                StepExportMode::AssemblyInstanced,
                                                "装配引用复用（推荐）",
                                            );
                                            ui.radio_value(
                                                &mut step_opts.mode,
                                                StepExportMode::PipingSimplified,
                                                "配管提资精简 (<2MB)",
                                            );
                                            ui.radio_value(
                                                &mut step_opts.mode,
                                                StepExportMode::FullExpanded,
                                                "全量展开",
                                            );
                                        });
                                        ui.end_row();

                                        ui.label("向上坐标轴:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                &mut step_opts.up_axis,
                                                StepUpAxis::ZUp,
                                                "Z 轴向上 (PDMS/AutoCAD)",
                                            );
                                            ui.radio_value(
                                                &mut step_opts.up_axis,
                                                StepUpAxis::YUp,
                                                "Y 轴向上 (SolidWorks/Inventor)",
                                            );
                                        });
                                        ui.end_row();

                                        ui.label("构件过滤选项:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.checkbox(
                                                &mut step_opts.main_components_only,
                                                "仅导出主体壳体",
                                            );
                                            ui.checkbox(
                                                &mut step_opts.hide_bolts_gaskets,
                                                "省略垫片细节",
                                            );
                                            ui.checkbox(
                                                &mut step_opts.hide_internals,
                                                "省略内部件(管束/塔盘/搅拌)",
                                            );
                                        });
                                        ui.end_row();
                                    });
                                ui.horizontal_wrapped(|ui| {
                                ui.checkbox(&mut step_opts.prefer_analytic_brep, "优先解析回转体精确 B-Rep");
                                ui.checkbox(&mut step_opts.use_workshop_colors, "导出车间报工配色");
                                ui.checkbox(&mut step_opts.use_solidcore_brep, "启用 SolidCore 真 B-Rep 布尔裁剪 (AP242)")
                                    .on_hover_text("调用 SolidCore 纯 Rust B-Rep 内核对壳体与接管执行真三维开孔布尔并导出 AP242 装配体（需 solidcore-brep 编译特性）");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("导出 STEP AP214").clicked() {
                                        let p = step_path.trim();
                                        if p.is_empty() {
                                            *toast_msg = Some("请先输入有效的 STEP 输出文件路径。".to_string());
                                        } else {
                                            cmds.push(
                                                ExportCommand::ExportStep {
                                                    path: p.to_string(),
                                                    options: step_opts.clone(),
                                                }
                                                .into(),
                                            );
                                        }
                                    }
                                });
                            });
                            },
                        );
                    }
                },
                |ui| {
                    let mut action = ExportFooterAction::None;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(
                                "注：兼容归档包 (.ghpv) 亦可从「文件」菜单直接按系统保存框导出。",
                            )
                            .size(10.8)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("关闭").clicked() {
                                action = ExportFooterAction::Close;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("一键导出全套工程交付包")
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                action = ExportFooterAction::ExportBundle;
                            }
                            if ui
                                .add(
                                    egui::Button::new("保存为默认导出预设")
                                        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE)),
                                )
                                .clicked()
                            {
                                action = ExportFooterAction::SavePrefs;
                            }
                        });
                    });
                    action
                },
            );
            ctx.data_mut(|d| d.insert_temp(tab_id, active_tab));

            for act in app_actions {
                match act {
                    PendingAppExport::PickDir => app.trigger_native_pick_export_dir(ctx),
                    PendingAppExport::OpenDir(dir) => {
                        let p = std::path::PathBuf::from(&dir);
                        PvStudioApp::open_directory_in_os(&p);
                    }
                    PendingAppExport::StepSlim => {
                        let mut slim = step_opts.clone();
                        slim.mode = StepExportMode::PipingSimplified;
                        let path = app.export_file_path(&format!("{eq_tag}_配管提资精简.stp"));
                        cmds.push(
                            ExportCommand::ExportStep {
                                path,
                                options: slim,
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::NativeDwg => {
                        let p = dxf_path.trim();
                        let dwg_out = if p.is_empty() {
                            app.export_file_path(&format!("{eq_tag}.dwg"))
                        } else {
                            let lower = p.to_ascii_lowercase();
                            if lower.ends_with(".dxf") {
                                format!("{}.dwg", &p[..p.len() - 4])
                            } else if lower.ends_with(".dwg") {
                                p.to_string()
                            } else {
                                format!("{p}.dwg")
                            }
                        };
                        cmds.push(
                            ExportCommand::ExportDwg {
                                path: dwg_out,
                                options: pv_engine::DwgExportOptions {
                                    dxf_options: dxf_opts.clone(),
                                    ..Default::default()
                                },
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::PartDrawings => {
                        let output_dir = app.export_file_path(&format!("{eq_tag}_部件图集"));
                        cmds.push(
                            ExportCommand::ExportPartDrawings {
                                output_dir,
                                encoding: dxf_opts.encoding,
                                also_export_dwg: true,
                                dwg_version: pv_engine::DwgVersion::R2018,
                                selected_part_nos: None,
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::FabDxf => {
                        let path = app.export_file_path(&format!("{eq_tag}_环纵焊缝展开图.dxf"));
                        cmds.push(
                            ExportCommand::ExportFabricationDxf {
                                path,
                                options: pv_engine::FabricationDxfOptions {
                                    paper_size: dxf_opts.paper_size,
                                    forced_scale: dxf_opts.forced_scale,
                                    encoding: dxf_opts.encoding,
                                    ..pv_engine::FabricationDxfOptions::default()
                                },
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::Ghpv(sp) => {
                        let out_path = if sp.is_empty() {
                            app.export_file_path(&format!("{eq_tag}.ghpv"))
                        } else {
                            derive_ghpv_path(&sp)
                        };
                        cmds.push(ExportCommand::ExportGhpv { path: out_path }.into());
                    }
                    PendingAppExport::Html => {
                        let path = app.export_file_path(&format!("{eq_tag}_离线3D看图.html"));
                        cmds.push(
                            ExportCommand::ExportHtmlDelivery {
                                path,
                                options: pv_engine::HtmlDeliveryOptions::default(),
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::FeaInp => {
                        let path = app.export_file_path(&format!("{eq_tag}_fea.inp"));
                        cmds.push(
                            ExportCommand::ExportFeaInp {
                                path,
                                options: pv_engine::FeaExportOptions::default(),
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::HlrIsoDxf => {
                        let path = app.export_file_path(&format!("{eq_tag}_HLR消隐轴测图.dxf"));
                        cmds.push(
                            ExportCommand::ExportHlrIsometricDxf {
                                path,
                                options: pv_engine::HlrDxfOptions {
                                    paper_size: dxf_opts.paper_size,
                                    encoding: dxf_opts.encoding,
                                    ..pv_engine::HlrDxfOptions::default()
                                },
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::PdmsMac => {
                        let path = app.export_file_path(&format!("{eq_tag}_pdms.mac"));
                        cmds.push(
                            ExportCommand::ExportPdmsMacro {
                                path,
                                options: pv_engine::PdmsExportOptions::default(),
                            }
                            .into(),
                        );
                    }
                    PendingAppExport::MeshExport(format, quality) => {
                        let ext = match format {
                            pv_engine::MeshExportFormat::StlBinary
                            | pv_engine::MeshExportFormat::StlAscii => "stl",
                            pv_engine::MeshExportFormat::ThreeMf => "3mf",
                            pv_engine::MeshExportFormat::Glb => "glb",
                        };
                        let path = app.export_file_path(&format!("{eq_tag}.{ext}"));
                        cmds.push(
                            ExportCommand::ExportMesh {
                                path,
                                options: pv_engine::MeshExportOptions {
                                    format,
                                    quality,
                                    ..pv_engine::MeshExportOptions::default()
                                },
                            }
                            .into(),
                        );
                    }
                }
            }

            match footer_action.unwrap_or(ExportFooterAction::None) {
                ExportFooterAction::Close => *close_clicked = true,
                ExportFooterAction::ExportBundle => {
                    let dir = bundle_dir.trim();
                    if dir.is_empty() {
                        *toast_msg = Some("请先输入有效的交付包输出目录。".to_string());
                    } else {
                        cmds.push(
                            ExportCommand::ExportDeliveryBundle {
                                output_dir: dir.to_string(),
                                dxf_opts: dxf_opts.clone(),
                                step_opts: step_opts.clone(),
                                high_hazard_medium: *high_hazard_medium,
                                check_full_vacuum: *check_full_vacuum,
                            }
                            .into(),
                        );
                    }
                }
                ExportFooterAction::SavePrefs => {
                    let out = output_dir.trim();
                    let new_prefs = ExportPreferences {
                        output_dir: normalize_export_root(out),
                        high_hazard_medium: *high_hazard_medium,
                        check_full_vacuum: *check_full_vacuum,
                        dxf_opts: dxf_opts.clone(),
                        step_opts: step_opts.clone(),
                    };
                    app.io.export_prefs = new_prefs.clone();
                    match save_export_preferences(&new_prefs) {
                        Ok(()) => {
                            *toast_msg = Some(format!(
                                "已保存默认导出预设（默认输出目录：{}）",
                                new_prefs.output_dir
                            ));
                        }
                        Err(err) => *toast_msg = Some(err),
                    }
                }
                ExportFooterAction::None => {}
            }
        }
        ProjectDialog::ProjectFileIo {
            scanned_files,
            folder_path,
            folder_scanned_files,
            folder_ref_meshes,
            ref_mesh_scale,
        } => {
            let picker_busy = app.io.native_picker.is_busy();
            let footer_close = cad_modal_dialog(
                ctx,
                "pv_dlg_file_io_2",
                "工作区目录扫描、最近项目与只读参考底模管理器",
                [720.0, 560.0],
                keep_open,
                |ui| {
                    gh_group_box(ui, "一、系统原生直通与最近打开", |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !picker_busy,
                                    egui::Button::new(
                                        RichText::new("打开项目文件 (Ctrl+O)…")
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                app.trigger_native_open_project(ctx);
                                *close_clicked = true;
                            }
                            if ui
                                .add_enabled(!picker_busy, egui::Button::new("另存为 (.pvdoc)…"))
                                .clicked()
                            {
                                app.trigger_native_save_pvdoc(ctx);
                            }
                            if ui
                                .add_enabled(
                                    !picker_busy,
                                    egui::Button::new("导入单个参考底模 (.stl/.obj)…"),
                                )
                                .clicked()
                            {
                                app.trigger_native_import_reference_mesh(ctx);
                            }
                            if ui.small_button("刷新本地工作区").clicked() {
                                *scanned_files = scan_local_pvdoc_files();
                            }
                        });
                        if !app.io.recent_files.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "最近打开（{} 条）：",
                                        app.io.recent_files.len()
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                                );
                                if ui.small_button("清空").clicked() {
                                    app.io.recent_files.clear();
                                    let _ = std::fs::remove_file(recent_files_path());
                                }
                            });
                            let recents = app.io.recent_files.clone();
                            for rpath in recents.iter().take(5) {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(rpath)
                                            .size(10.8)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    if ui.small_button("打开").clicked()
                                        && open_or_route_local_file(app, rpath)
                                    {
                                        *close_clicked = true;
                                    }
                                });
                            }
                        }
                    });

                    ui.add_space(6.0);

                    gh_group_box(
                        ui,
                        "二、本地工作区默认目录 (projects/ · output/ · backups/)",
                        |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "共发现 {} 个三维模型 (.pvdoc / .ghpv / .sc)：",
                                    scanned_files.len()
                                ))
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                            ScrollArea::vertical()
                            .id_salt("pvdoc_files_scroll")
                            .max_height(105.0)
                            .show(ui, |ui| {
                                if scanned_files.is_empty() {
                                    ui.label(
                                        RichText::new("工作区暂无已保存模型，可直接拖入文件或使用上方系统打开框选取。")
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                } else {
                                    for fpath in scanned_files.iter() {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(fpath).size(11.2));
                                            if ui.small_button("打开").clicked()
                                                && open_or_route_local_file(app, fpath)
                                            {
                                                *close_clicked = true;
                                            }
                                        });
                                    }
                                }
                            });
                        },
                    );

                    ui.add_space(6.0);

                    gh_group_box(
                        ui,
                        "三、任意文件夹递归扫描 & 参考底模批量叠加（亦支持直接拖入主窗口）",
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label("目录路径:");
                                ui.add(
                                    egui::TextEdit::singleline(folder_path)
                                        .hint_text("点击「浏览文件夹…」选择目录，或粘贴本地路径")
                                        .desired_width(270.0),
                                );
                                let pick_folder_lbl = if picker_busy {
                                    "选择中…"
                                } else {
                                    "浏览文件夹…"
                                };
                                if ui
                                    .add_enabled(!picker_busy, egui::Button::new(pick_folder_lbl))
                                    .clicked()
                                {
                                    app.io
                                        .native_picker
                                        .start(NativePickTarget::Folder, ctx.clone());
                                }
                                if ui.button("递归扫描").clicked() {
                                    let p = std::path::Path::new(folder_path.trim());
                                    if p.is_dir() {
                                        *folder_scanned_files = scan_model_files_in_dir(p, 6);
                                        *folder_ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
                                        *rescan_local_files = true;
                                        *toast_msg = Some(format!(
                                            "目录扫描完成：{} 个模型，{} 个 .stl/.obj 底模",
                                            folder_scanned_files.len(),
                                            folder_ref_meshes.len()
                                        ));
                                    } else {
                                        folder_scanned_files.clear();
                                        folder_ref_meshes.clear();
                                        *toast_msg = Some(format!(
                                            "目录不存在或不是文件夹：{}",
                                            folder_path.trim()
                                        ));
                                    }
                                }
                                if !folder_scanned_files.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("批量打开(≤12)")
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(theme::ACCENT_BLUE),
                                        )
                                        .clicked()
                                {
                                    for fpath in folder_scanned_files.iter().take(12) {
                                        cmds.push(
                                            ExportCommand::LoadDocument {
                                                path: fpath.clone(),
                                            }
                                            .into(),
                                        );
                                    }
                                    *close_clicked = true;
                                }
                            });
                            ScrollArea::vertical()
                            .id_salt("folder_models_scroll")
                            .max_height(96.0)
                            .show(ui, |ui| {
                                if folder_scanned_files.is_empty() {
                                    ui.label(
                                        RichText::new("点击「浏览文件夹…」选择本地目录即可发现该目录及子目录下的全部模型。")
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                } else {
                                    for fpath in folder_scanned_files.iter() {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(fpath).size(11.2));
                                            if ui.small_button("打开").clicked()
                                                && open_or_route_local_file(app, fpath)
                                            {
                                                *close_clicked = true;
                                            }
                                        });
                                    }
                                }
                            });
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "参考底模 (.stl / .obj，发现 {} 个)  导入尺度:",
                                        folder_ref_meshes.len()
                                    ))
                                    .size(11.2)
                                    .strong(),
                                );
                                ui.selectable_value(ref_mesh_scale, 1.0_f32, "1× (mm)");
                                ui.selectable_value(ref_mesh_scale, 1000.0_f32, "1000× (m→mm)");
                                if !folder_ref_meshes.is_empty()
                                    && ui.small_button("全部叠加(≤6)").clicked()
                                {
                                    for mpath in folder_ref_meshes.iter().take(6) {
                                        cmds.push(AppCommand::Core(
                                            EngineCommand::LoadReferenceMesh {
                                                path: mpath.clone(),
                                                scale: *ref_mesh_scale,
                                            },
                                        ));
                                    }
                                    *close_clicked = true;
                                }
                            });
                            if !folder_ref_meshes.is_empty() {
                                ScrollArea::vertical()
                                    .id_salt("folder_ref_meshes_scroll")
                                    .max_height(84.0)
                                    .show(ui, |ui| {
                                        for mpath in folder_ref_meshes.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(mpath)
                                                        .size(11.0)
                                                        .color(theme::TEXT_SECONDARY),
                                                );
                                                if ui.small_button("叠加底模").clicked() {
                                                    cmds.push(AppCommand::Core(
                                                        EngineCommand::LoadReferenceMesh {
                                                            path: mpath.clone(),
                                                            scale: *ref_mesh_scale,
                                                        },
                                                    ));
                                                    *close_clicked = true;
                                                }
                                            });
                                        }
                                    });
                            }
                        },
                    );
                },
                |ui| {
                    let mut should_close = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("参考底模以半透明只读体叠加至当前视口，不计入设备净重、焊接与 BOM。")
                                .size(10.8)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("关闭").clicked() {
                                should_close = true;
                            }
                        });
                    });
                    should_close
                },
            );
            if footer_close == Some(true) {
                *close_clicked = true;
            }
        }
        _ => return false,
    }
    true
}

/// 异步原生文件/文件夹选择框目标类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativePickTarget {
    ModelFile,
    Folder,
    AiConditionFile,
    ReferenceMesh,
    SavePvdoc,
    SaveGhpv,
    ExportDir,
}

#[derive(Debug)]
struct NativePickJob {
    target: NativePickTarget,
    rx: std::sync::mpsc::Receiver<Option<String>>,
}

/// 后台非阻塞原生文件/文件夹选择框句柄（避免 osascript/powershell/zenity 卡死 UI 主线程）
#[derive(Debug, Clone, Default)]
pub struct AsyncNativePicker {
    job: Arc<std::sync::Mutex<Option<NativePickJob>>>,
}

impl AsyncNativePicker {
    /// 当前是否有尚未关闭的系统选择框
    pub fn is_busy(&self) -> bool {
        self.job
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    /// 在后台线程拉起系统原生打开/目录选择框并在完成后通知 egui 刷新
    pub fn start(&self, target: NativePickTarget, ctx: Context) {
        self.start_with_default(target, None, "vessel", ctx);
    }

    /// 在后台线程拉起系统原生文件框（对保存类目标自动预填默认目录与建议文件名）
    pub fn start_with_default(
        &self,
        target: NativePickTarget,
        default_dir: Option<String>,
        default_stem: &str,
        ctx: Context,
    ) {
        let stem = if default_stem.trim().is_empty() {
            "vessel".to_string()
        } else {
            default_stem.trim().to_string()
        };
        self.start_with_runner(target, move || {
            let res = match target {
                NativePickTarget::ModelFile => pick_model_file_native(),
                NativePickTarget::Folder => pick_folder_native(),
                NativePickTarget::AiConditionFile => pick_ai_condition_file_native(),
                NativePickTarget::ReferenceMesh => pick_reference_mesh_native(),
                NativePickTarget::SavePvdoc => {
                    save_pvdoc_file_native(default_dir.as_deref(), &stem)
                }
                NativePickTarget::SaveGhpv => save_ghpv_file_native(default_dir.as_deref(), &stem),
                NativePickTarget::ExportDir => pick_export_dir_native(),
            };
            ctx.request_repaint();
            res
        });
    }

    fn start_with_runner<F>(&self, target: NativePickTarget, runner: F)
    where
        F: FnOnce() -> Option<String> + Send + 'static,
    {
        let Ok(mut guard) = self.job.lock() else {
            return;
        };
        if guard.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        *guard = Some(NativePickJob { target, rx });
        std::thread::spawn(move || {
            let _ = tx.send(runner());
        });
    }

    /// 非阻塞检查后台选择结果；若已完成则清理任务状态并返回结果
    pub fn poll(&self) -> Option<(NativePickTarget, Option<String>)> {
        let Ok(mut guard) = self.job.lock() else {
            return None;
        };
        let target = guard.as_ref()?.target;
        match guard.as_ref()?.rx.try_recv() {
            Ok(res) => {
                *guard = None;
                Some((target, res))
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                *guard = None;
                Some((target, None))
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        }
    }
}

/// 对 macOS AppleScript 字符串字面量转义反斜杠与双引号
#[cfg(target_os = "macos")]
fn escape_applescript_str(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 保证单机项目文件具有 `.pvdoc` 后缀（若原后缀误选为 `.ghpv` 则改写为 `.pvdoc` 防止覆盖兼容导出包）
pub fn ensure_pvdoc_extension(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return "projects/vessel.pvdoc".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".pvdoc") {
        trimmed.to_string()
    } else if lower.ends_with(".ghpv") {
        let cut = trimmed.len().saturating_sub(5);
        format!("{}.pvdoc", &trimmed[..cut])
    } else {
        format!("{trimmed}.pvdoc")
    }
}

/// 保证兼容归档文件具有 `.ghpv` 后缀
pub fn ensure_ghpv_extension(raw: &str) -> String {
    derive_ghpv_path(raw)
}

/// 调用系统原生文件选择对话框选择 AI 工艺条件或参考模型文件
pub fn pick_ai_condition_file_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择工程条件或参考模型 (.xlsx/.docx/.csv/.dxf/.json/.txt/.pvdoc/.ghpv)\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '工程条件/模型 (*.xlsx;*.docx;*.csv;*.tsv;*.dxf;*.json;*.txt;*.md;*.pvdoc;*.ghpv)|*.xlsx;*.docx;*.csv;*.tsv;*.dxf;*.json;*.txt;*.md;*.pvdoc;*.ghpv|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=选择工程条件或参考模型",
                "--file-filter=工程文件 | *.xlsx *.docx *.csv *.tsv *.dxf *.json *.txt *.md *.pvdoc *.ghpv",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 调用系统原生文件选择对话框选择单个 `.pvdoc` 或 `.ghpv` 模型文件
pub fn pick_model_file_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择压力容器项目文件 (.pvdoc / .ghpv / .sc)\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '压力容器模型 (*.pvdoc;*.ghpv;*.sc)|*.pvdoc;*.ghpv;*.sc|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=选择压力容器项目文件",
                "--file-filter=模型文件 | *.pvdoc *.ghpv *.sc",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 调用系统原生文件选择对话框选择外部 `.stl` / `.obj` 参考底模文件
pub fn pick_reference_mesh_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择只读三维参考底模 (.stl / .obj)\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '三维参考底模 (*.stl;*.obj)|*.stl;*.obj|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=选择只读三维参考底模 (.stl / .obj)",
                "--file-filter=三维网格 | *.stl *.obj",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

pub fn pick_folder_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose folder with prompt \"选择包含压力容器模型或参考底模的文件夹\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.SelectedPath }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=选择模型文件夹"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 调用系统原生目录框选择默认工程导出文件夹
pub fn pick_export_dir_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose folder with prompt \"选择默认工程导出目录\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        pick_folder_native()
    }
}

/// 调用系统原生保存框保存 `.pvdoc` 参数化项目文档
pub fn save_pvdoc_file_native(default_dir: Option<&str>, default_stem: &str) -> Option<String> {
    let default_name = format!("{}.pvdoc", default_stem.trim());
    save_file_native_impl(
        default_dir,
        &default_name,
        "保存压力容器项目 (.pvdoc)",
        "压力容器项目 (*.pvdoc)|*.pvdoc|所有文件 (*.*)|*.*",
    )
}

/// 调用系统原生保存框导出 `.ghpv` 兼容归档包
pub fn save_ghpv_file_native(default_dir: Option<&str>, default_stem: &str) -> Option<String> {
    let default_name = format!("{}.ghpv", default_stem.trim());
    save_file_native_impl(
        default_dir,
        &default_name,
        "导出兼容归档包 (.ghpv)",
        "兼容归档包 (*.ghpv)|*.ghpv|所有文件 (*.*)|*.*",
    )
}

fn save_file_native_impl(
    default_dir: Option<&str>,
    default_name: &str,
    prompt_title: &str,
    #[allow(unused_variables)] win_filter: &str,
) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let prompt = escape_applescript_str(prompt_title);
        let name = escape_applescript_str(default_name);
        let loc_clause = default_dir
            .map(str::trim)
            .filter(|d| !d.is_empty() && std::path::Path::new(d).is_dir())
            .map(|d| {
                format!(
                    " default location POSIX file \"{}\"",
                    escape_applescript_str(d)
                )
            })
            .unwrap_or_default();
        let script = format!(
            "POSIX path of (choose file name with prompt \"{prompt}\" default name \"{name}\"{loc_clause})"
        );
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let dir_clause = default_dir
            .map(str::trim)
            .filter(|d| !d.is_empty() && std::path::Path::new(d).is_dir())
            .map(|d| format!("$d.InitialDirectory = '{}'; ", d.replace('\'', "''")))
            .unwrap_or_default();
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; $d.Title = '{}'; $d.Filter = '{}'; $d.FileName = '{}'; {dir_clause}if($d.ShowDialog() -eq 'OK'){{ Write-Output $d.FileName }}",
            prompt_title.replace('\'', "''"),
            win_filter.replace('\'', "''"),
            default_name.replace('\'', "''")
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = win_filter;
        let suggested = default_dir
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| {
                std::path::Path::new(d)
                    .join(default_name)
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_else(|| default_name.to_string());
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                &format!("--title={prompt_title}"),
                &format!("--filename={suggested}"),
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 判断路径是否为本系统可导入的模型文件（`.pvdoc`、`.ghpv` 或 SolidCraft `.sc`）
pub fn is_supported_model_file(path: &std::path::Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("pvdoc")
                    || ext.eq_ignore_ascii_case("ghpv")
                    || ext.eq_ignore_ascii_case("sc")
            })
}

/// 判断路径是否为支持的外部只读参考底模文件（`.stl` 或 `.obj`）
pub fn is_reference_mesh_file(path: &std::path::Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("stl") || ext.eq_ignore_ascii_case("obj"))
}

/// 递归扫描指定目录下的 `.stl` 与 `.obj` 只读参考底模（上限 200 条）
pub fn scan_reference_mesh_files_in_dir(root: &std::path::Path, max_depth: usize) -> Vec<String> {
    fn walk(dir: &std::path::Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
        if depth > max_depth || out.len() >= 200 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= 200 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules");
                if !skip {
                    walk(&path, depth + 1, max_depth, out);
                }
            } else if is_reference_mesh_file(&path) {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, 0, max_depth, &mut found);
    found.sort();
    found.dedup();
    found
}

/// 递归扫描指定目录下的 `.pvdoc` 与 `.ghpv` 模型文件（自动跳过隐藏目录与 `target/`，上限 500 条）
pub fn scan_model_files_in_dir(root: &std::path::Path, max_depth: usize) -> Vec<String> {
    fn walk(dir: &std::path::Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
        if depth > max_depth || out.len() >= 500 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= 500 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules");
                if !skip {
                    walk(&path, depth + 1, max_depth, out);
                }
            } else if is_supported_model_file(&path) {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, 0, max_depth, &mut found);
    found.sort();
    found.dedup();
    found
}

/// 从给定导出/保存路径推导 `.ghpv` 输出路径（大小写不敏感剥离 `.stp` / `.step` / `.pvdoc`，已为 `.ghpv` 时保持原路径）
fn derive_ghpv_path(path: &str) -> String {
    let trimmed = path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".ghpv") {
        return trimmed.to_string();
    }
    for suffix in [".pvdoc", ".step", ".stp"] {
        if lower.ends_with(suffix) {
            let cut = trimmed.len().saturating_sub(suffix.len());
            return format!("{}.ghpv", &trimmed[..cut]);
        }
    }
    format!("{trimmed}.ghpv")
}

/// 解析用户级最近文件记录路径（避免污染仓库 `config/` 目录）
pub(crate) fn recent_files_path() -> std::path::PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return std::path::PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("PVStudio")
                .join("recent_files.json");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.trim().is_empty()
        {
            return std::path::PathBuf::from(appdata)
                .join("PVStudio")
                .join("recent_files.json");
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return std::path::PathBuf::from(xdg)
                .join("pvstudio")
                .join("recent_files.json");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return std::path::PathBuf::from(home)
                .join(".config")
                .join("pvstudio")
                .join("recent_files.json");
        }
    }
    // 平台目录均不可得时的兜底：走 AppPaths 标准配置目录（cwd 降级标记由 AppPaths 提示），
    // 禁止回退相对 `config/`（打包 .app 从启动器打开时 cwd=`/` 会静默失败）
    crate::default_config_file_path("recent_files.json").into()
}

/// 原子写盘最近打开文件列表（同目录临时文件 + rename，避免中途断电写坏）
fn write_recent_files_atomic(recent: &[String]) {
    let Ok(json) = serde_json::to_string_pretty(recent) else {
        return;
    };
    let target = recent_files_path();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = target.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, json.as_bytes()).is_ok() {
        if std::fs::rename(&tmp, &target).is_err() {
            let _ = std::fs::write(&target, json.as_bytes());
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// 加载持久化的最近打开文件历史（优先读取用户配置目录，兼容旧版 `config/recent_files.json`，最多 10 条）
pub fn load_recent_files() -> Vec<String> {
    let primary = recent_files_path();
    let raw = std::fs::read_to_string(&primary)
        .or_else(|_| std::fs::read_to_string("config/recent_files.json"))
        .ok();
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .take(10)
        .collect()
}

/// 记录最近打开的文件路径并原子落盘至用户配置目录
pub fn record_recent_file(recent: &mut Vec<String>, path: &str) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    recent.retain(|p| p != trimmed);
    recent.insert(0, trimmed.to_string());
    recent.truncate(10);
    write_recent_files_atomic(recent);
}

/// 清空最近打开的文件历史并同步落盘
pub fn clear_recent_files(recent: &mut Vec<String>) {
    recent.clear();
    write_recent_files_atomic(recent);
}

/// 统一桌面端文件打开路由：按后缀自动分流参数化模型、参考底模或 AI 工艺条件/批量设备表
pub fn open_or_route_local_file(app: &mut PvStudioApp, raw_path: &str) -> bool {
    let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return false;
    }
    let p = std::path::Path::new(trimmed);
    if !p.exists() {
        app.engine.status_message = format!("打开失败：文件不存在（{trimmed}）");
        return false;
    }
    if p.is_dir() {
        let models = scan_model_files_in_dir(p, 6);
        let ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
        if !models.is_empty() || !ref_meshes.is_empty() {
            let model_cnt = models.len();
            let mesh_cnt = ref_meshes.len();
            app.dialogs.project_dialog = Some(ProjectDialog::ProjectFileIo {
                scanned_files: scan_local_pvdoc_files(),
                folder_path: trimmed.to_string(),
                folder_scanned_files: models,
                folder_ref_meshes: ref_meshes,
                ref_mesh_scale: 1.0,
            });
            app.engine.status_message = format!(
                "已扫描目录「{trimmed}」：发现 {model_cnt} 个参数化模型、{mesh_cnt} 个参考底模，请在列表中选择打开"
            );
            return true;
        }
        let conds = pv_ai::planner::batch_build::collect_batch_spec_files(p, 4);
        if !conds.is_empty() {
            let paths: Vec<String> = conds
                .into_iter()
                .map(|c| c.to_string_lossy().into_owned())
                .collect();
            app.ui.show_inspector_panel = true;
            app.ui.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
            crate::ai_file_ingest::ingest_batch_files_into_ai_chat(app, &paths);
            return true;
        }
        app.engine.status_message = format!("所选目录中未发现支持的条件文件或模型：{trimmed}");
        return false;
    }
    if is_reference_mesh_file(p) {
        let outcome = match app.engine.try_dispatch(EngineCommand::LoadReferenceMesh {
            path: trimmed.to_string(),
            scale: 1.0,
        }) {
            Ok(outcome) => outcome,
            Err(err) => pv_engine::CommandOutcome {
                ok: false,
                message: err.to_string(),
                active_tab: app.engine.active_tab,
                scene_revision: 0,
            },
        };
        if outcome.ok {
            record_recent_file(&mut app.io.recent_files, trimmed);
        }
        return outcome.ok;
    }
    if crate::ai_file_ingest::is_ai_condition_file(p) {
        app.ui.show_inspector_panel = true;
        app.ui.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
        crate::ai_file_ingest::ingest_file_into_ai_chat(app, trimmed);
        record_recent_file(&mut app.io.recent_files, trimmed);
        return true;
    }
    let outcome = match app.engine.try_dispatch_export(ExportCommand::LoadDocument {
        path: trimmed.to_string(),
    }) {
        Ok(outcome) => outcome,
        Err(err) => pv_engine::CommandOutcome {
            ok: false,
            message: err.to_string(),
            active_tab: app.engine.active_tab,
            scene_revision: 0,
        },
    };
    if outcome.ok {
        record_recent_file(&mut app.io.recent_files, trimmed);
    }
    outcome.ok
}

/// 扫描本地 `projects/`、`output/` 与 `backups/` 目录下的 `.pvdoc` 与 `.ghpv` 项目文件
pub fn scan_local_pvdoc_files() -> Vec<String> {
    let mut found = Vec::new();
    for dir in ["projects", "output", "backups"] {
        found.extend(scan_model_files_in_dir(std::path::Path::new(dir), 3));
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::{
        AsyncNativePicker, ExportPreferences, NativePickTarget, derive_ghpv_path,
        ensure_pvdoc_extension, normalize_export_root,
    };

    /// 旧版相对默认值 `output` 读入时必须映射到 AppPaths 标准导出目录（cwd=`/` 静默失败修复）
    #[test]
    fn normalize_export_root_maps_legacy_relative_default() -> Result<(), String> {
        let resolved = crate::default_output_file_path("");
        assert_eq!(normalize_export_root(""), resolved);
        assert_eq!(normalize_export_root("output"), resolved);
        assert_eq!(normalize_export_root("  output  "), resolved);
        assert_eq!(normalize_export_root("custom_out"), "custom_out");
        assert!(
            std::path::Path::new(normalize_export_root("").as_str()).is_absolute(),
            "默认导出根必须绝对路径，实际 {}",
            normalize_export_root("")
        );
        Ok(())
    }

    #[test]
    fn ensure_pvdoc_extension_appends_and_guards_ghpv() {
        assert_eq!(
            ensure_pvdoc_extension("projects/V101"),
            "projects/V101.pvdoc"
        );
        assert_eq!(
            ensure_pvdoc_extension("projects/V101.pvdoc"),
            "projects/V101.pvdoc"
        );
        assert_eq!(
            ensure_pvdoc_extension("projects/V101.GHPV"),
            "projects/V101.pvdoc"
        );
    }

    #[test]
    fn export_preferences_roundtrip_serde() -> Result<(), String> {
        let prefs = ExportPreferences {
            output_dir: "custom_out".to_string(),
            check_full_vacuum: true,
            ..Default::default()
        };
        let raw = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
        let parsed: ExportPreferences = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        assert_eq!(parsed.output_dir, "custom_out");
        assert!(parsed.check_full_vacuum);
        Ok(())
    }

    #[test]
    fn derive_ghpv_path_handles_case_insensitive_extensions() {
        assert_eq!(derive_ghpv_path("output/V101.pvdoc"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.PVDOC"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.stp"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.STEP"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.GHPV"), "output/V101.GHPV");
        assert_eq!(derive_ghpv_path("  output/V101  "), "output/V101.ghpv");
    }

    #[test]
    fn async_native_picker_tracks_completion_and_cancellation_without_blocking() {
        let picker = AsyncNativePicker::default();
        assert!(!picker.is_busy());
        assert_eq!(picker.poll(), None);

        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        picker.start_with_runner(NativePickTarget::ModelFile, move || {
            let _ = gate_rx.recv();
            Some("projects/demo.pvdoc".to_string())
        });
        assert!(picker.is_busy());
        assert_eq!(picker.poll(), None);

        // 并发期间重复启动应被忽略，保持首个任务目标
        picker.start_with_runner(NativePickTarget::Folder, || Some("ignored".to_string()));
        let _ = gate_tx.send(());

        let mut got = None;
        for _ in 0..100 {
            if let Some(res) = picker.poll() {
                got = Some(res);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            got,
            Some((
                NativePickTarget::ModelFile,
                Some("projects/demo.pvdoc".to_string())
            ))
        );
        assert!(!picker.is_busy());

        // 取消路径（返回 None）也应正常释放 busy 状态
        picker.start_with_runner(NativePickTarget::Folder, || None);
        let mut canceled = None;
        for _ in 0..100 {
            if let Some(res) = picker.poll() {
                canceled = Some(res);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(canceled, Some((NativePickTarget::Folder, None)));
        assert!(!picker.is_busy());
    }

    #[test]
    fn scan_dir_finds_models_and_reference_meshes() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pvstudio_scan_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("V101.pvdoc"), b"{}").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("E201.ghpv"), b"zip").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("base.stl"), b"solid").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("notes.txt"), b"ignore").map_err(|e| e.to_string())?;

        let models = super::scan_model_files_in_dir(&dir, 2);
        let meshes = super::scan_reference_mesh_files_in_dir(&dir, 2);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(models.len(), 2);
        assert_eq!(meshes.len(), 1);
        Ok(())
    }
}
