//! 项目工况技术特性表、GB/T 150 材料库选择器、14 列报价与单价配置、BOM 明细与 CAPP 工艺过程卡可视弹窗
//!
//! 对齐高惠说明书 4.1 节（技术特性表 + 材料库）与湖阳工业 14 列报价、BOM 溯源及 CAPP 制造工艺卡全流程闭环。

use crate::HuyangPvApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    CappEngine, CappProcessCard, DrawingSheet, DxfExportOptions, DxfTextEncoding, EngineCommand,
    Entity2D, IssueSeverity, MediumHazardGroup, PaperSize, PricingProfile, QuoteEngine,
    QuoteReport, StepExportMode, StepExportOptions, StrengthCalcReport, StrengthReportEngine,
    TextAlign, WeldClass, WeightSource, round_cent,
};
use std::sync::Arc;
use pv_model::ProjectMeta;
use pv_ui_kit::theme;
use std::fmt::Write as _;

/// GB/T 150 常用受压元件材料目录条目（供材料库选择器快速检索与一键应用）
#[derive(Debug, Clone, Copy)]
struct MaterialCatalogItem {
    grade: &'static str,
    standard: &'static str,
    category: &'static str,
    density_kg_m3: f64,
    notes: &'static str,
}

const GB150_MATERIAL_CATALOG: &[MaterialCatalogItem] = &[
    MaterialCatalogItem {
        grade: "Q345R",
        standard: "GB/T 713-2023 《承压设备用钢板和钢带》",
        category: "碳素/低合金钢板",
        density_kg_m3: 7850.0,
        notes: "最常用中低压容器壳体与封头钢板（-20~475℃）",
    },
    MaterialCatalogItem {
        grade: "Q245R",
        standard: "GB/T 713-2023 《承压设备用钢板和钢带》",
        category: "碳素钢板",
        density_kg_m3: 7850.0,
        notes: "低压容器与衬胶/衬塑碳钢基体常用钢板",
    },
    MaterialCatalogItem {
        grade: "16MnDR",
        standard: "GB/T 713-2023 《承压设备用钢板和钢带》",
        category: "低温压力容器板",
        density_kg_m3: 7850.0,
        notes: "低温压力容器用钢板（-40℃ 冲击韧性）",
    },
    MaterialCatalogItem {
        grade: "09MnNiDR",
        standard: "GB/T 713-2023 《承压设备用钢板和钢带》",
        category: "深冷低温钢板",
        density_kg_m3: 7850.0,
        notes: "低温甲醇洗/液化烃深冷容器（-70℃）",
    },
    MaterialCatalogItem {
        grade: "Q370R",
        standard: "GB/T 713-2023 《承压设备用钢板和钢带》",
        category: "高强低合金板",
        density_kg_m3: 7850.0,
        notes: "大型液氨/液化气球罐主力球壳钢板",
    },
    MaterialCatalogItem {
        grade: "16MnII",
        standard: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        category: "压力容器锻件",
        density_kg_m3: 7850.0,
        notes: "设备法兰、平盖与承压接管 II 级锻件",
    },
    MaterialCatalogItem {
        grade: "16MnIII",
        standard: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        category: "压力容器锻件",
        density_kg_m3: 7850.0,
        notes: "换热器管板、高压法兰 III 级锻件",
    },
    MaterialCatalogItem {
        grade: "20#",
        standard: "GB/T 9948-2013 《石油裂化用无缝钢管》",
        category: "承压无缝钢管",
        density_kg_m3: 7850.0,
        notes: "石油裂化与压力容器接管用无缝钢管",
    },
    MaterialCatalogItem {
        grade: "S30408",
        standard: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        category: "奥氏体不锈钢",
        density_kg_m3: 7930.0,
        notes: "304 承压不锈钢，耐一般腐蚀与低温工况",
    },
    MaterialCatalogItem {
        grade: "S31603",
        standard: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        category: "奥氏体不锈钢",
        density_kg_m3: 7980.0,
        notes: "316L 超低碳含钼不锈钢，耐氯离子点蚀",
    },
    MaterialCatalogItem {
        grade: "S32168",
        standard: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        category: "奥氏体不锈钢",
        density_kg_m3: 7930.0,
        notes: "321 含钛稳定化不锈钢，抗晶间腐蚀",
    },
    MaterialCatalogItem {
        grade: "Q345R+S31603",
        standard: "NB/T 47002.1-2019 《压力容器用爆炸焊接复合板 第1部分：不锈钢-钢复合板》",
        category: "不锈钢复合板",
        density_kg_m3: 7870.0,
        notes: "基层 Q345R + 复层 316L 爆炸复合板",
    },
    MaterialCatalogItem {
        grade: "Q235B",
        standard: "GB/T 3274-2017 《碳素结构钢和低合金结构钢热轧钢板和钢带》",
        category: "非受压结构钢",
        density_kg_m3: 7850.0,
        notes: "鞍座、耳座、梯子平台与常压储罐结构用钢",
    },
];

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
        dxf_path: String,
        dxf_opts: DxfExportOptions,
        step_path: String,
        step_opts: StepExportOptions,
    },
    /// 本地 .pvdoc 项目文件保存与打开弹窗（含目录自动扫描）
    ProjectFileIo {
        save_path: String,
        load_path: String,
        scanned_files: Vec<String>,
    },
    /// 2D 工程施工图 / 3D 直出筒体环纵焊缝展开图实时矢量预览弹窗
    Drawing2DPreview {
        opts: DxfExportOptions,
        fab_opts: pv_engine::FabricationDxfOptions,
        preview_fab_unfold: bool,
        zoom: f32,
        pan: egui::Vec2,
        dark_cad_bg: bool,
        layer_mask: [bool; 11],
        cache: Option<Box<Drawing2DPreviewCache>>,
    },
    /// 设备主材预设弹窗（借鉴 VCAD `mainmt`，新建元件自动向下继承）
    MaterialPresetEditor(pv_model::MaterialPreset),
    /// 工程规范速查工具箱（GB/T 150.2 厚度分组许用应力/弹模、SCH壁厚、法兰MAWP、油漆保温与液位容积）
    CodeHandbook(crate::handbook_dialog::CodeHandbookState),
}

/// 2D 图纸预览缓存键（仅文档版本或出图参数变更时重建图纸）
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing2DPreviewCacheKey {
    pub active_tab: usize,
    pub scene_revision: u64,
    pub preview_fab_unfold: bool,
    pub opts: DxfExportOptions,
    pub fab_opts: pv_engine::FabricationDxfOptions,
}

/// 2D 图纸预览缓存体（避免平移/缩放/悬停时每帧重建全量图纸与焊缝分析）
#[derive(Debug, Clone)]
pub struct Drawing2DPreviewCache {
    pub key: Drawing2DPreviewCacheKey,
    pub sheet: Result<std::sync::Arc<DrawingSheet>, String>,
    pub seam_report: Option<pv_engine::ShellWeldSeamReport>,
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

/// 渲染当前打开的项目/报价/BOM/CAPP 业务弹窗
pub fn show_project_dialog(app: &mut HuyangPvApp, ctx: &Context) {
    let Some(mut dlg) = app.project_dialog.take() else {
        return;
    };
    let mut keep_open = true;
    let mut close_clicked = false;
    let mut cmds: Vec<EngineCommand> = Vec::new();
    let mut toast_msg: Option<String> = None;

    let screen = ctx.content_rect().size();
    let clamp_sz = |w: f32, h: f32| -> [f32; 2] {
        [
            w.min((screen.x - 28.0).max(480.0)),
            h.min((screen.y - 56.0).max(340.0)),
        ]
    };

    match &mut dlg {
        ProjectDialog::TechSpecAndMaterial { meta, mat_query } => {
            egui::Window::new("技术特性表编辑 & GB/T 150 材料库选择器")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(820.0, 520.0))
                .show(ctx, |ui| {
                    ui.columns(2, |cols| {
                        // 左栏：可编辑技术特性表
                        cols[0].label(
                            RichText::new("一、设备技术特性表（直接编辑保存）")
                                .size(12.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        cols[0].add_space(4.0);
                        ScrollArea::vertical()
                            .id_salt("tech_spec_scroll")
                            .max_height(390.0)
                            .show(&mut cols[0], |ui| {
                                Grid::new("tech_spec_grid")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("设备位号:");
                                        ui.text_edit_singleline(&mut meta.equipment_tag);
                                        ui.end_row();
                                        ui.label("设备名称:");
                                        ui.text_edit_singleline(&mut meta.equipment_name);
                                        ui.end_row();
                                        ui.label("建设单位:");
                                        ui.text_edit_singleline(&mut meta.client);
                                        ui.end_row();
                                        ui.label("设计单位:");
                                        ui.text_edit_singleline(&mut meta.company_name);
                                        ui.end_row();
                                        ui.label("设计规范:");
                                        ui.text_edit_singleline(&mut meta.design_code);
                                        ui.end_row();
                                        ui.label("设备类型:");
                                        ui.text_edit_singleline(&mut meta.equipment_type);
                                        ui.end_row();
                                        ui.label("设计寿命 (年):");
                                        ui.add(egui::DragValue::new(&mut meta.design_life_years).range(1..=50));
                                        ui.end_row();
                                        ui.label("壳/主腔压力 (MPa):");
                                        ui.add(egui::DragValue::new(&mut meta.design_pressure_a_mpa).range(-0.1..=40.0).speed(0.05));
                                        ui.end_row();
                                        ui.label("管/夹套压力 (MPa):");
                                        ui.add(egui::DragValue::new(&mut meta.design_pressure_b_mpa).range(-0.1..=40.0).speed(0.05));
                                        ui.end_row();
                                        ui.label("壳/主腔温度 (℃):");
                                        ui.add(egui::DragValue::new(&mut meta.design_temp_a_c).range(-196.0..=650.0).speed(5.0));
                                        ui.end_row();
                                        ui.label("管/夹套温度 (℃):");
                                        ui.add(egui::DragValue::new(&mut meta.design_temp_b_c).range(-196.0..=650.0).speed(5.0));
                                        ui.end_row();
                                        ui.label("腐蚀裕量 A/B (mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut meta.corr_allow_a_mm).range(0.0..=12.0).speed(0.5));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(&mut meta.corr_allow_b_mm).range(0.0..=12.0).speed(0.5));
                                        });
                                        ui.end_row();
                                        ui.label("介质名称:");
                                        ui.text_edit_singleline(&mut meta.medium);
                                        ui.end_row();
                                        ui.label("介质密度 (kg/m³):");
                                        ui.add(egui::DragValue::new(&mut meta.fluid_density_kg_m3).range(1.0..=5000.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("焊接接头系数 φ:");
                                        ui.add(egui::DragValue::new(&mut meta.weld_joint_efficiency).range(0.6..=1.0).speed(0.05));
                                        ui.end_row();
                                    });
                            });

                        // 右栏：GB/T 150 材料库选择器
                        cols[1].label(
                            RichText::new("二、GB/T 150 材料库（一键应用至选中件/全机主壳体）")
                                .size(12.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        cols[1].add_space(4.0);
                        cols[1].add(
                            egui::TextEdit::singleline(mat_query)
                                .hint_text("搜索牌号/标准/用途（如 Q345R、316、低温、复合板）...")
                                .desired_width(cols[1].available_width()),
                        );
                        cols[1].add_space(4.0);
                        let q = mat_query.trim().to_lowercase();
                        let sel_id = app.engine.current().and_then(|t| t.selected_node);
                        ScrollArea::vertical()
                            .id_salt("mat_catalog_scroll")
                            .max_height(360.0)
                            .show(&mut cols[1], |ui| {
                                for item in GB150_MATERIAL_CATALOG {
                                    if !q.is_empty()
                                        && !item.grade.to_lowercase().contains(&q)
                                        && !item.standard.to_lowercase().contains(&q)
                                        && !item.category.to_lowercase().contains(&q)
                                        && !item.notes.to_lowercase().contains(&q)
                                    {
                                        continue;
                                    }
                                    Frame::new()
                                        .fill(theme::SURFACE_TOP)
                                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::same(6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(item.grade)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(theme::ACCENT_DARK),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} | {} | {:.0} kg/m³",
                                                        item.standard, item.category, item.density_kg_m3
                                                    ))
                                                    .size(10.5)
                                                    .color(theme::TEXT_MUTED),
                                                );
                                            });
                                            ui.label(RichText::new(item.notes).size(11.0).color(theme::TEXT_SECONDARY));
                                            ui.horizontal(|ui| {
                                                if let Some(nid) = sel_id
                                                    && ui.small_button("应用至选中构件").clicked()
                                                {
                                                    cmds.push(EngineCommand::ApplyMaterialToNode {
                                                        node_id: nid,
                                                        material: item.grade.to_string(),
                                                        density_kg_m3: item.density_kg_m3,
                                                    });
                                                }
                                                if ui.small_button("一键应用至全机主壳体").clicked() {
                                                    cmds.push(EngineCommand::ApplyMaterialToAllShells {
                                                        material: item.grade.to_string(),
                                                        density_kg_m3: item.density_kg_m3,
                                                    });
                                                }
                                            });
                                        });
                                    ui.add_space(3.0);
                                }
                            });
                    });

