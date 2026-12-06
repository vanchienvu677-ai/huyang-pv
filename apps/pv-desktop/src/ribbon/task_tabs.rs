//! 9 大工程任务 Ribbon 新增页签渲染与结构元信息
//!
//! 承载「工况与设计条件」「校核与计算」与统一分类预设选择器，
//! 并提供 9 大页签结构元数据供界面与自动化回归测试共用。

use super::{
    DEMO_EQUIPMENT_PRESETS, RibbonTab, doc_equipment_tag, find_target_main_id,
    open_sphere_quick_calc, ribbon_large_menu_btn, start_sw6_json_picker_async,
    trigger_clash_check,
};
use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use egui::{RichText, Ui};
use pv_engine::EngineCommand;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{ribbon_group, ribbon_large_btn, theme};

/// 正式 Ribbon 单个页签的分组与核心按钮描述（用于架构规范校验与回归测试）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RibbonTabSpec {
    pub tab: RibbonTab,
    pub label: &'static str,
    pub groups: &'static [&'static str],
    pub buttons: &'static [&'static str],
}

/// 9 大正式 Ribbon 任务页结构清单（与实际渲染一一对应）
pub(crate) const RIBBON_TAB_SPECS: [RibbonTabSpec; 9] = [
    RibbonTabSpec {
        tab: RibbonTab::Start,
        label: "开始",
        groups: &["新建与示例", "协同与看板"],
        buttons: &[
            "向导建模",
            "空白设备",
            "内置示例",
            "AI 工艺建模",
            "保存方案快照",
            "车间报工",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::DesignConditions,
        label: "工况与设计条件",
        groups: &["工况与特性表", "全机批量配置", "标准与企业配置"],
        buttons: &[
            "技术特性表",
            "主材预设",
            "批量换材",
            "液位与保温",
            "特种内衬",
            "企业与图签",
            "规范速查",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::MainParts,
        label: "主构件",
        groups: &["承压壳体主构件", "法兰与密封", "支承与姿态"],
        buttons: &[
            "筒体",
            "椭圆封头",
            "锥壳",
            "球/碟封头",
            "平盖封头",
            "膨胀节",
            "设备法兰",
            "垫片",
            "固定管板",
            "裙座",
            "立/卧转换",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::Attachments,
        label: "附属件与内衬",
        groups: &[
            "接管与人孔",
            "支座与加强",
            "仪表与内件",
            "铭牌与接地",
            "吊装与安全防腐",
        ],
        buttons: &[
            "工艺管口",
            "法兰人孔",
            "管口工作台",
            "管口总表",
            "卧式鞍座",
            "立式耳座",
            "外压加强圈",
            "支腿 / 支座",
            "保温支承圈",
            "视镜",
            "塔盘/填料",
            "手孔与液位计",
            "内件与夹套",
            "铭牌支架",
            "静电接地板",
            "吊耳/轴耳",
            "安全泄放/排净",
            "牺牲阳极块",
            "特种内衬",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::HeatExchanger,
        label: "换热器",
        groups: &["管壳换热器核心", "专项换热器建模"],
        buttons: &["2D 交互布管", "抽芯爆炸", "固定管板", "绕管缠绕向导"],
    },
    RibbonTabSpec {
        tab: RibbonTab::ProprietaryEquipment,
        label: "专有设备",
        groups: &[
            "立式常压储罐 (GB 50341)",
            "球罐 (GB/T 12337)",
            "工业散料料仓 (Janssen)",
        ],
        buttons: &[
            "罐底板",
            "自支撑拱顶",
            "球壳板",
            "赤道支柱",
            "预焊件",
            "锥斗卸料",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::LadderPlatform,
        label: "梯子与平台",
        groups: &["塔器与卧式梯子平台 (HG/T 21543)"],
        buttons: &["塔器平台", "卧式平台", "钢直梯", "螺旋盘梯", "批量平台"],
    },
    RibbonTabSpec {
        tab: RibbonTab::Verification,
        label: "校核与计算",
        groups: &[
            "强度与规范校核",
            "碰撞与焊缝核查",
            "专有设备计算",
            "SW6 外部联动",
        ],
        buttons: &[
            "强度计算书",
            "规范速查",
            "自定义计算",
            "干涉与净距检查",
            "焊缝焊材核查",
            "专有设备计算",
            "SW6 联动",
        ],
    },
    RibbonTabSpec {
        tab: RibbonTab::Export,
        label: "图纸与交付",
        groups: &[
            "2D 图纸与预览",
            "工程清单与报价",
            "3D 模型与接口",
            "交付与配置",
        ],
        buttons: &[
            "2D 图预览",
            "排板与提资",
            "2D 出图",
            "材料 BOM",
            "14 列报价",
            "CAPP 工艺卡",
            "STEP 导出",
            "工程接口",
            "交付包",
            "导出配置",
        ],
    },
];

/// 返回指定 Ribbon 页签的悬停分组概览提示（复用 `RIBBON_TAB_SPECS` 唯一清单）
pub(super) fn ribbon_tab_hover_tip(tab: RibbonTab) -> String {
    RIBBON_TAB_SPECS
        .iter()
        .find(|s| s.tab == tab)
        .map(|s| {
            format!(
                "{}（{} 项入口）：{}",
                s.label,
                s.buttons.len(),
                s.groups.join(" / ")
            )
        })
        .unwrap_or_else(|| tab.label().to_string())
}

/// 按设备类别分组的内置示例清单（统一挂载于「开始 > 内置示例」，消除多处重复入口）
const PRESET_CATEGORIES: [(&str, &[&str]); 3] = [
    ("换热器示例", &["3e128", "e205", "aes", "wound"]),
    ("容器与塔器示例", &["v1101", "y101", "ydt10"]),
    ("专有设备示例", &["tank", "sphere", "silo"]),
];

fn preset_label(key: &str) -> &'static str {
    match key {
        "e205" => "E-205 U 形管换热器",
        "wound" => "绕管式换热器模板",
        _ => DEMO_EQUIPMENT_PRESETS
            .iter()
            .find(|(k, _)| *k == key)
            .map_or("内置示例设备", |(_, lbl)| *lbl),
    }
}

/// 统一分类内置示例菜单（仅保留在「开始」页签，消除与文件菜单及换热器页签的重复）
pub(super) fn render_categorized_preset_menu(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_large_menu_btn(ui, CadIcon::Wizard, "内置示例 ▾", |ui| {
        for (cat_idx, (cat_name, keys)) in PRESET_CATEGORIES.iter().enumerate() {
            if cat_idx > 0 {
                ui.separator();
            }
            ui.label(
                RichText::new(*cat_name)
                    .size(theme::FONT_LABEL)
                    .color(theme::TEXT_MUTED),
            );
            for &key in *keys {
                if ui.button(preset_label(key)).clicked() {
                    app.clear_document_dialogs_and_rollback();
                    app.engine.dispatch(EngineCommand::OpenPreset {
                        key: key.to_string(),
                    });
                    ui.close();
                }
            }
        }
    });
}

/// ② 工况与设计条件页签
pub(super) fn render_tab_design_conditions(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "工况与特性表", |ui| {
        if ribbon_large_btn(ui, CadIcon::TechTable, "技术特性表", false, None)
            .on_hover_text("编辑设备位号、设计压力/温度、腐蚀裕量与介质参数")
            .clicked()
        {
            app.open_tech_spec_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::FormatBrush, "主材预设", false, None)
            .on_hover_text("设置壳体、封头、接管、法兰、支座默认牌号，新建构件自动继承")
            .clicked()
        {
            app.open_material_preset_dialog();
        }
    });

    ribbon_group(ui, "全机批量配置", |ui| {
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "批量换材", false, None)
            .on_hover_text("按构件类别（主壳体/接管/法兰/支座）一键批量修改材料牌号")
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "edit.batch_material");
        }
        if ribbon_large_btn(ui, CadIcon::OverallDims, "液位与保温", false, None)
            .on_hover_text("3D 液位充液可视化联动与保温涂装批量估算")
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "edit.batch_liquid_insulation");
        }
        if ribbon_large_btn(
            ui,
            CadIcon::Lining,
            "特种内衬",
            app.ui.show_inspector_panel && app.ui.inspector_tab == InspectorTab::LiningQuote,
            None,
        )
        .on_hover_text("配置整机防腐内衬体系、厚度、电火花检验电压与翻边螺栓联动")
        .clicked()
        {
            app.ui.show_inspector_panel = true;
            app.ui.inspector_tab = InspectorTab::LiningQuote;
        }
    });

    ribbon_group(ui, "标准与企业配置", |ui| {
        if ribbon_large_btn(ui, CadIcon::ServerSync, "企业与图签", false, None)
            .on_hover_text("设置企业名称、图签栏抬头与标准图档信息")
            .clicked()
        {
            app.open_enterprise_settings_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "规范速查", false, None)
            .on_hover_text("查阅压力容器设计规范、材料许用应力与常用标准参数")
            .clicked()
        {
            app.open_code_handbook_dialog();
        }
    });
}

