//! 扩展三维参考底模解析器（纯 Rust：支持 `.3mf`、`.glb` 与 `.gltf`）
//!
//! 仅提取三角面顶点与索引，供视口只读参考底模叠加（不进入强度/BOM 流程）。

use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// 单个参考底模最大三角面数上限
const MAX_EXT_TRIANGLES: usize = 400_000;

/// 纯网格提取结果（位置与三角索引）
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedTriangleMesh {
    /// 顶点坐标（按 3MF 声明单位或原始 glTF 单位已按 `unit_scale_to_mm` 换算为毫米）
    pub positions: Vec<[f32; 3]>,
    /// 三角面索引（每 3 项构成一个三角形）
    pub indices: Vec<u32>,
    /// 格式建议/实际已应用的缩放说明
    pub format_note: String,
}

/// 根据文件扩展名读取并解析 `.3mf` / `.glb` / `.gltf` 三角网格
pub fn load_extended_reference_mesh(path: &Path) -> Result<LoadedTriangleMesh, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let bytes = std::fs::read(path)
        .map_err(|e| format!("读取扩展底模文件 {} 失败：{e}", path.display()))?;
    match ext.as_str() {
        "3mf" => parse_3mf_bytes(&bytes),
        "glb" => parse_glb_bytes(&bytes),
        "gltf" => parse_gltf_bytes(&bytes, path.parent()),
        other => Err(format!("不支持的扩展网格格式 '.{other}'")),
    }
}

/// 解析 `.3mf` ZIP 归档内的 3D Manufacturing Format XML 网格
pub fn parse_3mf_bytes(bytes: &[u8]) -> Result<LoadedTriangleMesh, String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| format!("打开 .3mf ZIP 归档失败：{e}"))?;

    let mut model_xmls: Vec<String> = Vec::new();
    for idx in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(idx) else {
            continue;
        };
        let raw_name = entry
            .name()
            .map_err(|e| format!("读取 3MF 条目名称失败：{e}"))?
            .into_owned();
        let name = raw_name.to_ascii_lowercase();
        if !name.ends_with(".model") {
            continue;
        }
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取 3MF 模型条目 {raw_name} 失败：{e}"))?;
        model_xmls.push(String::from_utf8_lossy(&buf).into_owned());
    }
    if model_xmls.is_empty() {
        return Err("3MF 归档中未找到任何 .model 网格文件".to_string());
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut detected_unit = "millimeter".to_string();

    for xml in &model_xmls {
        let unit = extract_3mf_model_unit(xml).unwrap_or("millimeter");
        detected_unit = unit.to_string();
        let unit_scale = match unit {
            "meter" => 1000.0_f32,
            "centimeter" => 10.0_f32,
            "micron" => 0.001_f32,
            "inch" => 25.4_f32,
            "foot" => 304.8_f32,
            _ => 1.0_f32,
        };
        parse_3mf_single_model_xml(xml, unit_scale, &mut positions, &mut indices)?;
    }

    if indices.len() < 3 {
        return Err("3MF 文件中未解析到有效三角面网格".to_string());
    }
    Ok(LoadedTriangleMesh {
        positions,
        indices,
        format_note: format!("3MF (unit={detected_unit})"),
    })
}

fn extract_3mf_model_unit(xml: &str) -> Option<&str> {
    let model_pos = xml.find("<model")?;
    let tail = &xml[model_pos..];
    let end = tail.find('>')?;
    extract_xml_attr(&tail[..end], "unit")
}

fn extract_xml_attr<'a>(tag_body: &'a str, attr_name: &str) -> Option<&'a str> {
    let pat_dq = format!("{attr_name}=\"");
    if let Some(p) = tag_body.find(&pat_dq) {
        let rest = &tag_body[p + pat_dq.len()..];
        if let Some(end) = rest.find('"') {
            return Some(&rest[..end]);
        }
    }
    let pat_sq = format!("{attr_name}='");
    if let Some(p) = tag_body.find(&pat_sq) {
        let rest = &tag_body[p + pat_sq.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(&rest[..end]);
        }
    }
    None
}

