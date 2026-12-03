//! SolidCraft `.sc` 工程包原生解析器（直接解码 `SCBREP05` 实体缓存与装配实例矩阵）
//!
//! 严格遵循零 `unsafe`、`unwrap`、`expect`、`panic!` 架构规范。

use super::tess::{estimate_record_bounds, measure_body_physical_props, record_to_cad_mesh};
use super::{Body, ensure_solidcore_session};
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, PhysicalProps};
use pv_standards::{AUSTENITIC_STAINLESS_DENSITY_KG_M3, CARBON_STEEL_DENSITY_KG_M3};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

/// 单个解析完成的 SolidCraft `.sc` 实体零件（已带组件世界变换与材质外观）
#[derive(Debug, Clone)]
pub struct SolidcraftPart {
    /// 零件或组件实例显示名称
    pub name: String,
    /// 材料牌号或材料类名
    pub material: String,
    /// 密度（kg/m³）
    pub density_kg_m3: f64,
    /// 表面 RGB 颜色
    pub color_rgb: [u8; 3],
    /// 不透明度（0..=255）
    pub alpha: u8,
    /// 是否为主壳体/主封头（供视口 X-Ray 透视查看内部构件）
    pub is_shell: bool,
    /// 精确离散后的三维三角网格与特征轮廓硬边
    pub mesh: CadMesh,
    /// 精确 B-Rep 积分得到的物理属性（重量/体积/表面积/质心）
    pub props: PhysicalProps,
}

/// SolidCraft `.sc` 工程包完整解析结果
#[derive(Debug, Clone)]
pub struct SolidcraftImport {
    /// 文档标题
    pub title: String,
    /// 原文件声明长度单位（如 `mm`）
    pub units: String,
    /// 已展开实例化变换的全部三维零件列表
    pub parts: Vec<SolidcraftPart>,
    /// 非致命解码/降级提示
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize, Default)]
struct ScContainerMeta {
    #[serde(default)]
    format: String,
}

#[derive(Debug, Deserialize, Default)]
struct ScDocumentJson {
    #[serde(default)]
    format: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    units: String,
    #[serde(default)]
    appearances: ScAppearances,
    #[serde(default)]
    materials: HashMap<String, String>,
    #[serde(default)]
    user_materials: Vec<ScUserMaterial>,
    #[serde(default)]
    occurrences: Vec<ScOccurrence>,
}