/// ⑧ 校核与计算页签
pub(super) fn render_tab_verification(app: &mut PvStudioApp, ui: &mut Ui) {
    let tank_di = app.suggested_diameter_mm().max(3000.0);
    ribbon_group(ui, "强度与规范校核", |ui| {
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "强度计算书", false, None)
            .on_hover_text("按 GB/T 150、NB/T 47041/47042 执行壁厚、外压、开孔补强与支座强度校核")
            .clicked()
        {
            app.open_strength_calc_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "规范速查", false, None)
            .on_hover_text("工程规范条文与材料性能速查手册")
            .clicked()
        {
            app.open_code_handbook_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::TechTable, "自定义计算", false, None)
            .on_hover_text("自定义变量公式求值并导出计算书")
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "calc.custom_formula");
        }
    });

    ribbon_group(ui, "碰撞与焊缝核查", |ui| {
        if ribbon_large_btn(ui, CadIcon::ClashCheck, "干涉与净距", false, None)
            .on_hover_text("3D 制造可达性、开孔焊缝净距与空间干涉体检")
            .clicked()
        {
            trigger_clash_check(app);
        }
        if ribbon_large_btn(ui, CadIcon::CappCard, "焊缝焊材", false, None)
            .on_hover_text("汇总整机 A/B/C/D/E 类焊缝总长与焊材定额")
            .clicked()
        {
            app.dispatch_core_command(EngineCommand::InspectWeldSummary);
        }
    });

    ribbon_group(ui, "专有设备计算", |ui| {
        ribbon_large_menu_btn(ui, CadIcon::StorageTank, "专有计算 ▾", |ui| {
            if ui.button("GB 50341 常压储罐变壁厚与罐底排版...").clicked() {
                let ((diam, di_src), (h, h_src)) =
                    crate::quick_calc_prefill::storage_tank_calc_prefill(
                        app.suggested_diameter_mm(),
                        app.engine.current().map(|t| &t.doc),
                    );
                app.open_new_dialog(ActiveDialog::QuickStorageTankCalc {
                    diameter_mm: diam,
                    total_height_mm: h,
                    di_from_model: di_src.is_from_model(),
                    height_from_model: h_src.is_from_model(),
                });
                ui.close();
            }
            if ui.button("GB/T 12337 球罐瓜瓣分带尺寸计算...").clicked() {
                open_sphere_quick_calc(app, 0);
                ui.close();
            }
            if ui.button("GB/T 12337 球罐强度壁厚计算...").clicked() {
                open_sphere_quick_calc(app, 1);
                ui.close();
            }
            if ui.button("Janssen 工业料仓侧压力与壁厚计算...").clicked() {
                let mut inp = pv_engine::SiloDetailedInput::default();
                inp.base.diameter_mm = tank_di;
                app.open_new_dialog(ActiveDialog::SiloCalc {
                    tab: 0,
                    input: inp,
                    synced_from_model: false,
                });
                ui.close();
            }
            if ui.button("绕管式换热器缠绕面积与管重计算...").clicked() {
                let ((di, di_src), (h, h_src)) = crate::quick_calc_prefill::wound_calc_prefill(
                    app.engine.current().map(|t| &t.doc),
                );
                app.open_new_dialog(ActiveDialog::QuickWoundCalc {
                    shell_inner_diameter_mm: di,
                    bundle_height_mm: h,
                    di_from_model: di_src.is_from_model(),
                    height_from_model: h_src.is_from_model(),
                });
                ui.close();
            }
        });
    });

    ribbon_group(ui, "SW6 外部联动", |ui| {
        ribbon_large_menu_btn(ui, CadIcon::ServerSync, "SW6 联动 ▾", |ui| {
            if ui.button("导出 SW6 数据桥 (.json)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}_sw6_transfer.json"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportSw6Transfer {
                    path,
                });
                ui.close();
            }
            if ui
                .button("SW6 核对单（选择计算书 JSON...）")
                .on_hover_text("后台异步呼出系统原生文件框选择 SW6 计算结果 .json")
                .clicked()
            {
                start_sw6_json_picker_async(app, ui.ctx());
                ui.close();
            }
        });
    });
}

