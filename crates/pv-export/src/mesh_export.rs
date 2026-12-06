//! 三维网格高精度交付导出（二进制/ASCII STL、3MF 装配包、GLB 2.0 二进制 glTF）
//!
//! 精度体系全面对齐 SolidCraft `export` 契约：
//! - `Standard`：`2e-4 × 包围盒尺寸`
//! - `Fine`：`5e-5 × 包围盒尺寸`
//! - `Finest`：`1e-5 × 包围盒尺寸`
//! - `CustomChordMm`：`0.001 ~ 1000.0 mm` 显式弦高控制

use crate::error::ExportError;
use glam::{Mat4, Vec3};
use pv_geom::CadMesh;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Write};
use std::path::Path;

/// 网格导出格式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum MeshExportFormat {
    /// 二进制 STL（工业快速成型/切片主流格式）
    StlBinary,
    /// ASCII 文本 STL
    StlAscii,
    /// 3MF 压缩装配体格式（支持多零件对象与命名保留）
    ThreeMf,
    /// GLB（glTF 2.0 二进制 PBR 格式，米制 Y-up，支持材质着色与节点树）
    Glb,
}

impl MeshExportFormat {
    /// 按文件后缀自动推断导出格式（未知后缀默认 `StlBinary`）
    #[must_use]
    pub fn from_extension(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("3mf") => Self::ThreeMf,
            Some("glb") | Some("gltf") => Self::Glb,
            Some("stla") => Self::StlAscii,
            _ => Self::StlBinary,
        }
    }
}

/// 网格离散质量档位（对照 SolidCraft `standard / fine / finest / chord`）
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub enum MeshExportQuality {
    /// 标准导出：`2e-4 × 实体尺寸`
    #[default]
    Standard,
    /// 精细导出：`5e-5 × 实体尺寸`
    Fine,
    /// 超精导出：`1e-5 × 实体尺寸`
    Finest,
    /// 显式绝对弦高容差（mm，范围 `0.001..=1000.0`）
    CustomChordMm(f64),
}

impl MeshExportQuality {
    /// 计算对应包围盒对角线尺寸下的弦高容差（mm）
    #[must_use]
    pub fn chord_tol_mm(self, diag_mm: f64) -> f64 {
        let d = diag_mm.max(10.0);
        match self {
            Self::Standard => (d * 2.0e-4).max(0.001),
            Self::Fine => (d * 5.0e-5).max(0.001),
            Self::Finest => (d * 1.0e-5).max(0.001),
            Self::CustomChordMm(c) => c.clamp(0.001, 1000.0),
        }
    }
}

/// 三维网格导出配置选项
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MeshExportOptions {
    /// 目标导出格式
    pub format: MeshExportFormat,
    /// 离散质量档位
    pub quality: MeshExportQuality,
    /// GLB 是否按 glTF 规范转换为米制 Y-up（默认为 `true`；STL/3MF 保持工程 mm 与 Z-up）
    pub y_up_meters: bool,
    /// 是否包含法兰紧固件与垫片（默认 `true`）
    pub include_fasteners: bool,
}

impl Default for MeshExportOptions {
    fn default() -> Self {
        Self {
            format: MeshExportFormat::StlBinary,
            quality: MeshExportQuality::Standard,
            y_up_meters: true,
            include_fasteners: true,
        }
    }
}

/// 网格导出完成报告
#[derive(Debug, Clone, Default)]
pub struct MeshExportReport {
    /// 导出的零件对象数量
    pub object_count: usize,
    /// 导出的总三角面片数
    pub triangle_count: usize,
    /// 输出文件字节数
    pub byte_len: usize,
}

struct ExportMeshObject {
    name: String,
    rgba: [f32; 4],
    positions: Vec<[f32; 3]>,
    indices: Vec<[u32; 3]>,
}

