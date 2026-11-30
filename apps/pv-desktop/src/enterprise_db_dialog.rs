//! 企业数据库管理中心（自定义 `.pvedb` 文件格式）
//!
//! 集成五大模块：
//! 1. 企业档案与图纸/BOM 表头模板；
//! 2. 焊接工艺评定库（PQR / WPS，依据 NB/T 47014-2023）；
//! 3. 人员持证资格库（焊工 TSG Z6002 / 无损检测 NB/T 47013 / 设计审批 TSG 07）；
//! 4. 自定义元件复用库（支持选中 3D 构件一键入库 + 一键复用插入当前设备）；
//! 5. `.pvedb` 自定义文件包读写、CSV 导出与当前设备焊评/持证实时合规审计。

use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::EngineCommand;
use pv_model::{
    EnterpriseDatabase, PersonnelCertRecord, ReusableComponentItem, WeldingPqrRecord,
    policy::csv_escape,
};
use pv_storage::app_paths::AppPaths;
use pv_storage::enterprise_store;
use pv_ui_kit::theme;
use std::fmt::Write as _;

/// 企业数据库管理中心 5 大页签
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnterpriseDbTab {
    #[default]
    Profile,
    WeldingPqr,
    PersonnelCerts,
    ReusableComponents,
    FileIoAndAudit,
}

/// 企业数据库管理中心弹窗状态
#[derive(Debug, Clone)]
pub struct EnterpriseDbDialogState {
    pub db: EnterpriseDatabase,
    pub db_path: String,
    pub active_tab: EnterpriseDbTab,
    pub pqr_query: String,
    pub cert_query: String,
    pub comp_query: String,
    pub comp_category: String,
    pub capture_code: String,
    pub capture_drawing_no: String,
    pub capture_notes: String,
    /// 用户显式勾选确认已替换示例种子数据为企业真实记录后，才允许解除 `is_sample_seed` 标记
    pub confirm_production_db: bool,
}

impl EnterpriseDbDialogState {
    /// 从磁盘 `.pvedb`（或旧版 JSON 迁移）加载并合并当前文档的企业表头配置
    #[must_use]
    pub fn load_for_app(app: &PvStudioApp) -> Self {
        let paths = AppPaths::resolve();
        let db_path = paths.config_dir.join("enterprise_db.pvedb");
        let legacy_profile = std::env::current_dir()
            .ok()
            .map(|cwd| cwd.join("config").join("enterprise_profile.json"))
            .or_else(|| {
                std::env::current_exe().ok().and_then(|e| {
                    e.parent()
                        .map(|d| d.join("config").join("enterprise_profile.json"))
                })
            });
        let outcome = enterprise_store::load_or_default(&db_path, legacy_profile.as_deref());
        let mut db = outcome.db;
        // 旧相对路径历史库兼容迁移：先备份标记再复制到新目录，失败回退旧路径（绝不丢数据）
        let db_path = migrate_legacy_relative_db(&db_path);
        // 仅用当前文档表头补齐全局档案中的空白字段，避免单项目表头反向覆盖全局 .pvedb 档案
        if let Some(tab) = app.engine.current()
            && tab.doc.meta.extra_params.contains_key("__enterprise")
        {
            let doc_prof = tab.doc.enterprise_profile();
            if db.profile.company_name.trim().is_empty() {
                db.profile.company_name = doc_prof.company_name;
            }
            if db.profile.project_name.trim().is_empty() {
                db.profile.project_name = doc_prof.project_name;
            }
            if db.profile.unit_name.trim().is_empty() {
                db.profile.unit_name = doc_prof.unit_name;
            }
            if db.profile.contract_no.trim().is_empty() {
                db.profile.contract_no = doc_prof.contract_no;
            }
            if db.profile.drawing_no.trim().is_empty() {
                db.profile.drawing_no = doc_prof.drawing_no;
            }
            if db.profile.revision.trim().is_empty() {
                db.profile.revision = doc_prof.revision;
            }
        }
        let next_idx = db.custom_components.len() + 1;
        let confirm_production_db = !db.is_sample_seed;
        Self {
            db,
            db_path: db_path.display().to_string(),
            active_tab: EnterpriseDbTab::Profile,
            pqr_query: String::new(),
            cert_query: String::new(),
            comp_query: String::new(),
            comp_category: String::new(),
            capture_code: format!("HY-COMP-{next_idx:03}"),
            capture_drawing_no: format!("HY-MOD-{next_idx:02}"),
            capture_notes: String::new(),
            confirm_production_db,
        }
    }
}

