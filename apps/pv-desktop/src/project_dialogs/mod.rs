//! 项目工况技术特性表、GB/T 150 材料库选择器、14 列报价与单价配置、BOM 明细与 CAPP 工艺过程卡可视弹窗
//!
//! 覆盖项目技术特性表、14 列报价、BOM 溯源、强度校核、CAPP 制造工艺卡及导出工作区管理全流程。

mod capp_strength;
mod file_io;
mod tech_quote_bom;
#[cfg(test)]
mod tech_quote_bom_tests;
pub(crate) mod tech_spec_dialog;

/// 仅限 crate 内复用的用户配置目录定位（AI 偏好文件同目录落盘）
pub(crate) use file_io::recent_files_path;
pub use file_io::{
    AsyncNativePicker, ExportPreferences, NativePickTarget, clear_recent_files,
    ensure_ghpv_extension, ensure_pvdoc_extension, is_reference_mesh_file, is_supported_model_file,
    load_export_preferences, load_recent_files, open_or_route_local_file, record_recent_file,
    save_export_preferences, scan_local_pvdoc_files, scan_model_files_in_dir,
    scan_reference_mesh_files_in_dir,
};

use crate::PvStudioApp;
use crate::dialog_helpers::{DialogAction, cad_modal_dialog, dialog_footer_buttons_ui};
use egui::{Context, RichText};
use pv_engine::{
    CappProcessCard, DxfExportOptions, MediumHazardGroup, PricingProfile, QuoteReport,
    StepExportOptions, StrengthCalcReport,
};
use pv_model::ProjectMeta;
use std::sync::Arc;

/// 第二批可视化业务与工程弹窗
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum ProjectDialog {
    /// 可编辑技术特性表 + GB/T 150 材料库选择器
    TechSpecAndMaterial {
        meta: ProjectMeta,
        mat_query: String,
    },
    /// 湖阳 14 列报价单 + PricingProfile 在线配置弹窗
    Quote14 {
        profile: PricingProfile,
        show_profile_editor: bool,
        cache: Option<Box<Quote14Cache>>,
    },
    /// 高惠风格 BOM 物料明细、材料采购汇总与管口成套表弹窗
    BomTable {
        active_tab: BomViewTab,
        filter_text: String,
        cache: Option<Box<BomDialogCache>>,
    },
    /// 规则驱动 CAPP 制造工艺过程卡 & 焊缝分类汇总弹窗
    CappAndWelds { cache: Option<Box<CappWeldsCache>> },
    /// GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书弹窗
    StrengthCalc {
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
        cache: Option<Box<StrengthCalcCache>>,
    },
    /// 2D DXF 工程图、STEP AP214 三维装配、默认导出目录及交付包配置弹窗
    ExportConfig {
        bundle_dir: String,
        output_dir: String,
        high_hazard_medium: bool,
        check_full_vacuum: bool,
        dxf_path: String,
        dxf_opts: DxfExportOptions,
        step_path: String,
        step_opts: StepExportOptions,
    },
    /// 工作区目录扫描、最近打开与只读 .stl/.obj 参考底模管理弹窗
    ProjectFileIo {
        scanned_files: Vec<String>,
        folder_path: String,
        folder_scanned_files: Vec<String>,
        folder_ref_meshes: Vec<String>,
        ref_mesh_scale: f32,
    },
    /// 2D 工程施工图 / 3D 直出筒体环纵焊缝展开图实时矢量预览弹窗
    Drawing2DPreview(Box<crate::drawing_2d_preview::Drawing2DPreviewState>),
    /// 设备主材预设弹窗（借鉴 VCAD `mainmt`，新建元件自动向下继承）
    MaterialPresetEditor(pv_model::MaterialPreset),
    /// 工程规范速查工具箱（GB/T 150.2 厚度分组许用应力/弹模、SCH壁厚、法兰MAWP、油漆保温与液位容积）
    CodeHandbook(crate::handbook_dialog::CodeHandbookState),
    /// 企业数据库管理中心（自定义 `.pvedb`：企业档案、焊评库、持证库、自定义元件复用库与合规审计）
    EnterpriseDb(Box<crate::enterprise_db_dialog::EnterpriseDbDialogState>),
}

