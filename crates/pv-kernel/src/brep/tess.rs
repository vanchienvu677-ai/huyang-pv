//! SolidCore `solidcore-tess` 网格/轮廓线桥接与 `solidcore_ops::measure` 物理量精算校验

use pv_geom::{CadMesh, MeshVertex, PhysicalProps};
use solidcore_ops::Body;
use solidcore_tess::{DISPLAY_ANGLE, MeshTolerance, plan};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CadTessellationDiagnostics {
    pub refused_face_count: usize,
    pub warnings: Vec<String>,
}

/// 从 `solidcore_record::brep::Brep` 顶点列表估算兜底包围盒（当 `Body::from_record` 无法构造实体时使用）
#[must_use]
pub fn estimate_record_bounds(record: &solidcore_record::brep::Brep) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &record.vertices {
        for i in 0..3 {
            let coord = v.point[i];
            if coord.is_finite() {
                lo[i] = lo[i].min(coord);
                hi[i] = hi[i].max(coord);
            }
        }
    }
    if lo.iter().all(|v| v.is_finite()) && hi.iter().all(|v| v.is_finite()) {
        (lo, hi)
    } else {
        ([-500.0, -500.0, -500.0], [500.0, 500.0, 500.0])
    }
}

/// 将 `solidcore_record::brep::Brep` 依据指定包围盒与显示精度直接离散为 `pv-geom::CadMesh`
pub fn record_to_cad_mesh(
    record: &solidcore_record::brep::Brep,
    bounds: ([f64; 3], [f64; 3]),
    precision: u8,
) -> Result<CadMesh, String> {
    record_to_cad_mesh_with_diagnostics(record, bounds, precision).map(|(mesh, _)| mesh)
}

/// Tessellate a B-Rep while returning rejected-face diagnostics to the caller.
pub fn record_to_cad_mesh_with_diagnostics(
    record: &solidcore_record::brep::Brep,
    bounds: ([f64; 3], [f64; 3]),
    precision: u8,
) -> Result<(CadMesh, CadTessellationDiagnostics), String> {
    let (lo, hi) = bounds;
    let dx = (hi[0] - lo[0]).abs();
    let dy = (hi[1] - lo[1]).abs();
    let dz = (hi[2] - lo[2]).abs();
    let diag = (dx * dx + dy * dy + dz * dz).sqrt().max(10.0);

    let (ratio, angle) = match precision.clamp(1, 5) {
        1 => (1.5e-3, DISPLAY_ANGLE),
        2 => (7.0e-4, DISPLAY_ANGLE * 0.85),
        3 => (3.0e-4, DISPLAY_ANGLE * 0.65),
        4 => (1.2e-4, DISPLAY_ANGLE * 0.45),
        _ => (5.0e-5, DISPLAY_ANGLE * 0.30),
    };
    let chord_tol = (diag * ratio).max(0.005);
    let tol = MeshTolerance {
        chord: chord_tol,
        angle: Some(angle),
    };

    let (tess_plan, _stats) =
        plan(record, &tol, diag).map_err(|e| format!("B-Rep 网格规划失败: {e}"))?;
    let (mesh, refused) = tess_plan.evaluate();
    let diagnostics = CadTessellationDiagnostics {
        refused_face_count: refused.len(),
        warnings: refused
            .iter()
            .map(|face| format!("B-Rep 面 {} 网格化被拒绝：{}", face.face, face.reason))
            .collect(),
    };

    let mut out = CadMesh::default();
    let v_count = mesh.positions.len().min(mesh.normals.len());
    out.vertices.reserve(v_count);
    for (p, n) in mesh.positions.iter().zip(mesh.normals.iter()).take(v_count) {
        let len = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
        let unit_n = if len > 1e-12 && len.is_finite() {
            [(n.x / len) as f32, (n.y / len) as f32, (n.z / len) as f32]
        } else {
            [0.0, 0.0, 1.0]
        };
        let pos = [p.x as f32, p.y as f32, p.z as f32];
        out.vertices.push(MeshVertex {
            position: if pos.iter().all(|v| v.is_finite()) {
                pos
            } else {
                [0.0; 3]
            },
            normal: if unit_n.iter().all(|v| v.is_finite()) {
                unit_n
            } else {
                [0.0, 0.0, 1.0]
            },
        });
    }

    out.indices.reserve(mesh.triangles.len() * 3);
    for tri in &mesh.triangles {
        if (tri[0] as usize) < v_count && (tri[1] as usize) < v_count && (tri[2] as usize) < v_count
        {
            out.indices.push(tri[0]);
            out.indices.push(tri[1]);
            out.indices.push(tri[2]);
        }
    }

    // 仅提取可见特征边（自动剔除参数拼接 seam 线和光顺切边，完整保留真实三维相贯轮廓线）
    for (edge_idx, polyline) in mesh.edges.iter().enumerate() {
        if !mesh.shaded_edge_visible(edge_idx) || polyline.len() < 2 {
            continue;
        }
        for pair in polyline.windows(2) {
            let p0 = [pair[0].x as f32, pair[0].y as f32, pair[0].z as f32];
            let p1 = [pair[1].x as f32, pair[1].y as f32, pair[1].z as f32];
            if p0.iter().all(|v| v.is_finite()) && p1.iter().all(|v| v.is_finite()) {
                out.edge_positions.push(p0);
                out.edge_positions.push(p1);
            }
        }
    }

    Ok((out, diagnostics))
}