/// 渲染企业数据库管理中心（`.pvedb`）主弹窗，返回是否请求关闭
pub fn show_enterprise_db_window(
    app: &mut PvStudioApp,
    ctx: &Context,
    keep_open: &mut bool,
    default_size: [f32; 2],
    state: &mut EnterpriseDbDialogState,
    cmds: &mut Vec<pv_engine::AppCommand>,
    toast_msg: &mut Option<String>,
) -> bool {
    let mut close_clicked = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    crate::dialog_helpers::cad_modal_window_canvas(
        ctx,
        "pv_dlg_enterprise_db",
        "企业数据库管理中心 (.pvedb) — 企业档案 · 焊评库 · 持证库 · 自定义元件复用",
        default_size,
        keep_open,
        |ui| {
            // 顶部摘要条
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "库名：{} | 格式：.pvedb v{} | 焊评：{} 条 | 持证：{} 人 | 复用元件：{} 个",
                                state.db.db_name,
                                state.db.schema_version,
                                state.db.pqr_library.len(),
                                state.db.cert_library.len(),
                                state.db.custom_components.len(),
                            ))
                            .size(11.2)
                            .strong()
                            .color(theme::ACCENT_DARK),
                        );
                    });
                });
            if let Some(warn) = &state.db.load_warning {
                ui.label(
                    RichText::new(format!("⚠ {warn}"))
                        .size(11.0)
                        .strong()
                        .color(Color32::from_rgb(198, 46, 46)),
                );
            } else if state.db.is_sample_seed {
                ui.label(
                    RichText::new("ℹ 当前为内置示例种子库（演示数据，不作为正式制造准入依据），请核对并保存为企业正式 .pvedb")
                        .size(11.0)
                        .strong()
                        .color(Color32::from_rgb(186, 102, 16)),
                );
            }
            ui.add_space(4.0);

            // 五大页签切换
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut state.active_tab,
                    EnterpriseDbTab::Profile,
                    "1. 企业与表头档案",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    EnterpriseDbTab::WeldingPqr,
                    "2. 焊评库 (PQR/WPS)",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    EnterpriseDbTab::PersonnelCerts,
                    "3. 持证库 (焊工/NDT)",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    EnterpriseDbTab::ReusableComponents,
                    "4. 自定义元件复用库",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    EnterpriseDbTab::FileIoAndAudit,
                    "5. .pvedb 打包与合规审计",
                );
            });
            ui.separator();

            match state.active_tab {
                EnterpriseDbTab::Profile => render_profile_tab(ui, &mut state.db),
                EnterpriseDbTab::WeldingPqr => render_pqr_tab(ui, state),
                EnterpriseDbTab::PersonnelCerts => render_cert_tab(ui, state),
                EnterpriseDbTab::ReusableComponents => {
                    render_reusable_components_tab(app, ui, state, cmds, toast_msg);
                }
                EnterpriseDbTab::FileIoAndAudit => {
                    render_file_io_and_audit_tab(app, ui, state, toast_msg);
                }
            }

            ui.separator();
            if state.db.is_sample_seed {
                ui.checkbox(
                    &mut state.confirm_production_db,
                    RichText::new("我确认已将示例焊评/持证替换为企业真实记录（勾选后保存将解除示例种子库标记）")
                        .size(11.0)
                        .color(Color32::from_rgb(186, 102, 16)),
                );
            }
            ui.horizontal(|ui| {
                if ui.button("保存 .pvedb 企业库").clicked() {
                    if state.confirm_production_db {
                        state.db.is_sample_seed = false;
                    }
                    state.db.load_warning = None;
                    match enterprise_store::save(&state.db_path, &state.db) {
                        Ok(bytes) => {
                            let suffix = if state.db.is_sample_seed {
                                "（仍保留示例库标记，待勾选确认真实记录后解除）"
                            } else {
                                ""
                            };
                            *toast_msg = Some(format!(
                                "已保存企业数据库至 {}（{bytes} 字节）{suffix}",
                                state.db_path
                            ));
                        }
                        Err(e) => *toast_msg = Some(e),
                    }
                }
                if ui.button("重新加载 .pvedb").clicked() {
                    let outcome = enterprise_store::load(&state.db_path);
                    if let Some(warn) = &outcome.load_warning {
                        *toast_msg = Some(warn.clone());
                    }
                    state.confirm_production_db = !outcome.db.is_sample_seed;
                    state.db = outcome.db;
                    if outcome.load_warning.is_none() {
                        *toast_msg = Some(format!("已加载企业数据库：{}", state.db_path));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("关闭").clicked() {
                        close_clicked = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("应用企业表头并保存 .pvedb").color(Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        if state.confirm_production_db {
                            state.db.is_sample_seed = false;
                        }
                        state.db.load_warning = None;
                        match enterprise_store::save(&state.db_path, &state.db) {
                            Ok(bytes) => {
                                let suffix = if state.db.is_sample_seed {
                                    "（示例库标记未解除）"
                                } else {
                                    ""
                                };
                                *toast_msg = Some(format!(
                                    "已保存 .pvedb（{bytes} 字节）并同步企业表头至当前文档{suffix}"
                                ));
                            }
                            Err(e) => *toast_msg = Some(e),
                        }
                        cmds.push(
                            EngineCommand::UpdateEnterpriseProfile {
                                profile: state.db.profile.clone(),
                            }
                            .into(),
                        );
                        close_clicked = true;
                    }
                });
            });
        },
    );
    close_clicked || !*keep_open
}