/// 收集可导出的完整三角网零件列表（支持启用 `solidcore-brep` 时按目标质量重新细化 B-Rep 构件）
fn collect_export_objects(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &MeshExportOptions,
) -> Result<Vec<ExportMeshObject>, ExportError> {
    let mut objects = Vec::new();

    #[cfg(feature = "solidcore-brep")]
    let brep_override: std::collections::HashMap<pv_model::NodeId, CadMesh> =
        build_high_precision_brep_meshes(doc, options.quality);
    #[cfg(not(feature = "solidcore-brep"))]
    let _ = doc;

    for part in &scene.parts {
        if !part.visual.visible {
            continue;
        }
        if !options.include_fasteners
            && (part.type_label.contains("紧固") || part.type_label.contains("垫片"))
        {
            continue;
        }
        #[cfg(feature = "solidcore-brep")]
        let mesh_ref: &CadMesh = if part.sub_part_key.is_none()
            && let Some(m) = brep_override.get(&part.node_id)
        {
            m
        } else {
            &part.mesh
        };
        #[cfg(not(feature = "solidcore-brep"))]
        let mesh_ref: &CadMesh = &part.mesh;

        if mesh_ref.vertices.is_empty() || mesh_ref.indices.len() < 3 {
            continue;
        }
        let positions: Vec<[f32; 3]> = mesh_ref.vertices.iter().map(|v| v.position).collect();
        let indices = collect_valid_triangles(positions.len(), &mesh_ref.indices);
        if indices.is_empty() {
            continue;
        }
        objects.push(ExportMeshObject {
            name: part.name.clone(),
            rgba: part.visual.to_f32_rgba(),
            positions,
            indices,
        });
    }

    for batch in &scene.instanced_batches {
        if !batch.visible || batch.instances.is_empty() || batch.unit_mesh.indices.len() < 3 {
            continue;
        }
        append_instanced_object(
            &mut objects,
            "换热管束",
            [0.72, 0.76, 0.80, 1.0],
            &batch.unit_mesh,
            &batch.instances,
        );
    }

    if options.include_fasteners {
        for batch in &scene.instanced_fasteners {
            if !batch.visible || batch.instances.is_empty() || batch.unit_mesh.indices.len() < 3 {
                continue;
            }
            append_instanced_object(
                &mut objects,
                &batch.name,
                [0.88, 0.77, 0.26, 1.0],
                &batch.unit_mesh,
                &batch.instances,
            );
        }
    }

    if objects.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前场景无可见实体，无法导出三维网格".to_string(),
        ));
    }
    Ok(objects)
}

#[cfg(feature = "solidcore-brep")]
fn build_high_precision_brep_meshes(
    doc: &PvDocument,
    quality: MeshExportQuality,
) -> std::collections::HashMap<pv_model::NodeId, CadMesh> {
    use pv_kernel::brep::{
        assembly_frame_quat_brep, build_main_component_body, cut_nozzles_on_main_body_for_document,
        ensure_solidcore_session,
    };
    use solidcore_tess::{MeshTolerance, plan};

    ensure_solidcore_session();
    let mut map = std::collections::HashMap::new();
    // Standard 下复用场景已缓存网格即可；Fine/Finest/Custom 时按目标弦高重离散真实 B-Rep 主体
    if matches!(quality, MeshExportQuality::Standard) {
        return map;
    }

    for ap in &doc.assemblies {
        let base_rot = assembly_frame_quat_brep(ap);
        let origin = Vec3::new(
            ap.origin_mm[0] as f32,
            ap.origin_mm[1] as f32,
            ap.origin_mm[2] as f32,
        );
        let axis_dir = base_rot * Vec3::Z;
        let mut cursor_mm = 0.0_f64;

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let placement = doc.get_main_placement(mc.id);
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm + placement.axial_gap_mm
            };
            let x_axis = base_rot * Vec3::X;
            let y_axis = base_rot * Vec3::Y;
            let seg_origin = origin
                + x_axis * (placement.radial_offset_mm[0] as f32)
                + y_axis * (placement.radial_offset_mm[1] as f32)
                + axis_dir * (seg_cursor_mm as f32);
            let local_to_world = Mat4::from_translation(seg_origin) * Mat4::from_quat(base_rot);

            if !nested_in_skirt {
                cursor_mm += advance + placement.axial_gap_mm;
            }

            let Ok(raw_body) = build_main_component_body(mc) else {
                continue;
            };
            let mut warnings = Vec::new();
            let (cut_body, _) =
                cut_nozzles_on_main_body_for_document(doc, mc, raw_body, &mut warnings);
            let Ok((record, _)) = cut_body.to_record() else {
                continue;
            };
            let Ok((lo, hi)) = cut_body.bounds() else {
                continue;
            };
            let diag =
                ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2))
                    .sqrt()
                    .max(10.0);
            let chord = quality.chord_tol_mm(diag);
            let tol = MeshTolerance::display(chord);
            let Ok((tess_plan, _)) = plan(&record, &tol, diag) else {
                continue;
            };
            let (mesh, _) = tess_plan.evaluate();
            let mut local_cad = CadMesh::default();
            let vc = mesh.positions.len().min(mesh.normals.len());
            for (p, n) in mesh.positions.iter().zip(mesh.normals.iter()).take(vc) {
                local_cad.vertices.push(pv_geom::MeshVertex {
                    position: [p.x as f32, p.y as f32, p.z as f32],
                    normal: [n.x as f32, n.y as f32, n.z as f32],
                });
            }
            for tri in &mesh.triangles {
                if (tri[0] as usize) < vc && (tri[1] as usize) < vc && (tri[2] as usize) < vc {
                    local_cad.indices.extend_from_slice(tri);
                }
            }
            if !local_cad.vertices.is_empty() && !local_cad.indices.is_empty() {
                let mut world_cad = CadMesh::default();
                world_cad.append_transformed(&local_cad, local_to_world);
                map.insert(mc.id, world_cad);
            }
        }
    }
    map
}