                    ui.add_space(4.0);
                    let all_stds = pv_standards::StandardsCatalog::all_standard_citations();
                    egui::CollapsingHeader::new(
                        RichText::new(format!(
                            "三、本系统采用国家标准 / 行业标准总表（{} 项，均含年号与完整标准名称）",
                            all_stds.len()
                        ))
                        .size(12.0)
                        .strong()
                        .color(theme::ACCENT_DARK),
                    )
                    .default_open(false)
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("adopted_standards_scroll")
                            .max_height(150.0)
                            .show(ui, |ui| {
                                Grid::new("adopted_standards_grid")
                                    .striped(true)
                                    .num_columns(3)
                                    .spacing([12.0, 3.0])
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("序号").strong());
                                        ui.label(RichText::new("标准编号（含年号）").strong());
                                        ui.label(RichText::new("完整标准名称").strong());
                                        ui.end_row();
                                        for (idx, std_ref) in all_stds.iter().enumerate() {
                                            ui.label(format!("{:02}", idx + 1));
                                            ui.label(
                                                RichText::new(std_ref.code_with_year)
                                                    .strong()
                                                    .color(theme::ACCENT_DARK),
                                            );
                                            ui.label(format!("《{}》", std_ref.full_title));
                                            ui.end_row();
                                        }
                                    });
                            });
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("导出技术特性表 CSV").clicked() {
                            let path = format!("output/{}_技术特性表.csv", meta.equipment_tag);
                            let csv = format!(
                                "项目,数值\n设备位号,{}\n设备名称,{}\n建设单位,{}\n设计单位,{}\n设计规范,{}\n设备类型,{}\n设计寿命(年),{}\n壳程设计压力(MPa),{:.3}\n管程设计压力(MPa),{:.3}\n壳程设计温度(℃),{:.1}\n管程设计温度(℃),{:.1}\n腐蚀裕量A(mm),{:.1}\n腐蚀裕量B(mm),{:.1}\n介质名称,{}\n介质密度(kg/m3),{:.1}\n焊接接头系数,{:.2}\n",
                                meta.equipment_tag,
                                meta.equipment_name,
                                meta.client,
                                meta.company_name,
                                meta.design_code,
                                meta.equipment_type,
                                meta.design_life_years,
                                meta.design_pressure_a_mpa,
                                meta.design_pressure_b_mpa,
                                meta.design_temp_a_c,
                                meta.design_temp_b_c,
                                meta.corr_allow_a_mm,
                                meta.corr_allow_b_mm,
                                meta.medium,
                                meta.fluid_density_kg_m3,
                                meta.weld_joint_efficiency,
                            );
                            toast_msg = Some(write_utf8_csv(&path, &csv));
                        }
                        if ui.button("导出采用标准清单 CSV").clicked() {
                            let path = format!("output/{}_采用标准清单.csv", meta.equipment_tag);
                            let mut csv = String::from("序号,标准编号(含年号),完整标准名称,完整引用\n");
                            for (idx, s) in all_stds.iter().enumerate() {
                                let _ = writeln!(
                                    csv,
                                    "{},{},《{}»,{}",
                                    idx + 1,
                                    s.code_with_year,
                                    s.full_title,
                                    s.display_full()
                                );
                            }
                            toast_msg = Some(write_utf8_csv(&path, &csv));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("保存技术特性表").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                cmds.push(EngineCommand::UpdateProjectMeta { meta: meta.clone() });
                                close_clicked = true;
                            }
                        });
                    });
                });
        }
        ProjectDialog::Quote14 {
            profile,
            show_profile_editor,
            cache,
        } => {
            egui::Window::new("湖阳工业 14 列设备报价单 & 单价配置表 (PricingProfile)")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(840.0, 560.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("配置表名称:").size(11.5));
                        ui.add(egui::TextEdit::singleline(&mut profile.profile_name).desired_width(180.0));
                        ui.checkbox(show_profile_editor, "展开厂内单价与费率配置面板");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("应用单价并重算14列报价").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                cmds.push(EngineCommand::UpdatePricingProfile {
                                    profile: profile.clone(),
                                });
                                cmds.push(EngineCommand::ComputeQuote {
                                    profile_override: Some(profile.clone()),
                                });
                            }
                        });
                    });

                    if *show_profile_editor {
                        ui.add_space(4.0);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("厂内单价与定额（填 0 表示未配置/TBD，绝不硬编码编造单价）")
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(4.0);
                                Grid::new("pricing_edit_grid")
                                    .num_columns(6)
                                    .spacing([8.0, 4.0])
                                    .show(ui, |ui| {
                                        opt_f64_cell(ui, "碳钢板(元/kg)", &mut profile.carbon_steel_price_cny_per_kg, 0.5);
                                        opt_f64_cell(ui, "不锈钢(元/kg)", &mut profile.stainless_steel_price_cny_per_kg, 0.5);
                                        opt_f64_cell(ui, "利用率(0~1)", &mut profile.material_utilization_ratio, 0.05);
                                        ui.end_row();

                                        opt_f64_cell(ui, "标准件(元/kg)", &mut profile.standard_part_price_cny_per_kg, 0.5);
                                        opt_f64_cell(ui, "冷作费(元/吨)", &mut profile.cold_work_cny_per_ton, 100.0);
                                        opt_f64_cell(ui, "管板钻孔(元/孔)", &mut profile.tubesheet_drill_cny_per_hole, 1.0);
                                        ui.end_row();

                                        opt_f64_cell(ui, "焊工费(元/h)", &mut profile.welding_labor_cny_per_hr, 5.0);
                                        opt_f64_cell(ui, "RT拍片(元/张)", &mut profile.rt_film_cny_each, 5.0);
                                        opt_f64_cell(ui, "油漆(元/m²)", &mut profile.carbon_paint_cny_per_m2, 5.0);
                                        ui.end_row();

                                        opt_f64_cell(ui, "管理费率(0~1)", &mut profile.overhead_rate, 0.01);
                                        opt_f64_cell(ui, "利润率(0~1)", &mut profile.profit_rate, 0.01);
                                        ui.label("增值税率:");
                                        ui.add(egui::DragValue::new(&mut profile.vat_rate).range(0.0..=0.25).speed(0.01));
                                        ui.end_row();
                                    });
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut profile.saddle_use_solid_weight_override, "鞍座改用 3D 实体重覆盖官标重（高惠红线）");
                                    if ui.small_button("保存单价表 JSON").clicked() {
                                        let path = "output/pricing_profile.json";
                                        match serde_json::to_string_pretty(profile) {
                                            Ok(json) => toast_msg = Some(write_utf8_csv(path, &json)),
                                            Err(e) => toast_msg = Some(format!("序列化失败: {e}")),
                                        }
                                    }
                                    if ui.small_button("加载单价表 JSON").clicked() {
                                        match std::fs::read_to_string("output/pricing_profile.json")
                                            .and_then(|s| {
                                                serde_json::from_str::<PricingProfile>(&s)
                                                    .map_err(std::io::Error::other)
                                            }) {
                                            Ok(loaded) => {
                                                *profile = loaded;
                                                toast_msg = Some("已从 output/pricing_profile.json 加载单价配置表".to_string());
                                            }
                                            Err(e) => {
                                                toast_msg = Some(format!("加载 output/pricing_profile.json 失败: {e}"));
                                            }
                                        }
                                    }
                                });
                            });
                    }

                    ui.separator();
                    // 按 (active_tab, scene_revision, profile) 缓存 14 列报价结果，避免每帧重算
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.active_tab != app.engine.active_tab
                                || c.scene_revision != tab.scene.revision
                                || c.profile != *profile
                        });
                        if need_rebuild {
                            let rep = QuoteEngine::evaluate(&tab.doc, &tab.scene, profile)
                                .ok()
                                .map(Arc::new);
                            *cache = Some(Box::new(Quote14Cache {
                                active_tab: app.engine.active_tab,
                                scene_revision: tab.scene.revision,
                                profile: profile.clone(),
                                report: rep,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some(rep) = cache.as_ref().and_then(|c| c.report.as_ref()) {
                        if !rep.missing_tbd_fields.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "⚠ 尚有 {} 项核心厂内单价/费率待录入 (TBD)：{}",
                                    rep.missing_tbd_fields.len(),
                                    rep.missing_tbd_fields.join(", ")
                                ))
                                .size(11.0)
                                .color(Color32::from_rgb(186, 102, 16)),
                            );
                        }
                        let c = &rep.columns;
                        let rows = [
                            ("第01列", "主材费（碳钢/不锈钢/复合板）", c.col01_main_material),
                            ("第02列", "外购标准件及附件费（法兰/螺栓/垫片）", c.col02_standard_parts),
                            ("第03列", "湖阳特种防腐内衬费", c.col03_lining_cost),
                            ("第04列", "焊材与保护气费", c.col04_welding_consumables),
                            ("第05列", "冷作与机加工费（含管板钻孔）", c.col05_cold_machining),
                            ("第06列", "焊接人工费", c.col06_welding_labor),
                            ("第07列", "无损检测与检验试验费（RT/PT/水压/电火花）", c.col07_ndt_inspection),
                            ("第08列", "焊后热处理 (PWHT) 费", c.col08_pwht),
                            ("第09列", "表面处理与涂装费（油漆/酸洗钝化）", c.col09_surface_coating),
                            ("第10列", "包装与运输吊装费", c.col10_packing_transport),
                            ("第11列", "设计、监检与工厂管理费", c.col11_design_mgmt),
                            ("第12列", "制造成本小计（不含税）= sum(01..11)", c.col12_total_cost),
                            ("第13列", "预期利润", c.col13_profit),
                            ("第14列", "含税出厂总报价（含增值税）", c.col14_tax_inclusive_total),
                        ];
                        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            Grid::new("quote14_table")
                                .striped(true)
                                .num_columns(3)
                                .spacing([16.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("列号").strong());
                                    ui.label(RichText::new("湖阳 14 列费用项目").strong());
                                    ui.label(RichText::new("金额（元 CNY，按分圆整）").strong());
                                    ui.end_row();
                                    for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
                                        let highlight = idx == 11 || idx == 13;
                                        let txt_col = if idx == 13 {
                                            theme::ACCENT_DARK
                                        } else {
                                            theme::TEXT_PRIMARY
                                        };
                                        ui.label(RichText::new(*col_no).color(txt_col).strong());
                                        if highlight {
                                            ui.label(RichText::new(*desc).color(txt_col).strong());
                                            ui.label(RichText::new(format!("¥{:.2}", round_cent(*val))).color(txt_col).strong());
                                        } else {
                                            ui.label(*desc);
                                            ui.label(format!("¥{:.2}", round_cent(*val)));
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "划类: {} | 单吨成本: ¥{:.0}/t | 焊缝: {:.2}m | 审计校验: {}",
                                rep.tsg21_category,
                                c.unit_cost_cny_per_ton,
                                rep.welds.total_weld_length_m,
                                if c.audit_invariants_ok() { "通过" } else { "异常" }
                            ));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(egui::Button::new(RichText::new("导出 A4 打印版报价单 HTML").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                    .clicked()
                                {
                                    let (company, client) = app
                                        .engine
                                        .current()
                                        .map(|t| (t.doc.meta.company_name.clone(), t.doc.meta.client.clone()))
                                        .unwrap_or_default();
                                    let path = format!("output/{}_14列报价单_打印版.html", rep.equipment_tag);
                                    let html = rep.to_printable_html(&company, &client);
                                    toast_msg = Some(write_utf8_csv(&path, &html));
                                }
                                if ui.button("导出 14 列报价单 CSV").clicked() {
                                    let path = format!("output/{}_14列报价单.csv", rep.equipment_tag);
                                    let mut csv = String::from("列号,费用项目,金额(元)\n");
                                    for (col_no, desc, val) in rows {
                                        let _ = writeln!(csv, "{col_no},{desc},{:.2}", round_cent(val));
                                    }
                                    toast_msg = Some(write_utf8_csv(&path, &csv));
                                }
                            });
                        });
                    }
                });
        }
        ProjectDialog::BomTable {
            active_tab,
            filter_text,
            cache,
        } => {
            egui::Window::new("高惠风格 BOM 零部件明细表 / 材料采购汇总表 / 管口成套表")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(1140.0, 580.0))
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.active_tab != app.engine.active_tab
                                || c.scene_revision != tab.scene.revision
                        });
                        if need_rebuild {
                            let rep = tab.quote_cache.clone().or_else(|| {
                                QuoteEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile)
                                    .ok()
                                    .map(Arc::new)
                            });
                            *cache = Some(Box::new(BomDialogCache {
                                active_tab: app.engine.active_tab,
                                scene_revision: tab.scene.revision,
                                equipment_name: tab.doc.meta.equipment_name.clone(),
                                report: rep,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some((eq_name, rep)) = cache
                        .as_ref()
                        .and_then(|c| c.report.as_ref().map(|r| (c.equipment_name.as_str(), r)))
                    {
                        let bom = &rep.bom;
                        // 顶部高惠 BOM 汇总头栏
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({}) | 净重：{:.1} kg | 碳钢：{:.1} kg | 不锈钢：{:.1} kg | 复合板：{:.1} kg | 外购标准件：{:.1} kg | 螺栓：{} 套",
                                            rep.equipment_tag,
                                            eq_name,
                                            bom.total_net_weight_kg,
                                            bom.carbon_steel_weight_kg,
                                            bom.stainless_steel_weight_kg,
                                            bom.clad_plate_weight_kg,
                                            bom.standard_parts_weight_kg,
                                            bom.total_bolts,
                                        ))
                                        .size(11.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                    );
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "衬里内表面积：{:.2} m²  |  油漆外表面积：{:.2} m²  |  设备总容积：{:.3} m³  |  管板钻孔：{} 孔",
                                            bom.total_lining_inner_area_m2,
                                            bom.total_paint_outer_area_m2,
                                            bom.total_internal_volume_m3,
                                            bom.total_tubesheet_holes,
                                        ))
                                        .size(11.0)
                                        .strong()
                                        .color(Color32::from_rgb(16, 132, 58)),
                                    );
                                });
                            });

                        ui.add_space(4.0);
                        // 三视图切换页签 + 实时过滤
                        ui.horizontal(|ui| {
                            ui.selectable_value(active_tab, BomViewTab::DetailBySection, "一、零部件明细表（高惠分组）");
                            ui.selectable_value(active_tab, BomViewTab::MaterialSummary, "二、材料采购汇总表");
                            ui.selectable_value(active_tab, BomViewTab::NozzleGrouped, "三、管口成套明细表");
                            ui.separator();
                            ui.label("筛选:");
                            ui.add(
                                egui::TextEdit::singleline(filter_text)
                                    .hint_text("零件名/材料/图号标准/管口位号...")
                                    .desired_width(210.0),
                            );
                        });
                        ui.separator();

                        let q = filter_text.trim().to_lowercase();
                        match active_tab {
                            BomViewTab::DetailBySection => {
                                ScrollArea::both().id_salt("gh_bom_detail_scroll").max_height(385.0).show(ui, |ui| {
                                    Grid::new("gh_bom_detail_grid")
                                        .striped(true)
                                        .num_columns(13)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            for h in [
                                                "件号",
                                                "图号/标准号（含年号全称）",
                                                "零件名称",
                                                "规格描述",
                                                "工艺下料尺寸",
                                                "材料",
                                                "数量",
                                                "备件",
                                                "单重(kg)",
                                                "总重(kg)",
                                                "内面积(m²)",
                                                "外面积(m²)",
                                                "工艺路线",
                                            ] {
                                                ui.label(RichText::new(h).strong());
                                            }
                                            ui.end_row();

                                            let sections = [
                                                "一、主体承压构件",
                                                "二、工艺管口及人孔组件",
                                                "三、支座、吊耳及结构附件",
                                            ];
                                            let mut item_no = 1_usize;
                                            for sec in sections {
                                                let sec_items: Vec<_> = bom
                                                    .items
                                                    .iter()
                                                    .filter(|it| it.category.gaohui_section() == sec)
                                                    .filter(|it| {
                                                        if q.is_empty() {
                                                            return true;
                                                        }
                                                        let std_str = match &it.weight_source {
                                                            WeightSource::StandardTable { standard } => standard.as_str(),
                                                            WeightSource::GeometricFallback => "自制件",
                                                        };
                                                        it.name.to_lowercase().contains(&q)
                                                            || it.material.to_lowercase().contains(&q)
                                                            || it.spec.to_lowercase().contains(&q)
                                                            || std_str.to_lowercase().contains(&q)
                                                            || it.nozzle_group.as_deref().unwrap_or("").to_lowercase().contains(&q)
                                                    })
                                                    .collect();
                                                if sec_items.is_empty() {
                                                    continue;
                                                }
                                                // 分组标题行
                                                ui.label(RichText::new("▸").strong().color(theme::ACCENT_DARK));
                                                ui.label(RichText::new(sec).strong().color(theme::ACCENT_DARK));
                                                for _ in 0..11 {
                                                    ui.label("");
                                                }
                                                ui.end_row();

                                                let mut sec_wt = 0.0;
                                                let mut sec_in = 0.0;
                                                let mut sec_out = 0.0;
                                                for it in &sec_items {
                                                    ui.label(format!("{:02}", item_no));
                                                    match &it.weight_source {
                                                        WeightSource::StandardTable { standard } => {
                                                            ui.label(RichText::new(standard).size(10.5).color(Color32::from_rgb(16, 132, 58)));
                                                        }
                                                        WeightSource::GeometricFallback => {
                                                            ui.label(RichText::new("自制件（3D解析重）").size(10.5).color(theme::TEXT_MUTED));
                                                        }
                                                    }
                                                    ui.label(RichText::new(&it.name).strong());
                                                    ui.label(&it.spec);
                                                    ui.label(RichText::new(&it.cutting_size).color(theme::ACCENT_DARK));
                                                    ui.label(&it.material);
                                                    ui.label(format!("{}", it.quantity));
                                                    ui.label(format!("{}", it.spare_quantity));
                                                    ui.label(format!("{:.2}", it.unit_weight_kg));
                                                    ui.label(format!("{:.2}", it.total_weight_kg));
                                                    ui.label(format!("{:.3}", it.inner_area_m2));
                                                    ui.label(format!("{:.3}", it.outer_area_m2));
                                                    ui.label(RichText::new(&it.process_route).size(10.5).color(theme::TEXT_SECONDARY));
                                                    ui.end_row();
                                                    sec_wt += it.total_weight_kg;
                                                    sec_in += it.inner_area_m2;
                                                    sec_out += it.outer_area_m2;
                                                    item_no += 1;
                                                }
                                                // 分组小计行
                                                ui.label("");
                                                ui.label(RichText::new(format!("{sec} 小计（{} 项）", sec_items.len())).strong().color(theme::TEXT_SECONDARY));
                                                for _ in 0..7 {
                                                    ui.label("");
                                                }
                                                ui.label(RichText::new(format!("{sec_wt:.2}")).strong().color(theme::ACCENT_DARK));
                                                ui.label(RichText::new(format!("{sec_in:.3}")).strong());
                                                ui.label(RichText::new(format!("{sec_out:.3}")).strong());
                                                ui.label("");
                                                ui.end_row();
                                            }

                                            // 整机合计行
                                            ui.label(RichText::new("合计").strong().color(theme::ACCENT_DARK));
                                            ui.label(RichText::new(format!("整机共 {} 项（含螺栓 {} 套）", bom.items.len(), bom.total_bolts)).strong().color(theme::ACCENT_DARK));
                                            for _ in 0..7 {
                                                ui.label("");
                                            }
                                            ui.label(RichText::new(format!("{:.2}", bom.total_net_weight_kg)).strong().color(theme::ACCENT_DARK));
                                            ui.label(RichText::new(format!("{:.3}", bom.total_lining_inner_area_m2)).strong().color(Color32::from_rgb(16, 132, 58)));
                                            ui.label(RichText::new(format!("{:.3}", bom.total_paint_outer_area_m2)).strong().color(Color32::from_rgb(16, 132, 58)));
                                            ui.label(RichText::new(format!("总容积 {:.3} m³", bom.total_internal_volume_m3)).strong());
                                            ui.end_row();
                                        });
                                });
                            }
                            BomViewTab::MaterialSummary => {
                                let rows = bom.material_procurement_summary();
                                ScrollArea::both().id_salt("gh_bom_mat_scroll").max_height(385.0).show(ui, |ui| {
                                    Grid::new("gh_bom_mat_grid")
                                        .striped(true)
                                        .num_columns(10)
                                        .spacing([12.0, 4.0])
                                        .show(ui, |ui| {
                                            for h in [
                                                "序号",
                                                "物料分类",
                                                "材料牌号",
                                                "代表规格/下料尺寸",
                                                "汇总件数",
                                                "汇总净重(kg)",
                                                "占净重比",
                                                "外表面积(m²)",
                                                "内表面积(m²)",
                                                "采购属性",
                                            ] {
                                                ui.label(RichText::new(h).strong());
                                            }
                                            ui.end_row();
                                            for (idx, r) in rows.iter().enumerate() {
                                                if !q.is_empty()
                                                    && !r.material.to_lowercase().contains(&q)
                                                    && !r.category_label.to_lowercase().contains(&q)
                                                    && !r.sample_spec.to_lowercase().contains(&q)
                                                {
                                                    continue;
                                                }
                                                ui.label(format!("{:02}", idx + 1));
                                                ui.label(&r.category_label);
                                                ui.label(RichText::new(&r.material).strong().color(theme::ACCENT_DARK));
                                                ui.label(&r.sample_spec);
                                                ui.label(format!("{}", r.total_quantity));
                                                ui.label(RichText::new(format!("{:.2}", r.total_weight_kg)).strong());
                                                ui.label(format!("{:.1}%", r.weight_ratio_pct));
                                                ui.label(format!("{:.3}", r.outer_area_m2));
                                                ui.label(format!("{:.3}", r.inner_area_m2));
                                                let (tag, col) = if r.is_standard_purchased {
                                                    ("外购标准件", Color32::from_rgb(16, 132, 58))
                                                } else {
                                                    ("主材/自制件", theme::ACCENT_DARK)
                                                };
                                                ui.label(RichText::new(tag).color(col));
                                                ui.end_row();
                                            }
                                        });
                                });
                            }
                            BomViewTab::NozzleGrouped => {
                                let groups = bom.nozzle_group_summary();
                                ScrollArea::both().id_salt("gh_bom_noz_scroll").max_height(385.0).show(ui, |ui| {
                                    if groups.is_empty() {
                                        ui.label(RichText::new("当前设备暂无工艺管口或视镜组件。").color(theme::TEXT_MUTED));
                                    } else {
                                        for g in &groups {
                                            if !q.is_empty() && !g.nozzle_tag.to_lowercase().contains(&q) {
                                                continue;
                                            }
                                            let bolt_note = match g.extended_bolt_length_mm {
                                                Some(len) => format!("螺栓 {} 套（内衬翻边加长 L={len:.0}mm）", g.total_bolts),
                                                None => format!("螺栓 {} 套", g.total_bolts),
                                            };
                                            egui::CollapsingHeader::new(
                                                RichText::new(format!(
                                                    "管口 {}  |  成套总重 {:.2} kg  |  {}  |  共 {} 子项",
                                                    g.nozzle_tag,
                                                    g.subtotal_weight_kg,
                                                    bolt_note,
                                                    g.items.len()
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(theme::ACCENT_DARK),
                                            )
                                            .default_open(true)
                                            .show(ui, |ui| {
                                                Grid::new(format!("noz_grp_{}", g.nozzle_tag))
                                                    .striped(true)
                                                    .num_columns(7)
                                                    .spacing([10.0, 3.0])
                                                    .show(ui, |ui| {
                                                        for h in ["子件名称", "材料", "规格描述", "下料尺寸", "单重(kg)", "总重(kg)", "依据标准（含年号全称）"] {
                                                            ui.label(RichText::new(h).strong());
                                                        }
                                                        ui.end_row();
                                                        for it in &g.items {
                                                            ui.label(&it.name);
                                                            ui.label(&it.material);
                                                            ui.label(&it.spec);
                                                            ui.label(&it.cutting_size);
                                                            ui.label(format!("{:.2}", it.unit_weight_kg));
                                                            ui.label(format!("{:.2}", it.total_weight_kg));
                                                            let std_txt = match &it.weight_source {
                                                                WeightSource::StandardTable { standard } => standard.as_str(),
                                                                WeightSource::GeometricFallback => "自制接管（3D解析重）",
                                                            };
                                                            ui.label(std_txt);
                                                            ui.end_row();
                                                        }
                                                    });
                                            });
                                        }
                                    }
                                });
                            }
                        }

                        ui.separator();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("导出 A4 打印版 BOM HTML").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                let company = app
                                    .engine
                                    .current()
                                    .map(|t| t.doc.meta.company_name.clone())
                                    .unwrap_or_default();
                                let path = format!("output/{}_高惠BOM_打印版.html", rep.equipment_tag);
                                let html = bom.to_gaohui_printable_html(&rep.equipment_tag, eq_name, &company);
                                toast_msg = Some(write_utf8_csv(&path, &html));
                            }
                            if ui.button("导出高惠零部件明细表 CSV").clicked() {
                                let path = format!("output/{}_高惠BOM零部件明细表.csv", rep.equipment_tag);
                                let csv = bom.to_gaohui_detail_csv(&rep.equipment_tag, eq_name);
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                            if ui.button("导出材料采购汇总表 CSV").clicked() {
                                let path = format!("output/{}_材料采购汇总表.csv", rep.equipment_tag);
                                let csv = bom.to_gaohui_material_summary_csv(&rep.equipment_tag);
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                        });
                    }
                });
        }
        ProjectDialog::CappAndWelds { cache } => {
            egui::Window::new("规则驱动 CAPP 制造工艺过程卡 & 焊缝分类汇总")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(880.0, 520.0))
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.active_tab != app.engine.active_tab
                                || c.scene_revision != tab.scene.revision
                        });
                        if need_rebuild {
                            let data = (|| {
                                let card = CappEngine::generate(
                                    &tab.doc,
                                    &tab.scene,
                                    &tab.pricing_profile,
                                )
                                .ok()?;
                                let rep = tab.quote_cache.clone().or_else(|| {
                                    QuoteEngine::evaluate(
                                        &tab.doc,
                                        &tab.scene,
                                        &tab.pricing_profile,
                                    )
                                    .ok()
                                    .map(Arc::new)
                                })?;
                                Some((Arc::new(card), rep))
                            })();
                            *cache = Some(Box::new(CappWeldsCache {
                                active_tab: app.engine.active_tab,
                                scene_revision: tab.scene.revision,
                                data,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some((card, rep)) = cache.as_ref().and_then(|c| c.data.as_ref()) {
                        let (mut a, mut b, mut c, mut d, mut e, mut tube) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                        for s in &rep.welds.seams {
                            let m = s.length_mm / 1000.0;
                            match s.weld_class {
                                WeldClass::ClassA => a += m,
                                WeldClass::ClassB => b += m,
                                WeldClass::ClassC => c += m,
                                WeldClass::ClassD => d += m,
                                WeldClass::ClassE => e += m,
                                WeldClass::TubeToTubesheet => tube += m,
                            }
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} ({}) | 工序 {} 道 | PWHT: {} | 焊缝总长 {:.2}m（A:{a:.1} B:{b:.1} C:{c:.1} D:{d:.1} E:{e:.1} 管头:{tube:.1}m）",
                                card.equipment_tag,
                                card.equipment_name,
                                card.steps.len(),
                                if card.requires_pwht { "需要" } else { "免除" },
                                card.total_weld_length_m,
                            ))
                            .size(11.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                        );
                        ui.separator();
                        ScrollArea::vertical().max_height(390.0).show(ui, |ui| {
                            Grid::new("capp_steps_grid")
                                .striped(true)
                                .num_columns(6)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    for h in ["工序号", "工序名称", "承制车间", "质控点", "依据标准", "工艺参数与检验要点"] {
                                        ui.label(RichText::new(h).strong());
                                    }
                                    ui.end_row();
                                    for step in &card.steps {
                                        ui.label(format!("{:02}", step.step_no));
                                        ui.label(RichText::new(&step.operation_name).strong());
                                        ui.label(&step.workshop);
                                        let qc_col = match step.qc_point.code() {
                                            "H" => Color32::from_rgb(206, 42, 42),
                                            "W" => Color32::from_rgb(212, 128, 22),
                                            _ => theme::ACCENT_DARK,
                                        };
                                        ui.label(RichText::new(step.qc_point.code()).strong().color(qc_col));
                                        ui.label(&step.standard_ref);
                                        ui.label(&step.key_requirements);
                                        ui.end_row();
                                    }
                                });
                        });
                        ui.separator();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("导出 A4 打印版 CAPP 工艺卡 HTML")
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                let company = app
                                    .engine
                                    .current()
                                    .map(|t| t.doc.meta.company_name.clone())
                                    .unwrap_or_default();
                                let path = format!(
                                    "output/{}_CAPP工艺过程卡_打印版.html",
                                    card.equipment_tag
                                );
                                let html = CappEngine::to_printable_html(card.as_ref(), &company);
                                toast_msg = Some(write_utf8_csv(&path, &html));
                            }
                            if ui.button("导出 CAPP 工艺卡 Markdown").clicked() {
                                let path = format!("output/{}_CAPP.md", card.equipment_tag);
                                let md = CappEngine::to_markdown(card.as_ref());
                                toast_msg = Some(write_utf8_csv(&path, &md));
                            }
                            if ui.button("导出 CAPP 工艺卡 CSV").clicked() {
                                let path = format!("output/{}_CAPP.csv", card.equipment_tag);
                                let mut csv = String::from("工序号,工序名称,承制车间,质控点,依据标准,工艺要点\n");
                                for s in &card.steps {
                                    let _ = writeln!(
                                        csv,
                                        "{},{},{},{},{},\"{}\"",
                                        s.step_no,
                                        s.operation_name,
                                        s.workshop,
                                        s.qc_point.code(),
                                        s.standard_ref,
                                        s.key_requirements.replace('"', "\"\"")
                                    );
                                }
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                        });
                    }
                });
        }
        ProjectDialog::StrengthCalc {
            hazard_group,
            check_full_vacuum,
            cache,
        } => {
            egui::Window::new("GB/T 150.1~150.4-2024 压力容器强度校核与设计计算书")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(920.0, 560.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("TSG 21-2016 介质分组:").size(11.5).strong());
                        ui.radio_value(
                            hazard_group,
                            MediumHazardGroup::Group2General,
                            "第二组（一般介质，图 A-2）",
                        );
                        ui.radio_value(
                            hazard_group,
                            MediumHazardGroup::Group1ToxicOrExplosive,
                            "第一组（极度/高度危害或易爆，图 A-1）",
                        );
                        ui.separator();
                        ui.checkbox(check_full_vacuum, "附加全负压 (-0.1 MPa) 外压稳定性校核");
                    });
                    ui.separator();

                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.active_tab != app.engine.active_tab
                                || c.scene_revision != tab.scene.revision
                                || c.hazard_group != *hazard_group
                                || c.check_full_vacuum != *check_full_vacuum
                        });
                        if need_rebuild {
                            let rep = Arc::new(StrengthReportEngine::evaluate(
                                &tab.doc,
                                *hazard_group,
                                *check_full_vacuum,
                            ));
                            *cache = Some(Box::new(StrengthCalcCache {
                                active_tab: app.engine.active_tab,
                                scene_revision: tab.scene.revision,
                                hazard_group: *hazard_group,
                                check_full_vacuum: *check_full_vacuum,
                                report: rep,
                            }));
                        }
                        if let Some(rep) = cache.as_ref().map(|c| &c.report) {
                        let status_col = if rep.all_passed {
                            Color32::from_rgb(16, 132, 58)
                        } else {
                            Color32::from_rgb(206, 42, 42)
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} ({}) | {} | {} | 监检: {} | 推荐无损检测: {:.0}% | 整机结论: {}",
                                rep.equipment_tag,
                                rep.equipment_name,
                                rep.tsg21.category_name,
                                rep.tsg21.min_license_level,
                                if rep.tsg21.requires_gov_inspection { "需要" } else { "免监检" },
                                rep.tsg21.recommended_ndt_ratio_pct,
                                if rep.all_passed { "全部合格" } else { "存在不合格项" },
                            ))
                            .size(11.5)
                            .strong()
                            .color(status_col),
                        );
                        let test_desc = if rep.design_pressure_mpa <= 0.0 {
                            "试验要求 (NB/T 47003.1-2022): 盛水试漏".to_string()
                        } else {
                            format!("耐压试验 (GB/T 150.1-2024): {}", rep.pressure_test.describe())
                        };
                        ui.label(
                            RichText::new(format!("设计规范: {} | {test_desc}", rep.design_code))
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if let Some(vac) = &rep.vacuum_check {
                            let vcol = if vac.is_stable {
                                Color32::from_rgb(16, 132, 58)
                            } else {
                                Color32::from_rgb(206, 42, 42)
                            };
                            ui.label(RichText::new(&vac.recommendation).size(11.0).color(vcol));
                        }
                        if let Some(tw) = &rep.tower_wind {
                            let tw_col = if tw.passed {
                                Color32::from_rgb(16, 132, 58)
                            } else {
                                Color32::from_rgb(206, 42, 42)
                            };
                            ui.label(
                                RichText::new(format!(
                                    "塔器风震 ({}) | {} | Mw={:.1} / Me={:.1} / Mmax={:.1} kN·m | 裙座压应力 {:.1}/{:.1} MPa | 地脚螺栓 {:.1}/{:.1} MPa | {}",
                                    tw.standard,
                                    tw.governing_case,
                                    tw.wind_base_moment_knm,
                                    tw.seismic_base_moment_knm,
                                    tw.governing_moment_knm,
                                    tw.skirt_compressive_stress_mpa,
                                    tw.skirt_allowable_stress_mpa,
                                    tw.anchor_bolt_stress_mpa,
                                    tw.bolt_allowable_stress_mpa,
                                    if tw.passed { "合格" } else { "超限" },
                                ))
                                .size(11.0)
                                .strong()
                                .color(tw_col),
                            );
                        }
                        ui.separator();

                        ScrollArea::vertical()
                            .id_salt("strength_calc_scroll")
                            .max_height(320.0)
                            .show(ui, |ui| {
                                Grid::new("strength_calc_grid")
                                    .striped(true)
                                    .num_columns(10)
                                    .spacing([10.0, 4.0])
                                    .show(ui, |ui| {
                                        for h in [
                                            "构件名称",
                                            "类型",
                                            "材料",
                                            "直径(mm)",
                                            "[σ]^t(MPa)",
                                            "计算δ(mm)",
                                            "名义δn(mm)",
                                            "推荐δn(mm)",
                                            "MAWP(MPa)",
                                            "结论",
                                        ] {
                                            ui.label(RichText::new(h).strong());
                                        }
                                        ui.end_row();
                                        for c in &rep.components {
                                            ui.label(RichText::new(&c.name).strong());
                                            ui.label(&c.component_type);
                                            ui.label(&c.material)
                                                .on_hover_text(&c.material_standard);
                                            ui.label(format!("{:.0}", c.calc_diameter_mm));
                                            ui.label(format!("{:.1}", c.allowable_stress_mpa));
                                            ui.label(format!("{:.2}", c.calculated_thickness_mm));
                                            ui.label(format!("{:.1}", c.nominal_thickness_mm));
                                            ui.label(format!("{:.0}", c.recommended_nominal_mm));
                                            ui.label(format!("{:.3}", c.mawp_mpa));
                                            let (lbl, col) = if c.passed {
                                                ("合格", Color32::from_rgb(16, 132, 58))
                                            } else {
                                                ("壁厚不足", Color32::from_rgb(206, 42, 42))
                                            };
                                            ui.label(RichText::new(lbl).strong().color(col))
                                                .on_hover_text(format!("{}\n{}", c.standard_basis, c.formula_note));
                                            ui.end_row();
                                        }
                                    });
                            });

                        if !rep.nozzle_checks.is_empty() {
                            ui.add_space(4.0);
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章，共 {} 处）",
                                    rep.nozzle_checks.len()
                                ))
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                ScrollArea::vertical()
                                    .id_salt("nozzle_reinf_scroll")
                                    .max_height(150.0)
                                    .show(ui, |ui| {
                                        Grid::new("nozzle_reinf_grid")
                                            .striped(true)
                                            .num_columns(8)
                                            .spacing([10.0, 3.0])
                                            .show(ui, |ui| {
                                                for h in ["管口", "母壳体", "DN", "补强圈", "需补强A(mm²)", "自身有效(mm²)", "总有效(mm²)", "结论"] {
                                                    ui.label(RichText::new(h).strong());
                                                }
                                                ui.end_row();
                                                for n in &rep.nozzle_checks {
                                                    ui.label(RichText::new(&n.nozzle_tag).strong());
                                                    ui.label(&n.parent_name);
                                                    ui.label(format!("DN{:.0}", n.dn_mm));
                                                    ui.label(if n.has_repad { "有" } else { "无" });
                                                    ui.label(format!("{:.1}", n.required_area_mm2));
                                                    ui.label(format!("{:.1}", n.shell_excess_a1_mm2 + n.nozzle_excess_a2_mm2 + n.weld_area_a3_mm2));
                                                    ui.label(format!("{:.1}", n.available_area_mm2));
                                                    let (lbl, col) = if n.passed {
                                                        ("合格", Color32::from_rgb(16, 132, 58))
                                                    } else {
                                                        ("需补强", Color32::from_rgb(206, 42, 42))
                                                    };
                                                    ui.label(RichText::new(lbl).strong().color(col))
                                                        .on_hover_text(format!("{}\n{}", n.standard_basis, n.note));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            });
                        }

                        if !rep.validation_issues.is_empty() {
                            ui.add_space(4.0);
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "工程与内衬制造门禁告警（{} 项）",
                                    rep.validation_issues.len()
                                ))
                                .size(11.5)
                                .strong()
                                .color(Color32::from_rgb(186, 102, 16)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                for issue in &rep.validation_issues {
                                    let ic = match issue.severity {
                                        IssueSeverity::Error => Color32::from_rgb(206, 42, 42),
                                        IssueSeverity::Warning => Color32::from_rgb(186, 102, 16),
                                        IssueSeverity::Info => theme::TEXT_SECONDARY,
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "• [{}] {}：{}",
                                            issue.component_tag, issue.title, issue.message
                                        ))
                                        .size(11.0)
                                        .color(ic),
                                    );
                                }
                            });
                        }

                        ui.separator();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("导出 A4 打印版计算书 HTML")
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                let path =
                                    format!("output/{}_GB150强度计算书_打印版.html", rep.equipment_tag);
                                let html = StrengthReportEngine::to_printable_html(
                                    rep.as_ref(),
                                    &tab.doc.meta.company_name,
                                );
                                toast_msg = Some(write_utf8_csv(&path, &html));
                            }
                            if ui.button("导出强度计算书 Markdown").clicked() {
                                let path = format!("output/{}_GB150强度计算书.md", rep.equipment_tag);
                                let md = StrengthReportEngine::to_markdown(rep.as_ref());
                                toast_msg = Some(write_utf8_csv(&path, &md));
                            }
                            if ui.button("导出校核汇总 CSV").clicked() {
                                let path = format!("output/{}_强度校核汇总.csv", rep.equipment_tag);
                                let csv = StrengthReportEngine::to_csv(rep.as_ref());
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                        });
                        }
                    }
                });
        }
        ProjectDialog::ExportConfig {
            bundle_dir,
            dxf_path,
            dxf_opts,
            step_path,
            step_opts,
        } => {
            egui::Window::new("全套工程交付包 & 2D DXF / STEP AP214 导出配置")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(720.0, 540.0))
                .show(ctx, |ui| {
                    // 零、一键全套工程与商务交付包（8 合 1 归档 + 离线目录索引 index.html）
                    Frame::new()
                        .fill(Color32::from_rgb(238, 245, 254))
                        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("零、一键导出全套工程与商务交付包（8 合 1 归档 + 离线目录索引 index.html）")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(
                                RichText::new("自动同步输出：2D DXF 施工图、STEP 三维装配、GB/T 150 强度计算书、14 列报价单、高惠 BOM、CAPP 工艺卡、GHPV View 3D 看图包与 .pvdoc 源文档。")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("交付目录:");
                                ui.add(egui::TextEdit::singleline(bundle_dir).desired_width(390.0));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("一键导出全套工程交付包").color(Color32::WHITE),
                                            )
                                            .fill(theme::ACCENT_BLUE),
                                        )
                                        .clicked()
                                    {
                                        cmds.push(EngineCommand::ExportDeliveryBundle {
                                            output_dir: bundle_dir.clone(),
                                            dxf_opts: dxf_opts.clone(),
                                            step_opts: step_opts.clone(),
                                            high_hazard_medium: false,
                                            check_full_vacuum: false,
                                        });
                                    }
                                });
                            });
                        });

                    ui.add_space(8.0);

                    // 一、2D DXF 配置
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("一、AutoCAD R12 (AC1009) 2D DXF 施工图导出（GB/T 14689-2008）")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.add_space(4.0);
                            Grid::new("dxf_cfg_grid")
                                .num_columns(2)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    ui.label("输出文件路径:");
                                    ui.add(egui::TextEdit::singleline(dxf_path).desired_width(420.0));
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
                                            "AutoCAD/中望/浩辰 无乱码 (\\U+XXXX)",
                                        );
                                        ui.radio_value(&mut dxf_opts.encoding, DxfTextEncoding::AsciiSafe, "纯 ASCII 安全回退");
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
                                    if ui
                                        .add(egui::Button::new(RichText::new("导出 2D DXF 施工图").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                        .clicked()
                                    {
                                        cmds.push(EngineCommand::ExportDxf {
                                            path: dxf_path.clone(),
                                            options: dxf_opts.clone(),
                                        });
                                    }
                                    if ui.button("导出环纵焊缝展开图 DXF").clicked() {
                                        let tag = app
                                            .engine
                                            .current()
                                            .map(|t| t.doc.meta.equipment_tag.clone())
                                            .unwrap_or_else(|| "vessel".to_string());
                                        cmds.push(EngineCommand::ExportFabricationDxf {
                                            path: format!("output/{tag}_环纵焊缝展开图.dxf"),
                                            options: pv_engine::FabricationDxfOptions::default(),
                                        });
                                    }
                                });
                            });
                        });

                    ui.add_space(8.0);

                    // 二、STEP AP214 配置
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("二、ISO 10303-21 STEP AP214 三维装配模型导出")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.add_space(4.0);
                            Grid::new("step_cfg_grid")
                                .num_columns(2)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    ui.label("输出文件路径:");
                                    ui.add(egui::TextEdit::singleline(step_path).desired_width(420.0));
                                    ui.end_row();

                                    ui.label("万管导出策略:");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut step_opts.mode, StepExportMode::AssemblyInstanced, "装配引用复用（推荐）");
                                        ui.radio_value(&mut step_opts.mode, StepExportMode::PipingSimplified, "配管提资精简 (<2MB)");
                                        ui.radio_value(&mut step_opts.mode, StepExportMode::FullExpanded, "全量展开");
                                    });
                                    ui.end_row();
                                });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut step_opts.prefer_analytic_brep, "优先解析回转体精确 B-Rep");
                                ui.checkbox(&mut step_opts.use_workshop_colors, "导出车间报工配色");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("导出 STEP AP214 模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                        .clicked()
                                    {
                                        cmds.push(EngineCommand::ExportStep {
                                            path: step_path.clone(),
                                            options: step_opts.clone(),
                                        });
                                    }
                                });
                            });
                        });

                    ui.add_space(8.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("三、高惠 GHPV V2.1 工程模型导出 (.ghpv)")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("导出高惠 .ghpv 模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                        .clicked()
                                    {
                                        let ghpv_out = if let Some(stem) = step_path.strip_suffix(".stp") {
                                            format!("{stem}.ghpv")
                                        } else if let Some(stem) = step_path.strip_suffix(".step") {
                                            format!("{stem}.ghpv")
                                        } else {
                                            format!("{step_path}.ghpv")
                                        };
                                        cmds.push(EngineCommand::ExportGhpv { path: ghpv_out });
                                    }
                                });
                            });
                            ui.label(
                                RichText::new("导出符合高惠 V2.1 归档结构的 .ghpv 工程包（含整机技术特性表 contrast、装配点、主构件与附属件全量参数）。")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                });
        }
        ProjectDialog::ProjectFileIo {
            save_path,
            load_path,
            scanned_files,
        } => {
            egui::Window::new("本地项目文件管理 (.pvdoc / .ghpv 导入与导出)")
                .open(&mut keep_open)
                .resizable(true)
                .default_size([660.0, 420.0])
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("一、保存 / 导出当前激活设备文档 (.pvdoc / .ghpv)")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.horizontal(|ui| {
                                ui.label("保存路径:");
                                ui.add(egui::TextEdit::singleline(save_path).desired_width(310.0));
                                if ui
                                    .add(egui::Button::new(RichText::new("保存文档").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                    .clicked()
                                {
                                    cmds.push(EngineCommand::SaveDocument {
                                        path: save_path.clone(),
                                    });
                                    *scanned_files = scan_local_pvdoc_files();
                                }
                                if ui.button("导出高惠 .ghpv").clicked() {
                                    let ghpv_path = if save_path.to_lowercase().ends_with(".ghpv") {
                                        save_path.clone()
                                    } else if let Some(stem) = save_path.strip_suffix(".pvdoc") {
                                        format!("{stem}.ghpv")
                                    } else {
                                        format!("{save_path}.ghpv")
                                    };
                                    cmds.push(EngineCommand::ExportGhpv { path: ghpv_path });
                                    *scanned_files = scan_local_pvdoc_files();
                                }
                            });
                        });

                    ui.add_space(8.0);

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("二、打开本地项目文件 (.pvdoc / .ghpv)")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                if ui.small_button("刷新本地目录").clicked() {
                                    *scanned_files = scan_local_pvdoc_files();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("打开路径:");
                                ui.add(egui::TextEdit::singleline(load_path).desired_width(380.0));
                                if ui.button("直接打开").clicked() && !load_path.trim().is_empty() {
                                    cmds.push(EngineCommand::LoadDocument {
                                        path: load_path.trim().to_string(),
                                    });
                                    close_clicked = true;
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("已发现 projects/ 与 output/ 下的项目文件（{} 个，支持 .pvdoc 与 .ghpv）：", scanned_files.len()))
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ScrollArea::vertical()
                                .id_salt("pvdoc_files_scroll")
                                .max_height(150.0)
                                .show(ui, |ui| {
                                    if scanned_files.is_empty() {
                                        ui.label(RichText::new("暂无已保存的 .pvdoc 或 .ghpv 文件，点击上方「保存文档」即可创建。").size(11.0).color(theme::TEXT_MUTED));
                                    } else {
                                        for fpath in scanned_files.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fpath).size(11.5));
                                                if ui.small_button("打开").clicked() {
                                                    cmds.push(EngineCommand::LoadDocument {
                                                        path: fpath.clone(),
                                                    });
                                                    close_clicked = true;
                                                }
                                            });
                                        }
                                    }
                                });
                        });
                });
        }
        ProjectDialog::Drawing2DPreview {
            opts,
            fab_opts,
            preview_fab_unfold,
            zoom,
            pan,
            dark_cad_bg,
            layer_mask,
            cache,
        } => {
            egui::Window::new("2D 工程施工图 & 3D 直出筒体环纵焊缝展开图实时预览")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(1060.0, 690.0))
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(preview_fab_unfold, false, "总装施工图");
                        ui.selectable_value(preview_fab_unfold, true, "筒体环纵焊缝展开图");
                        ui.separator();
                        if *preview_fab_unfold {
                            ui.label("钢板幅宽(mm):");
                            ui.add(
                                egui::DragValue::new(&mut fab_opts.plate_width_mm)
                                    .range(1000.0..=4000.0)
                                    .speed(50.0),
                            );
                            ui.label("最小错缝(mm):");
                            ui.add(
                                egui::DragValue::new(&mut fab_opts.min_long_seam_stagger_mm)
                                    .range(100.0..=1200.0)
                                    .speed(20.0),
                            );
                        } else {
                            ui.label("图幅:");
                            ui.selectable_value(&mut opts.paper_size, None, "自动");
                            ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A0), "A0");
                            ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A1), "A1");
                            ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A2), "A2");
                            ui.selectable_value(&mut opts.paper_size, Some(PaperSize::A3), "A3");
                            ui.separator();
                            ui.label("比例:");
                            ui.selectable_value(&mut opts.forced_scale, None, "自动");
                            for s in [10.0, 20.0, 25.0, 50.0] {
                                ui.selectable_value(&mut opts.forced_scale, Some(s), format!("1:{s:.0}"));
                            }
                            ui.separator();
                            for lang in pv_engine::DrawingLanguage::ALL {
                                ui.selectable_value(&mut opts.language, lang, lang.label());
                            }
                            ui.separator();
                            ui.checkbox(&mut opts.separate_nozzle_bom, "主体/管口分表");
                            ui.checkbox(&mut opts.include_nozzle_orientation_view, "管口方位图");
                            ui.checkbox(&mut opts.include_unfold_sheet, "展开排板");
                        }
                        ui.checkbox(dark_cad_bg, "CAD黑底");
                        ui.separator();
                        if ui.small_button("-").on_hover_text("缩小").clicked() {
                            *zoom = (*zoom * 0.8).clamp(0.25, 18.0);
                        }
                        if ui.small_button(format!("{:.0}%", *zoom * 100.0)).on_hover_text("重置 100% 适应图幅").clicked() {
                            *zoom = 1.0;
                            *pan = egui::Vec2::ZERO;
                        }
                        if ui.small_button("+").on_hover_text("放大").clicked() {
                            *zoom = (*zoom * 1.25).clamp(0.25, 18.0);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn_txt = if *preview_fab_unfold {
                                "导出环纵焊缝展开图 DXF"
                            } else {
                                "导出当前 DXF"
                            };
                            if ui
                                .add(egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                let tag = app
                                    .engine
                                    .current()
                                    .map(|t| t.doc.meta.equipment_tag.clone())
                                    .unwrap_or_else(|| "vessel".to_string());
                                if *preview_fab_unfold {
                                    cmds.push(EngineCommand::ExportFabricationDxf {
                                        path: format!("output/{tag}_环纵焊缝展开图.dxf"),
                                        options: fab_opts.clone(),
                                    });
                                } else {
                                    cmds.push(EngineCommand::ExportDxf {
                                        path: format!("output/{tag}.dxf"),
                                        options: opts.clone(),
                                    });
                                }
                            }
                        });
                    });
                    // 仅当文档 revision、激活标签或预览参数变化时重建 2D 图纸与焊缝报告
                    if let Some(tab) = app.engine.current() {
                        let desired_key = Drawing2DPreviewCacheKey {
                            active_tab: app.engine.active_tab,
                            scene_revision: tab.scene.revision,
                            preview_fab_unfold: *preview_fab_unfold,
                            opts: opts.clone(),
                            fab_opts: fab_opts.clone(),
                        };
                        let need_rebuild = cache
                            .as_ref()
                            .is_none_or(|c| c.key != desired_key);
                        if need_rebuild {
                            let sheet = if *preview_fab_unfold {
                                tab.build_fabrication_dxf_preview_sheet(fab_opts)
                            } else {
                                tab.build_dxf_preview_sheet(opts)
                            }
                            .map(std::sync::Arc::new);
                            let seam_report = if *preview_fab_unfold {
                                Some(tab.analyze_shell_weld_seams(fab_opts))
                            } else {
                                None
                            };
                            *cache = Some(Box::new(Drawing2DPreviewCache {
                                key: desired_key,
                                sheet,
                                seam_report,
                            }));
                        }
                    } else {
                        *cache = None;
                    }

                    if *preview_fab_unfold
                        && let Some(seam_rep) = cache.as_ref().and_then(|c| c.seam_report.as_ref())
                    {
                        let warn_col = if seam_rep.near_opening_count > 0 {
                            Color32::from_rgb(196, 102, 16)
                        } else {
                            Color32::from_rgb(16, 132, 58)
                        };
                        ui.label(
                            RichText::new(format!(
                                "环纵焊缝汇总：筒节 {} 段 / 分带 {} 圈 | A类纵缝总长 {:.2} m | B类环缝总长 {:.2} m | 错缝门禁 ≥ {:.0} mm | 邻孔100%RT预警 {} 处",
                                seam_rep.course_count,
                                seam_rep.band_count,
                                seam_rep.total_a_length_m,
                                seam_rep.total_b_length_m,
                                seam_rep.min_required_stagger_mm,
                                seam_rep.near_opening_count,
                            ))
                            .size(11.5)
                            .strong()
                            .color(warn_col),
                        );
                    }
                    // CAD 11 标准工程图层独立显隐切换栏
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("图层:").size(11.0).color(theme::TEXT_SECONDARY));
                        let labels = [
                            "图框",
                            "轮廓",
                            "隐藏线",
                            "中心线",
                            "尺寸",
                            "表格",
                            "文字",
                            "管口位号",
                            "剖面线",
                            "内衬",
                            "焊缝",
                        ];
                        for (idx, lbl) in labels.iter().enumerate() {
                            ui.checkbox(&mut layer_mask[idx], RichText::new(*lbl).size(11.0));
                        }
                        if ui.small_button("全显").clicked() {
                            *layer_mask = [true; 11];
                        }
                    });
                    ui.separator();

                    match cache.as_ref().map(|c| &c.sheet) {
                        Some(Ok(sheet)) => {
                            ui.label(
                                RichText::new(format!(
                                    "图幅 {:.0}×{:.0} mm | 比例 1:{:.0} | 矢量图元 {} 个 | 光标中心滚轮缩放 · 左键拖曳平移",
                                    sheet.paper_width_mm,
                                    sheet.paper_height_mm,
                                    sheet.scale,
                                    sheet.entities.len()
                                ))
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                            render_2d_drawing_canvas(ui, sheet, zoom, pan, *dark_cad_bg, *layer_mask);
                        }
                        Some(Err(err)) => {
                            ui.label(RichText::new(format!("无法生成 2D 预览：{err}")).color(Color32::from_rgb(206, 42, 42)));
                        }
                        None => {
                            ui.label("当前无打开的设备文档");
                        }
                    }
                });
        }
        ProjectDialog::MaterialPresetEditor(preset) => {
            if crate::handbook_dialog::show_material_preset_window(ctx, &mut keep_open, preset, &mut cmds) {
                close_clicked = true;
            }
        }
        ProjectDialog::CodeHandbook(state) => {
            crate::handbook_dialog::show_code_handbook_window(app, ctx, &mut keep_open, state);
        }
    }

    for c in cmds {
        app.engine.dispatch(c);
    }
    if let Some(msg) = toast_msg {
        app.engine.status_message = msg;
    }
    if keep_open && !close_clicked {
        app.project_dialog = Some(dlg);
    }
}

