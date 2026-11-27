//! 工程交付包 / DXF / STEP 导出默认偏好、工作区目录扫描与系统原生文件交互

use super::{ProjectDialog, ProjectDialogFrameState};
use crate::PvStudioApp;
use crate::dialog_helpers::{cad_modal_dialog, gh_group_box};
use egui::{Color32, Context, Grid, RichText, ScrollArea, Stroke};
use pv_engine::{DxfExportOptions, DxfTextEncoding, EngineCommand, PaperSize, StepExportMode, StepExportOptions, StepUpAxis};
use pv_ui_kit::theme;
use std::sync::Arc;

/// 全局持久化的导出默认目录与预设（保存于 `config/export_prefs.json`）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExportPreferences {
    /// 默认导出根目录（例如 `output` 或用户选择的工程交付目录）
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
            output_dir: env_dir.unwrap_or_else(|| "output".to_string()),
            high_hazard_medium: false,
            check_full_vacuum: false,
            dxf_opts: DxfExportOptions::default(),
            step_opts: StepExportOptions::default(),
        }
    }
}

/// 从 `config/export_prefs.json` 读取全局导出默认设置
pub fn load_export_preferences() -> ExportPreferences {
    std::fs::read_to_string("config/export_prefs.json")
        .ok()
        .and_then(|raw| serde_json::from_str::<ExportPreferences>(&raw).ok())
        .unwrap_or_default()
}