/// 14 列报价单弹窗缓存
#[derive(Debug, Clone)]
pub struct Quote14Cache {
    pub tab_uid: u64,
    pub scene_revision: u64,
    pub profile: PricingProfile,
    pub report: Option<Arc<QuoteReport>>,
}

/// 高惠 BOM 弹窗缓存
#[derive(Debug, Clone)]
pub struct BomDialogCache {
    pub tab_uid: u64,
    pub scene_revision: u64,
    pub equipment_name: String,
    pub report: Option<Arc<QuoteReport>>,
}

/// CAPP 工艺卡与焊缝汇总弹窗缓存
#[derive(Debug, Clone)]
pub struct CappWeldsCache {
    pub tab_uid: u64,
    pub scene_revision: u64,
    pub data: Option<(Arc<CappProcessCard>, Arc<QuoteReport>)>,
}

/// GB/T 150 强度校核弹窗缓存
#[derive(Debug, Clone)]
pub struct StrengthCalcCache {
    pub tab_uid: u64,
    pub scene_revision: u64,
    pub hazard_group: MediumHazardGroup,
    pub check_full_vacuum: bool,
    pub report: Arc<StrengthCalcReport>,
}

/// 高惠风格 BOM 三视图切换页签
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BomViewTab {
    /// 零部件明细表（按高惠三大结构分组 + 分组小计 + 整机合计）
    #[default]
    DetailBySection,
    /// 材料采购汇总表（按材料牌号与分类归并 + 占净重比）
    MaterialSummary,
    /// 管口成套明细表（按管口位号 N1/N2/M1 分组含螺栓与加长螺栓）
    NozzleGrouped,
}

/// 业务弹窗单帧共享状态（供各业务子模块复用）
#[derive(Default)]
pub(crate) struct ProjectDialogFrameState {
    pub keep_open: bool,
    pub close_clicked: bool,
    pub cmds: Vec<pv_engine::AppCommand>,
    pub toast_msg: Option<String>,
    pub open_formula_report: Option<pv_engine::FormulaReport>,
    pub rescan_local_files: bool,
}

pub(super) fn clamp_dialog_size(ctx: &Context, w: f32, h: f32) -> [f32; 2] {
    let screen = ctx.content_rect().size();
    [
        w.min((screen.x - 28.0).max(480.0)),
        h.min((screen.y - 56.0).max(340.0)),
    ]
}

fn project_dialog_edit_signature(dlg: &ProjectDialog) -> Option<String> {
    match dlg {
        ProjectDialog::TechSpecAndMaterial { meta, mat_query } => {
            Some(format!("{meta:?}|{mat_query}"))
        }
        ProjectDialog::Quote14 { profile, .. } => Some(format!("{profile:?}")),
        ProjectDialog::MaterialPresetEditor(preset) => Some(format!("{preset:?}")),
        _ => None,
    }
}

