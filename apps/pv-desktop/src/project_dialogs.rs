//! 项目工况技术特性表、GB/T 150 材料库选择器、14 列报价与单价配置、BOM 明细与 CAPP 工艺过程卡可视弹窗
//!
//! 对齐高惠说明书 4.1 节（技术特性表 + 材料库）与湖阳工业 14 列报价、BOM 溯源及 CAPP 制造工艺卡全流程闭环。

use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    CappEngine, CappProcessCard, DxfExportOptions, DxfTextEncoding, EngineCommand, GrooveParams,
    GrooveType, IssueSeverity, MediumHazardGroup, PaperSize, PricingProfile, QuoteEngine,
    QuoteReport, StepExportMode, StepExportOptions, StepUpAxis, StrengthCalcReport,
    StrengthReportEngine, WeldClass, WeightSource, compute_groove_area, round_cent,
};
use std::sync::Arc;
use pv_model::policy::csv_escape;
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

/// 渲染当前打开的项目/报价/BOM/CAPP 业务弹窗
pub fn show_project_dialog(app: &mut PvStudioApp, ctx: &Context) {
    let Some(mut dlg) = app.project_dialog.take() else {
        return;
    };
    let mut keep_open = true;
    let mut close_clicked = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut cmds: Vec<EngineCommand> = Vec::new();
    let mut toast_msg: Option<String> = None;
    let mut open_formula_report: Option<pv_engine::FormulaReport> = None;
    let mut rescan_local_files = false;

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
                                cols_extra_ui(ui, meta);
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
                            let get_extra = |k: &str| {
                                meta.extra_params.get(k).map(String::as_str).unwrap_or("")
                            };
                            let csv = format!(
                                "项目,数值\n设备位号,{}\n设备名称,{}\n建设单位,{}\n设计单位,{}\n设计规范,{}\n设备类型,{}\n设计寿命(年),{}\n壳程设计压力(MPa),{:.3}\n管程设计压力(MPa),{:.3}\n壳程设计温度(℃),{:.1}\n管程设计温度(℃),{:.1}\n腐蚀裕量A(mm),{:.1}\n腐蚀裕量B(mm),{:.1}\n介质名称,{}\n介质密度(kg/m3),{:.1}\n焊接接头系数,{:.2}\n基本风压Po(Pa),{}\n地面粗糙度类别,{}\n抗震设防烈度,{}\n保温层厚度(mm),{}\n场地类别,{}\n基本雪压(Pa),{}\n工作压力(MPa),{}\n工作温度(℃),{}\n充装系数,{}\n焊后热处理,{}\n介质特性,{}\n安全技术规范,{}\n焊接规程,{}\n焊材标准,{}\n无损检测要求,{}\n油漆包装运输,{}\n",
                                csv_escape(&meta.equipment_tag),
                                csv_escape(&meta.equipment_name),
                                csv_escape(&meta.client),
                                csv_escape(&meta.company_name),
                                csv_escape(&meta.design_code),
                                csv_escape(&meta.equipment_type),
                                meta.design_life_years,
                                meta.design_pressure_a_mpa,
                                meta.design_pressure_b_mpa,
                                meta.design_temp_a_c,
                                meta.design_temp_b_c,
                                meta.corr_allow_a_mm,
                                meta.corr_allow_b_mm,
                                csv_escape(&meta.medium),
                                meta.fluid_density_kg_m3,
                                meta.weld_joint_efficiency,
                                csv_escape(get_extra("基本风压Po(Pa)")),
                                csv_escape(get_extra("地面粗糙度类别")),
                                csv_escape(get_extra("抗震设防烈度")),
                                csv_escape(get_extra("保温层厚度(mm)")),
                                csv_escape(get_extra("场地类别")),
                                csv_escape(get_extra("基本雪压(Pa)")),
                                csv_escape(get_extra("工作压力(MPa)")),
                                csv_escape(get_extra("工作温度(℃)")),
                                csv_escape(get_extra("充装系数")),
                                csv_escape(get_extra("焊后热处理")),
                                csv_escape(get_extra("介质特性")),
                                csv_escape(get_extra("安全技术规范")),
                                csv_escape(get_extra("焊接规程")),
                                csv_escape(get_extra("焊材标准")),
                                csv_escape(get_extra("无损检测要求")),
                                csv_escape(get_extra("油漆包装运输")),
                            );
                            toast_msg = Some(write_utf8_csv(&path, &csv));
                        }
                        if ui.button("导出采用标准清单 CSV").clicked() {
                            let path = format!("output/{}_采用标准清单.csv", meta.equipment_tag);
                            let mut csv = String::from("序号,标准编号(含年号),完整标准名称,完整引用\n");
                            for (idx, s) in all_stds.iter().enumerate() {
                                let _ = writeln!(
                                    csv,
                                    "{},{},{},{}",
                                    idx + 1,
                                    csv_escape(s.code_with_year),
                                    csv_escape(&format!("《{}》", s.full_title)),
                                    csv_escape(&s.display_full())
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
            egui::Window::new("压力容器 14 列设备报价单 & 单价配置表 (PricingProfile)")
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
                                    ui.checkbox(&mut profile.saddle_use_solid_weight_override, "鞍座改用 3D 实体重覆盖官标重（防偏轻校核）");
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
                            ("第03列", "特种防腐内衬费", c.col03_lining_cost),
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
                                    ui.label(RichText::new("14 列费用项目").strong());
                                    ui.label(RichText::new("金额（元 CNY，按分圆整）").strong());
                                    ui.end_row();
                                    for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
                                        let col_idx = u8::try_from(idx + 1).unwrap_or(14);
                                        let is_tbd = rep.column_is_tbd(col_idx);
                                        let amt_txt = rep.format_column_amount(col_idx, *val);
                                        let highlight = idx == 11 || idx == 13;
                                        let txt_col = if idx == 13 {
                                            theme::ACCENT_DARK
                                        } else {
                                            theme::TEXT_PRIMARY
                                        };
                                        let amt_col = if is_tbd {
                                            Color32::from_rgb(186, 102, 16)
                                        } else {
                                            txt_col
                                        };
                                        ui.label(RichText::new(*col_no).color(txt_col).strong());
                                        if highlight {
                                            ui.label(RichText::new(*desc).color(txt_col).strong());
                                            ui.label(RichText::new(amt_txt).color(amt_col).strong());
                                        } else {
                                            ui.label(*desc);
                                            ui.label(RichText::new(amt_txt).color(amt_col));
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                        ui.add_space(4.0);
                        egui::CollapsingHeader::new(
                            RichText::new("🔧 焊接节点坡口型式配置与熔敷量试算 (GB/T 985.1)")
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        )
                        .id_salt("quote14_groove_cfg_hdr")
                        .default_open(false)
                        .show(ui, |ui| {
                            let gp_id = egui::Id::NULL.with("pv_quote14_groove_params");
                            let mut gp = ctx
                                .data_mut(|d| d.get_temp::<GrooveParams>(gp_id))
                                .unwrap_or_else(|| GrooveParams::single_v(14.0, 2.0, 2.0, 60.0, 2.5, 2.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.label("坡口型式:");
                                for (gt, lbl) in [
                                    (GrooveType::SquareI, "I形对接"),
                                    (GrooveType::SingleV, "单V形"),
                                    (GrooveType::DoubleX, "X形(双V)"),
                                    (GrooveType::SingleU, "单U形"),
                                    (GrooveType::FilletDouble, "双面角焊缝"),
                                ] {
                                    if ui.radio_value(&mut gp.groove_type, gt, lbl).clicked() {
                                        if matches!(gt, GrooveType::DoubleX | GrooveType::FilletDouble) {
                                            gp.double_sided = true;
                                            gp.front_depth_ratio = 0.5;
                                        }
                                        if matches!(gt, GrooveType::SingleU) && gp.u_root_radius_mm < 1.0 {
                                            gp.u_root_radius_mm = 6.0;
                                            gp.groove_angle_deg = 20.0;
                                        }
                                        if matches!(gt, GrooveType::FilletDouble) && gp.fillet_leg_mm < 1.0 {
                                            gp.fillet_leg_mm = (gp.thickness_mm * 0.7).clamp(6.0, 20.0);
                                        }
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("板厚 δ:");
                                ui.add(egui::DragValue::new(&mut gp.thickness_mm).range(4.0..=150.0).speed(0.5).suffix("mm"));
                                if matches!(gp.groove_type, GrooveType::FilletSingle | GrooveType::FilletDouble) {
                                    ui.label("焊脚 K:");
                                    ui.add(egui::DragValue::new(&mut gp.fillet_leg_mm).range(3.0..=30.0).speed(0.5).suffix("mm"));
                                } else {
                                    ui.label("间隙 b:");
                                    ui.add(egui::DragValue::new(&mut gp.root_gap_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                    ui.label("钝边 p:");
                                    ui.add(egui::DragValue::new(&mut gp.root_face_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                    if !matches!(gp.groove_type, GrooveType::SquareI) {
                                        ui.label("坡口角 α:");
                                        ui.add(egui::DragValue::new(&mut gp.groove_angle_deg).range(10.0..=90.0).speed(1.0).suffix("°"));
                                    }
                                    ui.label("余高 h:");
                                    ui.add(egui::DragValue::new(&mut gp.cap_height_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                }
                            });
                            match compute_groove_area(&gp) {
                                Ok(br) => {
                                    let kg_per_m = br.total_area_mm2 * 1e-6 * 7850.0;
                                    let est_total_kg = kg_per_m * rep.welds.total_weld_length_m;
                                    ui.label(
                                        RichText::new(format!(
                                            "坡口主体: {:.1} mm² | 余高: {:.1} mm² | 总熔敷截面: {:.1} mm² (顶宽 {:.1} mm) → 每米熔敷 {:.2} kg/m（按当前整机 {:.2}m 焊缝估算 {:.1} kg）",
                                            br.groove_body_area_mm2,
                                            br.reinforcement_area_mm2,
                                            br.total_area_mm2,
                                            br.front_top_width_mm,
                                            kg_per_m,
                                            rep.welds.total_weld_length_m,
                                            est_total_kg
                                        ))
                                        .size(10.6)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
                                Err(e) => {
                                    ui.label(
                                        RichText::new(format!("坡口参数校核提示: {e}"))
                                            .size(10.5)
                                            .color(Color32::from_rgb(196, 62, 42)),
                                    );
                                }
                            }
                            ctx.data_mut(|d| d.insert_temp(gp_id, gp));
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
                                    let mut csv = String::from("列号,费用项目,金额(元),单价状态\n");
                                    for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
                                        let col_idx = u8::try_from(idx + 1).unwrap_or(14);
                                        let is_tbd = rep.column_is_tbd(col_idx);
                                        let val_cell = if is_tbd && round_cent(*val).abs() < 1e-6 {
                                            "TBD".to_string()
                                        } else {
                                            format!("{:.2}", round_cent(*val))
                                        };
                                        let status = if is_tbd { "TBD" } else { "已核定" };
                                        let _ = writeln!(csv, "{col_no},{},{val_cell},{status}", csv_escape(desc));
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
            let include_internals = app
                .engine
                .current()
                .is_none_or(|t| t.doc.meta.bom_include_tower_internals);
            let mut toggle_internals: Option<bool> = None;
            egui::Window::new("压力容器 BOM 零部件明细表 / 材料采购汇总表 / 管口成套表")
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
                        ui.horizontal(|ui| {
                            let mut inc = include_internals;
                            if ui
                                .checkbox(&mut inc, "塔内件（塔盘/填料/除沫器）计入重量与报价")
                                .on_hover_text("甲供或另行采购时取消勾选：BOM 明细剔除塔内件，净重与 14 列报价随之重算；3D 三态重量与支承圈焊缝不变")
                                .changed()
                            {
                                toggle_internals = Some(inc);
                            }
                        });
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
                                    let hx_suffix = if bom.total_heat_transfer_area_m2 > 0.0 {
                                        format!("  |  换热管束面积：{:.2} m²", bom.total_heat_transfer_area_m2)
                                    } else {
                                        String::new()
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "衬里内表面积：{:.2} m²  |  油漆外表面积：{:.2} m²  |  设备总容积：{:.3} m³  |  管板钻孔：{} 孔{hx_suffix}",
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
                            ui.selectable_value(active_tab, BomViewTab::DetailBySection, "一、零部件明细表（结构分组）");
                            ui.selectable_value(active_tab, BomViewTab::MaterialSummary, "二、材料采购汇总表");
                            ui.selectable_value(active_tab, BomViewTab::NozzleGrouped, "三、管口成套明细表");
                            ui.separator();
                            ui.label("筛选:");
                            ui.add(
                                egui::TextEdit::singleline(filter_text)
                                    .hint_text("零件名/材料/图号标准/管口位号...")
                                    .desired_width(210.0),                            );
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
                                                            WeightSource::Estimated { basis } => basis.as_str(),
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
                                                        WeightSource::Estimated { basis } => {
                                                            ui.label(RichText::new(basis).size(10.5).color(theme::TEXT_MUTED));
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
                                                                WeightSource::Estimated { basis } => basis.as_str(),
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
                                let path = format!("output/{}_BOM明细表_打印版.html", rep.equipment_tag);
                                let html = bom.to_gaohui_printable_html(&rep.equipment_tag, eq_name, &company);
                                toast_msg = Some(write_utf8_csv(&path, &html));
                            }
                            if ui.button("导出零部件明细表 CSV").clicked() {
                                let path = format!("output/{}_BOM零部件明细表.csv", rep.equipment_tag);
                                let csv = bom.to_gaohui_detail_csv(&rep.equipment_tag, eq_name);
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                            if ui.button("导出材料采购汇总表 CSV").clicked() {
                                let path = format!("output/{}_材料采购汇总表.csv", rep.equipment_tag);
                                let csv = bom.to_gaohui_material_summary_csv(&rep.equipment_tag);
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                            if ui.button("导出平铺 BOM 明细表 CSV").clicked() {
                                let path = format!("output/{}_BOM明细表.csv", rep.equipment_tag);
                                let mut csv = String::from(
                                    "序号,管口分组,零件名称,材质,规格描述,工艺下料尺寸,单台数量,备件数量,单重(kg),总重(kg),工艺路线,内表面积(m2)-衬里,外表面积(m2)-油漆,内容积(m3),重量来源
",
                                );
                                for (idx, item) in bom.items.iter().enumerate() {
                                    let src = match &item.weight_source {
                                        WeightSource::StandardTable { standard } => standard.as_str(),
                                        WeightSource::GeometricFallback => "3D实体解析重",
                                        WeightSource::Estimated { basis } => basis.as_str(),
                                    };
                                    let grp = item.nozzle_group.as_deref().unwrap_or("主体");
                                    let _ = writeln!(
                                        csv,
                                        "{},{},{},{},{},{},{},{},{:.2},{:.2},{},{:.3},{:.3},{:.4},{}",
                                        idx + 1,
                                        csv_escape(grp),
                                        csv_escape(&item.name),
                                        csv_escape(&item.material),
                                        csv_escape(&item.spec),
                                        csv_escape(&item.cutting_size),
                                        item.quantity,
                                        item.spare_quantity,
                                        item.unit_weight_kg,
                                        item.total_weight_kg,
                                        csv_escape(&item.process_route),
                                        item.inner_area_m2,
                                        item.outer_area_m2,
                                        item.internal_volume_m3,
                                        csv_escape(src),
                                    );
                                }
                                let _ = writeln!(
                                    csv,
                                    "合计,,,,,,,,,{:.2},,{:.3},{:.3},{:.4},{}",
                                    bom.total_net_weight_kg,
                                    bom.total_lining_inner_area_m2,
                                    bom.total_paint_outer_area_m2,
                                    bom.total_internal_volume_m3,
                                    csv_escape(&if bom.total_heat_transfer_area_m2 > 0.0 {
                                        format!(
                                            "设备总净重/壳体衬里面积/壳体油漆面积/总容积(另含换热管束面积 {:.2} m2)",
                                            bom.total_heat_transfer_area_m2
                                        )
                                    } else {
                                        "设备总净重/壳体衬里面积/壳体油漆面积/总容积".to_string()
                                    }),
                                );
                                toast_msg = Some(write_utf8_csv(&path, &csv));
                            }
                        });
                    }
                });
            if let Some(v) = toggle_internals
                && let Some(tab) = app.engine.current()
            {
                let mut meta = tab.doc.meta.clone();
                meta.bom_include_tower_internals = v;
                app.engine.dispatch(EngineCommand::UpdateProjectMeta { meta });
            }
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
                                        "{},{},{},{},{},{}",
                                        s.step_no,
                                        csv_escape(&s.operation_name),
                                        csv_escape(&s.workshop),
                                        csv_escape(s.qc_point.code()),
                                        csv_escape(&s.standard_ref),
                                        csv_escape(&s.key_requirements)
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
                        let unchecked_n = rep.unchecked_components.len();
                        let status_col = if !rep.all_passed {
                            Color32::from_rgb(206, 42, 42)
                        } else if unchecked_n > 0 {
                            Color32::from_rgb(186, 102, 16)
                        } else {
                            Color32::from_rgb(16, 132, 58)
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
                                if !rep.all_passed {
                                    if unchecked_n > 0 {
                                        format!("存在不合格项（另有 {unchecked_n} 个受压元件未校核）")
                                    } else {
                                        "存在不合格项".to_string()
                                    }
                                } else if unchecked_n == 0 {
                                    "全部合格".to_string()
                                } else if rep.components.is_empty() {
                                    format!("无已校核受压主件，{unchecked_n} 个受压元件未校核")
                                } else {
                                    format!("已校核项合格，{unchecked_n} 个受压元件未校核")
                                },
                            ))
                            .size(11.5)
                            .strong()
                            .color(status_col),
                        );
                        if !rep.unchecked_components.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "⚠ 未纳入强度校核（须另行按 SW6 校核）：{}",
                                    rep.unchecked_components.join("；")
                                ))
                                .size(11.0)
                                .color(Color32::from_rgb(186, 102, 16)),
                            );
                        }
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
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "TSG 21-2016 双对数 p-V 划类曲线与工况落点（{}）",
                                match hazard_group {
                                    MediumHazardGroup::Group1ToxicOrExplosive => "图 A-1 第一组介质",
                                    MediumHazardGroup::Group2General => "图 A-2 第二组介质",
                                }
                            ))
                            .size(11.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            draw_tsg21_pv_chart(ui, *hazard_group, &rep.tsg21.chambers);
                        });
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
                                            } else if c.formula_note.contains("未命中")
                                                || c.formula_note.contains("不得外推")
                                                || c.formula_note.contains("超限")
                                                || c.formula_note.contains("超出")
                                                || c.formula_note.contains("适用范围")
                                                || c.formula_note.contains("无解")
                                            {
                                                ("超限/未校核", Color32::from_rgb(206, 42, 42))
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
                            if ui
                                .button("📐 打开公式计算书 (CalculateView)")
                                .on_hover_text("打开高惠风格符号公式与带单位代入可视化计算书视图")
                                .clicked()
                            {
                                open_formula_report =
                                    Some(StrengthReportEngine::to_formula_report(rep.as_ref()));
                            }
                        });
                        }
                    }
                });
        }
        ProjectDialog::ExportConfig {
            bundle_dir,
            high_hazard_medium,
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
                                RichText::new("自动同步输出：2D DXF 施工图、STEP 三维装配、GB/T 150 强度计算书、14 列报价单、BOM 明细表、CAPP 工艺卡、离线 3D 看图包与 .pvdoc 源文档。")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                            ui.checkbox(
                                high_hazard_medium,
                                "第一组高危介质（剧毒/高度危害/易爆，已按当前文档介质自动推断，可人工覆写）",
                            );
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
                                        let dir = bundle_dir.trim();
                                        if dir.is_empty() {
                                            toast_msg = Some("请先输入有效的交付包输出目录。".to_string());
                                        } else {
                                            cmds.push(EngineCommand::ExportDeliveryBundle {
                                                output_dir: dir.to_string(),
                                                dxf_opts: dxf_opts.clone(),
                                                step_opts: step_opts.clone(),
                                                high_hazard_medium: *high_hazard_medium,
                                                check_full_vacuum: false,
                                            });
                                        }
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
                                        let p = dxf_path.trim();
                                        if p.is_empty() {
                                            toast_msg = Some("请先输入有效的 DXF 输出文件路径。".to_string());
                                        } else {
                                            cmds.push(EngineCommand::ExportDxf {
                                                path: p.to_string(),
                                                options: dxf_opts.clone(),
                                            });
                                        }
                                    }
                                    if ui.button("导出环纵焊缝展开图 DXF").clicked() {
                                        let tag = app
                                            .engine
                                            .current()
                                            .map(|t| t.doc.meta.equipment_tag.clone())
                                            .unwrap_or_else(|| "vessel".to_string());
                                        cmds.push(EngineCommand::ExportFabricationDxf {
                                            path: format!("output/{tag}_环纵焊缝展开图.dxf"),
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
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("导出 STEP AP214 模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                        .clicked()
                                    {
                                        let p = step_path.trim();
                                        if p.is_empty() {
                                            toast_msg = Some("请先输入有效的 STEP 输出文件路径。".to_string());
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

                    ui.add_space(8.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("三、第三方兼容工程模型导出 (.ghpv)")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("导出 .ghpv 兼容模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                        .clicked()
                                    {
                                        let p = step_path.trim();
                                        if p.is_empty() {
                                            toast_msg = Some("请先输入有效的 .ghpv 输出文件路径。".to_string());
                                        } else {
                                            cmds.push(EngineCommand::ExportGhpv {
                                                path: derive_ghpv_path(p),
                                            });
                                        }
                                    }
                                });
                            });
                            ui.label(
                                RichText::new("导出标准 ZIP 归档结构的 .ghpv 兼容工程包（含整机技术特性表、装配点、主构件与附属件全量参数）。")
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
            folder_path,
            folder_scanned_files,
            folder_ref_meshes,
            ref_mesh_scale,
            picker,
        } => {
            if let Some((target, picked)) = picker.poll() {
                match (target, picked) {
                    (NativePickTarget::ModelFile, Some(chosen)) => {
                        *load_path = chosen.clone();
                        cmds.push(EngineCommand::LoadDocument { path: chosen });
                        close_clicked = true;
                    }
                    (NativePickTarget::ModelFile, None) => {
                        toast_msg = Some("已取消文件选择。".to_string());
                    }
                    (NativePickTarget::Folder, Some(chosen)) => {
                        *folder_path = chosen;
                        let p = std::path::Path::new(folder_path.trim());
                        if p.is_dir() {
                            *folder_scanned_files = scan_model_files_in_dir(p, 6);
                            *folder_ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
                            toast_msg = Some(format!(
                                "已扫描目录：{} 个参数化模型（.pvdoc/.ghpv），{} 个参考底模（.stl/.obj）",
                                folder_scanned_files.len(),
                                folder_ref_meshes.len()
                            ));
                        }
                    }
                    (NativePickTarget::Folder, None) => {
                        toast_msg = Some("已取消文件夹选择。".to_string());
                    }
                }
            }
            let picker_busy = picker.is_busy();
            if picker_busy {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            egui::Window::new("本地项目文件管理、文件夹浏览与参考底模导入 (.pvdoc / .ghpv / .stl / .obj)")
                .open(&mut keep_open)
                .resizable(true)
                .default_size(clamp_sz(720.0, 620.0))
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
                                ui.add(egui::TextEdit::singleline(save_path).desired_width(340.0));
                                if ui
                                    .add(egui::Button::new(RichText::new("保存文档").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                    .clicked()
                                {
                                    let p = save_path.trim();
                                    if p.is_empty() {
                                        toast_msg = Some("请先输入有效的文档保存路径。".to_string());
                                    } else {
                                        cmds.push(EngineCommand::SaveDocument {
                                            path: p.to_string(),
                                        });
                                        rescan_local_files = true;
                                    }
                                }
                                if ui.button("导出 .ghpv").clicked() {
                                    let p = save_path.trim();
                                    if p.is_empty() {
                                        toast_msg = Some("请先输入有效的 .ghpv 导出路径。".to_string());
                                    } else {
                                        cmds.push(EngineCommand::ExportGhpv {
                                            path: derive_ghpv_path(p),
                                        });
                                        rescan_local_files = true;
                                    }
                                }
                            });
                        });

                    ui.add_space(6.0);

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("二、打开单个项目文件 (.pvdoc / .ghpv)")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                if ui.small_button("刷新默认目录").clicked() {
                                    *scanned_files = scan_local_pvdoc_files();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("文件路径:");
                                ui.add(egui::TextEdit::singleline(load_path).desired_width(340.0));
                                let pick_lbl = if picker_busy { "选择中…" } else { "浏览文件…" };
                                if ui.add_enabled(!picker_busy, egui::Button::new(pick_lbl)).clicked() {
                                    picker.start(NativePickTarget::ModelFile, ctx.clone());
                                }
                                if ui.button("直接打开").clicked() && !load_path.trim().is_empty() {
                                    cmds.push(EngineCommand::LoadDocument {
                                        path: load_path.trim().to_string(),
                                    });
                                    close_clicked = true;
                                }
                            });
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(format!("已发现默认目录 (projects/、output/、backups/) 下的模型（{} 个）：", scanned_files.len()))
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ScrollArea::vertical()
                                .id_salt("pvdoc_files_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    if scanned_files.is_empty() {
                                        ui.label(RichText::new("暂无已保存的 .pvdoc 或 .ghpv 文件，可直接将模型文件或文件夹拖入窗口导入。").size(11.0).color(theme::TEXT_MUTED));
                                    } else {
                                        for fpath in scanned_files.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fpath).size(11.2));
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

                    ui.add_space(6.0);

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("三、从任意文件夹递归扫描并导入模型 / 只读参考底模（支持直接拖入主窗口）")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.horizontal(|ui| {
                                ui.label("目录路径:");
                                ui.add(
                                    egui::TextEdit::singleline(folder_path)
                                        .hint_text("点击「浏览文件夹…」选择目录，或粘贴本地路径")
                                        .desired_width(290.0),
                                );
                                let pick_folder_lbl = if picker_busy { "选择中…" } else { "浏览文件夹…" };
                                if ui.add_enabled(!picker_busy, egui::Button::new(pick_folder_lbl)).clicked() {
                                    picker.start(NativePickTarget::Folder, ctx.clone());
                                }
                                if ui.button("递归扫描").clicked() {
                                    let p = std::path::Path::new(folder_path.trim());
                                    if p.is_dir() {
                                        *folder_scanned_files = scan_model_files_in_dir(p, 6);
                                        *folder_ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
                                        toast_msg = Some(format!(
                                            "目录扫描完成：{} 个 .pvdoc/.ghpv，{} 个 .stl/.obj",
                                            folder_scanned_files.len(),
                                            folder_ref_meshes.len()
                                        ));
                                    } else {
                                        folder_scanned_files.clear();
                                        folder_ref_meshes.clear();
                                        toast_msg = Some(format!("目录不存在或不是文件夹：{}", folder_path.trim()));
                                    }
                                }
                                if !folder_scanned_files.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(RichText::new("批量导入(≤12)").color(Color32::WHITE))
                                                .fill(theme::ACCENT_BLUE),
                                        )
                                        .clicked()
                                {
                                    for fpath in folder_scanned_files.iter().take(12) {
                                        cmds.push(EngineCommand::LoadDocument {
                                            path: fpath.clone(),
                                        });
                                    }
                                    close_clicked = true;
                                }
                            });
                            ui.label(
                                RichText::new(
                                    "说明：.pvdoc / .ghpv 作为可编辑参数化文档打开；.stl / .obj 作为只读半透明参考底模叠加至当前视口（不计入设备重量/BOM）。",
                                )
                                .size(10.8)
                                .color(theme::TEXT_MUTED),
                            );
                            ScrollArea::vertical()
                                .id_salt("folder_models_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    if folder_scanned_files.is_empty() {
                                        ui.label(
                                            RichText::new("点击「浏览文件夹…」选择本地目录，或直接将文件夹拖入主窗口。")
                                                .size(11.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    } else {
                                        for fpath in folder_scanned_files.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fpath).size(11.2));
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
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("参考底模 (.stl / .obj，发现 {} 个)  单位比例:", folder_ref_meshes.len()))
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
                                    close_clicked = true;
                                }
                            });
                            if !folder_ref_meshes.is_empty() {
                                ScrollArea::vertical()
                                    .id_salt("folder_ref_meshes_scroll")
                                    .max_height(88.0)
                                    .show(ui, |ui| {
                                        for mpath in folder_ref_meshes.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(mpath).size(11.0).color(theme::TEXT_SECONDARY));
                                                if ui.small_button("叠加底模").clicked() {
                                                    cmds.push(EngineCommand::LoadReferenceMesh {
                                                        path: mpath.clone(),
                                                        scale: *ref_mesh_scale,
                                                    });
                                                    close_clicked = true;
                                                }
                                            });
                                        }
                                    });
                            }
                        });
                });
        }
        ProjectDialog::Drawing2DPreview(state) => {
            crate::drawing_2d_preview::show_drawing_2d_preview_window(
                app,
                ctx,
                &mut keep_open,
                clamp_sz(1060.0, 690.0),
                state,
                &mut cmds,
            );
        }
        ProjectDialog::MaterialPresetEditor(preset) => {
            if crate::handbook_dialog::show_material_preset_window(ctx, &mut keep_open, preset, &mut cmds) {
                close_clicked = true;
            }
        }
        ProjectDialog::CodeHandbook(state) => {
            crate::handbook_dialog::show_code_handbook_window(app, ctx, &mut keep_open, state);
        }
        ProjectDialog::EnterpriseDb(state) => {
            if crate::enterprise_db_dialog::show_enterprise_db_window(
                app,
                ctx,
                &mut keep_open,
                clamp_sz(940.0, 610.0),
                state,
                &mut cmds,
                &mut toast_msg,
            ) {
                close_clicked = true;
            }
        }
    }

    for c in cmds {
        app.engine.dispatch(c);
    }
    if rescan_local_files {
        if let ProjectDialog::ProjectFileIo { scanned_files, .. } = &mut dlg {
            *scanned_files = scan_local_pvdoc_files();
        }
    }
    if let Some(msg) = toast_msg {
        app.engine.status_message = msg;
    }
    if let Some(report) = open_formula_report {
        app.active_dialog = Some(crate::dialogs::ActiveDialog::FormulaCalcView {
            report,
            math_mode: true,
            decimals: 2,
            export_hint: String::new(),
        });
    }
    if keep_open && !close_clicked {
        app.project_dialog = Some(dlg);
    }
}