#[derive(Debug, Deserialize, Default)]
struct ScAppearances {
    #[serde(default)]
    bodies: HashMap<String, ScBodyAppearance>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ScBodyAppearance {
    #[serde(default)]
    color: Option<[f64; 3]>,
    #[serde(default)]
    opacity: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
struct ScUserMaterial {
    #[serde(default)]
    name: String,
    #[serde(default)]
    density: Option<f64>,
    #[serde(default)]
    appearance: Option<ScBodyAppearance>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ScOccurrence {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    component: u64,
    #[serde(default)]
    parent: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    transform: Option<[[f64; 4]; 4]>,
}

#[derive(Debug, Deserialize, Default)]
struct ScModelCache {
    #[serde(default)]
    bodies: Vec<Vec<usize>>,
    #[serde(default)]
    slices: Vec<[usize; 2]>,
    #[serde(default)]
    model: ScModelSection,
}

#[derive(Debug, Deserialize, Default)]
struct ScModelSection {
    #[serde(default)]
    model_bodies: Vec<ScModelBodyInfo>,
    #[serde(default)]
    states: Vec<ScModelState>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct ScModelBodyInfo {
    #[serde(default)]
    body: usize,
    #[serde(default)]
    component: u64,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize, Default)]
struct ScModelState {
    #[serde(default)]
    bodies: Vec<[usize; 2]>,
}

#[derive(Debug, Clone)]
struct CachedSlotGeometry {
    mesh: CadMesh,
    props_unit_density: PhysicalProps,
    fallback_warn: Option<String>,
}

/// 从磁盘路径加载 SolidCraft `.sc` 工程包并解码全部 `SCBREP05` 实体
pub fn load_solidcraft_sc(path: &Path, precision: u8) -> Result<SolidcraftImport, String> {
    if !path.exists() {
        return Err(format!("未找到 .sc 文件: {}", path.display()));
    }
    let file = File::open(path).map_err(|e| format!("打开 .sc 文件失败: {e}"))?;
    let reader = BufReader::new(file);
    let default_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SolidCraft_Model");
    parse_solidcraft_sc_archive(reader, default_title, precision)
}

/// 从内存字节切片加载 SolidCraft `.sc` 工程包
pub fn parse_solidcraft_sc_bytes(
    bytes: &[u8],
    default_title: &str,
    precision: u8,
) -> Result<SolidcraftImport, String> {
    parse_solidcraft_sc_archive(Cursor::new(bytes), default_title, precision)
}

fn parse_solidcraft_sc_archive<R: Read + Seek>(
    reader: R,
    default_title: &str,
    precision: u8,
) -> Result<SolidcraftImport, String> {
    let mut zip =
        ZipArchive::new(reader).map_err(|e| format!("无法作为 ZIP 归档读取 .sc 文件: {e}"))?;
    validate_sc_archive(&mut zip)?;

    let mut budget = ScZipBudget::default();
    let container_format = read_zip_string(&mut zip, &mut budget, "container.json", 1024 * 1024)
        .ok()
        .and_then(|s| serde_json::from_str::<ScContainerMeta>(&s).ok())
        .map(|c| c.format)
        .unwrap_or_default();

    let doc_raw = read_zip_string(&mut zip, &mut budget, "document.json", 32 * 1024 * 1024)
        .map_err(|e| format!(".sc 工程包缺少 document.json: {e}"))?;
    let doc_json: ScDocumentJson =
        serde_json::from_str(&doc_raw).map_err(|e| format!("解析 .sc document.json 失败: {e}"))?;

    let is_solidcraft_fmt = container_format.starts_with("solidcraft-container")
        || doc_json.format.starts_with("solidcraft/");
    if !is_solidcraft_fmt {
        return Err("归档缺少 SolidCraft 格式标记（container.json / format=solidcraft/*）".into());
    }

    let model_raw = read_zip_string(&mut zip, &mut budget, "cache/model.json", 32 * 1024 * 1024)
        .map_err(|e| format!(".sc 工程包缺少几何缓存 cache/model.json: {e}"))?;
    let model_cache: ScModelCache = serde_json::from_str(&model_raw)
        .map_err(|e| format!("解析 .sc cache/model.json 失败: {e}"))?;

    let bodies_bin = read_zip_bytes(&mut zip, &mut budget, "cache/bodies.bin", 64 * 1024 * 1024)
        .map_err(|e| format!(".sc 工程包缺少 B-Rep 二进制缓存 cache/bodies.bin: {e}"))?;

    ensure_solidcore_session();

    let unit_scale = unit_scale_to_mm(&doc_json.units);
    let title = if doc_json.name.trim().is_empty() {
        default_title.to_string()
    } else {
        doc_json.name.trim().to_string()
    };
    let units = if doc_json.units.trim().is_empty() {
        "mm".to_string()
    } else {
        doc_json.units.trim().to_string()
    };

    let active_bodies = collect_final_active_bodies(&model_cache);
    if active_bodies.is_empty() {
        return Err(".sc 模型缓存中没有可显示的最终 B-Rep 实体".into());
    }

    let mut comp_body_counts: HashMap<u64, usize> = HashMap::new();
    for info in &active_bodies {
        if info.component != 0 {
            *comp_body_counts.entry(info.component).or_insert(0) += 1;
        }
    }

    let mut occ_by_id: HashMap<u64, &ScOccurrence> = HashMap::new();
    let mut occs_by_comp: HashMap<u64, Vec<&ScOccurrence>> = HashMap::new();
    for occ in &doc_json.occurrences {
        occ_by_id.insert(occ.id, occ);
        occs_by_comp.entry(occ.component).or_default().push(occ);
    }

    let mut user_mat_map: HashMap<String, &ScUserMaterial> = HashMap::new();
    for um in &doc_json.user_materials {
        user_mat_map.insert(um.name.trim().to_string(), um);
    }

    let mut warnings: Vec<String> = Vec::new();
    let mut slot_cache: HashMap<usize, CachedSlotGeometry> = HashMap::new();
    let mut parts: Vec<SolidcraftPart> = Vec::with_capacity(active_bodies.len());

    for info in &active_bodies {
        let cached = if let Some(hit) = slot_cache.get(&info.body) {
            hit.clone()
        } else {
            let built = build_cached_slot_geometry(
                info.body,
                &model_cache,
                &bodies_bin,
                precision,
                unit_scale,
            )?;
            if let Some(w) = &built.fallback_warn {
                warnings.push(format!("{}: {w}", info.name));
            }
            slot_cache.insert(info.body, built.clone());
            built
        };

        let mat_name = doc_json
            .materials
            .get(&info.name)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Steel")
            .to_string();
        let (density_kg_m3, mat_appearance) =
            resolve_material_density_and_app(&mat_name, &user_mat_map);

        if info.component == 0 {
            let (color_rgb, alpha) = resolve_part_color(
                &info.name,
                None,
                mat_appearance,
                &doc_json.appearances.bodies,
            );
            let props = scale_props_by_density(&cached.props_unit_density, density_kg_m3);
            let is_shell = infer_is_shell_part(&info.name);
            parts.push(SolidcraftPart {
                name: info.name.clone(),
                material: mat_name,
                density_kg_m3,
                color_rgb,
                alpha,
                is_shell,
                mesh: cached.mesh,
                props,
            });
        } else if let Some(occ_list) = occs_by_comp.get(&info.component) {
            let multi_body = comp_body_counts.get(&info.component).copied().unwrap_or(1) > 1;
            for occ in occ_list {
                let world_xf = compute_occurrence_world_matrix(occ, &occ_by_id, unit_scale);
                let mut xformed_mesh = CadMesh::default();
                xformed_mesh.append_transformed(&cached.mesh, world_xf);
                let mut props = scale_props_by_density(&cached.props_unit_density, density_kg_m3);
                let cg_v = Vec3::new(
                    props.cg_world_mm[0] as f32,
                    props.cg_world_mm[1] as f32,
                    props.cg_world_mm[2] as f32,
                );
                let cg_world = world_xf.transform_point3(cg_v);
                props.cg_world_mm = [
                    f64::from(cg_world.x),
                    f64::from(cg_world.y),
                    f64::from(cg_world.z),
                ];
                let disp_name = if multi_body {
                    format!("{} - {}", occ.name, info.name)
                } else if occ.name.trim().is_empty() {
                    info.name.clone()
                } else {
                    occ.name.clone()
                };
                let (color_rgb, alpha) = resolve_part_color(
                    &info.name,
                    Some(&occ.name),
                    mat_appearance,
                    &doc_json.appearances.bodies,
                );
                parts.push(SolidcraftPart {
                    name: disp_name,
                    material: mat_name.clone(),
                    density_kg_m3,
                    color_rgb,
                    alpha,
                    is_shell: false,
                    mesh: xformed_mesh,
                    props,
                });
            }
        } else {
            let (color_rgb, alpha) = resolve_part_color(
                &info.name,
                None,
                mat_appearance,
                &doc_json.appearances.bodies,
            );
            let props = scale_props_by_density(&cached.props_unit_density, density_kg_m3);
            parts.push(SolidcraftPart {
                name: info.name.clone(),
                material: mat_name,
                density_kg_m3,
                color_rgb,
                alpha,
                is_shell: infer_is_shell_part(&info.name),
                mesh: cached.mesh,
                props,
            });
        }
    }

    Ok(SolidcraftImport {
        title,
        units,
        parts,
        warnings,
    })
}

const SC_MAX_ENTRIES: usize = 512;
const SC_MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
const SC_MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const SC_MAX_COMPRESSION_RATIO: u64 = 100;
const SC_RATIO_CHECK_MIN_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
struct ScZipBudget {
    total_read: u64,
}

fn validate_sc_archive<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Result<(), String> {
    if zip.len() > SC_MAX_ENTRIES {
        return Err(format!(
            ".sc ZIP 条目数超限：{} > {SC_MAX_ENTRIES}",
            zip.len()
        ));
    }
    for i in 0..zip.len() {
        let entry = zip
            .by_index(i)
            .map_err(|e| format!("读取 .sc ZIP 条目 #{i} 失败: {e}"))?;
        let name = entry
            .name()
            .map_err(|e| format!(".sc ZIP 条目 #{i} 名称编码无效: {e}"))?;
        if name.is_empty()
            || name.contains('\0')
            || name.starts_with('/')
            || name.starts_with('\\')
            || name.split(['/', '\\']).any(|segment| segment == "..")
        {
            return Err(format!(".sc ZIP 条目路径非法：{name}"));
        }
        let bytes = name.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(format!(".sc ZIP 条目包含盘符前缀：{name}"));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| ((mode >> 12) & 0o17) == 0o12)
        {
            return Err(format!(".sc ZIP 包含符号链接：{name}"));
        }
    }
    Ok(())
}

fn read_zip_string<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    budget: &mut ScZipBudget,
    name: &str,
    cap: u64,
) -> Result<String, String> {
    String::from_utf8(read_zip_bytes(zip, budget, name, cap)?)
        .map_err(|e| format!("解码 {name} UTF-8 失败: {e}"))
}

fn read_zip_bytes<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    budget: &mut ScZipBudget,
    name: &str,
    cap: u64,
) -> Result<Vec<u8>, String> {
    let entry_cap = cap.min(SC_MAX_ENTRY_BYTES);
    let remaining = SC_MAX_TOTAL_BYTES.saturating_sub(budget.total_read);
    let allowed = entry_cap.min(remaining);
    let mut entry = zip
        .by_name(name)
        .map_err(|e| format!("读取 {name} 失败: {e}"))?;
    let declared = entry.size();
    let compressed = entry.compressed_size();
    if declared > allowed {
        return Err(format!(
            ".sc ZIP 条目 {name} 解压大小超限：{declared} > {allowed}"
        ));
    }
    if declared >= SC_RATIO_CHECK_MIN_BYTES
        && compressed > 0
        && declared / compressed > SC_MAX_COMPRESSION_RATIO
    {
        return Err(format!(".sc ZIP 条目 {name} 压缩比异常，疑似 ZIP 炸弹"));
    }
    let mut out = Vec::with_capacity(usize::try_from(declared.min(1024 * 1024)).unwrap_or(0));
    entry
        .by_ref()
        .take(allowed.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| format!("读取 {name} 内容失败: {e}"))?;
    let actual = out.len() as u64;
    if actual > allowed {
        return Err(format!(".sc ZIP 条目 {name} 实际解压超过安全预算"));
    }
    if actual >= SC_RATIO_CHECK_MIN_BYTES
        && compressed > 0
        && actual / compressed > SC_MAX_COMPRESSION_RATIO
    {
        return Err(format!(".sc ZIP 条目 {name} 实际压缩比异常，疑似 ZIP 炸弹"));
    }
    budget.total_read = budget.total_read.saturating_add(actual);
    Ok(out)
}

