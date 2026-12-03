//! AI 面板缺失参数微确认表单与多模态图像 Base64 辅助模块
//!
//! 1. 当工程师发出模糊建机意向（如「画个储罐」「设计一个立式反应釜」）且未给齐尺寸时，
//!    在 AI 对话区展示内联「参数微确认卡片」，可即时点选型式与参数一键成机；
//! 2. 为 API 直连提供标准 `data:image/png;base64,...` 图像编码（支持本地图纸快照和无头 3D 视口自检图）。

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui};
use pv_engine::{EngineCommand, EquipmentWizardSpec, PvEngine, WizardEquipmentType};
use pv_ui_kit::theme;
use pv_viewport::save_headless_png;
use std::path::Path;

/// 缺失参数内联微确认表单状态
#[derive(Debug, Clone)]
pub struct AiClarifyFormState {
    pub active: bool,
    pub prompt_hint: String,
    pub eq_type_idx: usize,
    pub inner_diameter_mm: f64,
    pub cylinder_length_mm: f64,
    pub design_pressure_mpa: f64,
    pub material: String,
}

impl Default for AiClarifyFormState {
    fn default() -> Self {
        Self {
            active: false,
            prompt_hint: String::new(),
            eq_type_idx: 0,
            inner_diameter_mm: 1200.0,
            cylinder_length_mm: 3000.0,
            design_pressure_mpa: 1.6,
            material: "Q345R".to_string(),
        }
    }
}

const EQ_TYPES: [(&str, WizardEquipmentType); 5] = [
    ("立式容器/储罐", WizardEquipmentType::VerticalVessel),
    ("卧式容器/储罐", WizardEquipmentType::HorizontalVessel),
    ("固定管板换热器", WizardEquipmentType::FixedHeatExchanger),
    ("U形管换热器", WizardEquipmentType::UTubeHeatExchanger),
    ("立式塔器", WizardEquipmentType::Tower),
];

/// 从未命中具体规则的自然语言中尝试识别设备意图，填充微确认表单
pub fn try_seed_clarify_form_from_prompt(form: &mut AiClarifyFormState, line: &str) -> bool {
    let is_build_intent = [
        "画个",
        "做个",
        "做一台",
        "建一台",
        "新建",
        "设计一个",
        "设计一台",
        "生成",
        "罐",
        "换热器",
        "塔器",
        "容器",
        "反应釜",
    ]
    .iter()
    .any(|k| line.contains(k));
    if !is_build_intent {
        return false;
    }
    form.active = true;
    form.prompt_hint = line.trim().to_string();
    form.eq_type_idx = if line.contains("U形") || line.contains("u形") || line.contains("U型") {
        3
    } else if line.contains("换热器") {
        2
    } else if line.contains("塔") {
        4
    } else if line.contains("卧") {
        1
    } else {
        0
    };
    if line.contains("304") {
        form.material = "S30408".to_string();
    } else if line.contains("316") {
        form.material = "S31603".to_string();
    }
    true
}