fn render_profile_tab(ui: &mut egui::Ui, db: &mut EnterpriseDatabase) {
    let profile = &mut db.profile;
    ScrollArea::vertical()
        .id_salt("ent_db_profile_scroll")
        .max_height(430.0)
        .show(ui, |ui| {
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("一、企业与资质信息")
                            .size(12.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    Grid::new("ent_db_co_grid")
                        .num_columns(2)
                        .spacing([12.0, 5.0])
                        .show(ui, |ui| {
                            ui.label("企业库名称:");
                            ui.add(
                                egui::TextEdit::singleline(&mut db.db_name).desired_width(480.0),
                            );
                            ui.end_row();
                            ui.label("企业/制造单位名称:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.company_name)
                                    .desired_width(480.0),
                            );
                            ui.end_row();
                            ui.label("设计单位:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.design_unit)
                                    .desired_width(480.0),
                            );
                            ui.end_row();
                            ui.label("特种设备制造/设计许可证号:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.license_no)
                                    .desired_width(480.0),
                            );
                            ui.end_row();
                        });
                });
            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("二、项目与图纸/BOM 表头模板")
                            .size(12.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    Grid::new("ent_db_prj_grid")
                        .num_columns(4)
                        .spacing([10.0, 5.0])
                        .show(ui, |ui| {
                            ui.label("项目名称:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.project_name)
                                    .desired_width(210.0),
                            );
                            ui.label("装置或单元名称:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.unit_name)
                                    .desired_width(210.0),
                            );
                            ui.end_row();
                            ui.label("合同号:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.contract_no)
                                    .desired_width(210.0),
                            );
                            ui.label("图纸编号:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.drawing_no)
                                    .desired_width(210.0),
                            );
                            ui.end_row();
                            ui.label("版次:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.revision)
                                    .desired_width(210.0),
                            );
                            ui.label("");
                            ui.label("");
                            ui.end_row();
                        });
                });
            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("三、四级签审与默认设计规范")
                            .size(12.0)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    Grid::new("ent_db_sign_grid")
                        .num_columns(4)
                        .spacing([10.0, 5.0])
                        .show(ui, |ui| {
                            ui.label("编制:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.prepared_by)
                                    .desired_width(180.0),
                            );
                            ui.label("校核:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.checked_by)
                                    .desired_width(180.0),
                            );
                            ui.end_row();
                            ui.label("审核:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.reviewed_by)
                                    .desired_width(180.0),
                            );
                            ui.label("审定:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.approved_by)
                                    .desired_width(180.0),
                            );
                            ui.end_row();
                            ui.label("默认设计规范:");
                            ui.add(
                                egui::TextEdit::singleline(&mut profile.default_design_code)
                                    .desired_width(180.0),
                            );
                            ui.label("默认腐蚀裕量(mm):");
                            ui.add(
                                egui::DragValue::new(&mut profile.default_corrosion_mm)
                                    .range(0.0..=12.0)
                                    .speed(0.5),
                            );
                            ui.end_row();
                            ui.label("默认焊缝系数 φ:");
                            ui.add(
                                egui::DragValue::new(&mut profile.default_weld_phi)
                                    .range(0.6..=1.0)
                                    .speed(0.05),
                            );
                            ui.label("");
                            ui.label("");
                            ui.end_row();
                        });
                });
        });
}

