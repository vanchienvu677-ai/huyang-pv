//! Open CASCADE V4 slot extraction and tessellation for GHPV imports.

use pv_geom::{CadMesh, MeshVertex, PhysicalProps};
use std::io::Cursor;

/// Tessellated shape and exact B-Rep properties for one GHPV shape slot.
#[derive(Debug, Clone)]
pub struct GhpvBrepSlot {
    pub slot: u32,
    pub mesh: CadMesh,
    pub props: PhysicalProps,
}

/// Decode a `BinTools` V4 compound payload into one render mesh per direct slot.
pub fn decode_ghpv_brep_v4(payload: &[u8]) -> Result<Vec<GhpvBrepSlot>, String> {
    cadrum::occt::io::read_brep_slots(&mut Cursor::new(payload))
        .map_err(|error| format!("GHPV V4 B-Rep 读取失败: {error}"))?
        .into_iter()
        .enumerate()
        .map(|(slot, solids)| decode_slot(slot, &solids))
        .collect()
}

fn decode_slot(slot: usize, solids: &[cadrum::Solid]) -> Result<GhpvBrepSlot, String> {
    if solids.is_empty() {
        return Err(format!("槽位 {slot} 不包含可渲染的实体"));
    }

    let mut solid_volume_mm3 = 0.0;
    let mut area_mm2 = 0.0;
    let mut weighted_center_mm = [0.0_f64; 3];
    for solid in solids {
        let volume = solid.volume();
        let center = solid.center();
        solid_volume_mm3 += volume;
        area_mm2 += solid.area();
        weighted_center_mm[0] += center.x * volume;
        weighted_center_mm[1] += center.y * volume;
        weighted_center_mm[2] += center.z * volume;
    }

    let mesh = cadrum::Solid::mesh(solids.iter(), cadrum::Tessellation::default())
        .map_err(|error| format!("槽位 {slot} 三角化失败: {error}"))?;
    let vertices = mesh
        .vertices
        .iter()
        .zip(&mesh.normals)
        .map(|(position, normal)| MeshVertex {
            position: [position.x as f32, position.y as f32, position.z as f32],
            normal: [normal.x as f32, normal.y as f32, normal.z as f32],
        })
        .collect();
    let indices = mesh
        .indices
        .iter()
        .map(|index| {
            u32::try_from(*index).map_err(|_| format!("槽位 {slot} 网格索引超出 32 位范围"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mesh = CadMesh {
        vertices,
        indices,
        edge_positions: flatten_edges(&mesh.edges),
    };

    let center = if solid_volume_mm3 > 0.0 {
        [
            weighted_center_mm[0] / solid_volume_mm3,
            weighted_center_mm[1] / solid_volume_mm3,
            weighted_center_mm[2] / solid_volume_mm3,
        ]
    } else {
        [0.0; 3]
    };
    let props = PhysicalProps {
        solid_volume_m3: solid_volume_mm3 / 1_000_000_000.0,
        outer_area_m2: area_mm2 / 1_000_000.0,
        cg_world_mm: center,
        ..Default::default()
    };

    Ok(GhpvBrepSlot {
        slot: u32::try_from(slot).map_err(|_| "GHPV shape 槽位超出 32 位范围".to_string())?,
        mesh,
        props,
    })
}

fn flatten_edges(edges: &[cadrum::DVec3]) -> Vec<[f32; 3]> {
    let mut output = Vec::new();
    let mut previous = None;
    for point in edges {
        if !point.is_finite() {
            previous = None;
            continue;
        }
        let current = [point.x as f32, point.y as f32, point.z as f32];
        if let Some(start) = previous {
            output.push(start);
            output.push(current);
        }
        previous = Some(current);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::decode_ghpv_brep_v4;

    #[test]
    fn external_v4_payload_keeps_direct_compound_slots() -> Result<(), String> {
        let Ok(path) = std::env::var("PV_GHPV_BREP_PAYLOAD") else {
            return Ok(());
        };
        let payload = std::fs::read(&path)
            .map_err(|error| format!("读取测试 B-Rep 载荷 {path} 失败: {error}"))?;
        let slots = decode_ghpv_brep_v4(&payload)?;
        if slots.len() != 20 {
            return Err(format!(
                "预期读取 20 个直接槽位，实际读取 {} 个",
                slots.len()
            ));
        }
        if slots.iter().any(|slot| slot.mesh.indices.is_empty()) {
            return Err("样例中存在没有可渲染三角面的 shapeSlot".to_string());
        }
        Ok(())
    }
}