fn collect_valid_triangles(vcount: usize, indices: &[u32]) -> Vec<[u32; 3]> {
    let mut tris = Vec::with_capacity(indices.len() / 3);
    for tri in indices.as_chunks::<3>().0 {
        if (tri[0] as usize) < vcount && (tri[1] as usize) < vcount && (tri[2] as usize) < vcount {
            tris.push(*tri);
        }
    }
    tris
}

fn append_instanced_object(
    objects: &mut Vec<ExportMeshObject>,
    name: &str,
    rgba: [f32; 4],
    unit_mesh: &CadMesh,
    instances: &[pv_geom::InstanceRaw],
) {
    let unit_tris = collect_valid_triangles(unit_mesh.vertices.len(), &unit_mesh.indices);
    if unit_tris.is_empty() {
        return;
    }
    let unit_vc = unit_mesh.vertices.len();
    let mut positions = Vec::with_capacity(unit_vc * instances.len());
    let mut indices = Vec::with_capacity(unit_tris.len() * instances.len());

    for inst in instances {
        let base = positions.len() as u32;
        let xf = Mat4::from_cols_array_2d(&inst.model);
        for v in &unit_mesh.vertices {
            let wp = xf.transform_point3(Vec3::from(v.position));
            positions.push([wp.x, wp.y, wp.z]);
        }
        for tri in &unit_tris {
            indices.push([base + tri[0], base + tri[1], base + tri[2]]);
        }
    }
    objects.push(ExportMeshObject {
        name: name.to_string(),
        rgba,
        positions,
        indices,
    });
}

fn tri_normal(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3]) -> [f32; 3] {
    let a = Vec3::from(p0);
    let b = Vec3::from(p1);
    let c = Vec3::from(p2);
    let n = (b - a).cross(c - a).normalize_or_zero();
    [n.x, n.y, n.z]
}

fn encode_stl_binary(objects: &[ExportMeshObject]) -> (Vec<u8>, usize) {
    let total_tris: usize = objects.iter().map(|o| o.indices.len()).sum();
    let mut out = Vec::with_capacity(84 + total_tris * 50);
    let mut header = [b' '; 80];
    let title = b"HuyangPV Binary STL (units: mm, SolidCore/pv-export)";
    let n = title.len().min(80);
    header[..n].copy_from_slice(&title[..n]);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(total_tris as u32).to_le_bytes());

    for obj in objects {
        for tri in &obj.indices {
            let p0 = obj.positions[tri[0] as usize];
            let p1 = obj.positions[tri[1] as usize];
            let p2 = obj.positions[tri[2] as usize];
            let nrm = tri_normal(p0, p1, p2);
            for f in nrm {
                out.extend_from_slice(&f.to_le_bytes());
            }
            for pt in [p0, p1, p2] {
                for f in pt {
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
            out.extend_from_slice(&0_u16.to_le_bytes());
        }
    }
    (out, total_tris)
}

fn encode_stl_ascii(objects: &[ExportMeshObject]) -> (Vec<u8>, usize) {
    let mut s = String::from("solid HuyangPV\n");
    let mut total_tris = 0usize;
    for obj in objects {
        for tri in &obj.indices {
            let p0 = obj.positions[tri[0] as usize];
            let p1 = obj.positions[tri[1] as usize];
            let p2 = obj.positions[tri[2] as usize];
            let nrm = tri_normal(p0, p1, p2);
            s.push_str(&format!(
                "  facet normal {:.6} {:.6} {:.6}\n    outer loop\n      vertex {:.6} {:.6} {:.6}\n      vertex {:.6} {:.6} {:.6}\n      vertex {:.6} {:.6} {:.6}\n    endloop\n  endfacet\n",
                nrm[0], nrm[1], nrm[2], p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], p2[0], p2[1], p2[2]
            ));
            total_tris += 1;
        }
    }
    s.push_str("endsolid HuyangPV\n");
    (s.into_bytes(), total_tris)
}

fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn encode_3mf(objects: &[ExportMeshObject]) -> Result<(Vec<u8>, usize), ExportError> {
    let mut total_tris = 0usize;
    let mut model_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"zh-CN\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
         <metadata name=\"Application\">HuyangPV 2.2</metadata>\n\
         <resources>\n",
    );
    let mut build_xml = String::from("<build>\n");

    for (idx, obj) in objects.iter().enumerate() {
        let obj_id = idx + 1;
        model_xml.push_str(&format!(
            "  <object id=\"{obj_id}\" name=\"{}\" type=\"model\">\n    <mesh>\n      <vertices>\n",
            xml_escape(&obj.name)
        ));
        for p in &obj.positions {
            model_xml.push_str(&format!(
                "        <vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>\n",
                p[0], p[1], p[2]
            ));
        }
        model_xml.push_str("      </vertices>\n      <triangles>\n");
        for t in &obj.indices {
            model_xml.push_str(&format!(
                "        <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n",
                t[0], t[1], t[2]
            ));
            total_tris += 1;
        }
        model_xml.push_str("      </triangles>\n    </mesh>\n  </object>\n");
        build_xml.push_str(&format!("  <item objectid=\"{obj_id}\"/>\n"));
    }

    build_xml.push_str("</build>\n</model>\n");
    model_xml.push_str("</resources>\n");
    model_xml.push_str(&build_xml);

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
        <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n\
        </Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
        <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\n\
        </Relationships>\n";

    let buf = Cursor::new(Vec::new());
    let mut zw = zip::ZipWriter::new(buf);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let map_zip_err = |e: zip::result::ZipError| ExportError::Io(format!("3MF 压缩打包失败: {e}"));
    let map_io = |e: std::io::Error| ExportError::Io(format!("3MF 写入失败: {e}"));
    zw.start_file("[Content_Types].xml", opts)
        .map_err(map_zip_err)?;
    zw.write_all(content_types.as_bytes()).map_err(map_io)?;
    zw.start_file("_rels/.rels", opts).map_err(map_zip_err)?;
    zw.write_all(rels.as_bytes()).map_err(map_io)?;
    zw.start_file("3D/3dmodel.model", opts)
        .map_err(map_zip_err)?;
    zw.write_all(model_xml.as_bytes()).map_err(map_io)?;
    let finished = zw.finish().map_err(map_zip_err)?;
    Ok((finished.into_inner(), total_tris))
}

fn encode_glb(
    objects: &[ExportMeshObject],
    y_up_meters: bool,
) -> Result<(Vec<u8>, usize), ExportError> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut scene_nodes = Vec::new();
    let mut total_tris = 0usize;

    let convert_pt = |p: [f32; 3]| -> [f32; 3] {
        if y_up_meters {
            [p[0] * 0.001, p[2] * 0.001, -p[1] * 0.001]
        } else {
            p
        }
    };

    for (idx, obj) in objects.iter().enumerate() {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let pos_offset = bin.len();
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for raw_p in &obj.positions {
            let p = convert_pt(*raw_p);
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_offset;
        let pos_bv_idx = buffer_views.len();
        buffer_views.push(serde_json::json!({
            "buffer": 0,
            "byteOffset": pos_offset,
            "byteLength": pos_len,
            "target": 34962
        }));
        let pos_acc_idx = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": pos_bv_idx,
            "componentType": 5126,
            "count": obj.positions.len(),
            "type": "VEC3",
            "min": pmin,
            "max": pmax
        }));

        let idx_offset = bin.len();
        for tri in &obj.indices {
            for vi in tri {
                bin.extend_from_slice(&vi.to_le_bytes());
            }
            total_tris += 1;
        }
        let idx_len = bin.len() - idx_offset;
        let idx_bv_idx = buffer_views.len();
        buffer_views.push(serde_json::json!({
            "buffer": 0,
            "byteOffset": idx_offset,
            "byteLength": idx_len,
            "target": 34963
        }));
        let idx_acc_idx = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": idx_bv_idx,
            "componentType": 5125,
            "count": obj.indices.len() * 3,
            "type": "SCALAR"
        }));

        let mat_idx = materials.len();
        materials.push(serde_json::json!({
            "name": format!("mat_{idx}"),
            "doubleSided": true,
            "pbrMetallicRoughness": {
                "baseColorFactor": obj.rgba,
                "metallicFactor": 0.45,
                "roughnessFactor": 0.42
            }
        }));
        let mesh_idx = meshes.len();
        meshes.push(serde_json::json!({
            "name": obj.name,
            "primitives": [{
                "attributes": { "POSITION": pos_acc_idx },
                "indices": idx_acc_idx,
                "material": mat_idx
            }]
        }));
        let node_idx = nodes.len();
        nodes.push(serde_json::json!({
            "name": obj.name,
            "mesh": mesh_idx
        }));
        scene_nodes.push(node_idx);
    }

    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let gltf = serde_json::json!({
        "asset": {
            "version": "2.0",
            "generator": "HuyangPV pv-export"
        },
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }]
    });
    let mut json_bytes = serde_json::to_vec(&gltf)
        .map_err(|e| ExportError::Io(format!("GLB JSON 序列化失败: {e}")))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2_u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes()); // "JSON"
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942_u32.to_le_bytes()); // "BIN\0"
    glb.extend_from_slice(&bin);

    Ok((glb, total_tris))
}