/// 在 AI 面板消息流下方渲染「缺失参数微确认卡片」
pub fn render_clarify_micro_form(app: &mut PvStudioApp, ui: &mut Ui) {
    if !app.agent.ai_modeling.clarify_form.active {
        return;
    }
    let mut trigger_build = false;
    let mut trigger_dismiss = false;

    Frame::new()
        .fill(Color32::from_rgb(245, 249, 255))
        .stroke(Stroke::new(0.9, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("待补全设备主参数（微确认后一键生成）")
                        .size(10.8)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        trigger_dismiss = true;
                    }
                });
            });
            ui.add_space(3.0);

            let form = &mut app.agent.ai_modeling.clarify_form;
            Grid::new("ai_clarify_micro_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("设备型式:").size(10.2));
                    let sel_lbl = EQ_TYPES
                        .get(form.eq_type_idx)
                        .map_or("立式储罐/容器", |(l, _)| *l);
                    egui::ComboBox::from_id_salt("ai_clarify_eq_type")
                        .selected_text(sel_lbl)
                        .width(155.0)
                        .show_ui(ui, |ui| {
                            for (i, (lbl, _)) in EQ_TYPES.iter().enumerate() {
                                ui.selectable_value(&mut form.eq_type_idx, i, *lbl);
                            }
                        });
                    ui.end_row();

                    ui.label(RichText::new("公称内径 (mm):").size(10.2));
                    ui.add(
                        egui::DragValue::new(&mut form.inner_diameter_mm)
                            .range(200.0..=12000.0)
                            .speed(25.0),
                    );
                    ui.end_row();

                    ui.label(RichText::new("筒长/塔高 (mm):").size(10.2));
                    ui.add(
                        egui::DragValue::new(&mut form.cylinder_length_mm)
                            .range(400.0..=60000.0)
                            .speed(50.0),
                    );
                    ui.end_row();

                    ui.label(RichText::new("设计压力 (MPa):").size(10.2));
                    ui.add(
                        egui::DragValue::new(&mut form.design_pressure_mpa)
                            .range(0.0..=35.0)
                            .speed(0.1),
                    );
                    ui.end_row();

                    ui.label(RichText::new("主体牌号:").size(10.2));
                    ui.horizontal(|ui| {
                        for mat in ["Q345R", "S30408", "S31603"] {
                            ui.selectable_value(&mut form.material, mat.to_string(), mat);
                        }
                    });
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("按此参数一键建机")
                                .size(10.6)
                                .color(Color32::WHITE),
                        )
                        .fill(theme::ACCENT_BLUE),
                    )
                    .clicked()
                {
                    trigger_build = true;
                }
                if ui.small_button("暂不生成").clicked() {
                    trigger_dismiss = true;
                }
            });
        });

    if trigger_dismiss {
        app.agent.ai_modeling.clarify_form.active = false;
        return;
    }
    if trigger_build {
        let f = app.agent.ai_modeling.clarify_form.clone();
        let eq_type = EQ_TYPES
            .get(f.eq_type_idx)
            .map_or(WizardEquipmentType::VerticalVessel, |(_, t)| *t);
        let spec = EquipmentWizardSpec {
            equipment_type: eq_type,
            inner_diameter_mm: f.inner_diameter_mm,
            shell_length_mm: f.cylinder_length_mm,
            design_pressure_mpa: f.design_pressure_mpa,
            material: f.material,
            ..EquipmentWizardSpec::default()
        };
        app.agent.ai_modeling.clarify_form.active = false;

        if app.can_mutate_geometry("AI 微确认生成新设备") {
            app.engine.set_ai_history_scope(true);
            let ok = app.dispatch_core_command(EngineCommand::GenerateFromWizard { spec });
            app.engine.set_ai_history_scope(false);
            if ok {
                app.agent
                    .ai_modeling
                    .messages
                    .push(crate::ai_modeling_panel::AiChatMessage {
                        is_user: false,
                        summary: format!(
                            "已按微确认参数生成新设备（内径 {:.0} mm × 长 {:.0} mm · {:.2} MPa）",
                            f.inner_diameter_mm, f.cylinder_length_mm, f.design_pressure_mpa
                        ),
                        executed_steps: vec!["GenerateFromWizard 建机成功".to_string()],
                        review_items: Vec::new(),
                    });
            }
        }
    }
}

/// 纯标准库 RFC4648 Base64 编码（无外部依赖）
#[must_use]
pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// 将不超过 4 MiB 的本地 PNG/JPG 图片转为 OpenAI `image_url` data URL
#[must_use]
pub fn image_file_to_data_url(path: &Path) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let raw = std::fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", encode_base64(&raw)))
}

/// 渲染当前激活文档的轻量 3D 无头预览图并转为 `data:image/png;base64,...` 供多模态模型审图
#[must_use]
pub fn render_viewport_snapshot_data_url(engine: &PvEngine) -> Option<String> {
    let tab = engine.current()?;
    let tmp = std::env::temp_dir().join(format!(
        "pv_ai_vision_{}_{}.png",
        std::process::id(),
        tab.scene.revision
    ));
    let mut vp = tab.viewport.clone();
    vp.camera.fit_aabb(&tab.scene.total_aabb);
    save_headless_png(
        &tab.scene,
        &vp,
        tab.doc.work_mode,
        tab.selected_node,
        640,
        420,
        &tmp,
    )
    .ok()?;
    let bytes = std::fs::read(&tmp).ok();
    let _ = std::fs::remove_file(&tmp);
    bytes.map(|b| format!("data:image/png;base64,{}", encode_base64(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_encodes_rfc4648_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn clarify_form_seeds_from_ambiguous_build_prompt() {
        let mut form = AiClarifyFormState::default();
        assert!(try_seed_clarify_form_from_prompt(
            &mut form,
            "请帮我画个立式储罐 304"
        ));
        assert!(form.active);
        assert_eq!(form.material, "S30408");
        assert!(!try_seed_clarify_form_from_prompt(&mut form, "查询重量"));
    }
}