fn parse_3mf_single_model_xml(
    xml: &str,
    unit_scale: f32,
    out_positions: &mut Vec<[f32; 3]>,
    out_indices: &mut Vec<u32>,
) -> Result<(), String> {
    let mut cursor = 0_usize;
    let mut mesh_base_vertex = u32::try_from(out_positions.len())
        .map_err(|_| "3MF 顶点数超出 32 位索引上限".to_string())?;
    let mut in_mesh = false;

    while let Some(rel_lt) = xml[cursor..].find('<') {
        let start = cursor + rel_lt;
        let Some(rel_gt) = xml[start..].find('>') else {
            break;
        };
        let end = start + rel_gt + 1;
        let tag = &xml[start + 1..start + rel_gt];
        cursor = end;

        let trimmed = tag.trim();
        if trimmed.starts_with("mesh") {
            in_mesh = true;
            mesh_base_vertex = u32::try_from(out_positions.len())
                .map_err(|_| "3MF 顶点数超出 32 位索引上限".to_string())?;
        } else if trimmed.starts_with("/mesh") {
            in_mesh = false;
        } else if in_mesh && trimmed.starts_with("vertex ") {
            let x = extract_xml_attr(trimmed, "x")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0);
            let y = extract_xml_attr(trimmed, "y")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0);
            let z = extract_xml_attr(trimmed, "z")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0);
            if x.is_finite() && y.is_finite() && z.is_finite() {
                out_positions.push([x * unit_scale, y * unit_scale, z * unit_scale]);
            }
        } else if in_mesh && trimmed.starts_with("triangle ") {
            if out_indices.len() / 3 >= MAX_EXT_TRIANGLES {
                return Err(format!(
                    "3MF 三角面数超出上限（> {MAX_EXT_TRIANGLES}），请先简化网格"
                ));
            }
            let v1 = extract_xml_attr(trimmed, "v1").and_then(|s| s.parse::<u32>().ok());
            let v2 = extract_xml_attr(trimmed, "v2").and_then(|s| s.parse::<u32>().ok());
            let v3 = extract_xml_attr(trimmed, "v3").and_then(|s| s.parse::<u32>().ok());
            if let (Some(a), Some(b), Some(c)) = (v1, v2, v3) {
                let ga = mesh_base_vertex.saturating_add(a);
                let gb = mesh_base_vertex.saturating_add(b);
                let gc = mesh_base_vertex.saturating_add(c);
                let limit = out_positions.len() as u32;
                if ga < limit && gb < limit && gc < limit {
                    out_indices.extend_from_slice(&[ga, gb, gc]);
                }
            }
        }
    }
    Ok(())
}

/// 解析二进制 `.glb` (glTF 2.0 Binary) 三角网格
pub fn parse_glb_bytes(bytes: &[u8]) -> Result<LoadedTriangleMesh, String> {
    if bytes.len() < 20 {
        return Err("GLB 文件过小或头部不完整".to_string());
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if magic != 0x4654_6C67 || version != 2 {
        return Err("不是有效的 glTF 2.0 GLB 二进制文件".to_string());
    }

    let mut offset = 12_usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_chunk: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let kind = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        offset += 8;
        let Some(payload) = bytes.get(offset..offset.saturating_add(len)) else {
            return Err("GLB Chunk 长度越界或文件被截断".to_string());
        };
        offset += len;
        if kind == 0x4E4F_534A && json_chunk.is_none() {
            json_chunk = Some(payload);
        } else if kind == 0x004E_4942 && bin_chunk.is_none() {
            bin_chunk = Some(payload);
        }
    }

    let json_bytes = json_chunk.ok_or_else(|| "GLB 缺少 JSON Chunk".to_string())?;
    let doc: Value =
        serde_json::from_slice(json_bytes).map_err(|e| format!("解析 GLB JSON 失败：{e}"))?;
    extract_gltf_document(&doc, bin_chunk, None, "GLB 2.0")
}

/// 解析 `.gltf` JSON 文件（支持 base64 内嵌缓冲与同目录相对 `.bin` 文件）
pub fn parse_gltf_bytes(
    bytes: &[u8],
    base_dir: Option<&Path>,
) -> Result<LoadedTriangleMesh, String> {
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("解析 .gltf JSON 失败：{e}"))?;
    extract_gltf_document(&doc, None, base_dir, "glTF 2.0")
}