/// 生成三维网格交付字节数据（STL 二进制 / ASCII、3MF、GLB）
pub fn export_mesh_to_bytes(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &MeshExportOptions,
) -> Result<(Vec<u8>, MeshExportReport), ExportError> {
    let objects = collect_export_objects(doc, scene, options)?;
    let object_count = objects.len();
    let (bytes, triangle_count) = match options.format {
        MeshExportFormat::StlBinary => encode_stl_binary(&objects),
        MeshExportFormat::StlAscii => encode_stl_ascii(&objects),
        MeshExportFormat::ThreeMf => encode_3mf(&objects)?,
        MeshExportFormat::Glb => encode_glb(&objects, options.y_up_meters)?,
    };
    let byte_len = bytes.len();
    Ok((
        bytes,
        MeshExportReport {
            object_count,
            triangle_count,
            byte_len,
        },
    ))
}

/// 将三维网格交付文件写盘（支持原子替换）
pub fn export_mesh_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &MeshExportOptions,
) -> Result<MeshExportReport, ExportError> {
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建网格导出目录失败: {e}")))?;
    }
    let (bytes, report) = export_mesh_to_bytes(doc, scene, options)?;
    let tmp = path_ref.with_extension("mesh.tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| ExportError::Io(format!("写入网格临时文件失败: {e}")))?;
    match std::fs::rename(&tmp, path_ref) {
        Ok(()) => Ok(report),
        Err(err) => {
            let _ = std::fs::remove_file(&tmp);
            Err(ExportError::Io(format!("原子替换目标网格文件失败: {err}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;

    #[test]
    fn mesh_export_generates_valid_stl_3mf_and_glb_with_quality_presets()
    -> Result<(), Box<dyn std::error::Error>> {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);

        let (stl_bytes, stl_rep) = export_mesh_to_bytes(
            &doc,
            &scene,
            &MeshExportOptions {
                format: MeshExportFormat::StlBinary,
                quality: MeshExportQuality::Standard,
                ..Default::default()
            },
        )?;
        assert_eq!(stl_bytes.len(), 84 + stl_rep.triangle_count * 50);
        assert!(stl_rep.triangle_count > 100);

        let (tmf_bytes, tmf_rep) = export_mesh_to_bytes(
            &doc,
            &scene,
            &MeshExportOptions {
                format: MeshExportFormat::ThreeMf,
                quality: MeshExportQuality::Fine,
                ..Default::default()
            },
        )?;
        assert!(tmf_rep.object_count > 1);
        let mut archive = zip::ZipArchive::new(Cursor::new(tmf_bytes))?;
        assert!(archive.by_name("3D/3dmodel.model").is_ok());

        let (glb_bytes, glb_rep) = export_mesh_to_bytes(
            &doc,
            &scene,
            &MeshExportOptions {
                format: MeshExportFormat::Glb,
                quality: MeshExportQuality::Standard,
                y_up_meters: true,
                include_fasteners: false,
            },
        )?;
        assert_eq!(&glb_bytes[0..4], b"glTF");
        assert_eq!(glb_rep.byte_len, glb_bytes.len());
        Ok(())
    }
}