/// 保存全局导出默认设置到 `config/export_prefs.json`
pub fn save_export_preferences(prefs: &ExportPreferences) -> Result<(), String> {
    let json = serde_json::to_string_pretty(prefs).map_err(|e| format!("序列化导出预设失败: {e}"))?;
    std::fs::create_dir_all("config").map_err(|e| format!("创建 config 目录失败: {e}"))?;
    std::fs::write("config/export_prefs.json", json.as_bytes())
        .map_err(|e| format!("写入 export_prefs.json 失败: {e}"))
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
            let picker_busy = app.native_picker.is_busy();
            let footer_action = cad_modal_dialog(
                ctx,
                "pv_dlg_file_io_1",
                "导出默认参数选项与工程交付输出配置",
                [740.0, 560.0],
                keep_open,
                |ui| {
                    gh_group_box(ui, "默认导出目录与全局交付规则", |ui| {
                        ui.label(
                            RichText::new("设置新建或一键导出工程包、2D DXF、STEP 与工艺卡时的默认输出文件夹及公共预设。")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("默认导出目录:");
                            ui.add(egui::TextEdit::singleline(output_dir).desired_width(380.0));
                            let pick_lbl = if picker_busy { "选择中…" } else { "浏览目录…" };
                            if ui.add_enabled(!picker_busy, egui::Button::new(pick_lbl)).clicked() {
                                app.trigger_native_pick_export_dir(ctx);
                            }
                            if ui.button("打开目录").clicked() {
                                let p = std::path::PathBuf::from(output_dir.trim());
                                PvStudioApp::open_directory_in_os(&p);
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
                            ui.add(egui::TextEdit::singleline(bundle_dir).desired_width(470.0));
                        });
                    });

                    ui.add_space(6.0);

                    gh_group_box(ui, "一、AutoCAD R12 (AC1009) 2D DXF 施工图默认配置（GB/T 14689-2008）", |ui| {
                        Grid::new("dxf_cfg_grid")
                            .num_columns(2)
                            .spacing([10.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("输出文件路径:");
                                ui.add(egui::TextEdit::singleline(dxf_path).desired_width(460.0));
                                ui.end_row();

                                ui.label("标准图幅:");
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut dxf_opts.paper_size, None, "自动匹配");
                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A0), "A0");
                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A1), "A1");
                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A2), "A2");
                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A3), "A3");
                                });
                                ui.end_row();

                                ui.label("出图比例:");
                                ui.horizontal(|ui| {
                                    ui.selectable_value(&mut dxf_opts.forced_scale, None, "自动匹配");
                                    for s in [10.0, 20.0, 25.0, 50.0] {
                                        ui.selectable_value(&mut dxf_opts.forced_scale, Some(s), format!("1:{s:.0}"));
                                    }
                                });
                                ui.end_row();

                                ui.label("字符编码:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut dxf_opts.encoding, DxfTextEncoding::Utf8, "UTF-8 中文工程字符");
                                    ui.radio_value(
                                        &mut dxf_opts.encoding,
                                        DxfTextEncoding::AutoCadUnicode,
                                        "AutoCAD/中望/浩辰 (\\U+XXXX)",
                                    );
                                    ui.radio_value(&mut dxf_opts.encoding, DxfTextEncoding::AsciiSafe, "纯 ASCII 回退");
                                });
                                ui.end_row();

                                ui.label("图纸语言:");
                                ui.horizontal(|ui| {
                                    for lang in pv_engine::DrawingLanguage::ALL {
                                        ui.selectable_value(&mut dxf_opts.language, lang, lang.label());
                                    }
                                });
                                ui.end_row();
                            });
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut dxf_opts.include_nozzle_orientation_view, "输出管口方位图");
                            ui.checkbox(&mut dxf_opts.include_unfold_sheet, "附加筒节展开排板与封头下料圆");
                            ui.checkbox(&mut dxf_opts.separate_nozzle_bom, "主体/管口明细表分离");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("导出 2D DXF").clicked() {
                                    let p = dxf_path.trim();
                                    if p.is_empty() {
                                        *toast_msg = Some("请先输入有效的 DXF 输出文件路径。".to_string());
                                    } else {
                                        cmds.push(EngineCommand::ExportDxf {
                                            path: p.to_string(),
                                            options: dxf_opts.clone(),
                                        });
                                    }
                                }
                                if ui.button("导出环纵焊缝展开图").clicked() {
                                    let tag = app
                                        .engine
                                        .current()
                                        .map(|t| t.doc.meta.equipment_tag.clone())
                                        .unwrap_or_else(|| "vessel".to_string());
                                    let path = app.export_file_path(&format!("{tag}_环纵焊缝展开图.dxf"));
                                    cmds.push(EngineCommand::ExportFabricationDxf {
                                        path,
                                        options: pv_engine::FabricationDxfOptions {
                                            paper_size: dxf_opts.paper_size,
                                            forced_scale: dxf_opts.forced_scale,
                                            encoding: dxf_opts.encoding,
                                            ..pv_engine::FabricationDxfOptions::default()
                                        },
                                    });
                                }
                            });
                        });
                    });

                    ui.add_space(6.0);

                    gh_group_box(ui, "二、ISO 10303-21 STEP AP214 三维装配默认配置", |ui| {
                        Grid::new("step_cfg_grid")
                            .num_columns(2)
                            .spacing([10.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("输出文件路径:");
                                ui.add(egui::TextEdit::singleline(step_path).desired_width(460.0));
                                ui.end_row();

                                ui.label("管束导出策略:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut step_opts.mode, StepExportMode::AssemblyInstanced, "装配引用复用（推荐）");
                                    ui.radio_value(&mut step_opts.mode, StepExportMode::PipingSimplified, "配管提资精简 (<2MB)");
                                    ui.radio_value(&mut step_opts.mode, StepExportMode::FullExpanded, "全量展开");
                                });
                                ui.end_row();

                                ui.label("向上坐标轴:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut step_opts.up_axis, StepUpAxis::ZUp, "Z 轴向上 (PDMS/AutoCAD)");
                                    ui.radio_value(&mut step_opts.up_axis, StepUpAxis::YUp, "Y 轴向上 (SolidWorks/Inventor)");
                                });
                                ui.end_row();

                                ui.label("构件过滤选项:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(&mut step_opts.main_components_only, "仅导出主体壳体");
                                    ui.checkbox(&mut step_opts.hide_bolts_gaskets, "省略垫片细节");
                                    ui.checkbox(&mut step_opts.hide_internals, "省略内部件(管束/塔盘/搅拌)");
                                });
                                ui.end_row();
                            });
                        ui.horizontal(|ui| {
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
                                        cmds.push(EngineCommand::ExportStep {
                                            path: p.to_string(),
                                            options: step_opts.clone(),
                                        });
                                    }
                                }
                            });
                        });
                    });
                },
                |ui| {
                    let mut action = ExportFooterAction::None;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("注：兼容归档包 (.ghpv) 请从「文件」菜单或「输出」功能区直接按系统保存框导出。")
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
                                        RichText::new("一键导出全套工程交付包").color(Color32::WHITE),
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
            match footer_action.unwrap_or(ExportFooterAction::None) {
                ExportFooterAction::Close => *close_clicked = true,
                ExportFooterAction::ExportBundle => {
                    let dir = bundle_dir.trim();
                    if dir.is_empty() {
                        *toast_msg = Some("请先输入有效的交付包输出目录。".to_string());
                    } else {
                        cmds.push(EngineCommand::ExportDeliveryBundle {
                            output_dir: dir.to_string(),
                            dxf_opts: dxf_opts.clone(),
                            step_opts: step_opts.clone(),
                            high_hazard_medium: *high_hazard_medium,
                            check_full_vacuum: *check_full_vacuum,
                        });
                    }
                }
                ExportFooterAction::SavePrefs => {
                    let out = output_dir.trim();
                    let new_prefs = ExportPreferences {
                        output_dir: if out.is_empty() {
                            "output".to_string()
                        } else {
                            out.to_string()
                        },
                        high_hazard_medium: *high_hazard_medium,
                        check_full_vacuum: *check_full_vacuum,
                        dxf_opts: dxf_opts.clone(),
                        step_opts: step_opts.clone(),
                    };
                    app.export_prefs = new_prefs.clone();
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
            let picker_busy = app.native_picker.is_busy();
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
                                        RichText::new("打开项目文件 (Ctrl+O)…").color(Color32::WHITE),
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
                        if !app.recent_files.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("最近打开（{} 条）：", app.recent_files.len()))
                                        .size(11.0)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                if ui.small_button("清空").clicked() {
                                    app.recent_files.clear();
                                    let _ = std::fs::remove_file("config/recent_files.json");
                                }
                            });
                            let recents = app.recent_files.clone();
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

                    gh_group_box(ui, "二、本地工作区默认目录 (projects/ · output/ · backups/)", |ui| {
                        ui.label(
                            RichText::new(format!("共发现 {} 个三维模型 (.pvdoc / .ghpv / .sc)：", scanned_files.len()))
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
                    });

                    ui.add_space(6.0);

                    gh_group_box(ui, "三、任意文件夹递归扫描 & 参考底模批量叠加（亦支持直接拖入主窗口）", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("目录路径:");
                            ui.add(
                                egui::TextEdit::singleline(folder_path)
                                    .hint_text("点击「浏览文件夹…」选择目录，或粘贴本地路径")
                                    .desired_width(270.0),
                            );
                            let pick_folder_lbl = if picker_busy { "选择中…" } else { "浏览文件夹…" };
                            if ui
                                .add_enabled(!picker_busy, egui::Button::new(pick_folder_lbl))
                                .clicked()
                            {
                                app.native_picker.start(NativePickTarget::Folder, ctx.clone());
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
                                    *toast_msg = Some(format!("目录不存在或不是文件夹：{}", folder_path.trim()));
                                }
                            }
                            if !folder_scanned_files.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(RichText::new("批量打开(≤12)").color(Color32::WHITE))
                                            .fill(theme::ACCENT_BLUE),
                                    )
                                    .clicked()
                            {
                                for fpath in folder_scanned_files.iter().take(12) {
                                    cmds.push(EngineCommand::LoadDocument {
                                        path: fpath.clone(),
                                    });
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
                            if !folder_ref_meshes.is_empty() && ui.small_button("全部叠加(≤6)").clicked() {
                                for mpath in folder_ref_meshes.iter().take(6) {
                                    cmds.push(EngineCommand::LoadReferenceMesh {
                                        path: mpath.clone(),
                                        scale: *ref_mesh_scale,
                                    });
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
                                                cmds.push(EngineCommand::LoadReferenceMesh {
                                                    path: mpath.clone(),
                                                    scale: *ref_mesh_scale,
                                                });
                                                *close_clicked = true;
                                            }
                                        });
                                    }
                                });
                        }
                    });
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
                NativePickTarget::SaveGhpv => {
                    save_ghpv_file_native(default_dir.as_deref(), &stem)
                }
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
            .map(|d| format!(" default location POSIX file \"{}\"", escape_applescript_str(d)))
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
            .map(|d| std::path::Path::new(d).join(default_name).to_string_lossy().into_owned())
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
fn recent_files_path() -> std::path::PathBuf {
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
    std::path::PathBuf::from("config/recent_files.json")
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
            app.project_dialog = Some(ProjectDialog::ProjectFileIo {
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
        let conds = pv_engine::batch_build::collect_batch_spec_files(p, 4);
        if !conds.is_empty() {
            let paths: Vec<String> = conds
                .into_iter()
                .map(|c| c.to_string_lossy().into_owned())
                .collect();
            app.show_inspector_panel = true;
            app.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
            crate::ai_file_ingest::ingest_batch_files_into_ai_chat(app, &paths);
            return true;
        }
        app.engine.status_message = format!("所选目录中未发现支持的条件文件或模型：{trimmed}");
        return false;
    }
    if is_reference_mesh_file(p) {
        let outcome = app
            .engine
            .dispatch_with_outcome(EngineCommand::LoadReferenceMesh {
                path: trimmed.to_string(),
                scale: 1.0,
            });
        if outcome.ok {
            record_recent_file(&mut app.recent_files, trimmed);
        }
        return outcome.ok;
    }
    if crate::ai_file_ingest::is_ai_condition_file(p) {
        app.show_inspector_panel = true;
        app.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
        crate::ai_file_ingest::ingest_file_into_ai_chat(app, trimmed);
        record_recent_file(&mut app.recent_files, trimmed);
        return true;
    }
    let outcome = app
        .engine
        .dispatch_with_outcome(EngineCommand::LoadDocument {
            path: trimmed.to_string(),
        });
    if outcome.ok {
        record_recent_file(&mut app.recent_files, trimmed);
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
        ensure_pvdoc_extension,
    };

    #[test]
    fn ensure_pvdoc_extension_appends_and_guards_ghpv() {
        assert_eq!(ensure_pvdoc_extension("projects/V101"), "projects/V101.pvdoc");
        assert_eq!(ensure_pvdoc_extension("projects/V101.pvdoc"), "projects/V101.pvdoc");
        assert_eq!(ensure_pvdoc_extension("projects/V101.GHPV"), "projects/V101.pvdoc");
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
            Some((NativePickTarget::ModelFile, Some("projects/demo.pvdoc".to_string())))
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
        let dir = std::env::temp_dir().join(format!(
            "pvstudio_scan_test_{}",
            std::process::id()
        ));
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
