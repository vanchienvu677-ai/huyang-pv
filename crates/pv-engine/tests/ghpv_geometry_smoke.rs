use pv_kernel::{GeometryCache, evaluate_document_cached};
use pv_storage::load_ghpv;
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
