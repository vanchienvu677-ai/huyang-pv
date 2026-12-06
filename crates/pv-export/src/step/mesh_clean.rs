//! `CadMesh` 清洗与 `FACETED_BREP` 写入流水线
//!
//! 1. 空间量化哈希焊接重复顶点（默认容差 `1e-4 mm`），大幅压缩 `CARTESIAN_POINT` 数量；
//! 2. 剔除含非有限浮点数或面积小于 `1e-6 mm²` 的退化三角形；
//! 3. 校验面法向与顶点法向一致性并写出 `CLOSED_SHELL` → `FACETED_BREP`。

use crate::error::ExportError;
use crate::step::encoding::quote_step_string;
use crate::step::writer::{StepId, StepWriter};
use glam::Vec3;
use pv_geom::CadMesh;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// 针对量化整型三维坐标 `(i64, i64, i64)` 的确定性零依赖快速混合哈希器（替代慢速 SipHash）
#[derive(Default)]
struct CoordHasher {
    state: u64,
}

impl Hasher for CoordHasher {
    #[inline]
    fn finish(&self) -> u64 {
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state = self.state.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(b);
        }
    }

    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.state = self
            .state
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add(i as u64);
    }
}

/// 清洗后的三角网格（供 `FACETED_BREP` 导出）
#[derive(Debug, Clone)]
pub struct CleanedMesh {
    /// 去重焊接后的顶点坐标（mm）
    pub positions: Vec<[f64; 3]>,
    /// 有效三角形索引（每 3 个索引组成一个非退化三角面）
    pub triangles: Vec<[usize; 3]>,
    /// 被剔除的退化面数
    pub culled_triangles: usize,
}

/// 对 `CadMesh` 执行顶点量化焊接、非有限值过滤与退化三角形剔除
pub fn clean_cad_mesh(mesh: &CadMesh, weld_tolerance_mm: f64) -> Result<CleanedMesh, ExportError> {
    if !weld_tolerance_mm.is_finite() || weld_tolerance_mm <= 0.0 {
        return Err(ExportError::InvalidParameter(format!(
            "顶点焊接容差必须为正有限数: {weld_tolerance_mm}"
        )));
    }

    let inv_tol = 1.0 / weld_tolerance_mm;
    let vert_len = mesh.vertices.len();
    let mut vertex_map: HashMap<(i64, i64, i64), usize, BuildHasherDefault<CoordHasher>> =
        HashMap::with_capacity_and_hasher(vert_len, BuildHasherDefault::default());
    let mut positions: Vec<[f64; 3]> = Vec::with_capacity(vert_len / 2 + 16);
    let mut remap: Vec<Option<usize>> = Vec::with_capacity(vert_len);

    for v in &mesh.vertices {
        let p = [
            f64::from(v.position[0]),
            f64::from(v.position[1]),
            f64::from(v.position[2]),
        ];
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            remap.push(None);
            continue;
        }
        let key = (
            (p[0] * inv_tol).round() as i64,
            (p[1] * inv_tol).round() as i64,
            (p[2] * inv_tol).round() as i64,
        );
        let idx = *vertex_map.entry(key).or_insert_with(|| {
            let next = positions.len();
            positions.push(p);
            next
        });
        remap.push(Some(idx));
    }

    let mut triangles = Vec::with_capacity(mesh.indices.len() / 3);
    let mut culled_triangles = 0_usize;

    for tri in mesh.indices.as_chunks::<3>().0 {
        let (Some(&Some(i0)), Some(&Some(i1)), Some(&Some(i2))) = (
            remap.get(tri[0] as usize),
            remap.get(tri[1] as usize),
            remap.get(tri[2] as usize),
        ) else {
            culled_triangles += 1;
            continue;
        };

        if i0 == i1 || i1 == i2 || i2 == i0 {
            culled_triangles += 1;
            continue;
        }

        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        let v0 = Vec3::new(p0[0] as f32, p0[1] as f32, p0[2] as f32);
        let v1 = Vec3::new(p1[0] as f32, p1[1] as f32, p1[2] as f32);
        let v2 = Vec3::new(p2[0] as f32, p2[1] as f32, p2[2] as f32);
        let cross = (v1 - v0).cross(v2 - v0);
        let area = 0.5 * f64::from(cross.length());
        if !area.is_finite() || area < 1e-6 {
            culled_triangles += 1;
            continue;
        }

        // 与原始网格首顶点法向比对，若反向则翻转绕序
        let mut ordered = [i0, i1, i2];
        if let Some(raw_v0) = mesh.vertices.get(tri[0] as usize) {
            let vn = Vec3::from(raw_v0.normal);
            if vn.length_squared() > 1e-6 && cross.dot(vn) < 0.0 {
                ordered.swap(1, 2);
            }
        }
        triangles.push(ordered);
    }

    Ok(CleanedMesh {
        positions,
        triangles,
        culled_triangles,
    })
}

/// 将清洗后的三角网格写入 STEP `FACETED_BREP` 实体并返回其 `StepId`
pub fn write_faceted_brep(
    writer: &mut StepWriter,
    name: &str,
    cleaned: &CleanedMesh,
) -> Result<StepId, ExportError> {
    if cleaned.triangles.is_empty() {
        return Err(ExportError::DegenerateGeometry(format!(
            "构件「{name}」清洗后无有效三角面"
        )));
    }

    // 预估单部件 STEP 文本字节数并一次预留，消除内循环扩容检查
    writer.reserve_bytes(
        cleaned
            .positions
            .len()
            .saturating_mul(64)
            .saturating_add(cleaned.triangles.len().saturating_mul(145)),
    );

    let first_pt_id = writer.peek_next_id();
    for &p in &cleaned.positions {
        let _ = writer.push_point_unnamed(p);
    }

    // 每个三角面严格连续分配 3 条实体（POLY_LOOP, FACE_OUTER_BOUND, FACE），
    // 故第 t 个 FACE ID 恒等于 first_face_id + 3 * t，免除百万级 Vec<StepId> 堆分配与查表
    let first_face_id = writer.peek_next_id() + 2;
    for &[i0, i1, i2] in &cleaned.triangles {
        let _ = writer.push_faceted_tri(
            first_pt_id + i0 as StepId,
            first_pt_id + i1 as StepId,
            first_pt_id + i2 as StepId,
        );
    }

    let q_name = quote_step_string(name);
    let shell =
        writer.push_closed_shell_strided(&q_name, first_face_id, 3, cleaned.triangles.len());
    Ok(writer.push_faceted_brep(&q_name, shell))
}