/// 将 SolidCore `Body` 通过 `solidcore-tess` 离散为 `pv-geom::CadMesh`（含真实相贯线/特征硬边）
pub fn body_to_cad_mesh(body: &Body, precision: u8) -> Result<CadMesh, String> {
    body_to_cad_mesh_with_diagnostics(body, precision).map(|(mesh, _)| mesh)
}

/// Tessellate a SolidCore body and expose rejected-face diagnostics.
pub fn body_to_cad_mesh_with_diagnostics(
    body: &Body,
    precision: u8,
) -> Result<(CadMesh, CadTessellationDiagnostics), String> {
    let (record, _order) = body
        .to_record()
        .map_err(|e| format!("B-Rep 转规范记录失败: {e}"))?;
    let bounds = body
        .bounds()
        .map_err(|e| format!("读取 B-Rep 紧致包围盒失败: {e}"))?;
    record_to_cad_mesh_with_diagnostics(&record, bounds, precision)
}

/// 通过 `solidcore_ops::measure::Body::mass_properties` 对真布尔扣孔后的实体进行精确金属重量与质心校准，
/// 若 B-Rep 积分失败或体积退化，回退 `fallback` 并返回诊断原因（杜绝静默吞错）。
#[must_use]
pub fn measure_body_physical_props_checked(
    body: &Body,
    density_kg_m3: f64,
    fallback: PhysicalProps,
) -> (PhysicalProps, Option<String>) {
    let est = match body.mass_properties(1e-6) {
        Ok(e) => e,
        Err(err) => {
            return (
                fallback,
                Some(format!("B-Rep 实体质量积分失败，已回退解析重量：{err}")),
            );
        }
    };
    if !est.volume.is_finite() || est.volume <= 1.0 {
        return (
            fallback,
            Some(format!(
                "B-Rep 实体积分体积无效（{:.3} mm³），已回退解析重量",
                est.volume
            )),
        );
    }
    let solid_volume_m3 = est.volume * 1e-9;
    let weight_kg = solid_volume_m3 * density_kg_m3;
    let mut out = fallback;
    out.solid_volume_m3 = solid_volume_m3;
    out.weight_kg = weight_kg;
    if est.centroid.iter().all(|v| v.is_finite()) {
        out.cg_offset_mm = est.centroid[2];
        out.cg_world_mm = est.centroid;
    }
    // 当开孔扣除显著影响壁面外积时，按精确闭合壳总表面积与内径比例折算修正
    if est.area.is_finite()
        && est.area > 1.0
        && fallback.outer_area_m2 + fallback.inner_area_m2 > 1e-6
    {
        let total_area_m2 = est.area * 1e-6;
        let orig_sum = fallback.outer_area_m2 + fallback.inner_area_m2;
        if (total_area_m2 / orig_sum) > 0.35 && (total_area_m2 / orig_sum) < 1.5 {
            let outer_ratio = (fallback.outer_area_m2 / orig_sum).clamp(0.1, 0.9);
            out.outer_area_m2 = total_area_m2 * outer_ratio;
            out.inner_area_m2 = total_area_m2 * (1.0 - outer_ratio);
        }
    }
    (out, None)
}

/// 通过 `solidcore_ops::measure::Body::mass_properties` 对真布尔扣孔后的实体进行精确金属重量与质心校准
#[must_use]
pub fn measure_body_physical_props(
    body: &Body,
    density_kg_m3: f64,
    fallback: PhysicalProps,
) -> PhysicalProps {
    measure_body_physical_props_checked(body, density_kg_m3, fallback).0
}

/// 基于 SolidCore `closest_faces` 精确求解两个 B-Rep 实体之间的最小空间净距及见证最近点对
#[must_use]
pub fn measure_brep_min_clearance(a: &Body, b: &Body) -> Option<(f64, [f64; 3], [f64; 3])> {
    let a_order = a.own_order();
    let b_order = b.own_order();
    if a_order.faces.is_empty() || b_order.faces.is_empty() {
        return None;
    }
    let a_faces: Vec<usize> = (0..a_order.faces.len()).collect();
    let b_faces: Vec<usize> = (0..b_order.faces.len()).collect();
    let res = a
        .closest_faces(&a_order, &a_faces, b, &b_order, &b_faces)
        .ok()?;
    if res.distance.is_finite() {
        Some((res.distance, res.from, res.to))
    } else {
        None
    }
}

/// 基于 SolidCore B-Rep 精确布尔求交测算两实体重叠干涉体积（mm³），不相交或无法求交时返回 `None`
#[must_use]
pub fn measure_brep_interference_volume_mm3(a: &Body, b: &Body) -> Option<f64> {
    let (ra, _) = a.to_record().ok()?;
    let (rb, _) = b.to_record().ok()?;
    let (ba, _) = Body::from_record(&ra, true).ok()?;
    let (bb, _) = Body::from_record(&rb, true).ok()?;
    let inter =
        solidcore_ops::boolean::boolean(ba, bb, solidcore_ops::boolean::BooleanOp::Intersect)
            .ok()??;
    let props = inter.mass_properties(1e-5).ok()?;
    if props.volume.is_finite() && props.volume > 1e-3 {
        Some(props.volume)
    } else {
        None
    }
}