fn render_pqr_tab(ui: &mut egui::Ui, state: &mut EnterpriseDbDialogState) {
    ui.horizontal(|ui| {
        ui.label("检索焊评:");
        ui.add(
            egui::TextEdit::singleline(&mut state.pqr_query)
                .hint_text("PQR/WPS编号、母材牌号、焊接方法、焊材...")
                .desired_width(300.0),
        );
        if ui
            .add(
                egui::Button::new(RichText::new("+ 新增焊评 (PQR/WPS)").color(Color32::WHITE))
                    .fill(theme::ACCENT_BLUE),
            )
            .clicked()
        {
            let seq = state.db.pqr_library.len() + 1;
            let rec = WeldingPqrRecord {
                pqr_no: format!("PQR-HY-2026-{seq:03}"),
                wps_no: format!("WPS-HY-{seq:03}"),
                ..Default::default()
            };
            state.db.pqr_library.push(rec);
        }
    });
    ui.add_space(4.0);
    let q = state.pqr_query.trim().to_lowercase();
    let mut del_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("ent_db_pqr_scroll")
        .max_height(400.0)
        .show(ui, |ui| {
            for (idx, rec) in state.db.pqr_library.iter_mut().enumerate() {
                if !q.is_empty()
                    && !rec.pqr_no.to_lowercase().contains(&q)
                    && !rec.wps_no.to_lowercase().contains(&q)
                    && !rec.base_metal_a.to_lowercase().contains(&q)
                    && !rec.base_metal_b.to_lowercase().contains(&q)
                    && !rec.welding_process.to_lowercase().contains(&q)
                    && !rec.filler_metal.to_lowercase().contains(&q)
                {
                    continue;
                }
                Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("#{:02}", idx + 1))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label("PQR:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.pqr_no).desired_width(130.0),
                            );
                            ui.label("WPS:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.wps_no).desired_width(120.0),
                            );
                            ui.label("方法:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.welding_process)
                                    .desired_width(95.0),
                            );
                            ui.label("状态:");
                            egui::ComboBox::from_id_salt(format!("pqr_st_{idx}"))
                                .width(64.0)
                                .selected_text(&rec.valid_status)
                                .show_ui(ui, |ui| {
                                    for st in ["有效", "暂停", "作废"] {
                                        ui.selectable_value(
                                            &mut rec.valid_status,
                                            st.to_string(),
                                            st,
                                        );
                                    }
                                });
                            ui.checkbox(&mut rec.pwht_required, "含PWHT");
                            if ui.small_button("删除").clicked() {
                                del_idx = Some(idx);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("母材A:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.base_metal_a)
                                    .desired_width(145.0),
                            );
                            ui.label("母材B:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.base_metal_b)
                                    .desired_width(145.0),
                            );
                            ui.label("厚范围(mm):");
                            ui.add(
                                egui::DragValue::new(&mut rec.thickness_min_mm)
                                    .range(1.0..=300.0)
                                    .speed(1.0),
                            );
                            ui.label("~");
                            ui.add(
                                egui::DragValue::new(&mut rec.thickness_max_mm)
                                    .range(1.0..=300.0)
                                    .speed(1.0),
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("焊材:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.filler_metal)
                                    .desired_width(240.0),
                            );
                            ui.label("标准:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.standard).desired_width(120.0),
                            );
                            ui.label("备注:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.remarks).desired_width(200.0),
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        });
    if let Some(i) = del_idx
        && i < state.db.pqr_library.len()
    {
        state.db.pqr_library.remove(i);
    }
}

fn render_cert_tab(ui: &mut egui::Ui, state: &mut EnterpriseDbDialogState) {
    ui.horizontal(|ui| {
        ui.label("检索持证:");
        ui.add(
            egui::TextEdit::singleline(&mut state.cert_query)
                .hint_text("姓名、钢印号、证书号、合格项目、角色...")
                .desired_width(300.0),
        );
        if ui
            .add(
                egui::Button::new(RichText::new("+ 新增持证人").color(Color32::WHITE))
                    .fill(theme::ACCENT_BLUE),
            )
            .clicked()
        {
            let seq = state.db.cert_library.len() + 1;
            let rec = PersonnelCertRecord {
                cert_no: format!("TSZ-6500-2026-{seq:04}"),
                stamp_code: format!("HY-W{seq:02}"),
                ..Default::default()
            };
            state.db.cert_library.push(rec);
        }
    });
    ui.add_space(4.0);
    let q = state.cert_query.trim().to_lowercase();
    let mut del_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("ent_db_cert_scroll")
        .max_height(400.0)
        .show(ui, |ui| {
            for (idx, rec) in state.db.cert_library.iter_mut().enumerate() {
                if !q.is_empty()
                    && !rec.holder_name.to_lowercase().contains(&q)
                    && !rec.stamp_code.to_lowercase().contains(&q)
                    && !rec.cert_no.to_lowercase().contains(&q)
                    && !rec.cert_role.to_lowercase().contains(&q)
                    && !rec.qualified_items.to_lowercase().contains(&q)
                {
                    continue;
                }
                Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("#{:02}", idx + 1))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label("姓名:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.holder_name)
                                    .desired_width(75.0),
                            );
                            ui.label("钢印/签章:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.stamp_code).desired_width(75.0),
                            );
                            ui.label("类别:");
                            egui::ComboBox::from_id_salt(format!("cert_role_{idx}"))
                                .width(135.0)
                                .selected_text(&rec.cert_role)
                                .show_ui(ui, |ui| {
                                    for r in [
                                        "焊工 (TSG Z6002)",
                                        "无损检测 (NB/T 47013)",
                                        "设计审批 (TSG 07)",
                                        "质保责任人",
                                    ] {
                                        ui.selectable_value(&mut rec.cert_role, r.to_string(), r);
                                    }
                                });
                            ui.label("状态:");
                            egui::ComboBox::from_id_salt(format!("cert_st_{idx}"))
                                .width(60.0)
                                .selected_text(&rec.status)
                                .show_ui(ui, |ui| {
                                    for st in ["在用", "临期", "过期"] {
                                        ui.selectable_value(&mut rec.status, st.to_string(), st);
                                    }
                                });
                            if ui.small_button("删除").clicked() {
                                del_idx = Some(idx);
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("证号:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.cert_no).desired_width(145.0),
                            );
                            ui.label("方法:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.welding_process)
                                    .desired_width(95.0),
                            );
                            ui.label("最大壁厚(mm):");
                            ui.add(
                                egui::DragValue::new(&mut rec.max_thickness_mm)
                                    .range(0.0..=300.0)
                                    .speed(1.0),
                            );
                            ui.label("有效期至:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.expiry_date)
                                    .hint_text("YYYY-MM-DD")
                                    .desired_width(95.0),
                            );
                            if !PersonnelCertRecord::is_valid_ymd(rec.expiry_date.trim()) {
                                ui.label(
                                    RichText::new("⚠ 需 YYYY-MM-DD（否则按失效拦截）")
                                        .size(10.5)
                                        .color(Color32::from_rgb(198, 40, 40)),
                                );
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label("合格项目代号:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.qualified_items)
                                    .desired_width(350.0),
                            );
                            ui.label("备注:");
                            ui.add(
                                egui::TextEdit::singleline(&mut rec.remarks).desired_width(195.0),
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        });
    if let Some(i) = del_idx
        && i < state.db.cert_library.len()
    {
        state.db.cert_library.remove(i);
    }
}

fn render_reusable_components_tab(
    app: &PvStudioApp,
    ui: &mut egui::Ui,
    state: &mut EnterpriseDbDialogState,
    cmds: &mut Vec<pv_engine::AppCommand>,
    toast_msg: &mut Option<String>,
) {
    // 顶部：将当前 3D 选中构件一键入库
    let selected_summary = app.engine.current().and_then(|tab| {
        let sel = tab.selected_node?;
        if let Some(mc) = tab.doc.find_main(sel) {
            Some((
                sel,
                mc.attachments.len(),
                format!(
                    "主构件「{}」— {}（下挂 {} 件附属件）",
                    mc.name,
                    mc.kind.spec_description(),
                    mc.attachments.len()
                ),
            ))
        } else {
            tab.doc.find_attachment(sel).map(|att| {
                (
                    sel,
                    0_usize,
                    format!("附属件「{}」— {}", att.name, att.kind.spec_description()),
                )
            })
        }
    });
    Frame::new()
        .fill(Color32::from_rgb(238, 245, 254))
        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("将当前 3D 视口/元件树选中构件存入企业复用库（完整保留几何、复层、设计条件与平台细部）")
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            if let Some((sel_id, child_cnt, desc)) = &selected_summary {
                ui.label(RichText::new(format!("当前选中：{desc}")).size(11.0).color(Color32::from_rgb(16, 132, 58)));
                ui.horizontal_wrapped(|ui| {
                    ui.label("库编码:");
                    ui.add(egui::TextEdit::singleline(&mut state.capture_code).desired_width(110.0));
                    ui.label("企业图号:");
                    ui.add(egui::TextEdit::singleline(&mut state.capture_drawing_no).desired_width(130.0));
                    ui.label("说明:");
                    ui.add(egui::TextEdit::singleline(&mut state.capture_notes).desired_width(190.0));
                    if ui
                        .add(egui::Button::new(RichText::new("存入复用库").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                        .clicked()
                        && let Some(tab) = app.engine.current()
                        && let Some(item) = ReusableComponentItem::from_doc_node(
                            &tab.doc,
                            *sel_id,
                            state.capture_code.trim().to_string(),
                            state.capture_drawing_no.trim().to_string(),
                            state.capture_notes.trim().to_string(),
                        )
                    {
                        let item_name = item.name.clone();
                        state.db.custom_components.push(item);
                        let next_idx = state.db.custom_components.len() + 1;
                        state.capture_code = format!("HY-COMP-{next_idx:03}");
                        state.capture_drawing_no = format!("HY-MOD-{next_idx:02}");
                        state.capture_notes.clear();
                        *toast_msg = Some(format!("已将「{item_name}」存入企业复用库（点击底部保存 .pvedb 持久化）"));
                    }
                    if *child_cnt > 0
                        && ui
                            .button(format!("打包下挂 {child_cnt} 件为组合模块"))
                            .on_hover_text("将当前主构件下挂的全部附属件打包为组合子装配模块，跨直径插入时自动补偿外伸")
                            .clicked()
                        && let Some(tab) = app.engine.current()
                        && let Some(item) = ReusableComponentItem::from_main_attachments(
                            &tab.doc,
                            *sel_id,
                            state.capture_code.trim().to_string(),
                            state.capture_drawing_no.trim().to_string(),
                            state.capture_notes.trim().to_string(),
                        )
                    {
                        let item_name = item.name.clone();
                        state.db.custom_components.push(item);
                        let next_idx = state.db.custom_components.len() + 1;
                        state.capture_code = format!("HY-COMP-{next_idx:03}");
                        state.capture_drawing_no = format!("HY-MOD-{next_idx:02}");
                        state.capture_notes.clear();
                        *toast_msg = Some(format!("已将组合模块「{item_name}」存入企业复用库（点击底部保存 .pvedb 持久化）"));
                    }
                });
            } else {
                ui.label(
                    RichText::new("提示：请先在主界面左侧元件树或 3D 视口点选任意主构件/附属件，即可在此一键入库。")
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                );
            }
        });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for (val, lbl) in [
            ("", "全部"),
            ("主构件", "主构件"),
            ("接管人孔", "接管人孔"),
            ("支座结构", "支座结构"),
            ("梯台内件", "梯台内件"),
            ("组合模块", "组合模块"),
        ] {
            if ui
                .selectable_label(state.comp_category == val, lbl)
                .clicked()
            {
                state.comp_category = val.to_string();
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.comp_query)
                .hint_text("搜索名称、企业图号、规格、材质...")
                .desired_width(240.0),
        );
    });
    ui.add_space(4.0);

    let q = state.comp_query.trim().to_lowercase();
    let sel_parent = app.engine.current().and_then(|t| t.selected_node);
    let mut del_idx: Option<usize> = None;

    ScrollArea::vertical()
        .id_salt("ent_db_comp_scroll")
        .max_height(285.0)
        .show(ui, |ui| {
            for (idx, item) in state.db.custom_components.iter().enumerate() {
                if !state.comp_category.is_empty() && item.category != state.comp_category {
                    continue;
                }
                let spec = item.summary_spec();
                if !q.is_empty()
                    && !item.code.to_lowercase().contains(&q)
                    && !item.name.to_lowercase().contains(&q)
                    && !item.enterprise_drawing_no.to_lowercase().contains(&q)
                    && !spec.to_lowercase().contains(&q)
                    && !item.notes.to_lowercase().contains(&q)
                {
                    continue;
                }
                Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("[{}] {}", item.code, item.name))
                                    .size(12.0)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} | 图号：{}",
                                    item.category,
                                    if item.enterprise_drawing_no.is_empty() {
                                        "-"
                                    } else {
                                        item.enterprise_drawing_no.as_str()
                                    }
                                ))
                                .size(10.8)
                                .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("删除").clicked() {
                                        del_idx = Some(idx);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("一键插入当前设备")
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(theme::ACCENT_BLUE),
                                        )
                                        .clicked()
                                    {
                                        cmds.push(
                                            EngineCommand::InsertReusableComponent {
                                                item: item.clone(),
                                                parent_main_id: sel_parent,
                                            }
                                            .into(),
                                        );
                                    }
                                },
                            );
                        });
                        ui.label(RichText::new(spec).size(11.0).color(theme::TEXT_PRIMARY));
                        if !item.notes.is_empty() {
                            ui.label(
                                RichText::new(&item.notes)
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                    });
                ui.add_space(4.0);
            }
        });

    if let Some(i) = del_idx
        && i < state.db.custom_components.len()
    {
        state.db.custom_components.remove(i);
    }
}