/// 渲染当前打开的项目/报价/BOM/CAPP 业务弹窗
pub fn show_project_dialog(app: &mut PvStudioApp, ctx: &Context, esc_pressed: bool) {
    // 项目级弹窗的脏数据跟踪：只把文本输入/删除计为编辑（主材预设一键套用等
    // 非文本编辑路径由弹窗内自行置位），打开首帧不计；复用
    // 使用独立的 confirm_discard_project_dialog，避免与参数弹窗确认状态机互相干扰。
    if app.dialogs.project_dialog.is_some() {
        if app.dialogs.project_dialog_was_open {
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
                app.dialogs.project_dialog_dirty = true;
            }
        } else {
            app.dialogs.project_dialog_was_open = true;
            app.dialogs.project_dialog_dirty = false;
        }
    } else {
        app.dialogs.project_dialog_was_open = false;
        app.dialogs.project_dialog_dirty = false;
    }

    let Some(mut dlg) = app.dialogs.project_dialog.take() else {
        return;
    };
    let dialog_before = project_dialog_edit_signature(&dlg);
    let mut frame = ProjectDialogFrameState {
        keep_open: true,
        close_clicked: esc_pressed,
        cmds: Vec::new(),
        toast_msg: None,
        open_formula_report: None,
        rescan_local_files: false,
    };

    if !tech_quote_bom::try_show_tech_quote_bom(&mut dlg, app, ctx, &mut frame)
        && !capp_strength::try_show_capp_strength(&mut dlg, app, ctx, &mut frame)
        && !file_io::try_show_export_and_file_io(&mut dlg, app, ctx, &mut frame)
    {
        match &mut dlg {
            ProjectDialog::Drawing2DPreview(state) => {
                crate::drawing_2d_preview::show_drawing_2d_preview_window(
                    app,
                    ctx,
                    &mut frame.keep_open,
                    clamp_dialog_size(ctx, 1060.0, 690.0),
                    state,
                    &mut frame.cmds,
                );
            }
            ProjectDialog::MaterialPresetEditor(preset) => {
                if crate::handbook_dialog::show_material_preset_window(
                    ctx,
                    &mut frame.keep_open,
                    preset,
                    &mut frame.cmds,
                    &mut app.dialogs.project_dialog_dirty,
                ) {
                    frame.close_clicked = true;
                }
            }
            ProjectDialog::CodeHandbook(state) => {
                if crate::handbook_dialog::show_code_handbook_window(
                    app,
                    ctx,
                    &mut frame.keep_open,
                    state,
                ) {
                    frame.close_clicked = true;
                    app.trigger_registered_command(ctx, "edit.batch_liquid_insulation");
                }
            }
            ProjectDialog::EnterpriseDb(state) => {
                if crate::enterprise_db_dialog::show_enterprise_db_window(
                    app,
                    ctx,
                    &mut frame.keep_open,
                    clamp_dialog_size(ctx, 940.0, 610.0),
                    state,
                    &mut frame.cmds,
                    &mut frame.toast_msg,
                ) {
                    frame.close_clicked = true;
                }
            }
            _ => {}
        }
    }

    if app.dialogs.project_dialog_was_open
        && matches!(
            &dlg,
            ProjectDialog::TechSpecAndMaterial { .. }
                | ProjectDialog::Quote14 { .. }
                | ProjectDialog::MaterialPresetEditor(_)
        )
        && project_dialog_edit_signature(&dlg) != dialog_before
    {
        app.dialogs.project_dialog_dirty = true;
    }
    let mut saved_doc = false;
    for c in frame.cmds.drain(..) {
        if let pv_engine::AppCommand::Export(pv_engine::ExportCommand::SaveDocument { ref path }) =
            c
        {
            saved_doc = true;
            record_recent_file(&mut app.io.recent_files, path);
        }
        match c {
            pv_engine::AppCommand::Export(export_cmd) => app.dispatch_or_confirm_export(export_cmd),
            pv_engine::AppCommand::Core(core_cmd) => {
                app.dispatch_core_command(core_cmd);
            }
            pv_engine::AppCommand::Ai(ai_cmd) => match ai_cmd {},
        }
    }
    if saved_doc && app.engine.current().is_some_and(|t| !t.doc.dirty) {
        app.advance_pending_close_after_save(ctx);
    }
    if frame.rescan_local_files
        && let ProjectDialog::ProjectFileIo { scanned_files, .. } = &mut dlg
    {
        *scanned_files = scan_local_pvdoc_files();
    }
    if let Some(msg) = frame.toast_msg.take() {
        app.engine.status_message = msg;
    }
    if let Some(report) = frame.open_formula_report.take() {
        app.open_active_dialog(crate::dialogs::ActiveDialog::new_formula_calculator(
            report, 2,
        ));
    }
    finalize_project_dialog_frame(app, ctx, dlg, &mut frame);
}

