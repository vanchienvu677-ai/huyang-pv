//! 多实体 `.step` / `.stp` 结构识别与收编入模工具
//!
//! 将外部 STEP 装配体中的各个独立 B-Rep 实体解析为带包围盒与角色预判的候选项，
//! 支持一键批量收编为挂载在主壳体上的可编辑 `CustomPartShape::ImportedBrep`（支持单事务 Ctrl+Z 撤销）。

use crate::{EngineCommand, PvEngine};
use pv_model::{AttachmentKind, CustomPartShape, NodeId, PartVisual};
use std::path::Path;

/// 根据 STEP 实体名称与几何比例推断的容器结构角色
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepCandidateRole {
    ShellCylinder,
    EllipticalHead,
    NozzleOrFlange,
    SupportOrStructure,
    CustomPart,
}

impl StepCandidateRole {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ShellCylinder => "筒体/壳段",
            Self::EllipticalHead => "封头/端盖",
            Self::NozzleOrFlange => "接管/法兰",
            Self::SupportOrStructure => "支座/钢结构",
            Self::CustomPart => "非标自定义件",
        }
    }
}

/// 单个被识别出的 STEP 实体候选项
#[derive(Debug, Clone)]
pub struct StepCandidateInfo {
    pub index: usize,
    pub name: String,
    pub product: String,
    pub role: StepCandidateRole,
    pub size_mm: [f64; 3],
    pub face_count: usize,
    pub brep_record_json: String,
}

/// 提交收编请求的单条选择
#[derive(Debug, Clone)]
pub struct StepAdoptChoice {
    pub name: String,
    pub brep_record_json: String,
    pub source_file: String,
    pub scale: f64,
    pub is_purchased: bool,
}

/// 依据名称关键词与长宽比启发式推断 STEP 实体角色
#[must_use]
pub fn classify_step_candidate(name: &str, product: &str, size_mm: [f64; 3]) -> StepCandidateRole {
    let lower = format!("{name} {product}").to_ascii_lowercase();
    if lower.contains("head")
        || lower.contains("cap")
        || lower.contains("dish")
        || lower.contains("封头")
    {
        return StepCandidateRole::EllipticalHead;
    }
    if lower.contains("nozzle")
        || lower.contains("flange")
        || lower.contains("pipe")
        || lower.contains("valve")
        || lower.contains("接管")
        || lower.contains("法兰")
        || lower.contains("管口")
    {
        return StepCandidateRole::NozzleOrFlange;
    }
    if lower.contains("saddle")
        || lower.contains("skirt")
        || lower.contains("lug")
        || lower.contains("bracket")
        || lower.contains("ladder")
        || lower.contains("platform")
        || lower.contains("支座")
        || lower.contains("裙座")
        || lower.contains("平台")
    {
        return StepCandidateRole::SupportOrStructure;
    }
    if lower.contains("shell")
        || lower.contains("cylinder")
        || lower.contains("drum")
        || lower.contains("筒")
    {
        return StepCandidateRole::ShellCylinder;
    }
    let max_d = size_mm[0].max(size_mm[1]).max(size_mm[2]);
    let min_d = size_mm[0].min(size_mm[1]).min(size_mm[2]).max(1e-3);
    if max_d >= 400.0 && max_d / min_d >= 1.8 {
        StepCandidateRole::ShellCylinder
    } else {
        StepCandidateRole::CustomPart
    }
}

/// 检查路径是否为 `.step` / `.stp`
#[must_use]
pub fn is_step_file(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    matches!(ext.to_ascii_lowercase().as_str(), "step" | "stp")
}

/// 解析多体 STEP 文件并返回候选项列表与拒绝诊断明细
pub fn inspect_step_file_candidates(
    path: &Path,
) -> Result<(Vec<StepCandidateInfo>, Vec<String>), String> {
    #[cfg(feature = "solidcore-brep")]
    {
        let (solids, failures) = pv_kernel::step_import::import_step_file(path)?;
        let mut candidates = Vec::with_capacity(solids.len());
        for (idx, solid) in solids.iter().enumerate() {
            let sum = pv_kernel::step_import::summarize_step_solid(solid)?;
            let size_mm = [
                (sum.max_mm[0] - sum.min_mm[0]).abs(),
                (sum.max_mm[1] - sum.min_mm[1]).abs(),
                (sum.max_mm[2] - sum.min_mm[2]).abs(),
            ];
            let product = solid.product.clone().unwrap_or_default();
            let role = classify_step_candidate(&solid.name, &product, size_mm);
            candidates.push(StepCandidateInfo {
                index: idx,
                name: solid.name.clone(),
                product,
                role,
                size_mm,
                face_count: sum.face_count,
                brep_record_json: sum.brep_record_json,
            });
        }
        Ok((candidates, failures))
    }
    #[cfg(not(feature = "solidcore-brep"))]
    {
        let _ = path;
        Err("STEP 多体识别需要启用 solidcore-brep 特性".to_string())
    }
}