fn unit_scale_to_mm(units: &str) -> f64 {
    match units.trim().to_ascii_lowercase().as_str() {
        "" | "mm" | "millimeter" | "millimeters" => 1.0,
        "cm" | "centimeter" | "centimeters" => 10.0,
        "m" | "meter" | "meters" => 1000.0,
        "in" | "inch" | "inches" => 25.4,
        "ft" | "foot" | "feet" => 304.8,
        _ => 1.0,
    }
}

fn collect_final_active_bodies(model_cache: &ScModelCache) -> Vec<ScModelBodyInfo> {
    let mb = &model_cache.model.model_bodies;
    if let Some(last_state) = model_cache.model.states.last()
        && !last_state.bodies.is_empty()
    {
        let mut out = Vec::new();
        for &[start, count] in &last_state.bodies {
            let end = start.saturating_add(count).min(mb.len());
            if start < end {
                out.extend(mb[start..end].iter().cloned());
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    // 兜底：若缺失最终 state，按 (component, name) 保留最后一个修订版本
    let mut seen: HashSet<(u64, String)> = HashSet::new();
    let mut rev_out = Vec::new();
    for info in mb.iter().rev() {
        if seen.insert((info.component, info.name.clone())) {
            rev_out.push(info.clone());
        }
    }
    rev_out.reverse();
    rev_out
}

fn build_cached_slot_geometry(
    body_slot: usize,
    model_cache: &ScModelCache,
    bodies_bin: &[u8],
    precision: u8,
    unit_scale: f64,
) -> Result<CachedSlotGeometry, String> {
    let slice_ids = model_cache
        .bodies
        .get(body_slot)
        .ok_or_else(|| format!("body_slot={body_slot} 超出 cache.bodies 范围"))?;

    let mut merged_mesh = CadMesh::default();
    let mut props = PhysicalProps::default();
    let mut weighted_cg = [0.0_f64; 3];
    let mut fallback_notes: Vec<String> = Vec::new();

    for &slice_idx in slice_ids {
        let &[offset, len] = model_cache
            .slices
            .get(slice_idx)
            .ok_or_else(|| format!("slice_idx={slice_idx} 超出 cache.slices 范围"))?;
        let end = offset
            .checked_add(len)
            .ok_or_else(|| format!("slice_idx={slice_idx} 长度溢出"))?;
        let raw_slice = bodies_bin
            .get(offset..end)
            .ok_or_else(|| format!("slice_idx={slice_idx} [{offset}..{end}] 越界"))?;

        let saved = solidcore_record::native::decode(raw_slice)
            .map_err(|e| format!("SCBREP05 解码失败 (slice={slice_idx}): {e}"))?;

        let mut slot_props_kg1 = PhysicalProps::default();
        let (mesh_part, slot_warn) = match Body::from_record(&saved.solid, true) {
            Ok((body, _order)) => {
                let bounds = body
                    .bounds()
                    .unwrap_or_else(|_| estimate_record_bounds(&saved.solid));
                slot_props_kg1 = measure_body_physical_props(&body, 1.0, PhysicalProps::default());
                let m = record_to_cad_mesh(&saved.solid, bounds, precision)?;
                (m, None)
            }
            Err(err) => {
                let bounds = estimate_record_bounds(&saved.solid);
                let m = record_to_cad_mesh(&saved.solid, bounds, precision)?;
                let aabb = m.compute_aabb();
                let dx = f64::from((aabb.max[0] - aabb.min[0]).max(0.0));
                let dy = f64::from((aabb.max[1] - aabb.min[1]).max(0.0));
                let dz = f64::from((aabb.max[2] - aabb.min[2]).max(0.0));
                let est_vol = dx * dy * dz * 1e-9 * 0.25;
                slot_props_kg1.solid_volume_m3 = est_vol;
                slot_props_kg1.weight_kg = est_vol;
                let c = aabb.center();
                slot_props_kg1.cg_world_mm = [f64::from(c.x), f64::from(c.y), f64::from(c.z)];
                slot_props_kg1.cg_offset_mm = f64::from(c.z);
                (m, Some(format!("B-Rep 实体校验回退估算物理属性 ({err})")))
            }
        };

        if let Some(w) = slot_warn {
            fallback_notes.push(w);
        }

        let final_mesh = if (unit_scale - 1.0).abs() > 1e-6 {
            mesh_part.scaled_translated(unit_scale as f32, [0.0; 3])
        } else {
            mesh_part
        };
        merged_mesh.append_transformed(&final_mesh, Mat4::IDENTITY);

        let scale_vol = unit_scale.powi(3);
        let scale_area = unit_scale.powi(2);
        let w = slot_props_kg1.weight_kg * scale_vol;
        props.weight_kg += w;
        props.solid_volume_m3 += slot_props_kg1.solid_volume_m3 * scale_vol;
        props.outer_area_m2 += slot_props_kg1.outer_area_m2 * scale_area;
        props.inner_area_m2 += slot_props_kg1.inner_area_m2 * scale_area;
        weighted_cg[0] += slot_props_kg1.cg_world_mm[0] * unit_scale * w;
        weighted_cg[1] += slot_props_kg1.cg_world_mm[1] * unit_scale * w;
        weighted_cg[2] += slot_props_kg1.cg_world_mm[2] * unit_scale * w;
    }

    if props.weight_kg > 1e-9 {
        props.cg_world_mm = [
            weighted_cg[0] / props.weight_kg,
            weighted_cg[1] / props.weight_kg,
            weighted_cg[2] / props.weight_kg,
        ];
        props.cg_offset_mm = props.cg_world_mm[2];
    }

    Ok(CachedSlotGeometry {
        mesh: merged_mesh,
        props_unit_density: props,
        fallback_warn: (!fallback_notes.is_empty()).then(|| fallback_notes.join("; ")),
    })
}

fn compute_occurrence_world_matrix(
    occ: &ScOccurrence,
    occ_by_id: &HashMap<u64, &ScOccurrence>,
    unit_scale: f64,
) -> Mat4 {
    let mut chain = Vec::new();
    let mut cur = Some(occ);
    let mut depth = 0usize;
    while let Some(node) = cur
        && depth < 32
    {
        chain.push(occurrence_local_matrix(node, unit_scale));
        cur = if node.parent == 0 {
            None
        } else {
            occ_by_id.get(&node.parent).copied()
        };
        depth += 1;
    }
    let mut world = Mat4::IDENTITY;
    for m in chain.into_iter().rev() {
        world *= m;
    }
    world
}

fn occurrence_local_matrix(occ: &ScOccurrence, unit_scale: f64) -> Mat4 {
    let Some(m) = occ.transform else {
        return Mat4::IDENTITY;
    };
    let cols = [
        [
            m[0][0] as f32,
            m[0][1] as f32,
            m[0][2] as f32,
            m[0][3] as f32,
        ],
        [
            m[1][0] as f32,
            m[1][1] as f32,
            m[1][2] as f32,
            m[1][3] as f32,
        ],
        [
            m[2][0] as f32,
            m[2][1] as f32,
            m[2][2] as f32,
            m[2][3] as f32,
        ],
        [
            (m[3][0] * unit_scale) as f32,
            (m[3][1] * unit_scale) as f32,
            (m[3][2] * unit_scale) as f32,
            m[3][3] as f32,
        ],
    ];
    Mat4::from_cols_array_2d(&cols)
}

fn resolve_material_density_and_app<'a>(
    mat_name: &str,
    user_mats: &HashMap<String, &'a ScUserMaterial>,
) -> (f64, Option<&'a ScBodyAppearance>) {
    if let Some(um) = user_mats.get(mat_name) {
        let density = um
            .density
            .filter(|d| d.is_finite() && *d > 0.0)
            .map(|d| if d < 50.0 { d * 1000.0 } else { d })
            .unwrap_or_else(|| default_density_for_material_name(mat_name));
        return (density, um.appearance.as_ref());
    }
    (default_density_for_material_name(mat_name), None)
}

fn default_density_for_material_name(name: &str) -> f64 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("ptfe") || lower.contains("gasket") {
        2200.0
    } else if lower.contains("304")
        || lower.contains("316")
        || lower.contains("321")
        || lower.contains("2205")
        || lower.contains("s3")
        || lower.contains("stainless")
    {
        AUSTENITIC_STAINLESS_DENSITY_KG_M3
    } else if lower.contains("al") || lower.contains("铝") {
        2700.0
    } else if lower.contains("cu") || lower.contains("铜") {
        8900.0
    } else {
        CARBON_STEEL_DENSITY_KG_M3
    }
}

fn scale_props_by_density(unit_props: &PhysicalProps, density_kg_m3: f64) -> PhysicalProps {
    let mut out = *unit_props;
    out.weight_kg = unit_props.solid_volume_m3 * density_kg_m3;
    out
}

fn resolve_part_color(
    body_name: &str,
    occ_name: Option<&str>,
    mat_app: Option<&ScBodyAppearance>,
    body_apps: &HashMap<String, ScBodyAppearance>,
) -> ([u8; 3], u8) {
    let found = body_apps
        .get(body_name)
        .or_else(|| occ_name.and_then(|n| body_apps.get(n)))
        .or_else(|| {
            occ_name
                .and_then(|n| n.split(':').next())
                .and_then(|base| body_apps.get(base))
        })
        .or(mat_app);

    if let Some(app) = found {
        let rgb = app.color.map_or([182, 194, 206], |c| {
            [
                c[0].clamp(0.0, 255.0).round() as u8,
                c[1].clamp(0.0, 255.0).round() as u8,
                c[2].clamp(0.0, 255.0).round() as u8,
            ]
        });
        let alpha = app
            .opacity
            .filter(|a| a.is_finite())
            .map_or(255, |a| (a.clamp(0.05, 1.0) * 255.0).round() as u8);
        return (rgb, alpha);
    }
    ([182, 194, 206], 255)
}

fn infer_is_shell_part(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let looks_shell = name.contains("筒体")
        || name.contains("封头")
        || name.contains("壳体")
        || lower.contains("shell")
        || lower.contains("head");
    let is_internal = name.contains("内") || lower.contains("inner") || lower.contains("internal");
    looks_shell && !is_internal
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcore_ops::make_cylinder;
    use solidcore_record::brep::envelope::{Metadata, VERSION as ENV_VER};
    use solidcore_record::native::{Runtime, Saved, encode};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn synthetic_sc_archive_decodes_instances_units_and_rejects_bad_archive() -> Result<(), String>
    {
        ensure_solidcore_session();
        let cyl = make_cylinder([0.0, 0.0, 0.0], 0.1, 1.0)
            .map_err(|e| format!("create test cylinder failed: {e}"))?;
        let (record, _order) = cyl
            .to_record()
            .map_err(|e| format!("to_record failed: {e}"))?;
        let saved = Saved {
            solid: record,
            metadata: Metadata {
                version: ENV_VER,
                color: None,
                paint: None,
                boundaries: None,
                face_sources: None,
                history: None,
                preserve_boundaries: false,
            },
            runtime: Runtime {
                size: 1.0,
                coarse_missing: None,
            },
        };
        let slice_bytes = encode(&saved).map_err(|e| format!("encode SCBREP05 failed: {e}"))?;
        let slice_len = slice_bytes.len();

        let container_json = r#"{"format":"solidcraft-container/1"}"#;
        let doc_json = serde_json::json!({
            "format": "solidcraft/69",
            "name": "测试SC模型",
            "units": "m",
            "appearances": {
                "bodies": {
                    "主筒体": {"color": [120, 160, 200], "opacity": 0.9},
                    "法兰_Body": {"color": [80, 140, 90], "opacity": 1.0}
                }
            },
            "materials": {
                "主筒体": "S30408",
                "法兰_Body": "Steel"
            },
            "user_materials": [
                {"name": "S30408", "density": 7.93}
            ],
            "occurrences": [
                {
                    "id": 10,
                    "component": 99,
                    "parent": 0,
                    "name": "法兰:1",
                    "transform": [[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[0.5,0.0,0.0,1.0]]
                },
                {
                    "id": 11,
                    "component": 99,
                    "parent": 0,
                    "name": "法兰:2",
                    "transform": [[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[-0.5,0.0,0.0,1.0]]
                }
            ]
        });
        let model_json = serde_json::json!({
            "format": "solidcraft-model-cache/10",
            "bodies": [[0], [0]],
            "slices": [[0, slice_len]],
            "model": {
                "model_bodies": [
                    {"body": 0, "component": 0, "name": "主筒体"},
                    {"body": 1, "component": 99, "name": "法兰_Body"}
                ],
                "states": [
                    {"bodies": [[0, 2]]}
                ]
            }
        });

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("container.json", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(container_json.as_bytes())
                .map_err(|e| e.to_string())?;
            zip.start_file("document.json", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(doc_json.to_string().as_bytes())
                .map_err(|e| e.to_string())?;
            zip.start_file("cache/model.json", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(model_json.to_string().as_bytes())
                .map_err(|e| e.to_string())?;
            zip.start_file("cache/bodies.bin", opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(&slice_bytes).map_err(|e| e.to_string())?;
            zip.finish().map_err(|e| e.to_string())?;
        }

        let imported = parse_solidcraft_sc_bytes(&cursor.into_inner(), "fallback", 3)?;
        assert_eq!(imported.title, "测试SC模型");
        assert_eq!(imported.parts.len(), 3);
        let shell = &imported.parts[0];
        assert!(shell.is_shell);
        assert_eq!(shell.color_rgb, [120, 160, 200]);
        assert!((shell.density_kg_m3 - 7930.0).abs() < 1e-6);
        // 单位 m -> mm：直径 0.2m -> 200mm
        let ab0 = shell.mesh.compute_aabb();
        assert!((ab0.max[0] - 100.0).abs() < 5.0);

        let f1 = &imported.parts[1];
        let f2 = &imported.parts[2];
        assert_eq!(f1.name, "法兰:1");
        assert_eq!(f2.name, "法兰:2");
        assert!((f1.props.cg_world_mm[0] - 500.0).abs() < 2.0);
        assert!((f2.props.cg_world_mm[0] + 500.0).abs() < 2.0);

        // 非法的空 ZIP 与 Zip Slip 条目均应明确报错
        assert!(parse_solidcraft_sc_bytes(b"not_a_zip", "bad", 3).is_err());
        let mut malicious = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut malicious);
            zip.start_file("../escape.json", SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            zip.write_all(b"{} ").map_err(|e| e.to_string())?;
            zip.finish().map_err(|e| e.to_string())?;
        }
        let mut archive =
            ZipArchive::new(Cursor::new(malicious.into_inner())).map_err(|e| e.to_string())?;
        assert!(validate_sc_archive(&mut archive).is_err());
        Ok(())
    }

    #[test]
    fn desktop_real_sc_file_decodes_all_bodies_and_instances_cleanly() -> Result<(), String> {
        let p = Path::new("/Users/apple/Desktop/V623(a~d)14_含尘煤气水分配器.sc");
        if !p.exists() {
            return Ok(());
        }
        let imported = load_solidcraft_sc(p, 3)?;
        assert!(
            imported.parts.len() >= 50,
            "实盘 .sc 展开实例后零件数应 ≥ 50，实际为 {}",
            imported.parts.len()
        );
        let wn300: Vec<&SolidcraftPart> = imported
            .parts
            .iter()
            .filter(|pt| pt.name.starts_with("WN300_CL150_RF"))
            .collect();
        assert_eq!(wn300.len(), 4, "WN300_CL150_RF 应有 4 个实例化副本");
        for i in 0..wn300.len() {
            for j in (i + 1)..wn300.len() {
                let d2 = (0..3)
                    .map(|k| {
                        let d = wn300[i].props.cg_world_mm[k] - wn300[j].props.cg_world_mm[k];
                        d * d
                    })
                    .sum::<f64>();
                assert!(d2 > 100.0, "WN300 实例质心重合: i={i} j={j}");
            }
        }
        let vb_cnt = imported
            .parts
            .iter()
            .filter(|pt| pt.name.starts_with("VortexBreaker_305x6"))
            .count();
        assert_eq!(vb_cnt, 3, "VortexBreaker_305x6 应有 3 个实例化副本");

        let mut total_wt = 0.0_f64;
        for pt in &imported.parts {
            assert!(
                !pt.mesh.vertices.is_empty(),
                "零件 {} 网格顶点数为空",
                pt.name
            );
            assert!(!pt.mesh.indices.is_empty(), "零件 {} 索引数为空", pt.name);
            let ab = pt.mesh.compute_aabb();
            assert!(ab.is_valid(), "零件 {} AABB 无效", pt.name);
            total_wt += pt.props.weight_kg;
        }
        assert!(
            total_wt > 500.0,
            "V623 煤气水分配器计算总重应 > 500 kg，实际为 {total_wt:.1} kg"
        );
        Ok(())
    }
}