/// 结算单帧项目级弹窗提交、关闭与脏状态丢弃确认（供主渲染循环与无头单测共用）
pub(crate) fn finalize_project_dialog_frame(
    app: &mut PvStudioApp,
    ctx: &Context,
    dlg: ProjectDialog,
    frame: &mut ProjectDialogFrameState,
) {
    // Esc / × / 取消 关闭前，若表单已编辑则复用统一的丢弃确认
    // （覆盖：技术特性表、14 列报价单、设备主材预设——票4 X5 补齐后两个弹窗）。
    let needs_discard_confirm = project_dialog_needs_discard_confirm(&dlg);
    if needs_discard_confirm
        && (frame.close_clicked || !frame.keep_open)
        && app.dialogs.project_dialog_dirty
        && !app.dialogs.confirm_discard_project_dialog
    {
        frame.close_clicked = false;
        frame.keep_open = true;
        app.dialogs.confirm_discard_project_dialog = true;
    }
    if needs_discard_confirm && app.dialogs.confirm_discard_project_dialog {
        // 确认框打开期间强制维持底层项目弹窗开启，防止再次按 Esc 或点 × 绕过确认丢弃编辑
        frame.close_clicked = false;
        frame.keep_open = true;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.dialogs.confirm_discard_project_dialog = false;
        } else {
            let mut confirm_open = true;
            let action = cad_modal_dialog(
                ctx,
                "pv_overlay_discard_project_dialog",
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
                app.dialogs.confirm_discard_project_dialog = false;
            } else {
                match action {
                    Some(DialogAction::ConfirmClose) => {
                        frame.close_clicked = true;
                        app.dialogs.project_dialog_dirty = false;
                        app.dialogs.confirm_discard_project_dialog = false;
                    }
                    Some(DialogAction::Cancel) => {
                        app.dialogs.confirm_discard_project_dialog = false;
                    }
                    _ => {}
                }
            }
        }
    }
    // 审图模式下报价单价「只读临时草稿测算」：
    // 「应用单价并重算」先弹确认；确认后仅使用临时草稿重算 14 列报价（不写入文档持久化配置）并置顶部横幅。
    if app.dialogs.confirm_review_quote_apply {
        frame.close_clicked = false;
        frame.keep_open = true;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            app.dialogs.confirm_review_quote_apply = false;
        } else {
            let mut confirm_open = true;
            let action = cad_modal_dialog(
                ctx,
                "pv_overlay_confirm_review_quote_apply",
                "确认临时草稿报价测算？",
                [470.0, 190.0],
                &mut confirm_open,
                |ui| {
                    ui.label(RichText::new(
                        "当前处于审图批注只读模式：将以临时草稿单价重算 14 列报价（不写入文档），顶部将常驻横幅注明。是否继续？",
                    ).size(11.8));
                },
                |ui| dialog_footer_buttons_ui(ui, false, false, "确认重算"),
            );
            if !confirm_open {
                app.dialogs.confirm_review_quote_apply = false;
            } else {
                match action {
                    Some(DialogAction::ConfirmClose) => {
                        app.dialogs.confirm_review_quote_apply = false;
                        if let ProjectDialog::Quote14 { profile, .. } = &dlg {
                            app.dispatch_core_command(pv_engine::EngineCommand::ComputeQuote {
                                profile_override: Some(profile.clone()),
                            });
                        }
                        app.dialogs.project_dialog_dirty = false;
                        app.review.quote_price_modified_in_review = true;
                        app.engine.status_message =
                            "审图模式下已按临时草稿单价重算 14 列报价（未写入文档）".to_string();
                    }
                    Some(DialogAction::Cancel) => {
                        app.dialogs.confirm_review_quote_apply = false;
                    }
                    _ => {}
                }
            }
        }
    }

    if frame.keep_open && !frame.close_clicked {
        app.dialogs.project_dialog = Some(dlg);
    } else {
        app.dialogs.project_dialog_was_open = false;
        app.dialogs.project_dialog_dirty = false;
        app.dialogs.confirm_discard_project_dialog = false;
        app.dialogs.confirm_review_quote_apply = false;
        if matches!(dlg, ProjectDialog::ProjectFileIo { .. }) {
            app.dialogs.pending_after_save_close = None;
        }
    }
}

