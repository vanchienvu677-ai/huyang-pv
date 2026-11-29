//! 外部三维参考底模解析器（纯 Rust，支持 ASCII/Binary `.stl` 与 Wavefront `.obj`）
//!
//! 仅用于 3D 视口只读参考底模叠加（如厂房钢结构、管道走廊、相邻设备包络），
//! 不进入压力容器参数化 `PvDocument`、重量汇总、BOM、强度计算书或 DXF 出图。

use crate::{CadMesh, MeshVertex};
use glam::Vec3;
use std::path::Path;

/// 单个参考底模允许的最大三角面数上限，防止超大网格阻塞桌面端
const MAX_REFERENCE_TRIANGLES: usize = 400_000;

/// 按文件扩展名加载 `.stl`（自动区分 Binary/ASCII）或 `.obj` 参考网格
pub fn load_reference_mesh_file(path: &Path) -> Result<CadMesh, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let bytes =
        std::fs::read(path).map_err(|e| format!("读取参考底模 {} 失败：{e}", path.display()))?;
    match ext.as_str() {
        "stl" => parse_stl_bytes(&bytes),
        "obj" => {
            let text = String::from_utf8_lossy(&bytes);
            parse_obj_str(&text)
        }
        other => Err(format!(
            "暂不支持的参考底模格式 '.{other}'（支持 .stl / .obj）"
        )),
    }
}

/// 解析 STL 字节流（自动识别 Binary STL 与 ASCII STL）
pub fn parse_stl_bytes(bytes: &[u8]) -> Result<CadMesh, String> {
    if bytes.len() >= 84 {
        let count_bytes = [bytes[80], bytes[81], bytes[82], bytes[83]];
        let tri_count = u32::from_le_bytes(count_bytes) as usize;
        let expected_len = 84_usize.saturating_add(tri_count.saturating_mul(50));
        if tri_count > 0 && expected_len == bytes.len() {
            return parse_binary_stl(bytes, tri_count);
        }
    }
    let text = String::from_utf8_lossy(bytes);
    if text.trim_start().starts_with("solid") {
        parse_ascii_stl(&text)
    } else if bytes.len() >= 84 {
        let count_bytes = [bytes[80], bytes[81], bytes[82], bytes[83]];
        let tri_count = u32::from_le_bytes(count_bytes) as usize;
        let expected_len = 84_usize.saturating_add(tri_count.saturating_mul(50));
        if tri_count > 0 && bytes.len() >= expected_len {
            return parse_binary_stl(bytes, tri_count);
        }
        Err("无法识别 STL 文件格式（既非有效 Binary STL 也非 ASCII STL）".to_string())
    } else {
        Err("STL 文件过小或内容为空".to_string())
    }
}

