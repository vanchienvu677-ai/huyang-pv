//! 统一只读三维参考底模加载器（支持 `.stl` / `.obj` / `.3mf` / `.glb` / `.gltf`）

use pv_geom::{CadMesh, MeshVertex, load_reference_mesh_file};
use pv_storage::load_extended_reference_mesh;
use std::path::Path;

/// 判断路径是否属于支持加载的只读参考底模格式
#[must_use]
pub fn is_supported_reference_mesh_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "stl" | "obj" | "3mf" | "glb" | "gltf"
    )
}

/// 根据扩展名自动加载 `.stl` / `.obj` / `.3mf` / `.glb` / `.gltf` 网格为 `CadMesh`
pub fn load_any_reference_mesh(path: &Path) -> Result<CadMesh, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "stl" | "obj" => load_reference_mesh_file(path),
        "3mf" | "glb" | "gltf" => {
            let tri = load_extended_reference_mesh(path)?;
            Ok(triangle_mesh_to_cad_mesh(&tri.positions, &tri.indices))
        }
        other => Err(format!(
            "暂不支持的底模格式 '.{other}'（支持 .stl / .obj / .3mf / .glb / .gltf）"
        )),
    }
}

/// 将位置数组与索引数组展开为带面法线的只读渲染 `CadMesh`
#[must_use]
pub fn triangle_mesh_to_cad_mesh(positions: &[[f32; 3]], indices: &[u32]) -> CadMesh {
    let mut mesh = CadMesh {
        vertices: Vec::with_capacity(indices.len()),
        indices: Vec::with_capacity(indices.len()),
        edge_positions: Vec::new(),
    };
    for &[i0, i1, i2] in indices.as_chunks::<3>().0 {
        let Some(&p0) = positions.get(i0 as usize) else {
            continue;
        };
        let Some(&p1) = positions.get(i1 as usize) else {
            continue;
        };
        let Some(&p2) = positions.get(i2 as usize) else {
            continue;
        };
        let n = compute_tri_normal(p0, p1, p2);
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(MeshVertex {
            position: p0,
            normal: n,
        });
        mesh.vertices.push(MeshVertex {
            position: p1,
            normal: n,
        });
        mesh.vertices.push(MeshVertex {
            position: p2,
            normal: n,
        });
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    mesh
}

fn compute_tri_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ux = b[0] - a[0];
    let uy = b[1] - a[1];
    let uz = b[2] - a[2];
    let vx = c[0] - a[0];
    let vy = c[1] - a[1];
    let vz = c[2] - a[2];
    let nx = uy * vz - uz * vy;
    let ny = uz * vx - ux * vz;
    let nz = ux * vy - uy * vx;
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    if len > 1e-8 && len.is_finite() {
        [nx / len, ny / len, nz / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_mesh_converts_and_computes_unit_normal() {
        let pos = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]];
        let idx = [0, 1, 2];
        let cad = triangle_mesh_to_cad_mesh(&pos, &idx);
        assert_eq!(cad.vertices.len(), 3);
        assert_eq!(cad.indices, vec![0, 1, 2]);
        assert!((cad.vertices[0].normal[2] - 1.0).abs() < 1e-5);
        assert!(is_supported_reference_mesh_ext("3mf"));
        assert!(is_supported_reference_mesh_ext("GLB"));
    }
}