/// 批量挂载上下温带预焊件命令构造（专有设备球罐区使用）
pub(super) fn trigger_sphere_pre_weld_batch(app: &mut PvStudioApp) {
    let Some(pid) = find_target_main_id(app) else {
        return;
    };
    let cmds: Vec<EngineCommand> = [("上温带预焊件×16", 35.0), ("下温带预焊件×16", -35.0)]
        .into_iter()
        .map(|(label, lat)| EngineCommand::AttachToMain {
            parent_main_id: pid,
            name: label.to_string(),
            material: "Q345R".to_string(),
            kind: pv_model::AttachmentKind::PreWeldClip {
                count: 16,
                latitude_deg: lat,
                clip_width_mm: 160.0,
                clip_height_mm: 120.0,
                azimuths_deg: Vec::new(),
            },
            visual: pv_model::PartVisual::rgb(228, 134, 52),
        })
        .collect();
    app.dispatch_core_command(EngineCommand::BatchTransaction {
        label: "批量挂载上下温带预焊件".to_string(),
        commands: cmds,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_ribbon_tabs_have_exact_order_and_names() {
        let expected = [
            (RibbonTab::Start, "开始"),
            (RibbonTab::DesignConditions, "工况与设计条件"),
            (RibbonTab::MainParts, "主构件"),
            (RibbonTab::Attachments, "附属件与内衬"),
            (RibbonTab::HeatExchanger, "换热器"),
            (RibbonTab::ProprietaryEquipment, "专有设备"),
            (RibbonTab::LadderPlatform, "梯子与平台"),
            (RibbonTab::Verification, "校核与计算"),
            (RibbonTab::Export, "图纸与交付"),
        ];
        assert_eq!(RibbonTab::ALL.len(), 9, "正式 Ribbon 必须为 9 大任务页");
        assert_eq!(RIBBON_TAB_SPECS.len(), 9);
        for (idx, (tab, name)) in expected.iter().enumerate() {
            assert_eq!(RibbonTab::ALL[idx], *tab);
            assert_eq!(RibbonTab::ALL[idx].label(), *name);
            assert_eq!(RIBBON_TAB_SPECS[idx].tab, *tab);
            assert_eq!(RIBBON_TAB_SPECS[idx].label, *name);
        }
    }

    #[test]
    fn formal_ribbon_excludes_stress_tube_bundle_button() {
        for spec in RIBBON_TAB_SPECS {
            for btn in spec.buttons {
                assert!(
                    !btn.contains("压测") && !btn.contains("2 万管") && !btn.contains("万管"),
                    "正式 Ribbon 页签「{}」严禁包含压测按钮：{btn}",
                    spec.label
                );
            }
        }
    }

    #[test]
    fn nameplate_and_ground_lug_are_independent_entries_in_attachments_tab() {
        let att_spec = RIBBON_TAB_SPECS
            .iter()
            .find(|s| s.tab == RibbonTab::Attachments);
        assert!(att_spec.is_some(), "应存在「附属件与内衬」页签配置");
        if let Some(spec) = att_spec {
            assert!(
                spec.buttons.contains(&"铭牌支架"),
                "「附属件与内衬」页签必须提供独立的「铭牌支架」入口"
            );
            assert!(
                spec.buttons.contains(&"静电接地板"),
                "「附属件与内衬」页签必须提供独立的「静电接地板」入口"
            );
            assert!(
                !spec
                    .buttons
                    .iter()
                    .any(|b| b.contains("铭牌") && b.contains("接地")),
                "铭牌支架与静电接地板严禁合并为单一按钮"
            );
        }
    }

    #[test]
    fn ribbon_source_files_have_no_formal_stress_button_or_internal_dirs() {
        let tabs_src = include_str!("tabs.rs");
        let menu_src = include_str!("menu_bar.rs");
        assert!(
            !tabs_src.contains("ToggleStressTubeBundle")
                && !tabs_src.contains("2 万管压测")
                && !tabs_src.contains("万管渲染自检"),
            "正式 Ribbon 渲染文件 tabs.rs 不得包含万管压测按钮"
        );
        assert!(
            !menu_src.contains("backups/") && !menu_src.contains("plugins/"),
            "菜单栏文案不得暴露内部目录名 backups/ 或 plugins/"
        );
        assert!(
            !tabs_src.contains("new_nameplate_and_ground")
                && !menu_src.contains("new_nameplate_and_ground"),
            "正式 Ribbon 与共享右键菜单不得提供旧版铭牌座与接地极合并入口"
        );
    }
}