/// 将用户勾选的 STEP 实体批量收编为挂载在主壳体上的可编辑 `CustomPartShape::ImportedBrep`
pub fn adopt_step_candidates(
    engine: &mut PvEngine,
    parent_main_id: NodeId,
    choices: &[StepAdoptChoice],
) -> Result<usize, String> {
    if choices.is_empty() {
        return Err("请至少勾选 1 个 STEP 实体".to_string());
    }
    let material = engine
        .current()
        .map(|t| t.doc.meta.material_preset.internal_part.clone())
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "S30408".to_string());

    let mut commands = Vec::with_capacity(choices.len());
    for (idx, item) in choices.iter().enumerate() {
        commands.push(EngineCommand::AttachToMain {
            parent_main_id,
            name: item.name.clone(),
            material: material.clone(),
            kind: AttachmentKind::CustomPart {
                part_no: format!("STEP-{:02}", idx + 1),
                shape: CustomPartShape::ImportedBrep {
                    source_file: item.source_file.clone(),
                    brep_record_json: item.brep_record_json.clone(),
                    scale: item.scale.clamp(0.001, 10000.0),
                    features: Vec::new(),
                },
                axial_offset_mm: 200.0 + (idx as f64) * 180.0,
                angle_deg: 0.0,
                radial_offset_mm: 0.0,
                rot_deg: [0.0, 0.0, 0.0],
                override_weight_kg: None,
                is_purchased: item.is_purchased,
                remark: "STEP 多体识别收编件".to_string(),
            },
            visual: PartVisual::rgb(138, 174, 212),
        });
    }

    let count = commands.len();
    engine
        .try_dispatch(EngineCommand::BatchTransaction {
            label: format!("收编 {count} 个 STEP 实体"),
            commands,
        })
        .map_err(|e| e.to_string())?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_step_candidate_detects_roles_by_name_and_aspect() {
        assert_eq!(
            classify_step_candidate("Top_Elliptical_Head", "", [1000.0, 1000.0, 260.0]),
            StepCandidateRole::EllipticalHead
        );
        assert_eq!(
            classify_step_candidate("DN200_Nozzle_Flange", "", [200.0, 200.0, 180.0]),
            StepCandidateRole::NozzleOrFlange
        );
        assert_eq!(
            classify_step_candidate("Body_01", "", [1200.0, 1200.0, 2800.0]),
            StepCandidateRole::ShellCylinder
        );
        assert!(is_step_file(Path::new("vessel.STP")));
    }

    #[cfg(feature = "solidcore-brep")]
    #[test]
    fn inspect_and_adopt_step_roundtrip_into_engine() -> Result<(), String> {
        let tmp =
            std::env::temp_dir().join(format!("pv_step_adopt_smoke_{}.step", std::process::id()));
        pv_kernel::step_import::write_test_step_cube(&tmp, 120.0)?;
        let (cands, fails) = inspect_step_file_candidates(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        assert!(fails.is_empty());
        assert_eq!(cands.len(), 1);

        let mut engine = PvEngine::new();
        let parent_id = engine
            .current()
            .and_then(|t| t.doc.assemblies.first()?.main_chain.first().map(|m| m.id))
            .ok_or_else(|| "missing main component".to_string())?;
        let adopted = adopt_step_candidates(
            &mut engine,
            parent_id,
            &[StepAdoptChoice {
                name: cands[0].name.clone(),
                brep_record_json: cands[0].brep_record_json.clone(),
                source_file: tmp.display().to_string(),
                scale: 1.0,
                is_purchased: false,
            }],
        )?;
        assert_eq!(adopted, 1);
        assert_eq!(engine.current().map(|t| t.undo_depth()), Some(1));
        Ok(())
    }
}