fn read_f32_le(slice: &[u8]) -> Option<f32> {
    if slice.len() < 4 {
        return None;
    }
    Some(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_binary_stl(bytes: &[u8], tri_count: usize) -> Result<CadMesh, String> {
    if tri_count > MAX_REFERENCE_TRIANGLES {
        return Err(format!(
            "STL 三角面数过多（{tri_count} > {MAX_REFERENCE_TRIANGLES}），请先在外部软件简化网格"
        ));
    }
    let mut mesh = CadMesh {
        vertices: Vec::with_capacity(tri_count * 3),
        indices: Vec::with_capacity(tri_count * 3),
        edge_positions: Vec::new(),
    };
    let mut offset = 84_usize;
    for _ in 0..tri_count {
        let Some(rec) = bytes.get(offset..offset + 50) else {
            break;
        };
        offset += 50;
        let (Some(nx), Some(ny), Some(nz)) = (
            read_f32_le(&rec[0..4]),
            read_f32_le(&rec[4..8]),
            read_f32_le(&rec[8..12]),
        ) else {
            continue;
        };
        let (Some(x0), Some(y0), Some(z0)) = (
            read_f32_le(&rec[12..16]),
            read_f32_le(&rec[16..20]),
            read_f32_le(&rec[20..24]),
        ) else {
            continue;
        };
        let (Some(x1), Some(y1), Some(z1)) = (
            read_f32_le(&rec[24..28]),
            read_f32_le(&rec[28..32]),
            read_f32_le(&rec[32..36]),
        ) else {
            continue;
        };
        let (Some(x2), Some(y2), Some(z2)) = (
            read_f32_le(&rec[36..40]),
            read_f32_le(&rec[40..44]),
            read_f32_le(&rec[44..48]),
        ) else {
            continue;
        };
        let p0 = Vec3::new(x0, y0, z0);
        let p1 = Vec3::new(x1, y1, z1);
        let p2 = Vec3::new(x2, y2, z2);
        if !(p0.is_finite() && p1.is_finite() && p2.is_finite()) {
            continue;
        }
        let mut n = Vec3::new(nx, ny, nz);
        if !n.is_finite() || n.length_squared() < 1e-8 {
            n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        } else {
            n = n.normalize_or_zero();
        }
        push_tri(&mut mesh, p0, p1, p2, n);
    }
    if mesh.indices.is_empty() {
        return Err("Binary STL 中未解析到有效三角面".to_string());
    }
    Ok(mesh)
}

fn parse_ascii_stl(text: &str) -> Result<CadMesh, String> {
    let mut mesh = CadMesh::default();
    let mut current_normal = Vec3::ZERO;
    let mut tri_pts: Vec<Vec3> = Vec::with_capacity(3);
    let mut tri_count = 0_usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(head) = it.next() else {
            continue;
        };
        if head.eq_ignore_ascii_case("facet") {
            tri_pts.clear();
            if it.next().is_some_and(|w| w.eq_ignore_ascii_case("normal")) {
                let nx = it.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let ny = it.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let nz = it.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                current_normal = Vec3::new(nx, ny, nz);
            } else {
                current_normal = Vec3::ZERO;
            }
        } else if head.eq_ignore_ascii_case("vertex") {
            if let (Some(x), Some(y), Some(z)) = (
                it.next().and_then(|s| s.parse::<f32>().ok()),
                it.next().and_then(|s| s.parse::<f32>().ok()),
                it.next().and_then(|s| s.parse::<f32>().ok()),
            ) {
                let p = Vec3::new(x, y, z);
                if p.is_finite() {
                    tri_pts.push(p);
                }
            }
        } else if head.eq_ignore_ascii_case("endfacet") && tri_pts.len() >= 3 {
            tri_count += 1;
            if tri_count > MAX_REFERENCE_TRIANGLES {
                return Err(format!(
                    "ASCII STL 三角面数超过上限 ({MAX_REFERENCE_TRIANGLES})"
                ));
            }
            let p0 = tri_pts[0];
            let p1 = tri_pts[1];
            let p2 = tri_pts[2];
            let n = if current_normal.is_finite() && current_normal.length_squared() > 1e-8 {
                current_normal.normalize_or_zero()
            } else {
                (p1 - p0).cross(p2 - p0).normalize_or_zero()
            };
            push_tri(&mut mesh, p0, p1, p2, n);
            tri_pts.clear();
        }
    }

    if mesh.indices.is_empty() {
        return Err("ASCII STL 中未解析到有效三角面".to_string());
    }
    Ok(mesh)
}

/// 解析 Wavefront `.obj` 文本（支持三角面、四边形/多边形扇形剖分、顶点法线与负索引）
pub fn parse_obj_str(text: &str) -> Result<CadMesh, String> {
    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut mesh = CadMesh::default();
    let mut tri_count = 0_usize;

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(head) = it.next() else {
            continue;
        };
        match head {
            "v" => {
                if let (Some(x), Some(y), Some(z)) = (
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    let p = Vec3::new(x, y, z);
                    if p.is_finite() {
                        positions.push(p);
                    }
                }
            }
            "vn" => {
                if let (Some(x), Some(y), Some(z)) = (
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                    it.next().and_then(|s| s.parse::<f32>().ok()),
                ) {
                    let n = Vec3::new(x, y, z).normalize_or_zero();
                    normals.push(n);
                }
            }
            "f" => {
                let mut face_verts: Vec<(usize, Option<usize>)> = Vec::new();
                for tok in it {
                    let mut segs = tok.split('/');
                    let Some(v_str) = segs.next() else {
                        continue;
                    };
                    let Ok(v_idx_raw) = v_str.parse::<isize>() else {
                        continue;
                    };
                    let Some(v_idx) = resolve_obj_index(v_idx_raw, positions.len()) else {
                        continue;
                    };
                    let _vt = segs.next();
                    let vn_idx = segs
                        .next()
                        .and_then(|s| s.parse::<isize>().ok())
                        .and_then(|raw| resolve_obj_index(raw, normals.len()));
                    face_verts.push((v_idx, vn_idx));
                }
                if face_verts.len() < 3 {
                    continue;
                }
                // 扇形三角化 (0, k, k+1)
                let (i0, n0_opt) = face_verts[0];
                for k in 1..(face_verts.len() - 1) {
                    tri_count += 1;
                    if tri_count > MAX_REFERENCE_TRIANGLES {
                        return Err(format!("OBJ 三角面数超过上限 ({MAX_REFERENCE_TRIANGLES})"));
                    }
                    let (i1, n1_opt) = face_verts[k];
                    let (i2, n2_opt) = face_verts[k + 1];
                    let p0 = positions[i0];
                    let p1 = positions[i1];
                    let p2 = positions[i2];
                    let face_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
                    let n0 = n0_opt
                        .and_then(|i| normals.get(i).copied())
                        .unwrap_or(face_n);
                    let n1 = n1_opt
                        .and_then(|i| normals.get(i).copied())
                        .unwrap_or(face_n);
                    let n2 = n2_opt
                        .and_then(|i| normals.get(i).copied())
                        .unwrap_or(face_n);
                    let base = mesh.vertices.len() as u32;
                    mesh.vertices.push(MeshVertex {
                        position: p0.to_array(),
                        normal: n0.to_array(),
                    });
                    mesh.vertices.push(MeshVertex {
                        position: p1.to_array(),
                        normal: n1.to_array(),
                    });
                    mesh.vertices.push(MeshVertex {
                        position: p2.to_array(),
                        normal: n2.to_array(),
                    });
                    mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
                }
            }
            _ => {}
        }
    }

    if mesh.indices.is_empty() {
        return Err("OBJ 文件中未解析到有效三角面".to_string());
    }
    Ok(mesh)
}