/// 绘制 TSG 21-2016 附件 A 图 A-1 / 图 A-2 双对数 p-V 划类曲线与当前工况红十字落点
fn draw_tsg21_pv_chart(
    ui: &mut egui::Ui,
    hazard_group: MediumHazardGroup,
    chambers: &[pv_engine::ChamberPlotPoint],
) {
    let desired = egui::vec2(ui.available_width().clamp(420.0, 860.0), 175.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(249, 252, 255));
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    let pad_l = 52.0;
    let pad_r = 18.0;
    let pad_t = 16.0;
    let pad_b = 28.0;
    let plot = egui::Rect::from_min_max(
        egui::pos2(rect.left() + pad_l, rect.top() + pad_t),
        egui::pos2(rect.right() - pad_r, rect.bottom() - pad_b),
    );
    if plot.width() <= 20.0 || plot.height() <= 20.0 {
        return;
    }

    let log_v_min = 0.03_f64.log10();
    let log_v_max = 1000.0_f64.log10();
    let log_p_min = 0.1_f64.log10();
    let log_p_max = 100.0_f64.log10();
    let to_pos = |v: f64, p: f64| -> egui::Pos2 {
        let lv = v.clamp(0.03, 1000.0).log10();
        let lp = p.clamp(0.1, 100.0).log10();
        let tx = ((lv - log_v_min) / (log_v_max - log_v_min)) as f32;
        let ty = ((lp - log_p_min) / (log_p_max - log_p_min)) as f32;
        egui::pos2(plot.left() + tx * plot.width(), plot.bottom() - ty * plot.height())
    };

    let grid_stroke = Stroke::new(0.7, Color32::from_rgb(218, 228, 238));
    for &(v, lbl) in &[
        (0.03, "0.03"),
        (0.1, "0.1"),
        (1.0, "1"),
        (10.0, "10"),
        (100.0, "100"),
        (1000.0, "1000"),
    ] {
        let x = to_pos(v, 0.1).x;
        painter.line_segment([egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())], grid_stroke);
        painter.text(
            egui::pos2(x, plot.bottom() + 4.0),
            egui::Align2::CENTER_TOP,
            lbl,
            egui::FontId::proportional(9.5),
            theme::TEXT_SECONDARY,
        );
    }
    for &(p, lbl) in &[(0.1, "0.1"), (1.0, "1.0"), (1.6, "1.6"), (10.0, "10"), (100.0, "100")] {
        let y = to_pos(0.03, p).y;
        painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], grid_stroke);
        painter.text(
            egui::pos2(plot.left() - 5.0, y),
            egui::Align2::RIGHT_CENTER,
            lbl,
            egui::FontId::proportional(9.5),
            theme::TEXT_SECONDARY,
        );
    }
    painter.rect_stroke(plot, CornerRadius::ZERO, Stroke::new(1.0, theme::TEXT_SECONDARY), egui::StrokeKind::Inside);

    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 2.0),
        egui::Align2::CENTER_BOTTOM,
        "几何容积 V (m³，对数坐标)",
        egui::FontId::proportional(10.0),
        theme::TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        "p (MPa)",
        egui::FontId::proportional(10.0),
        theme::TEXT_SECONDARY,
    );

    let bound_stroke = Stroke::new(1.8, theme::ACCENT_BLUE);
    let bound_stroke_hi = Stroke::new(1.8, Color32::from_rgb(196, 86, 22));
    match hazard_group {
        MediumHazardGroup::Group1ToxicOrExplosive => {
            let pts = vec![to_pos(0.03, 1.6), to_pos(0.125, 1.6), to_pos(2.0, 0.1)];
            painter.add(egui::Shape::line(pts, bound_stroke_hi));
            painter.text(
                to_pos(0.22, 0.28),
                egui::Align2::CENTER_CENTER,
                "第 II 类",
                egui::FontId::proportional(11.5),
                theme::ACCENT_DARK,
            );
            painter.text(
                to_pos(18.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "第 III 类 (p≥1.6 或 p·V≥0.2)",
                egui::FontId::proportional(11.5),
                Color32::from_rgb(180, 60, 24),
            );
        }
        MediumHazardGroup::Group2General => {
            let pts_12 = vec![to_pos(0.03, 1.6), to_pos(0.625, 1.6), to_pos(10.0, 0.1)];
            painter.add(egui::Shape::line(pts_12, bound_stroke));
            let pts_23 = vec![
                to_pos(0.03, 10.0),
                to_pos(0.1, 10.0),
                to_pos(0.625, 1.6),
                to_pos(1000.0, 1.6),
            ];
            painter.add(egui::Shape::line(pts_23, bound_stroke_hi));
            painter.text(
                to_pos(0.35, 0.35),
                egui::Align2::CENTER_CENTER,
                "第 I 类",
                egui::FontId::proportional(11.0),
                Color32::from_rgb(16, 132, 58),
            );
            painter.text(
                to_pos(60.0, 0.45),
                egui::Align2::CENTER_CENTER,
                "第 II 类",
                egui::FontId::proportional(11.0),
                theme::ACCENT_DARK,
            );
            painter.text(
                to_pos(30.0, 12.0),
                egui::Align2::CENTER_CENTER,
                "第 III 类",
                egui::FontId::proportional(11.5),
                Color32::from_rgb(180, 60, 24),
            );
        }
    }

    let dot_col = Color32::from_rgb(216, 38, 38);
    let cross_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(216, 38, 38, 135));
    for ch in chambers {
        if ch.design_pressure_mpa < 0.1 || ch.volume_m3 < 0.03 {
            painter.text(
                egui::pos2(plot.right() - 6.0, plot.bottom() - 6.0),
                egui::Align2::RIGHT_BOTTOM,
                format!("{}: 常压/微容积不入图 (p={:.2} MPa, V={:.3} m³)", ch.chamber_name, ch.design_pressure_mpa, ch.volume_m3),
                egui::FontId::proportional(10.0),
                theme::TEXT_MUTED,
            );
            continue;
        }
        let pt = to_pos(ch.volume_m3, ch.design_pressure_mpa);
        painter.line_segment([egui::pos2(plot.left(), pt.y), egui::pos2(plot.right(), pt.y)], cross_stroke);
        painter.line_segment([egui::pos2(pt.x, plot.top()), egui::pos2(pt.x, plot.bottom())], cross_stroke);
        painter.circle_filled(pt, 4.5, dot_col);
        painter.circle_stroke(pt, 6.5, Stroke::new(1.2, dot_col));
        let lbl = format!("{} ({:.2}m³, {:.2}MPa)", ch.chamber_name, ch.volume_m3, ch.design_pressure_mpa);
        let align = if pt.x > plot.center().x {
            egui::Align2::RIGHT_BOTTOM
        } else {
            egui::Align2::LEFT_BOTTOM
        };
        let dx = if pt.x > plot.center().x { -8.0 } else { 8.0 };
        painter.text(
            egui::pos2(pt.x + dx, (pt.y - 6.0).max(plot.top() + 12.0)),
            align,
            lbl,
            egui::FontId::proportional(10.2),
            dot_col,
        );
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

/// 异步原生系统文件/文件夹选择框类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativePickTarget {
    ModelFile,
    Folder,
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

    /// 在后台线程拉起系统原生选择框并在完成后通知 egui 刷新
    pub fn start(&self, target: NativePickTarget, ctx: Context) {
        self.start_with_runner(target, move || {
            let res = match target {
                NativePickTarget::ModelFile => pick_model_file_native(),
                NativePickTarget::Folder => pick_folder_native(),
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

/// 调用系统原生文件选择对话框选择单个 `.pvdoc` 或 `.ghpv` 模型文件
pub fn pick_model_file_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择压力容器模型文件 (.pvdoc / .ghpv)\")")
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
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '压力容器模型 (*.pvdoc;*.ghpv)|*.pvdoc;*.ghpv|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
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
                "--title=选择压力容器模型文件",
                "--file-filter=模型文件 | *.pvdoc *.ghpv",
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

/// 判断路径是否为本系统可导入的参数化模型文件（`.pvdoc` 或 `.ghpv`）
pub fn is_supported_model_file(path: &std::path::Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pvdoc") || ext.eq_ignore_ascii_case("ghpv"))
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

/// 渲染并编辑技术特性表左栏的「制造检验与环境载荷参数（对齐高惠 V2.1 规范）」子分区
fn cols_extra_ui(ui: &mut egui::Ui, meta: &mut ProjectMeta) {
    ui.add_space(6.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("制造检验与环境载荷参数（高惠 V2.1 规范）")
                .size(11.5)
                .strong()
                .color(theme::ACCENT_DARK),
        );
    });
    ui.add_space(3.0);
    if ui
        .small_button("一键套用高惠行业推荐规范 (C=3mm / φ=1.0 / 100%RT)")
        .clicked()
    {
        meta.apply_ghpv_industry_defaults();
    }
    ui.add_space(4.0);
    Grid::new("tech_spec_ghpv_extra_grid")
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            for (label, key, hint) in [
                ("基本风压 Po (Pa):", "基本风压Po(Pa)", "如 550 / 850"),
                ("地面粗糙度类别:", "地面粗糙度类别", "A类 / B类 / C类"),
                ("抗震设防烈度:", "抗震设防烈度", "如 7度(0.10g)"),
                ("保温层厚度 (mm):", "保温层厚度(mm)", "0 或 50 / 80"),
                ("场地类别:", "场地类别", "Ⅰ类 / Ⅱ类 / Ⅲ类 / Ⅳ类"),
                ("基本雪压 (Pa):", "基本雪压(Pa)", "如 450 / 600"),
                ("工作压力 (MPa):", "工作压力(MPa)", "如 0.1 / 0.4"),
                ("工作温度 (℃):", "工作温度(℃)", "如 20 / 80"),
                ("充装系数:", "充装系数", "0.85 ~ 0.90"),
                ("焊后热处理:", "焊后热处理", "不需要 / 需要"),
                ("介质特性:", "介质特性", "无毒不易爆 / 易燃易爆 / 极度危害"),
                ("安全技术规范:", "安全技术规范", "TSG 21-2016"),
                ("焊接规程:", "焊接规程", "NB/T 47015-2023"),
                ("焊材标准:", "焊材标准", "NB/T 47018"),
                (
                    "无损检测要求:",
                    "无损检测要求",
                    "RT 100% | NB/T 47013.2-2015 AB级 II级合格",
                ),
                ("油漆包装运输:", "油漆包装运输", "NB/T 10558-2021"),
            ] {
                ui.label(label);
                let mut val = meta
                    .extra_params
                    .get(key)
                    .cloned()
                    .unwrap_or_default();
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut val)
                        .hint_text(hint)
                        .desired_width(190.0),
                );
                if resp.changed() {
                    if val.trim().is_empty() {
                        meta.extra_params.remove(key);
                    } else {
                        meta.extra_params.insert(key.to_string(), val);
                    }
                }
                ui.end_row();
            }
        });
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
    use super::{AsyncNativePicker, NativePickTarget, derive_ghpv_path};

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
}