fn render_file_io_and_audit_tab(
    app: &mut PvStudioApp,
    ui: &mut egui::Ui,
    state: &mut EnterpriseDbDialogState,
    toast_msg: &mut Option<String>,
) {
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("一、自定义企业数据库文件 (.pvedb) 管理与台账导出")
                    .size(12.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("文件路径:");
                ui.add(egui::TextEdit::singleline(&mut state.db_path).desired_width(300.0));
                if ui.button("导出 .pvedb").clicked() {
                    if state.confirm_production_db {
                        state.db.is_sample_seed = false;
                    }
                    state.db.load_warning = None;
                    match enterprise_store::save(&state.db_path, &state.db) {
                        Ok(bytes) => {
                            let suffix = if state.db.is_sample_seed {
                                "（示例库标记未解除）"
                            } else {
                                ""
                            };
                            *toast_msg = Some(format!(
                                "已导出 .pvedb 至 {}（{bytes} 字节）{suffix}",
                                state.db_path
                            ));
                        }
                        Err(e) => *toast_msg = Some(e),
                    }
                }
                if ui.button("导入 .pvedb").clicked() {
                    let outcome = enterprise_store::load(&state.db_path);
                    if let Some(warn) = &outcome.load_warning {
                        *toast_msg = Some(warn.clone());
                    }
                    state.db = outcome.db;
                    if outcome.load_warning.is_none() {
                        *toast_msg = Some(format!("已导入 .pvedb：{}", state.db_path));
                    }
                }
                if ui.button("恢复默认种子库").clicked() {
                    state.db = EnterpriseDatabase::default_seed();
                    *toast_msg = Some("已恢复默认工业企业种子库（尚未覆盖磁盘文件）".to_string());
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("导出焊评库 CSV").clicked() {
                    let mut csv = String::from(
                        "\u{feff}PQR编号,WPS编号,依据标准,焊接方法,母材A,母材B,最小厚度mm,最大厚度mm,焊材,含PWHT,状态,备注\n",
                    );
                    for r in &state.db.pqr_library {
                        let _ = writeln!(
                            csv,
                            "{},{},{},{},{},{},{:.1},{:.1},{},{},{},{}",
                            csv_escape(&r.pqr_no),
                            csv_escape(&r.wps_no),
                            csv_escape(&r.standard),
                            csv_escape(&r.welding_process),
                            csv_escape(&r.base_metal_a),
                            csv_escape(&r.base_metal_b),
                            r.thickness_min_mm,
                            r.thickness_max_mm,
                            csv_escape(&r.filler_metal),
                            if r.pwht_required { "是" } else { "否" },
                            csv_escape(&r.valid_status),
                            csv_escape(&r.remarks),
                        );
                    }
                    let path = app.export_file_path("企业焊评库_PQR.csv");
                    app.request_export_text_file("企业焊评库 PQR (CSV)", path, csv);
                }
                if ui.small_button("导出持证库 CSV").clicked() {
                    let mut csv = String::from(
                        "\u{feff}证书编号,姓名,钢印/签章,类别,焊接/检测方法,最大壁厚mm,合格项目,有效期至,状态,备注\n",
                    );
                    for c in &state.db.cert_library {
                        let _ = writeln!(
                            csv,
                            "{},{},{},{},{},{:.1},{},{},{},{}",
                            csv_escape(&c.cert_no),
                            csv_escape(&c.holder_name),
                            csv_escape(&c.stamp_code),
                            csv_escape(&c.cert_role),
                            csv_escape(&c.welding_process),
                            c.max_thickness_mm,
                            csv_escape(&c.qualified_items),
                            csv_escape(&c.expiry_date),
                            csv_escape(&c.status),
                            csv_escape(&c.remarks),
                        );
                    }
                    let path = app.export_file_path("企业人员持证库.csv");
                    app.request_export_text_file("企业人员持证库 (CSV)", path, csv);
                }
            });
        });

    ui.add_space(6.0);
    ui.label(
        RichText::new("二、当前设备承压构件 vs 企业焊评库/持证焊工 实时合规审计")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    if let Some(tab) = app.engine.current() {
        let audit = state.db.audit_document(&tab.doc);
        let summary_col = if audit.all_passed {
            Color32::from_rgb(16, 132, 58)
        } else {
            Color32::from_rgb(186, 102, 16)
        };
        ui.label(
            RichText::new(format!(
                "设备 {} 共检核 {} 件承压主构件 | 焊评覆盖：{}/{} | 持证焊工覆盖：{}/{} | 结论：{}",
                tab.doc.meta.equipment_tag,
                audit.items.len(),
                audit.pqr_covered_count,
                audit.items.len(),
                audit.welder_covered_count,
                audit.items.len(),
                if audit.all_passed {
                    "全部满足制造准入"
                } else if state.db.load_warning.is_some() {
                    "企业库加载失败回退态，不作为正式制造准入依据"
                } else if state.db.is_sample_seed {
                    "当前为示例种子库，不作为正式制造准入依据（请录入企业真实焊评/持证并保存）"
                } else {
                    "存在未覆盖项，请补录焊评或持证焊工"
                },
            ))
            .size(11.2)
            .strong()
            .color(summary_col),
        );
        ScrollArea::vertical()
            .id_salt("ent_db_audit_scroll")
            .max_height(245.0)
            .show(ui, |ui| {
                Grid::new("ent_db_audit_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "构件名称",
                            "材料",
                            "壁厚(mm)",
                            "匹配焊评(PQR)",
                            "匹配持证焊工",
                            "审计结论",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for it in &audit.items {
                            ui.label(RichText::new(&it.component_name).strong());
                            ui.label(&it.material);
                            ui.label(format!("{:.1}", it.thickness_mm));
                            ui.label(it.matched_pqr_no.as_deref().unwrap_or("缺失"));
                            ui.label(it.matched_welder.as_deref().unwrap_or("缺失"));
                            let col = if it.passed {
                                Color32::from_rgb(16, 132, 58)
                            } else {
                                Color32::from_rgb(206, 42, 42)
                            };
                            ui.label(RichText::new(&it.issue_note).color(col));
                            ui.end_row();
                        }
                    });
            });
    } else {
        ui.label("当前无打开的设备文档。");
    }
}

