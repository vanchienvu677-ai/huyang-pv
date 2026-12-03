//! SolidCore 原生 STEP-to-B-Rep 导入桥接（用于可编辑非标自定义件）。

use pv_model::CustomPartFeature;
use solidcore_record::brep::Brep;
use std::path::Path;

/// 转换为可序列化 SolidCore B-Rep 记录的单个 STEP 实体。
#[derive(Debug, Clone)]
pub struct ImportedStepSolid {
    pub name: String,
    pub product: Option<String>,
    pub brep: Brep,
    pub notes: Vec<String>,
}

/// 单个 STEP 实体的包围盒、面数与持久化 JSON 摘要
#[derive(Debug, Clone)]
pub struct StepSolidSummary {
    pub face_count: usize,
    pub min_mm: [f64; 3],
    pub max_mm: [f64; 3],
    pub brep_record_json: String,
}

/// 统计 STEP 实体的 B-Rep 包围盒、面数并生成可持久化 B-Rep JSON
pub fn summarize_step_solid(solid: &ImportedStepSolid) -> Result<StepSolidSummary, String> {
    let (body, _) = solidcore_ops::Body::from_record(&solid.brep, false)
        .map_err(|error| format!("校验 STEP 实体 {} 失败：{error}", solid.name))?;
    let (min_mm, max_mm) = body
        .bounds()
        .map_err(|error| format!("计算 STEP 实体 {} 包围盒失败：{error}", solid.name))?;
    let face_count = body.kernel().faces().len();
    let brep_record_json = serde_json::to_string(&solid.brep)
        .map_err(|error| format!("编码 STEP B-Rep 记录失败：{error}"))?;
    Ok(StepSolidSummary {
        face_count,
        min_mm,
        max_mm,
        brep_record_json,
    })
}

/// 将 STEP 文本解析为 SolidCore B-Rep 实体，并保留被拒绝实体的诊断明细。
pub fn import_step_text(text: &str) -> Result<(Vec<ImportedStepSolid>, Vec<String>), String> {
    let exchange = solidcore_step::p21::parse(text)
        .map_err(|error| format!("STEP Part 21 解析失败：{error}"))?;
    let imported = solidcore_step::topology::read_solids(&exchange);
    let solids = imported
        .solids
        .into_iter()
        .map(|solid| ImportedStepSolid {
            name: if solid.name.trim().is_empty() {
                format!("STEP 实体 #{}", solid.item)
            } else {
                solid.name
            },
            product: solid.product,
            brep: solid.brep,
            notes: solid.notes,
        })
        .collect();
    let failures = imported
        .failures
        .into_iter()
        .map(|failure| format!("STEP 实体 #{} 导入失败：{}", failure.item, failure.message))
        .collect();
    Ok((solids, failures))
}

/// 从磁盘读取 STEP 文件并导入实体，附带路径级错误说明。
pub fn import_step_file(path: &Path) -> Result<(Vec<ImportedStepSolid>, Vec<String>), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读取 STEP 文件 {} 失败：{error}", path.display()))?;
    import_step_text(&text)
}

/// 从持久化的 STEP B-Rep 底模重放参数化特征，供编辑后重建与视口生成共用。
pub fn replay_custom_part_features(
    record: &Brep,
    features: &[CustomPartFeature],
) -> Result<Brep, String> {
    let (mut body, _) = solidcore_ops::Body::from_record(record, false)
        .map_err(|error| format!("恢复 STEP B-Rep 底模失败：{error}"))?;
    for (index, feature) in features.iter().enumerate() {
        match feature {
            CustomPartFeature::CylindricalCut {
                origin_mm,
                radius_mm,
                height_mm,
            } => {
                if !origin_mm.iter().all(|value| value.is_finite())
                    || !radius_mm.is_finite()
                    || !height_mm.is_finite()
                    || *radius_mm <= 0.0
                    || *height_mm <= 0.0
                {
                    return Err(format!("第 {} 个圆柱切除特征参数无效", index + 1));
                }
                let cutter = solidcore_ops::make_cylinder(*origin_mm, *radius_mm, *height_mm)
                    .map_err(|error| format!("建立第 {} 个切除工具失败：{error}", index + 1))?;
                body = solidcore_ops::boolean::boolean(
                    body,
                    cutter,
                    solidcore_ops::BooleanOp::Subtract,
                )
                .map_err(|error| format!("重放第 {} 个切除特征失败：{error}", index + 1))?
                .ok_or_else(|| format!("第 {} 个切除特征结果为空", index + 1))?;
            }
        }
    }
    body.to_record()
        .map(|(record, _)| record)
        .map_err(|error| format!("保存重建后的 B-Rep 记录失败：{error}"))
}