fn extract_gltf_document(
    doc: &Value,
    glb_bin: Option<&[u8]>,
    base_dir: Option<&Path>,
    note_prefix: &str,
) -> Result<LoadedTriangleMesh, String> {
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    let empty_arr = Vec::new();
    let buf_defs = doc
        .get("buffers")
        .and_then(Value::as_array)
        .unwrap_or(&empty_arr);
    for (idx, bdef) in buf_defs.iter().enumerate() {
        if idx == 0
            && bdef.get("uri").is_none()
            && let Some(bin) = glb_bin
        {
            buffers.push(bin.to_vec());
            continue;
        }
        if let Some(uri) = bdef.get("uri").and_then(Value::as_str) {
            if let Some(b64) = decode_data_uri(uri) {
                buffers.push(b64);
                continue;
            }
            if let Some(dir) = base_dir
                && !uri.contains("..")
                && !uri.starts_with('/')
                && !uri.starts_with('\\')
            {
                let bin_path = dir.join(uri);
                if let Ok(raw) = std::fs::read(&bin_path) {
                    buffers.push(raw);
                    continue;
                }
            }
        }
        buffers.push(Vec::new());
    }

    let accessors = doc
        .get("accessors")
        .and_then(Value::as_array)
        .ok_or_else(|| "glTF 缺少 accessors 定义".to_string())?;
    let buffer_views = doc
        .get("bufferViews")
        .and_then(Value::as_array)
        .ok_or_else(|| "glTF 缺少 bufferViews 定义".to_string())?;
    let meshes = doc
        .get("meshes")
        .and_then(Value::as_array)
        .ok_or_else(|| "glTF 缺少 meshes 定义".to_string())?;

    // 收集每个 mesh 的节点平移偏置（仅做简化平移叠加）
    let mut mesh_offsets: HashMap<usize, [f32; 3]> = HashMap::new();
    if let Some(nodes) = doc.get("nodes").and_then(Value::as_array) {
        for n in nodes {
            if let Some(mi) = n.get("mesh").and_then(Value::as_u64).map(|u| u as usize) {
                let mut tr = [0.0_f32; 3];
                if let Some(t) = n.get("translation").and_then(Value::as_array) {
                    for (k, v) in t.iter().take(3).enumerate() {
                        tr[k] = v.as_f64().unwrap_or(0.0) as f32;
                    }
                } else if let Some(m) = n.get("matrix").and_then(Value::as_array)
                    && m.len() == 16
                {
                    tr[0] = m[12].as_f64().unwrap_or(0.0) as f32;
                    tr[1] = m[13].as_f64().unwrap_or(0.0) as f32;
                    tr[2] = m[14].as_f64().unwrap_or(0.0) as f32;
                }
                mesh_offsets.entry(mi).or_insert(tr);
            }
        }
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (mi, mesh) in meshes.iter().enumerate() {
        let Some(prims) = mesh.get("primitives").and_then(Value::as_array) else {
            continue;
        };
        let offset_tr = mesh_offsets.get(&mi).copied().unwrap_or([0.0, 0.0, 0.0]);
        for prim in prims {
            let mode = prim.get("mode").and_then(Value::as_u64).unwrap_or(4);
            if mode != 4 {
                continue; // 仅解析 TRIANGLES
            }
            let Some(pos_acc_idx) = prim
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .and_then(Value::as_u64)
                .map(|u| u as usize)
            else {
                continue;
            };
            let prim_pts = read_gltf_vec3_f32(pos_acc_idx, accessors, buffer_views, &buffers)?;
            let base_v = u32::try_from(positions.len())
                .map_err(|_| "glTF 顶点数超出 32 位索引上限".to_string())?;
            for p in &prim_pts {
                positions.push([
                    p[0] + offset_tr[0],
                    p[1] + offset_tr[1],
                    p[2] + offset_tr[2],
                ]);
            }

            let raw_idx = if let Some(idx_acc) = prim
                .get("indices")
                .and_then(Value::as_u64)
                .map(|u| u as usize)
            {
                read_gltf_indices(idx_acc, accessors, buffer_views, &buffers)?
            } else {
                (0..prim_pts.len() as u32).collect()
            };
            if (indices.len() + raw_idx.len()) / 3 > MAX_EXT_TRIANGLES {
                return Err(format!(
                    "glTF 三角面数超出上限（> {MAX_EXT_TRIANGLES}），请先简化网格"
                ));
            }
            let limit = positions.len() as u32;
            for &[t0, t1, t2] in raw_idx.as_chunks::<3>().0 {
                let a = base_v.saturating_add(t0);
                let b = base_v.saturating_add(t1);
                let c = base_v.saturating_add(t2);
                if a < limit && b < limit && c < limit {
                    indices.extend_from_slice(&[a, b, c]);
                }
            }
        }
    }

    if indices.len() < 3 {
        return Err(format!("{note_prefix} 中未找到有效三角网格（TRIANGLES）"));
    }
    Ok(LoadedTriangleMesh {
        positions,
        indices,
        format_note: format!("{note_prefix} (默认缩放可按需调 1000×)"),
    })
}

fn resolve_accessor_slice<'a>(
    acc_idx: usize,
    accessors: &[Value],
    buffer_views: &[Value],
    buffers: &'a [Vec<u8>],
) -> Result<(u64, usize, &'a [u8], usize), String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("glTF accessor 越界: {acc_idx}"))?;
    let bv_idx =
        acc.get("bufferView")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("glTF accessor #{acc_idx} 缺少 bufferView"))? as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| format!("glTF bufferView 越界: {bv_idx}"))?;
    let buf_idx = bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) as usize;
    let buf = buffers
        .get(buf_idx)
        .ok_or_else(|| format!("glTF buffer 越界: {buf_idx}"))?;
    let bv_offset = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let acc_offset = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let start = bv_offset.saturating_add(acc_offset);
    let count = acc.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
    let comp_type = acc
        .get("componentType")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let stride = bv.get("byteStride").and_then(Value::as_u64).unwrap_or(0) as usize;
    let slice = buf
        .get(start..)
        .ok_or_else(|| "glTF buffer offset 越界".to_string())?;
    Ok((comp_type, count, slice, stride))
}