/// 关闭前需要「放弃未保存修改」确认的项目级弹窗：
/// 技术特性表、14 列报价单与设备主材预设（表单缓冲未写回文档时关闭即丢失编辑）。
fn project_dialog_needs_discard_confirm(dlg: &ProjectDialog) -> bool {
    matches!(
        dlg,
        ProjectDialog::TechSpecAndMaterial { .. }
            | ProjectDialog::Quote14 { .. }
            | ProjectDialog::MaterialPresetEditor(_)
    )
}

pub(crate) fn write_utf8_csv(path: &str, content: &str) -> String {
    let p = std::path::Path::new(path);
    if let Some(parent) = p.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload: std::borrow::Cow<'_, str> =
        if path.to_ascii_lowercase().ends_with(".csv") && !content.starts_with('\u{feff}') {
            std::borrow::Cow::Owned(format!("\u{feff}{content}"))
        } else {
            std::borrow::Cow::Borrowed(content)
        };
    match std::fs::write(p, payload.as_bytes()) {
        Ok(()) => format!("已导出文件至 {path}（{} 字节）", payload.len()),
        Err(e) => format!("写出文件 {path} 失败：{e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::MaterialPreset;

    /// 关闭前丢弃确认须覆盖：技术特性表、14 列报价单与设备主材预设；
    /// 其余只读/导出类项目弹窗不拦截（票4 X5：报价与主材预设弹窗补齐脏数据确认）
    #[test]
    fn discard_confirm_covers_quote_and_material_preset_dialogs() {
        let mut preset_before = MaterialPreset::default();
        let signature_before = project_dialog_edit_signature(&ProjectDialog::MaterialPresetEditor(
            preset_before.clone(),
        ));
        preset_before.clad_layer.push_str("S31603");
        assert_ne!(
            signature_before,
            project_dialog_edit_signature(&ProjectDialog::MaterialPresetEditor(
                preset_before.clone()
            )),
            "非文本主材预设变更应进入脏状态签名"
        );
        let tech_spec = ProjectDialog::TechSpecAndMaterial {
            meta: ProjectMeta::default(),
            mat_query: String::new(),
        };
        let quote14 = ProjectDialog::Quote14 {
            profile: PricingProfile::default(),
            show_profile_editor: false,
            cache: None,
        };
        let material_preset = ProjectDialog::MaterialPresetEditor(MaterialPreset::default());
        let bom_table = ProjectDialog::BomTable {
            active_tab: BomViewTab::DetailBySection,
            filter_text: String::new(),
            cache: None,
        };
        let capp = ProjectDialog::CappAndWelds { cache: None };

        assert!(
            project_dialog_needs_discard_confirm(&tech_spec),
            "技术特性表弹窗需丢弃确认"
        );
        assert!(
            project_dialog_needs_discard_confirm(&quote14),
            "14 列报价单弹窗需丢弃确认"
        );
        assert!(
            project_dialog_needs_discard_confirm(&material_preset),
            "设备主材预设弹窗需丢弃确认"
        );
        assert!(
            !project_dialog_needs_discard_confirm(&bom_table),
            "BOM 明细弹窗为只读重算视图，不需丢弃确认"
        );
        assert!(
            !project_dialog_needs_discard_confirm(&capp),
            "CAPP 工艺卡弹窗为只读重算视图，不需丢弃确认"
        );
    }
}