fn opt_f64_cell(ui: &mut egui::Ui, label: &str, field: &mut Option<f64>, speed: f64) {
    ui.label(RichText::new(label).size(11.0));
    let mut val = field.unwrap_or(0.0);
    if ui
        .add(egui::DragValue::new(&mut val).range(0.0..=1_000_000.0).speed(speed))
        .changed()
    {
        *field = if val > 0.0 { Some(val) } else { None };
    }
}

fn write_utf8_csv(path: &str, content: &str) -> String {
    let p = std::path::Path::new(path);
    if let Some(parent) = p.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::write(p, content.as_bytes()) {
        Ok(()) => format!("已导出文件至 {path}（{} 字节）", content.len()),
        Err(e) => format!("写出文件 {path} 失败：{e}"),
    }
}

/// 扫描本地 `projects/`、`output/` 及 `../高惠资料/2.1模型参考` 目录下的 `.pvdoc` 与 `.ghpv` 项目文件
pub fn scan_local_pvdoc_files() -> Vec<String> {
    let mut found = Vec::new();
    for dir in ["projects", "output", "../高惠资料/2.1模型参考"] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension().and_then(|e| e.to_str())
                    && (ext.eq_ignore_ascii_case("pvdoc") || ext.eq_ignore_ascii_case("ghpv"))
                {
                    found.push(path.to_string_lossy().to_string());
                }
            }
        }
    }
    found.sort();
    found
}

