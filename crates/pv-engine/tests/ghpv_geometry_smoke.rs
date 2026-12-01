use pv_kernel::{GeometryCache, evaluate_document_cached};
use pv_storage::{load_ghpv, load_ghpv_with_geometry_and_report};
use std::path::PathBuf;

#[test]
fn representative_ghpv_models_parse_and_evaluate() -> Result<(), String> {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ghpv-smoke");

    for file_name in [
        "DN800反应气缓冲罐_2.0兼容.ghpv",
        "卧式梯子测试2.ghpv",
        "立式锥壳.ghpv",
    ] {
        let path = fixture_dir.join(file_name);
        let document =
            load_ghpv(&path).map_err(|error| format!("{file_name} 解析失败: {error}"))?;
        let mut cache = GeometryCache::default();
        let scene = evaluate_document_cached(&document, &mut cache);

        if scene.parts.is_empty() {
            return Err(format!("{file_name} 未生成几何构件"));
        }
        if !scene.summary.dry_weight_kg.is_finite() || scene.summary.dry_weight_kg <= 0.0 {
            return Err(format!(
                "{file_name} 总干重异常: {}",
                scene.summary.dry_weight_kg
            ));
        }
        for axis in 0..3 {
            if !scene.total_aabb.min[axis].is_finite()
                || !scene.total_aabb.max[axis].is_finite()
                || scene.total_aabb.min[axis] > scene.total_aabb.max[axis] + 1e-2
            {
                return Err(format!("{file_name} AABB 异常: {:?}", scene.total_aabb));
            }
        }
    }
    Ok(())
}

#[test]
fn external_v4_ghpv_geometry_reaches_the_document_scene() -> Result<(), String> {
    let Ok(path) = std::env::var("PV_GHPV_BREP_SAMPLE") else {
        return Ok(());
    };
    let (document, geometry, report) = load_ghpv_with_geometry_and_report(&path)
        .map_err(|error| format!("读取 GHPV 几何样例失败: {error}"))?;
    let geometry = geometry.ok_or_else(|| "GHPV 样例没有可导入的 V4 几何".to_string())?;
    if report.stats.brep_shape_count_dropped != 0 {
        return Err("成功解析的 V4 几何仍被审计为已丢弃".to_string());
    }

    let mut tab = pv_engine::DocumentTab::from_document(document);
    let imported_nodes = tab.attach_ghpv_geometry(geometry)?;
    if imported_nodes == 0 || tab.scene.summary.triangle_count == 0 {
        return Err("V4 几何未进入可渲染场景".to_string());
    }
    Ok(())
}