fn resolve_obj_index(raw: isize, len: usize) -> Option<usize> {
    if raw > 0 {
        let idx = (raw - 1) as usize;
        (idx < len).then_some(idx)
    } else if raw < 0 {
        let back = (-raw) as usize;
        len.checked_sub(back)
    } else {
        None
    }
}

fn push_tri(mesh: &mut CadMesh, p0: Vec3, p1: Vec3, p2: Vec3, normal: Vec3) {
    let base = mesh.vertices.len() as u32;
    let n = normal.to_array();
    mesh.vertices.push(MeshVertex {
        position: p0.to_array(),
        normal: n,
    });
    mesh.vertices.push(MeshVertex {
        position: p1.to_array(),
        normal: n,
    });
    mesh.vertices.push(MeshVertex {
        position: p2.to_array(),
        normal: n,
    });
    mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ascii_stl_single_triangle() -> Result<(), String> {
        let stl = "solid test\n\
            facet normal 0 0 1\n\
              outer loop\n\
                vertex 0 0 0\n\
                vertex 100 0 0\n\
                vertex 0 100 0\n\
              endloop\n\
            endfacet\n\
            endsolid test\n";
        let mesh = parse_stl_bytes(stl.as_bytes())?;
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        Ok(())
    }

    #[test]
    fn parse_binary_stl_single_triangle() -> Result<(), String> {
        let mut buf = vec![0u8; 84 + 50];
        buf[80..84].copy_from_slice(&1u32.to_le_bytes());
        // normal (0,0,1)
        buf[84 + 8..84 + 12].copy_from_slice(&1.0f32.to_le_bytes());
        // v1 (10,0,0), v2 (0,10,0)
        buf[84 + 24..84 + 28].copy_from_slice(&10.0f32.to_le_bytes());
        buf[84 + 40..84 + 44].copy_from_slice(&10.0f32.to_le_bytes());
        let mesh = parse_stl_bytes(&buf)?;
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        Ok(())
    }

    #[test]
    fn parse_obj_quad_and_negative_indices() -> Result<(), String> {
        let obj = "v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\nf -4 -3 -2 -1\n";
        let mesh = parse_obj_str(obj)?;
        assert_eq!(mesh.indices.len(), 6);
        assert_eq!(mesh.vertices.len(), 6);
        Ok(())
    }
}