/// 旧相对路径历史库兼容迁移：`.pvedb` 尚未落到标准目录时，从旧相对位置
/// （cwd / exe 目录两候选）先留 `.migrated-<时间戳>` 备份标记再复制迁移；
/// 任一步失败回退旧路径（新路径仅在迁移成功时生效），绝不丢数据。
fn migrate_legacy_relative_db(new_path: &std::path::Path) -> std::path::PathBuf {
    use std::path::PathBuf;
    if new_path.exists() {
        return PathBuf::from(new_path);
    }
    let candidates = [
        std::env::current_dir()
            .ok()
            .map(|c| c.join("config").join("enterprise_db.pvedb")),
        std::env::current_exe().ok().and_then(|e| {
            e.parent()
                .map(|d| d.join("config").join("enterprise_db.pvedb"))
        }),
    ];
    for legacy in candidates.into_iter().flatten() {
        if !legacy.exists() {
            continue;
        }
        // 迁移 = 复制（旧地留原文件 + .migrated-<ts> 备份标记），失败回退旧路径
        match std::fs::read(&legacy) {
            Ok(bytes) => {
                if pv_storage::atomic_fs::write_atomic(new_path, &bytes).is_ok() {
                    let ts = pv_model::current_ymd_string();
                    let _ = std::fs::write(
                        legacy
                            .clone()
                            .with_file_name(format!("enterprise_db.pvedb.migrated-{ts}")),
                        &bytes,
                    );
                    return PathBuf::from(new_path);
                }
                return legacy.clone();
            }
            Err(_) => return legacy.clone(),
        }
    }
    PathBuf::from(new_path)
}
