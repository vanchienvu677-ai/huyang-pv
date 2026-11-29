//! 参考底模库（产品侧最小切片）：任意 .pvdoc 可存为参数化模板供规划器检索复用。
//!
//! 冷启动自播种：空库时从 pv-model presets 的可规格化设备提取摘要入库
//! （球罐/料仓不支持规格化，跳过）。检索按型式一致 + Di 接近度（见 planner）。

use pv_model::spec::{EquipmentKind, TemplateDigest, extract_spec};
use std::path::Path;

fn templates_path(dir: &Path) -> std::path::PathBuf {
    dir.join("templates.json")
}

/// 回读全部底模
pub fn load_templates(dir: &Path) -> Result<Vec<TemplateDigest>, String> {
    let path = templates_path(dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读底模库失败: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("解析底模库失败: {e}"))
}

fn save_all(dir: &Path, all: &[TemplateDigest]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(all).map_err(|e| format!("序列化底模库失败: {e}"))?;
    std::fs::write(templates_path(dir), text).map_err(|e| format!("写底模库失败: {e}"))
}

/// 空库时从内置预置自播种（已有库不动）
pub fn seed_from_presets_if_empty(dir: &Path) -> Result<usize, String> {
    let existing = load_templates(dir)?;
    if !existing.is_empty() {
        return Ok(existing.len());
    }
    let docs = [
        ("3e128", pv_model::presets::preset_3e_128_kettle_exchanger()),
        (
            "v1101",
            pv_model::presets::preset_v1101_vertical_ptfe_tank(),
        ),
        ("e205", pv_model::presets::preset_u_tube_exchanger()),
        (
            "t301",
            pv_model::presets::preset_t301_atmospheric_storage_tank(),
        ),
        ("y101", pv_model::presets::preset_y101_spray_tower()),
        (
            "aes",
            pv_model::presets::preset_aes_floating_head_exchanger(),
        ),
        (
            "drum",
            pv_model::presets::preset_pressure_transfer_drum_10m3(),
        ),
    ];
    let mut seeds = Vec::new();
    for (key, doc) in &docs {
        if let Ok(spec) = extract_spec(doc, None)
            && spec.shell.di_mm.value > 0.0
        {
            seeds.push(TemplateDigest {
                template_id: format!("preset-{key}"),
                name: doc.meta.equipment_name.clone(),
                kind: spec.kind,
                di_mm: spec.shell.di_mm.value,
                shell_length_mm: spec.shell.straight_length_mm.value,
                thickness_mm: spec.shell.thickness_mm.value,
                material: spec.shell.material.value.clone(),
            });
        }
    }
    let n = seeds.len();
    save_all(dir, &seeds)?;
    Ok(n)
}

/// 把当前文档规格化摘要存为模板（同 template_id 覆盖）
pub fn save_template_from_doc(
    dir: &Path,
    name: &str,
    doc: &pv_model::PvDocument,
) -> Result<String, String> {
    let spec = extract_spec(doc, None).map_err(|e| format!("文档不可规格化: {e:?}"))?;
    let tag = doc.meta.equipment_tag.trim();
    let template_id = if tag.is_empty() {
        "tpl-untitled".to_string()
    } else {
        format!("tpl-{tag}")
    };
    let digest = TemplateDigest {
        template_id: template_id.clone(),
        name: name.to_string(),
        kind: spec.kind,
        di_mm: spec.shell.di_mm.value,
        shell_length_mm: spec.shell.straight_length_mm.value,
        thickness_mm: spec.shell.thickness_mm.value,
        material: spec.shell.material.value.clone(),
    };
    let mut all = load_templates(dir)?;
    all.retain(|t| t.template_id != template_id);
    all.push(digest);
    save_all(dir, &all)?;
    Ok(template_id)
}

/// 供 ai-bench promote：确认样本转草稿（调用方落盘 pending/，本函数只组装 JSON 串）
pub fn promote_draft_json(field_path: &str, confirmed: &str) -> String {
    format!(
        "{{\n  \"id\": \"promoted\",\n  \"_status\": \"草稿待人工补全输入与不变量\",\n  \"input\": {{\"nl\": null, \"csv\": null}},\n  \"expected_spec\": {{\"{field_path}\": {confirmed}}},\n  \"invariants\": {{}},\n  \"tbd_expected\": false\n}}\n"
    )
}

/// EquipmentKind 判等辅助（模板库排序展示用）
#[must_use]
pub fn kind_label(k: EquipmentKind) -> &'static str {
    match k {
        EquipmentKind::VerticalVessel => "立式容器",
        EquipmentKind::HorizontalVessel => "卧式容器",
        EquipmentKind::Tower => "塔器",
        EquipmentKind::FixedHeatExchanger => "固定管板换热器",
        EquipmentKind::UTubeHeatExchanger => "U形管换热器",
        EquipmentKind::AtmosphericStorageTank => "常压储罐",
        EquipmentKind::SprayTower => "喷淋塔",
    }
}