fn read_gltf_vec3_f32(
    acc_idx: usize,
    accessors: &[Value],
    buffer_views: &[Value],
    buffers: &[Vec<u8>],
) -> Result<Vec<[f32; 3]>, String> {
    let (comp_type, count, slice, stride) =
        resolve_accessor_slice(acc_idx, accessors, buffer_views, buffers)?;
    if comp_type != 5126 {
        return Err(format!(
            "glTF POSITION 暂仅支持 FLOAT(5126)，收到 {comp_type}"
        ));
    }
    let step = if stride >= 12 { stride } else { 12 };
    let mut pts = Vec::with_capacity(count);
    for i in 0..count {
        let base = i.saturating_mul(step);
        let Some(rec) = slice.get(base..base + 12) else {
            break;
        };
        let x = f32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
        let y = f32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]);
        let z = f32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]);
        if x.is_finite() && y.is_finite() && z.is_finite() {
            pts.push([x, y, z]);
        } else {
            pts.push([0.0, 0.0, 0.0]);
        }
    }
    Ok(pts)
}

fn read_gltf_indices(
    acc_idx: usize,
    accessors: &[Value],
    buffer_views: &[Value],
    buffers: &[Vec<u8>],
) -> Result<Vec<u32>, String> {
    let (comp_type, count, slice, stride) =
        resolve_accessor_slice(acc_idx, accessors, buffer_views, buffers)?;
    let mut out = Vec::with_capacity(count);
    match comp_type {
        5121 => {
            let step = stride.max(1);
            for i in 0..count {
                if let Some(&v) = slice.get(i * step) {
                    out.push(u32::from(v));
                }
            }
        }
        5123 => {
            let step = stride.max(2);
            for i in 0..count {
                let base = i * step;
                if let Some(rec) = slice.get(base..base + 2) {
                    out.push(u32::from(u16::from_le_bytes([rec[0], rec[1]])));
                }
            }
        }
        5125 => {
            let step = stride.max(4);
            for i in 0..count {
                let base = i * step;
                if let Some(rec) = slice.get(base..base + 4) {
                    out.push(u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]));
                }
            }
        }
        other => {
            return Err(format!("不支持的 glTF indices 数据类型 {other}"));
        }
    }
    Ok(out)
}

fn decode_data_uri(uri: &str) -> Option<Vec<u8>> {
    let rest = uri.strip_prefix("data:")?;
    let (_, payload) = rest.split_once(";base64,")?;
    decode_base64_str(payload)
}

fn decode_base64_str(input: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            vals.push(0xFF);
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity((vals.len() / 4) * 3);
    for &[a, b, c, d] in vals.as_chunks::<4>().0 {
        if a == 0xFF || b == 0xFF {
            return None;
        }
        out.push((a << 2) | (b >> 4));
        if c != 0xFF {
            out.push((b << 4) | (c >> 2));
            if d != 0xFF {
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn parses_valid_3mf_zip_archive_with_meter_unit_scaling() -> Result<(), String> {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="meter">
  <resources>
    <object id="1" type="model">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0" />
          <vertex x="1" y="0" z="0" />
          <vertex x="0" y="2" z="0" />
        </vertices>
        <triangles>
          <triangle v1="0" v2="1" v3="2" />
        </triangles>
      </mesh>
    </object>
  </resources>
</model>"#;
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut zw = ZipArchive::new(std::io::Cursor::new(Vec::<u8>::new())).err();
            let _ = zw.take();
            let mut writer = zip::ZipWriter::new(&mut cursor);
            writer
                .start_file("3D/3dmodel.model", SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            writer
                .write_all(xml.as_bytes())
                .map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        let mesh = parse_3mf_bytes(cursor.get_ref())?;
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert!((mesh.positions[1][0] - 1000.0).abs() < 1e-3);
        assert!((mesh.positions[2][1] - 2000.0).abs() < 1e-3);
        Ok(())
    }

    #[test]
    fn parses_valid_glb_binary_triangle() -> Result<(), String> {
        let mut bin = Vec::new();
        for f in [0.0_f32, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 100.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        for i in [0_u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let json_str = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": 36 },
                { "buffer": 0, "byteOffset": 36, "byteLength": 6 }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }]
        })
        .to_string();
        let mut json_bytes = json_str.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67_u32.to_le_bytes());
        glb.extend_from_slice(&2_u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942_u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let mesh = parse_glb_bytes(&glb)?;
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert!((mesh.positions[1][0] - 100.0).abs() < 1e-3);
        Ok(())
    }
}