#[doc(hidden)]
pub fn write_test_step_cube(path: &Path, edge_mm: f64) -> Result<(), String> {
    let box_body = solidcore_ops::make_box([0.0, 0.0, 0.0], [edge_mm, edge_mm, edge_mm])
        .map_err(|error| format!("生成测试 B-Rep 立方体失败：{error}"))?;
    let (record, _) = box_body
        .to_record()
        .map_err(|error| format!("导出测试 B-Rep 记录失败：{error}"))?;
    let products = [solidcore_step::write::product::ExportProduct {
        name: "TestCube".to_string(),
        bodies: vec![solidcore_step::write::product::ExportBody {
            name: "CubeSolid".to_string(),
            record: &record,
            color: None,
            faces: Vec::new(),
        }],
        children: Vec::new(),
    }];
    let header = solidcore_step::write::product::Header {
        file_name: "test_cube.stp".to_string(),
        time_stamp: String::new(),
        author: "PVStudio".to_string(),
        organization: "PVStudioTest".to_string(),
        description: "Test STEP cube".to_string(),
        preprocessor_version: "PVStudio".to_string(),
        originating_system: "PVStudio".to_string(),
    };
    let step_text = solidcore_step::write::product::products(&products, 0, &header)
        .map_err(|error| format!("写出测试 STEP 文本失败：{error}"))?;
    std::fs::write(path, step_text).map_err(|error| format!("写入测试 STEP 文件失败：{error}"))
}

#[cfg(test)]
mod tests {
    use super::{import_step_file, replay_custom_part_features, write_test_step_cube};
    use pv_model::CustomPartFeature;
    use std::path::Path;

    #[test]
    fn generated_step_imports_as_valid_solidcore_brep() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../")
            .join("target/solidcore-step-import-smoke.step");
        std::fs::create_dir_all(path.parent().ok_or("缺少测试输出目录")?)
            .map_err(|error| error.to_string())?;
        write_test_step_cube(&path, 100.0)?;

        let result = import_step_file(&path);
        let _ = std::fs::remove_file(&path);
        let (solids, failures) = result?;
        if solids.len() != 1 || !failures.is_empty() {
            return Err(format!(
                "预期 1 个 STEP 实体且无失败，实际实体 {}，失败 {failures:?}",
                solids.len()
            ));
        }
        solids[0]
            .brep
            .validate()
            .map_err(|error| format!("B-Rep 记录校验失败：{error}"))?;

        let persisted = serde_json::to_string(&solids[0].brep)
            .map_err(|error| format!("B-Rep 保存编码失败：{error}"))?;
        let restored: solidcore_record::brep::Brep = serde_json::from_str(&persisted)
            .map_err(|error| format!("B-Rep 保存解码失败：{error}"))?;
        restored
            .validate()
            .map_err(|error| format!("恢复的 B-Rep 记录校验失败：{error}"))?;

        let edited = replay_custom_part_features(
            &restored,
            &[CustomPartFeature::CylindricalCut {
                origin_mm: [50.0, 50.0, -1.0],
                radius_mm: 10.0,
                height_mm: 102.0,
            }],
        )?;
        edited
            .validate()
            .map_err(|error| format!("特征重放后的 B-Rep 校验失败：{error}"))?;
        let (edited_body, _) = solidcore_ops::Body::from_record(&edited, false)
            .map_err(|error| format!("恢复特征重放结果失败：{error}"))?;
        if edited_body.kernel().faces().len() <= restored.faces.len() {
            return Err("SolidCore 圆柱切除没有生成新增 B-Rep 拓扑".to_string());
        }
        Ok(())
    }

    #[test]
    fn workspace_step_sample_imports_as_editable_records_when_configured() -> Result<(), String> {
        let Ok(path) = std::env::var("PV_STEP_IMPORT_SMOKE") else {
            return Ok(());
        };
        let (solids, failures) = import_step_file(Path::new(&path))?;
        if solids.is_empty() {
            return Err(format!(
                "样例未导入任何 SolidCore B-Rep，失败信息：{failures:?}"
            ));
        }
        for solid in &solids {
            solid
                .brep
                .validate()
                .map_err(|error| format!("{} 的 B-Rep 记录校验失败：{error}", solid.name))?;
        }
        eprintln!(
            "导入实体数：{}，拒绝实体数：{}，拒绝明细：{failures:#?}",
            solids.len(),
            failures.len()
        );
        Ok(())
    }
}