/// Liang-Barsky 2D 线段视口裁剪（在 CPU 端先裁掉视口外线段，杜绝放大时虚线/点划线分段爆炸）
fn clip_segment_to_rect(
    a: egui::Pos2,
    b: egui::Pos2,
    clip: egui::Rect,
) -> Option<(egui::Pos2, egui::Pos2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;

    let checks = [
        (-dx, a.x - clip.min.x),
        (dx, clip.max.x - a.x),
        (-dy, a.y - clip.min.y),
        (dy, clip.max.y - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-6 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((
        egui::pos2(a.x + t0 * dx, a.y + t0 * dy),
        egui::pos2(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

/// 绘制已裁剪至视口内的 CAD 点划线（中心线）或虚线（内衬/隐藏线）
fn draw_cad_patterned_line(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    stroke: Stroke,
    dash_dot: bool,
) {
    const MAX_DASH_SEGMENTS: usize = 256;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 2.0 {
        painter.line_segment([a, b], stroke);
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    // 当单条可见线段极长时自动放大步长，确保单线分段数有硬上限
    let min_step = len / (MAX_DASH_SEGMENTS as f32);
    let gap = 3.5_f32.max(min_step * 0.35);
    let mut t = 0.0_f32;
    let mut long_seg = true;
    let mut count = 0_usize;
    while t < len && count < MAX_DASH_SEGMENTS {
        let base_seg: f32 = if dash_dot {
            if long_seg { 10.0 } else { 2.0 }
        } else {
            6.0
        };
        let seg = base_seg.max(min_step * 0.65);
        let t1 = (t + seg).min(len);
        painter.line_segment(
            [egui::pos2(a.x + ux * t, a.y + uy * t), egui::pos2(a.x + ux * t1, a.y + uy * t1)],
            stroke,
        );
        t = t1 + gap;
        long_seg = !long_seg;
        count += 1;
    }
}

/// 所见即所得 2D CAD 工程图纸矢量画布渲染器（光标中心滚轮缩放 + 拖曳平移 + 视口裁剪 + 图层显隐 + 线型 + 坐标 HUD）
fn render_2d_drawing_canvas(
    ui: &mut egui::Ui,
    sheet: &DrawingSheet,
    zoom: &mut f32,
    pan: &mut egui::Vec2,
    dark_cad_bg: bool,
    layer_mask: [bool; 11],
) {
    let desired = egui::vec2(ui.available_width().max(320.0), (ui.available_height() - 6.0).max(380.0));
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click_and_drag());
    if resp.dragged() {
        *pan += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_zoom = *zoom;
            let factor = (1.0 + scroll * 0.0018).clamp(0.75, 1.35);
            let new_zoom = (old_zoom * factor).clamp(0.25, 18.0);
            if let Some(pointer) = resp.hover_pos() {
                let rel = pointer - (rect.center() + *pan);
                *pan -= rel * (new_zoom / old_zoom - 1.0);
            }
            *zoom = new_zoom;
        }
    }

    let bg = if dark_cad_bg {
        Color32::from_rgb(20, 24, 30)
    } else {
        Color32::from_rgb(252, 253, 255)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(3), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    if !sheet.extents.is_valid() {
        return;
    }

    let world_w = sheet.extents.width().max(1.0) as f32;
    let world_h = sheet.extents.height().max(1.0) as f32;
    let pad = 18.0_f32;
    let base_scale = ((rect.width() - 2.0 * pad) / world_w)
        .min((rect.height() - 2.0 * pad) / world_h)
        .max(1e-5);
    let px_per_mm = base_scale * (*zoom);

    let world_cx = 0.5 * (sheet.extents.min_x + sheet.extents.max_x) as f32;
    let world_cy = 0.5 * (sheet.extents.min_y + sheet.extents.max_y) as f32;
    let center = rect.center() + *pan;

    let to_screen = |wx: f64, wy: f64| -> egui::Pos2 {
        egui::pos2(
            center.x + ((wx as f32) - world_cx) * px_per_mm,
            center.y - ((wy as f32) - world_cy) * px_per_mm,
        )
    };

    let clip_rect = rect.expand(3.0);
    let text_clip_rect = rect.expand2(egui::vec2(260.0, 40.0));

    let layer_visible = |layer: &str| -> bool {
        let idx = match layer {
            "PV_FRAME" => 0,
            "PV_OUTLINE" => 1,
            "PV_HIDDEN" => 2,
            "PV_CENTER" => 3,
            "PV_DIM" => 4,
            "PV_TABLE" => 5,
            "PV_TEXT" => 6,
            "PV_NOZZLE_TAG" => 7,
            "PV_HATCH" => 8,
            "PV_LINING" => 9,
            "PV_WELD" => 10,
            _ => return true,
        };
        layer_mask[idx]
    };

    let layer_color = |layer: &str| -> Color32 {
        if dark_cad_bg {
            match layer {
                "PV_FRAME" => Color32::from_rgb(185, 200, 218),
                "PV_OUTLINE" => Color32::from_rgb(245, 248, 252),
                "PV_HIDDEN" => Color32::from_rgb(142, 156, 174),
                "PV_CENTER" => Color32::from_rgb(232, 92, 92),
                "PV_DIM" => Color32::from_rgb(76, 212, 128),
                "PV_TABLE" => Color32::from_rgb(138, 178, 224),
                "PV_TEXT" => Color32::from_rgb(240, 224, 136),
                "PV_NOZZLE_TAG" => Color32::from_rgb(112, 198, 255),
                "PV_HATCH" => Color32::from_rgb(132, 146, 162),
                "PV_LINING" => Color32::from_rgb(236, 128, 216),
                "PV_WELD" => Color32::from_rgb(245, 166, 66),
                _ => Color32::from_rgb(200, 210, 220),
            }
        } else {
            match layer {
                "PV_FRAME" => Color32::from_rgb(45, 58, 74),
                "PV_OUTLINE" => Color32::from_rgb(18, 24, 34),
                "PV_HIDDEN" => Color32::from_rgb(112, 124, 138),
                "PV_CENTER" => Color32::from_rgb(196, 42, 42),
                "PV_DIM" => Color32::from_rgb(18, 138, 66),
                "PV_TABLE" => Color32::from_rgb(48, 92, 152),
                "PV_TEXT" => Color32::from_rgb(30, 40, 56),
                "PV_NOZZLE_TAG" => Color32::from_rgb(18, 96, 186),
                "PV_HATCH" => Color32::from_rgb(122, 134, 148),
                "PV_LINING" => Color32::from_rgb(168, 36, 148),
                "PV_WELD" => Color32::from_rgb(198, 108, 16),
                _ => Color32::from_rgb(60, 72, 86),
            }
        }
    };

    for ent in &sheet.entities {
        let ent_layer = match ent {
            Entity2D::Line { layer, .. }
            | Entity2D::Circle { layer, .. }
            | Entity2D::Arc { layer, .. }
            | Entity2D::Polyline { layer, .. }
            | Entity2D::Text { layer, .. } => *layer,
        };
        if !layer_visible(ent_layer) {
            continue;
        }
        match ent {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
            } => {
                let p1 = to_screen(*x1, *y1);
                let p2 = to_screen(*x2, *y2);
                let Some((c1, c2)) = clip_segment_to_rect(p1, p2, clip_rect) else {
                    continue;
                };
                let col = layer_color(layer);
                if *layer == "PV_CENTER" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.9, col), true);
                } else if *layer == "PV_LINING" || *layer == "PV_HIDDEN" {
                    draw_cad_patterned_line(&painter, c1, c2, Stroke::new(0.95, col), false);
                } else {
                    let width = if *layer == "PV_OUTLINE" || *layer == "PV_FRAME" {
                        1.35
                    } else {
                        0.9
                    };
                    painter.line_segment([c1, c2], Stroke::new(width, col));
                }
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
            } => {
                let r_px = (*radius as f32) * px_per_mm;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                painter.circle_stroke(c, r_px, Stroke::new(1.1, layer_color(layer)));
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
            } => {
                let r_px = (*radius as f32) * px_per_mm;
                if r_px < 0.6 {
                    continue;
                }
                let c = to_screen(*cx, *cy);
                if c.x + r_px < clip_rect.min.x
                    || c.x - r_px > clip_rect.max.x
                    || c.y + r_px < clip_rect.min.y
                    || c.y - r_px > clip_rect.max.y
                {
                    continue;
                }
                let mut span = end_angle_deg - start_angle_deg;
                if span <= 0.0 {
                    span += 360.0;
                }
                let arc_px = r_px * (span as f32).to_radians();
                let segs = ((arc_px / 6.0).ceil() as usize).clamp(4, 48);
                let mut pts = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let ang = (start_angle_deg + span * (i as f64 / segs as f64)).to_radians();
                    pts.push(to_screen(cx + radius * ang.cos(), cy + radius * ang.sin()));
                }
                painter.add(egui::Shape::line(pts, Stroke::new(1.1, layer_color(layer))));
            }
            Entity2D::Polyline {
                layer,
                points,
                closed,
            } => {
                if points.len() >= 2 {
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for &(x, y) in points {
                        let sp = to_screen(x, y);
                        min_x = min_x.min(sp.x);
                        min_y = min_y.min(sp.y);
                        max_x = max_x.max(sp.x);
                        max_y = max_y.max(sp.y);
                    }
                    if max_x < clip_rect.min.x
                        || min_x > clip_rect.max.x
                        || max_y < clip_rect.min.y
                        || min_y > clip_rect.max.y
                    {
                        continue;
                    }
                    let mut pts = Vec::with_capacity(points.len() + usize::from(*closed));
                    for &(x, y) in points {
                        pts.push(to_screen(x, y));
                    }
                    if *closed
                        && let Some(&first) = pts.first()
                    {
                        pts.push(first);
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(1.1, layer_color(layer))));
                }
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                align,
                content,
                ..
            } => {
                let font_px = ((*height as f32) * px_per_mm * 1.15).clamp(5.0, 26.0);
                if font_px < 5.5 {
                    continue;
                }
                let sp = to_screen(*x, *y);
                if !text_clip_rect.contains(sp) {
                    continue;
                }
                let anchor = match align {
                    TextAlign::Left => egui::Align2::LEFT_BOTTOM,
                    TextAlign::Center => egui::Align2::CENTER_BOTTOM,
                    TextAlign::Right => egui::Align2::RIGHT_BOTTOM,
                };
                painter.text(
                    sp,
                    anchor,
                    content,
                    egui::FontId::proportional(font_px),
                    layer_color(layer),
                );
            }
        }
    }

    // 右下角 CAD 实时坐标与缩放比 HUD 胶囊
    let hud_text = if let Some(ptr) = resp.hover_pos() {
        let wx = ((ptr.x - center.x) / px_per_mm) + world_cx;
        let wy = ((center.y - ptr.y) / px_per_mm) + world_cy;
        format!("X: {wx:.0} mm   Y: {wy:.0} mm   |   缩放 {:.0}%", *zoom * 100.0)
    } else {
        format!("比例 1:{:.0}   |   缩放 {:.0}%", sheet.scale, *zoom * 100.0)
    };
    let hud_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 255.0, rect.bottom() - 24.0),
        egui::vec2(248.0, 19.0),
    );
    let hud_bg = if dark_cad_bg {
        Color32::from_rgba_unmultiplied(15, 22, 32, 210)
    } else {
        Color32::from_rgba_unmultiplied(242, 246, 252, 225)
    };
    let hud_fg = if dark_cad_bg {
        Color32::from_rgb(210, 224, 240)
    } else {
        theme::TEXT_PRIMARY
    };
    painter.rect_filled(hud_rect, CornerRadius::same(4), hud_bg);
    painter.rect_stroke(hud_rect, CornerRadius::same(4), Stroke::new(0.8, theme::BORDER_LIGHT), egui::StrokeKind::Inside);
    painter.text(
        hud_rect.center(),
        egui::Align2::CENTER_CENTER,
        hud_text,
        egui::FontId::proportional(10.5),
        hud_fg,
    );
}
