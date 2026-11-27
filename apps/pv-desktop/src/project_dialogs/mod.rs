//! 项目工况技术特性表、GB/T 150 材料库选择器、14 列报价与单价配置、BOM 明细与 CAPP 工艺过程卡可视弹窗
//!
//! 对齐高惠说明书 4.1 节（技术特性表 + 材料库）与湖阳工业 14 列报价、BOM 溯源及 CAPP 制造工艺卡全流程闭环。

mod capp_strength;
mod file_io;
mod tech_quote_bom;

pub use file_io::{
    AsyncNativePicker, NativePickTarget, clear_recent_files, is_reference_mesh_file,
    is_supported_model_file, load_recent_files, open_or_route_local_file, scan_local_pvdoc_files,
    scan_model_files_in_dir, scan_reference_mesh_files_in_dir,
};

use crate::PvStudioApp;
use egui::Context;
use pv_engine::{
    CappProcessCard, DxfExportOptions, EngineCommand, MediumHazardGroup, PricingProfile,
    QuoteReport, StepExportOptions, StrengthCalcReport,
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
    CappAndWelds {
        cache: Option<Box<CappWeldsCache>>,
    },
    /// GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书弹窗
    StrengthCalc {
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
        cache: Option<Box<StrengthCalcCache>>,
    },
    /// 2D DXF 工程图 & STEP AP214 三维装配与全套交付包导出配置弹窗
    ExportConfig {
        bundle_dir: String,
        high_hazard_medium: bool,
        dxf_path: String,
        dxf_opts: DxfExportOptions,
        step_path: String,
        step_opts: StepExportOptions,
    },
    /// 本地 .pvdoc / .ghpv 项目文件保存、打开、原生文件夹浏览与外部 .stl/.obj 参考底模导入弹窗
    ProjectFileIo {
        save_path: String,
        load_path: String,
        scanned_files: Vec<String>,
        folder_path: String,
        folder_scanned_files: Vec<String>,
        folder_ref_meshes: Vec<String>,
        ref_mesh_scale: f32,
        picker: AsyncNativePicker,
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
    pub active_tab: usize,
    pub scene_revision: u64,
    pub profile: PricingProfile,
    pub report: Option<Arc<QuoteReport>>,
}

/// 高惠 BOM 弹窗缓存
#[derive(Debug, Clone)]
pub struct BomDialogCache {
    pub active_tab: usize,
    pub scene_revision: u64,
    pub equipment_name: String,
    pub report: Option<Arc<QuoteReport>>,
}

/// CAPP 工艺卡与焊缝汇总弹窗缓存
#[derive(Debug, Clone)]
pub struct CappWeldsCache {
    pub active_tab: usize,
    pub scene_revision: u64,
    pub data: Option<(Arc<CappProcessCard>, Arc<QuoteReport>)>,
}

/// GB/T 150 强度校核弹窗缓存
#[derive(Debug, Clone)]
pub struct StrengthCalcCache {
    pub active_tab: usize,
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
pub(super) struct ProjectDialogFrameState {
    pub keep_open: bool,
    pub close_clicked: bool,
    pub cmds: Vec<EngineCommand>,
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

/// 渲染当前打开的项目/报价/BOM/CAPP 业务弹窗
pub fn show_project_dialog(app: &mut PvStudioApp, ctx: &Context, esc_pressed: bool) {
    let Some(mut dlg) = app.project_dialog.take() else {
        return;
    };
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
                ) {
                    frame.close_clicked = true;
                }
            }
            ProjectDialog::CodeHandbook(state) => {
                crate::handbook_dialog::show_code_handbook_window(
                    app,
                    ctx,
                    &mut frame.keep_open,
                    state,
                );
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

    let mut saved_doc = false;
    for c in frame.cmds {
        if matches!(c, EngineCommand::SaveDocument { .. }) {
            saved_doc = true;
        }
        app.engine.dispatch(c);
    }
    if saved_doc
        && app.engine.current().is_some_and(|t| !t.doc.dirty)
        && let Some(after_close) = app.pending_after_save_close.take()
    {
        frame.close_clicked = true;
        match after_close {
            crate::PendingCloseAction::CloseTab(idx) => {
                app.engine.close_tab(idx);
                app.active_dialog = None;
                app.viewport_context_menu = None;
            }
            crate::PendingCloseAction::ExitApp => {
                if app.engine.tabs.iter().any(|t| t.doc.dirty) {
                    app.pending_close_action = Some(crate::PendingCloseAction::ExitApp);
                } else {
                    app.allow_force_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
    if frame.rescan_local_files
        && let ProjectDialog::ProjectFileIo { scanned_files, .. } = &mut dlg
    {
        *scanned_files = scan_local_pvdoc_files();
    }
    if let Some(msg) = frame.toast_msg {
        app.engine.status_message = msg;
    }
    if let Some(report) = frame.open_formula_report {
        app.active_dialog = Some(crate::dialogs::ActiveDialog::FormulaCalcView {
            report,
            math_mode: true,
            decimals: 2,
            export_hint: String::new(),
        });
    }
    if frame.keep_open && !frame.close_clicked {
        app.project_dialog = Some(dlg);
    } else if matches!(dlg, ProjectDialog::ProjectFileIo { .. }) {
        app.pending_after_save_close = None;
    }
}

pub(super) fn write_utf8_csv(path: &str, content: &str) -> String {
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
