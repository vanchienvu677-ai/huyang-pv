//! GHPV V2.1 节点树到 `PvDocument` 的核心导入转换器

#[cfg(test)]
pub(super) use super::import_attachments::convert_attachment_node;
#[cfg(test)]
pub(super) use super::import_components::convert_component_node;
use super::import_components::convert_component_node_full;
use super::*;
use pv_model::{AssemblyPoint, LiningSpec, MainComponentKind, NodeId, ProjectMeta, WorkMode};
/// 将反序列化后的 GHPV 节点树转译为标准 `PvDocument`
pub(super) fn convert_ghpv_to_pvdoc(
    root_json: GhpvDocumentRoot,
    default_title: &str,
) -> Result<PvDocument, StorageError> {
    let root_node = root_json
        .root
        .ok_or_else(|| StorageError::Ghpv(".ghpv 工程包缺少根节点 root".into()))?;

    let mut next_id: NodeId = 1;
    let mut alloc_id = || {
        let cur = next_id;
        next_id += 1;
        cur
    };

    // 提取设备位号
    let equipment_tag = if default_title.to_lowercase().ends_with(".ghpv") {
        default_title[..default_title.len() - 5].to_string()
    } else {
        default_title.to_string()
    };

    let app_ver = root_json
        .header
        .as_ref()
        .and_then(|h| h.app_version.as_deref())
        .unwrap_or("V2.1");
    let mut meta = ProjectMeta {
        equipment_tag: equipment_tag.clone(),
        equipment_name: equipment_tag.clone(),
        equipment_type: format!("导入工程模型 ({app_ver})"),
        ..Default::default()
    };

    // 解析高惠根节点 contrast 中的完整整机技术特性参数
    let has_explicit_design_p_a = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("DesignPressureA"))
        .and_then(|s| parse_first_f64_str(s))
        .is_some();
    if let Some(contrast) = &root_node.contrast {
        let get_nonempty = |k: &str| -> Option<String> {
            contrast
                .get(k)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let get_f64 = |k: &str| -> Option<f64> {
            get_nonempty(k).and_then(|s| parse_first_f64_str(&s))
        };
        if let Some(v) = get_nonempty("Title") {
            meta.equipment_name = v;
        }
        if let Some(v) = get_nonempty("EquipmentType") {
            meta.equipment_type = v;
        }
        if let Some(v) = get_nonempty("Client") {
            meta.client = v;
        }
        if let Some(v) = get_nonempty("CompanyName") {
            meta.company_name = v;
        }
        if let Some(v) = get_nonempty("DESIGN_CODE") {
            meta.design_code = v;
        }
        if let Some(v) = get_nonempty("DESIGNLIFE") {
            let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(years) = digits.parse::<u32>() && years > 0 {
                meta.design_life_years = years;
            }
        }
        if let Some(v) = get_f64("DesignPressureA") {
            meta.design_pressure_a_mpa = v;
        }
        if let Some(v) = get_f64("DesignPressureB") {
            meta.design_pressure_b_mpa = v;
        }
        if let Some(v) = get_f64("DesignTemperatureA") {
            meta.design_temp_a_c = v;
        }
        if let Some(v) = get_f64("DesignTemperatureB") {
            meta.design_temp_b_c = v;
        }
        if let Some(v) = get_f64("CORRALLOWA") {
            meta.corr_allow_a_mm = v;
        }
        if let Some(v) = get_f64("CORRALLOWB") {
            meta.corr_allow_b_mm = v;
        }
        if let Some(v) = get_f64("FLUIDDENSITYA") && v > 0.0 {
            meta.fluid_density_kg_m3 = v;
        }
        if let Some(v) = get_nonempty("FLUIDnameA") {
            meta.medium = v;
        }
        if let Some(v) = get_f64("JOINTEFFA") && (0.5..=1.0).contains(&v) {
            meta.weld_joint_efficiency = v;
        }
        for (k, v) in contrast {
            if k == "PV_LINING_JSON" {
                continue;
            }
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                meta.extra_params.insert(k.clone(), trimmed.to_string());
            }
        }
        bridge_ghpv_root_engineering_params(&mut meta, contrast);
    }

    // R4：往返保留 GHPV 原生元数据（itemno / appVersion / createdBy / created / modified）→ extra_params（键前缀 GHPV.），
    // 导出时优先读回，避免被文件名 / 固定版本号覆盖
    if let Some(itemno) = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("itemno"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        meta.extra_params
            .insert("GHPV.itemno".to_string(), itemno.to_string());
    }
    if let Some(header) = root_json.header.as_ref() {
        let mut keep = |key: &str, value: Option<&String>| {
            if let Some(v) = value.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                meta.extra_params.insert(key.to_string(), v.to_string());
            }
        };
        keep("GHPV.appVersion", header.app_version.as_ref());
        keep("GHPV.createdBy", header.created_by.as_ref());
        keep("GHPV.created", header.created.as_ref());
        keep("GHPV.modified", header.modified.as_ref());
    }

    let lining = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("PV_LINING_JSON"))
        .and_then(|s| serde_json::from_str::<LiningSpec>(s).ok())
        .unwrap_or_default();

    let mut assemblies = Vec::new();

    // 根节点下的直接子节点通常为装配点（如 `装配点1(X:0 Y:0 Z:0 卧)`）
    let children = root_node.children.unwrap_or_default();
    for ap_node in children {
        if ap_node.part_type == Some(1000) && ap_node.kind == Some(0) {
            let ap_name = ap_node.name.unwrap_or_else(|| "装配点1".to_string());
            let (orientation, custom_frame) = resolve_ghpv_assembly_frame(
                &ap_name,
                ap_node.ax3_dir.map(GhpvPoint3::to_array),
                ap_node.ax3_x_dir.map(GhpvPoint3::to_array),
            );
            let mut origin_mm = ap_node
                .ax3_loc
                .map(GhpvPoint3::to_array)
                .or_else(|| parse_ap_origin_from_name(&ap_name))
                .unwrap_or([0.0, 0.0, 0.0]);

            let mut main_chain = Vec::new();
            let mut raw_main_locs: Vec<Option<[f64; 3]>> = Vec::new();
            let sub_nodes = ap_node.children.unwrap_or_default();
            let total_subs = sub_nodes.len();

            for (idx, comp_chain_node) in sub_nodes.iter().enumerate() {
                // comp_chain_node (partType=1000, kind=1) 下挂主构件 (kind=2) 与附属件 (kind=3)
                let mut extracted_stds: Vec<(NodeId, String)> = Vec::new();
                let mut extracted_meta_extras: Vec<(String, String)> = Vec::new();
                if let Some(main_comp) = convert_component_node_full(
                    comp_chain_node,
                    idx,
                    total_subs,
                    &mut alloc_id,
                    &mut extracted_stds,
                    &mut extracted_meta_extras,
                ) {
                    // 保留高惠模型主构件与附属件自带的执行标准字段 → __std.{node_id}（构造期一一对应，避免 zip 错位）
                    for (nid, std_val) in extracted_stds {
                        meta.extra_params.insert(format!("__std.{nid}"), std_val);
                    }
                    // 将高惠非实体元数据附件（液位/保温层/液位标尺/焊缝线）归集为项目工程参数
                    for (ek, ev) in extracted_meta_extras {
                        if ek == "保温层厚度(mm)" {
                            let has_pos_insul = meta
                                .extra_params
                                .get("保温层厚度(mm)")
                                .and_then(|s| parse_first_f64_str(s))
                                .is_some_and(|v| v > 0.0);
                            if !has_pos_insul {
                                meta.extra_params.insert(ek, ev);
                            }
                        } else {
                            meta.extra_params.insert(ek, ev);
                        }
                    }
                    let raw_loc = comp_chain_node
                        .children
                        .as_deref()
                        .and_then(|kids| kids.iter().find(|n| n.kind == Some(2)))
                        .and_then(|m| m.ax3_loc)
                        .map(GhpvPoint3::to_array);
                    raw_main_locs.push(raw_loc);
                    main_chain.push(main_comp);
                }
            }

            // 高惠切线基准对齐：若首件为左/下封头（flipped=true）且与紧邻第二件共享同一 ax3_Loc，
            // 说明高惠原点定在封头切线（封头向 -axis_dir 凸出），将装配点起点沿 -axis_dir 回退一个封头总高
            let mut ap = AssemblyPoint {
                id: alloc_id(),
                name: ap_name,
                origin_mm,
                orientation,
                custom_frame,
                main_chain,
            };
            if ap.main_chain.len() >= 2
                && matches!(
                    ap.main_chain[0].kind,
                    MainComponentKind::EllipticalHead { flipped: true, .. }
                        | MainComponentKind::SphericalDishedHead { flipped: true, .. }
                )
                && let (Some(loc0), Some(loc1)) = (raw_main_locs[0], raw_main_locs[1])
            {
                let dist_sq = (loc0[0] - loc1[0]).powi(2)
                    + (loc0[1] - loc1[1]).powi(2)
                    + (loc0[2] - loc1[2]).powi(2);
                if dist_sq < 1.0 {
                    let (_, _, axis) = ap.world_axes();
                    let adv = ap.main_chain[0].kind.axial_advance_mm();
                    origin_mm[0] -= axis[0] * adv;
                    origin_mm[1] -= axis[1] * adv;
                    origin_mm[2] -= axis[2] * adv;
                    ap.origin_mm = origin_mm;
                }
            }

            assemblies.push(ap);
        }
    }

    // 若无明确装配点，回退为单装配点承载
    if assemblies.is_empty() {
        assemblies.push(AssemblyPoint {
            id: alloc_id(),
            name: "装配点1(X:0 Y:0 Z:0 卧)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: Vec::new(),
        });
    }

    // 仅当根节点未显式提供 DesignPressureA 时，才由设备法兰公称压力推断默认设计压力
    if !has_explicit_design_p_a {
        for ap in &assemblies {
            for mc in &ap.main_chain {
                if let MainComponentKind::EquipmentFlange { pn_mpa, .. } = mc.kind
                    && pn_mpa > meta.design_pressure_a_mpa
                {
                    meta.design_pressure_a_mpa = pn_mpa;
                }
            }
        }
    }

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!("{equipment_tag}.pvdoc"),
        dirty: false,
        work_mode: WorkMode::Design,
        meta,
        lining,
        assemblies,
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: next_id,
    };

    // 保留高惠 additionalData 的只读工程统计快照，便于快速汇总和前后重量核对
    for ap in &doc.assemblies.clone() {
        for mc in &ap.main_chain {
            let mut snap = pv_model::ComponentComputedSnapshot::default();
            let mut has_any = false;
            for seg in mc.mfg.remark.split('|') {
                let s = seg.trim();
                if let Some(v) = s.strip_prefix("重量=").and_then(|x| x.trim_end_matches("kg").trim().parse::<f64>().ok()) {
                    snap.weight_kg = v;
                    has_any = true;
                }
            }
            if has_any {
                doc.set_computed_snapshot(mc.id, &snap);
            }
        }
    }

    Ok(doc)
}

/// 将高惠根 `contrast` 中的风压/地面粗糙度/抗震设防/保温/焊接/无损检测/油漆规范桥接为 HuyangPV 标准中文键
fn bridge_ghpv_root_engineering_params(
    meta: &mut ProjectMeta,
    contrast: &HashMap<String, String>,
) {
    let get = |k: &str| -> Option<&str> {
        contrast
            .get(k)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if let Some(raw_wind) = get("BASEWINDPRESSURE")
        && let Some(val) = parse_first_f64_str(raw_wind)
    {
        let pa = if val > 0.0 && val < 10.0 {
            val * 1000.0
        } else {
            val
        };
        let formatted = if (pa.fract()).abs() < 1e-6 {
            format!("{pa:.0}")
        } else {
            format!("{pa:.1}")
        };
        meta.extra_params
            .insert("基本风压Po(Pa)".to_string(), formatted);
    }
    if let Some(rough) = get("GROUNDROUGHNESSCLASS") {
        let normalized = if rough.ends_with('类') {
            rough.to_string()
        } else {
            format!("{rough}类")
        };
        meta.extra_params
            .insert("地面粗糙度类别".to_string(), normalized);
    }
    if let Some(seis) = get("SEISMICINTENSITY") {
        meta.extra_params
            .insert("抗震设防烈度".to_string(), seis.to_string());
    }
    if let Some(thk) = get("insuthicknessA")
        .and_then(parse_first_f64_str)
        .filter(|&v| v > 0.0)
        .or_else(|| {
            get("InsulationLayerA")
                .and_then(parse_first_f64_str)
                // 仅当数值 >= 10mm 时视作毫米厚度，规避高惠 "0"/"1" 保温开关
                .filter(|&v| v >= 10.0)
        })
    {
        meta.extra_params
            .insert("保温层厚度(mm)".to_string(), format!("{thk}"));
    }
    if let Some(sc) = get("siteclass")
        && sc != "/"
    {
        let normalized = if sc.ends_with('类') || sc.contains('0') {
            sc.to_string()
        } else {
            format!("{sc}类")
        };
        meta.extra_params.insert("场地类别".to_string(), normalized);
    }
    for (gh_key, cn_key) in [
        ("WorkingPressureA", "工作压力(MPa)"),
        ("WorkingTemperatureA", "工作温度(℃)"),
        ("fillfactorA", "充装系数"),
        ("pwhtA", "焊后热处理"),
        ("FLUIDPROPERTYANDTYPEA", "介质特性"),
        ("REGULATIONCN", "安全技术规范"),
        ("SNOWLOAD", "基本雪压(Pa)"),
        ("ProjectName", "项目名称"),
        ("Unit", "装置名称"),
        ("workarea", "工段"),
        ("jobno", "工程号"),
        ("drawingNO", "图号"),
        ("dwgdesign", "设计人"),
        ("dwgckd", "校核人"),
        ("dwgdiscapp", "审核人"),
        ("dwgdescription", "出图阶段"),
    ] {
        if let Some(v) = get(gh_key)
            && v != "/"
        {
            meta.extra_params.insert(cn_key.to_string(), v.to_string());
        }
    }
    // 从高惠根 contrast 自动同步设备主材预设（壳体/接管/锻件/紧固件/垫片/支座/换热管）
    if let Some(v) = get("mtplatenameA")
        && v != "/"
    {
        meta.material_preset.shell_plate = v.to_string();
    }
    if let Some(v) = get("mtpipenameA")
        && v != "/"
    {
        meta.material_preset.nozzle_pipe = v.to_string();
    }
    if let Some(name) = get("mtforgingnameA").or_else(|| get("mtvessleflangenameA"))
        && name != "/"
    {
        let mut forging = name.to_string();
        if let Some(cls) = get("mtforgingclassA") {
            let has_roman = forging.contains('I')
                || forging.contains('Ⅰ')
                || forging.contains('Ⅱ')
                || forging.contains('Ⅲ');
            let is_ss_or_asme = forging.starts_with("S304")
                || forging.starts_with("S316")
                || forging.starts_with("SA-");
            if !has_roman && !is_ss_or_asme && matches!(cls, "Ⅰ" | "Ⅱ" | "Ⅲ") {
                forging.push_str(cls);
            }
        }
        meta.material_preset.flange_forging = forging;
    }
    if let Some(v) = get("mtstudnameA")
        && v != "/"
    {
        meta.material_preset.fastener_bolt = v.to_string();
    }
    if let Some(v) = get("mtgasketnameA")
        && v != "/"
    {
        meta.material_preset.gasket = v.to_string();
    }
    if let Some(v) = get("mtstructureplatenameA")
        && v != "/"
    {
        meta.material_preset.support_steel = v.to_string();
    }
    if let Some(v) = get("mtTube_Name")
        && v != "/"
    {
        meta.material_preset.internal_part = v.to_string();
    }
    if let Some(weld_mat) = get("WELDMATERIALSPEC1") {
        meta.extra_params
            .insert("焊材标准".to_string(), weld_mat.to_string());
    }
    if let Some(weld_proc) = get("WELDMATERIALSPEC2") {
        meta.extra_params
            .insert("焊接规程".to_string(), weld_proc.to_string());
    }
    if let Some(paint) = get("PAINTINGTRANSPORTATION") {
        meta.extra_params
            .insert("油漆包装运输".to_string(), paint.to_string());
    }
    let method = get("NDEmethod1A").unwrap_or("");
    let pct = get("NDEpercent1A").unwrap_or("");
    let std = get("NDEstd1A").unwrap_or("");
    let tech = get("NDEtechgrd1A").unwrap_or("");
    let crit = get("NDEaccecrit1A").unwrap_or("");
    if !(method.is_empty() && pct.is_empty() && std.is_empty() && tech.is_empty() && crit.is_empty()) {
        let left = [method, pct]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let tech_str = if tech.is_empty() {
            String::new()
        } else if tech.contains('级') {
            tech.to_string()
        } else {
            format!("{tech}级")
        };
        let crit_str = if crit.is_empty() {
            String::new()
        } else if crit.contains('级') {
            crit.to_string()
        } else {
            format!("{crit}级合格")
        };
        let right = [std, tech_str.as_str(), crit_str.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let combined = match (left.is_empty(), right.is_empty()) {
            (false, false) => format!("{left} | {right}"),
            (false, true) => left,
            (true, false) => right,
            (true, true) => String::new(),
        };
        if !combined.is_empty() {
            meta.extra_params.insert("无损检测要求".to_string(), combined);
        }
    }
}

/// 将高惠非实体/标注型附件（3580 保温 / 3570 介质液位 / 3660 五级液位标尺 / 3130 焊缝线）归集为文档工程参数
pub(super) fn collect_meta_attachment(node: &GhpvNode, out: &mut Vec<(String, String)>) {
    let pt = node.part_type.unwrap_or(0);
    let props = node.additional_data.as_ref();
    let empty = HashMap::new();
    let props_ref = props.unwrap_or(&empty);
    let contrast = node.contrast.as_ref();
    let raw_name = node
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("未命名");
    match pt {
        3580 => {
            let thk = extract_f64_any(props_ref, contrast, &["insul_thk", "thk"], &["保温厚度"]);
            let den = extract_f64_any(props_ref, contrast, &["insul_density", "density"], &["密度"]);
            let h = extract_f64_any(props_ref, contrast, &["insul_height", "height"], &["高度"]);
            let mut desc = Vec::new();
            if let Some(t) = thk {
                desc.push(format!("厚={t:.1}mm"));
                if t > 0.0 {
                    out.push(("保温层厚度(mm)".to_string(), format!("{t}")));
                }
            }
            if let Some(d) = den {
                desc.push(format!("密度={d:.3}"));
            }
            if let Some(hv) = h {
                desc.push(format!("覆盖高={hv:.0}mm"));
            }
            let val = if desc.is_empty() {
                format_ghpv_metadata_summary(node, props_ref, pt)
            } else {
                desc.join(", ")
            };
            out.push((format!("高惠.保温层.{raw_name}"), val));
        }
        3570 => {
            let liq = extract_str_any(props_ref, contrast, &["liq_name"], &["介质名称"])
                .unwrap_or_else(|| raw_name.to_string());
            let h = extract_f64_any(props_ref, contrast, &["liq_height", "H"], &["液位高度"]);
            let den = extract_f64_any(
                props_ref,
                contrast,
                &["liq_density", "MaterialDensity"],
                &["密度(t/m3)"],
            );
            let mut parts = vec![liq];
            if let Some(hv) = h {
                parts.push(format!("H={hv:.1}mm"));
            }
            if let Some(d) = den {
                parts.push(format!("ρ={d:.3}t/m³"));
            }
            out.push((format!("高惠.工作液位.{raw_name}"), parts.join(" ")));
        }
        3660 => {
            let mut levels = Vec::new();
            for (tag, keys, labels) in [
                ("HHLL", &["Lqdl_hhll"][..], &["高高液位"][..]),
                ("HLL", &["Lqdl_hll"][..], &["高液位"][..]),
                ("NLL", &["Lqdl_nll"][..], &["正常液位"][..]),
                ("LLL", &["Lqdl_lll"][..], &["低液位"][..]),
                ("LLLL", &["Lqdl_llll"][..], &["低低液位"][..]),
            ] {
                if let Some(v) = extract_f64_any(props_ref, contrast, keys, labels) {
                    levels.push(format!("{tag}={v:.0}"));
                }
            }
            let val = if levels.is_empty() {
                "已标注液位标尺".to_string()
            } else {
                levels.join(" / ")
            };
            out.push(("高惠.五级液位(mm)".to_string(), val));
        }
        3130 => {
            let len = extract_str_any(props_ref, contrast, &["g_sunLength"], &["焊缝总长(m)"]);
            let desc = extract_str_any(props_ref, contrast, &["f_describe"], &["坡口描述"]);
            let groove = extract_str_any(props_ref, contrast, &["g_groove"], &["内外坡口"]);
            let mut parts = Vec::new();
            if let Some(l) = len {
                parts.push(format!("总长={l}m"));
            }
            if let Some(d) = desc {
                parts.push(d);
            }
            if let Some(g) = groove {
                parts.push(g);
            }
            let val = if parts.is_empty() {
                "焊缝分布统计".to_string()
            } else {
                parts.join(" | ")
            };
            out.push((format!("高惠.焊缝汇总.{raw_name}"), val));
        }
        _ => {}
    }
}

/// 将高惠 `.ghpv` 节点 `additionalData`、`customData` 及空间定位信息汇总为结构化字符串，写入 `mfg.remark` 供右侧属性面板逐条展开显示
pub(super) fn format_ghpv_metadata_summary(
    node: &GhpvNode,
    props: &HashMap<String, GhpvProperty>,
    part_type: u32,
) -> String {
    let mut pairs: Vec<(String, String)> = props
        .iter()
        .filter_map(|(k, p)| {
            let val = p.value.as_deref()?.trim();
            if val.is_empty() {
                return None;
            }
            let label = p
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(k.as_str());
            Some((label.to_string(), val.replace('|', "/")))
        })
        .collect();

    if let Some(custom) = &node.custom_data {
        for (k, v) in custom {
            let str_val = match v {
                serde_json::Value::String(s) => s.trim().to_string(),
                serde_json::Value::Null => String::new(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            if !str_val.is_empty() {
                pairs.push((format!("自定义.{k}"), str_val.replace('|', "/")));
            }
        }
    }
    if let Some(loc) = node.ax3_loc {
        let arr = loc.to_array();
        pairs.push((
            "空间坐标(XYZ)".to_string(),
            format!("({:.1}, {:.1}, {:.1})", arr[0], arr[1], arr[2]),
        ));
    }
    if let Some(key) = node.part_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        pairs.push(("原始构件键".to_string(), key.to_string()));
    }
    if let Some(slot) = node.shape_slot.filter(|&s| s >= 0) {
        pairs.push(("B-Rep槽位".to_string(), slot.to_string()));
    }

    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    if pairs.is_empty() {
        return format!("[GHPV:{part_type}]");
    }
    let joined = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}:{v}"))
        .collect::<Vec<_>>()
        .join(" | ");
    format!("[GHPV:{part_type}] {joined}")
}

