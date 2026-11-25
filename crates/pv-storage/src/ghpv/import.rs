//! GHPV V2.1 节点树到 `PvDocument` 的核心导入转换器

pub(super) use super::import_attachments::convert_attachment_node;
use super::*;
use pv_model::{
    AssemblyPoint, LiningSpec, MainComponent, MainComponentKind, MfgStatus, NodeId, PartVisual,
    ProjectMeta, SkirtChairSpec, SphericalHeadKind, TankRoofKind, WorkMode,
};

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
fn collect_meta_attachment(node: &GhpvNode, out: &mut Vec<(String, String)>) {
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

/// 将构件链节点（kind=1）下的主要部件（kind=2）与附属部件（kind=3）整合为 `MainComponent`
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn convert_component_node<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
) -> Option<MainComponent> {
    let mut ignored = Vec::new();
    convert_component_node_with_standards(chain_node, idx, total, alloc_id, &mut ignored)
}

/// 将构件链节点整合为 `MainComponent`，并在构造每个节点时同步提取对应的执行标准号
#[cfg_attr(not(test), allow(dead_code))]
fn convert_component_node_with_standards<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
) -> Option<MainComponent> {
    let mut ignored_extras = Vec::new();
    convert_component_node_full(
        chain_node,
        idx,
        total,
        alloc_id,
        extracted_stds,
        &mut ignored_extras,
    )
}

/// 将构件链节点整合为 `MainComponent`，同时提取节点级执行标准与元数据型附件信息
fn convert_component_node_full<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
    extracted_meta_extras: &mut Vec<(String, String)>,
) -> Option<MainComponent> {
    let chain_name = chain_node.name.clone().unwrap_or_default();
    let children = chain_node.children.as_deref().unwrap_or_default();

    // 寻找主构件节点（kind == 2）
    let main_sub = children.iter().find(|n| n.kind == Some(2));
    let main_sub_node = main_sub?;

    let part_type = main_sub_node.part_type.unwrap_or(1000);
    let props = main_sub_node.additional_data.clone().unwrap_or_default();
    let contrast = main_sub_node.contrast.as_ref();

    // 提取材质（优先从主构件提取，次选子构件或默认 Q345R）
    let material = extract_str_any(&props, contrast, &["Material", "material"], &["材料", "材质"])
        .or_else(|| {
            main_sub_node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find_map(|sub| {
                    sub.additional_data.as_ref().and_then(|p| {
                        extract_str_by_label_or_key(p, "Material", "材料")
                            .filter(|m| !m.trim().is_empty())
                    })
                })
        })
        .unwrap_or_else(|| "Q345R".to_string());

    let density_kg_m3 =
        extract_f64_any(&props, contrast, &["MaterialDensity", "density"], &["材料密度", "密度"])
            .map_or(7850.0, |d| {
                if d < 50.0 { d * 1000.0 } else { d }
            });

    let visual = main_sub_node
        .color
        .as_ref()
        .map_or(PartVisual::rgb(140, 180, 220), |c| PartVisual {
            r: c.r,
            g: c.g,
            b: c.b,
            alpha: c.a,
            visible: true,
        });

    // 核心参数映射根据 partType 区分
    let kind = match part_type {
        // 1070 / 1060: 筒体 / 液包筒体 (Cylinder) 或膨胀节 (ExpansionJoint)
        1070 | 1060 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["f_shelldiameter", "inner_dia", "shell_diameter", "Di", "ID"],
                &["筒体直径(mm)", "筒体直径", "内径", "筒体内径"],
            )
            .unwrap_or(1000.0);

            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["g_shellthickness", "thk", "shell_thk", "thickness"],
                &["筒体厚度(mm)", "筒体厚度", "壁厚", "厚度"],
            )
            .unwrap_or(16.0);

            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["h_shelllength", "shell_length", "length", "L"],
                &["筒体长度(mm)", "筒体长度", "长度(mm)", "高度"],
            )
            .unwrap_or(1000.0);

            let pv_kind = extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]);
            if pv_kind.as_deref() == Some("ExpansionJoint") {
                let wave_count = extract_f64_any(&props, contrast, &["wave_count"], &["波数"])
                    .map_or(3u32, |v| (v.round() as u32).clamp(1, 20));
                let wave_height_mm = extract_f64_any(&props, contrast, &["wave_height_mm"], &["波高"])
                    .unwrap_or(40.0);
                let wave_pitch_mm = extract_f64_any(&props, contrast, &["wave_pitch_mm"], &["波距"])
                    .unwrap_or(60.0);
                let ply_count = extract_f64_any(&props, contrast, &["ply_count"], &["层数"])
                    .map_or(1u32, |v| (v.round() as u32).clamp(1, 8));
                let standard = extract_str_any(&props, contrast, &["stand", "standard"], &["执行标准"])
                    .unwrap_or_else(|| "GB/T 16749-2018".to_string());
                MainComponentKind::ExpansionJoint {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                    wave_count,
                    wave_height_mm,
                    wave_pitch_mm,
                    ply_count,
                    standard,
                }
            } else {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                }
            }
        }
        // 1170: 储罐罐底 (TankBottom)——真实键 tkbt_D / tkbt_BottomTHK / tkbt_AnnularTHK 优先
        1170 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let plate_thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_PLATE_KEYS,
                &["厚度", "壁厚"],
            )
            .unwrap_or(8.0);
            let annular_ring_thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_ANNULAR_KEYS,
                &["环板厚度"],
            )
            .unwrap_or(plate_thickness_mm + 2.0);
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm,
                slope_ratio: 0.015,
            }
        }
        // 1180: 储罐罐壁 (Cylinder)——真实键 ID / tankShell_thki / Height 优先（thkList 多层写法如 8*8 时回退 tankShell_thki）
        1180 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_THICKNESS_KEYS,
                &["厚度", "壁厚"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_HEIGHT_KEYS,
                &["总高(mm)", "高度", "总高"],
            )
            .unwrap_or(4000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1190: 储罐罐顶 (TankRoof)——真实键 TankRoof_Dome_D1(内径) / TankRoof_Type(型式) 优先
        1190 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_ROOF_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(6.0);
            let rise_height_mm = extract_f64_any(
                &props,
                contrast,
                &["Height", "rise"],
                &["拱高", "高度"],
            )
            .unwrap_or(diameter_mm * 0.15);
            let roof_kind = match extract_str_any(
                &props,
                contrast,
                TANK_ROOF_TYPE_KEYS,
                &["罐顶型式"],
            )
            .as_deref()
            {
                Some(t) if t.contains("锥顶") => TankRoofKind::Cone,
                _ => TankRoofKind::Dome,
            };
            MainComponentKind::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            }
        }
        // 1080: 塔器裙座 (Skirt)
        1080 => {
            let bottom_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["g_ID", "ID", "skirt_id"],
                &["裙座内径ID", "内径"],
            )
            .unwrap_or(1600.0);
            let top_diameter_mm = extract_f64_any(
                &props,
                contrast,
                SKIRT_TOP_DIAMETER_KEYS,
                &["上部内径TD", "上部内径"],
            )
            .unwrap_or(bottom_diameter_mm);
            let height_mm = extract_f64_any(
                &props,
                contrast,
                &["i_SkirtH", "skirt_h", "height"],
                &["裙座高度", "高度"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["j_SkirtTHK", "skirt_thk", "thickness"],
                &["裙座厚度", "厚度"],
            )
            .unwrap_or(12.0);
            let anchor_bolt_size = extract_str_any(
                &props,
                contrast,
                &["m_boltSize", "skirt_anchorboltsize", "bolt_size"],
                &["地脚螺栓规格", "螺栓规格"],
            )
            .unwrap_or_else(|| "M36".to_string());
            let overlap_bottom_head = extract_str_any(
                &props,
                contrast,
                &["overlap_bottom_head"],
                &["搭接下封头"],
            )
            .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("false"));
            let base_ring_od_mm = extract_f64_any(
                &props,
                contrast,
                &["base_ring_od_mm", "base_ring_od", "q_basePlateOD", "skirt_baseod"],
                &["基础环外径"],
            )
            .unwrap_or(bottom_diameter_mm + 260.0);
            let base_ring_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["base_ring_thickness_mm", "base_ring_thk", "r_basePlateTHK", "skirt_detb"],
                &["基础环厚度"],
            )
            .unwrap_or(24.0);
            let anchor_bolt_count = extract_f64_any(
                &props,
                contrast,
                &["anchor_bolt_count", "bolt_count", "n_boltNumber", "skirt_anchorboltquantity"],
                &["地脚螺栓数量"],
            )
            .map_or(16u32, |n| (n.round() as u32).clamp(4, 64));
            let anchor_bolt_circle_mm = extract_f64_any(
                &props,
                contrast,
                &["anchor_bolt_circle_mm", "bolt_circle", "o_BCD", "skirt_basebcd"],
                &["地脚螺栓分布圆"],
            )
            .unwrap_or(bottom_diameter_mm + 160.0);
            // R2：螺栓座型式与筋板/盖板/垫板细节优先取高惠真实键，未命中时沿用模型默认
            let chair_default = SkirtChairSpec::default();
            let same_cap_width = extract_str_any(
                &props,
                contrast,
                &["skirt_samewidth"],
                &["盖板同宽"],
            )
            .map_or(chair_default.same_cap_width, |v| {
                v != "0" && !v.eq_ignore_ascii_case("false")
            });
            let chair_spec = SkirtChairSpec {
                chair_type: extract_str_any(
                    &props,
                    contrast,
                    SKIRT_CHAIR_TYPE_KEYS,
                    &["螺栓座型式"],
                )
                .unwrap_or(chair_default.chair_type),
                rib_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["t_ribbedePlateTHK", "skirt_detg"],
                    &["筋板厚度"],
                )
                .unwrap_or(chair_default.rib_thickness_mm),
                rib_height_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["s_ribbedePlateH", "skirt_l1"],
                    &["筋板高度", "螺栓座高度"],
                )
                .unwrap_or(chair_default.rib_height_mm),
                cap_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["u_coverPlateTHK", "skirt_detc"],
                    &["盖板厚度"],
                )
                .unwrap_or(chair_default.cap_thickness_mm),
                pad_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["v_padPlateTHK", "skirt_detz"],
                    &["垫板厚度"],
                )
                .unwrap_or(chair_default.pad_thickness_mm),
                same_cap_width,
                ..chair_default
            };
            MainComponentKind::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                overlap_bottom_head,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
            }
        }
        // 1130: 平盖 (FlatCover)——真实键 fh_deth(厚度)/fh_Dc(外径) 优先，旧键回退
        1130 => {
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                FLAT_COVER_THICKNESS_KEYS,
                &["平盖厚度", "厚度"],
            )
            .unwrap_or(40.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                FLAT_COVER_DIAMETER_KEYS,
                &["外径", "法兰外径"],
            )
            .unwrap_or(1000.0);
            MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            }
        }
        // 1010: 锥壳 (Cone)
        1010 => {
            let raw_d1_mm = extract_f64_any(
                &props,
                contrast,
                &["i_cone_d_", "cone_d_", "d1", "cone_d1"],
                &["小端内径", "小端直径"],
            )
            .unwrap_or(500.0);
            let raw_d2_mm = extract_f64_any(
                &props,
                contrast,
                &["j_cone_D", "cone_D", "d2", "cone_d2"],
                &["大端内径", "大端直径"],
            )
            .unwrap_or(1000.0);
            let cone_overturn = extract_str_any(&props, contrast, &["cone_overturn"], &["锥壳反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            let (d1_mm, d2_mm) = if cone_overturn {
                (raw_d2_mm, raw_d1_mm)
            } else {
                (raw_d1_mm, raw_d2_mm)
            };
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["k_cone_t", "cone_t", "thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(16.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["l_cone_H", "cone_H", "cone_h", "length"],
                &["锥体总长", "总长", "高度"],
            )
            .unwrap_or(800.0);
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1040: 设备法兰 (EquipmentFlange)
        1040 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["p_Bdflid", "bdflid", "inner_dia", "k_Bdflstddn", "bdflstddn"],
                &["法兰内径", "公称直径", "公称通径"],
            )
            .unwrap_or(600.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["q_Bdflod", "bdflod", "outer_dia", "od"],
                &["法兰外径", "外径"],
            )
            .unwrap_or(900.0);
            let height_mm = extract_f64_any(
                &props,
                contrast,
                &["s_TotalHeight", "bdflwh", "o_Bdflthk", "bdflthk", "thk"],
                &["法兰总高", "法兰盘厚度", "法兰厚度"],
            )
            .unwrap_or(120.0);
            let pn_mpa = extract_f64_any(
                &props,
                contrast,
                &["j_Bdflstdpn", "bdflstdpn", "pn"],
                &["公称压力", "法兰压力等级"],
            )
            .map_or(2.5, |p| {
                if p >= 100.0 {
                    p * 0.006_895 // 300 磅级折算约为 2.0~4.0 MPa
                } else {
                    p
                }
            });
            let facing = extract_str_any(
                &props,
                contrast,
                &["n_Bdflfacetype", "bdflfacetype", "facing"],
                &["法兰密封面", "密封面"],
            )
            .unwrap_or_else(|| "RF".to_string());
            let bolt_count = extract_f64_any(
                &props,
                contrast,
                &["so_nn", "bdflboltnumb", "bolt_count"],
                &["螺栓孔数", "螺栓数量"],
            )
            .map_or(24u32, |n| {
                if (4.0..=300.0).contains(&n) {
                    n as u32
                } else {
                    24u32
                }
            });
            let flipped = extract_str_any(&props, contrast, &["flange_overturn"], &["法兰反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count,
                facing,
                pn_mpa,
                flipped,
            }
        }
        // 1050: 垫片 (Gasket)
        1050 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakd1", "h_GasketDN", "gasket_DN", "dn"],
                &["垫片公称直径", "公称直径"],
            )
            .unwrap_or(600.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakd2", "gasket_od"],
                &["垫片外径"],
            )
            .unwrap_or(inner_diameter_mm + 60.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakthk1", "gasket_thk", "thk"],
                &["垫片厚度", "厚度"],
            )
            .unwrap_or(3.0);
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
            }
        }
        // 1090 / 1100 / 1120: 固定管板 / U形管板 / 焊接管板 (Tubesheet)
        // R2：换热管外径 / 心距 / 孔数取数据真实键——同链管排(3140) contrast 的 tube_od / tube_pitch、换热管子节点 f_TubeOd、
        // 管板自身 tube_holes_number 或管排 f_tubeNumber；旧导出键 tube_od / tube_pitch / hole_count 回退
        1090 | 1100 | 1120 => {
            let direct_od = extract_f64_any(&props, contrast, &["k_", "od"], &["管板外径", "外径"]);
            let direct_thk = extract_f64_any(
                &props,
                contrast,
                &["j_", "uc_", "thk"],
                &["管板厚度", "起始点到结束点距", "厚度"],
            );
            let (sub_od, sub_thk) = main_sub_node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find_map(|sub| {
                    sub.additional_data.as_ref().map(|p| {
                        let od = extract_f64(p, "k_").unwrap_or(1200.0);
                        let thk = extract_f64(p, "j_").unwrap_or(80.0);
                        (od, thk)
                    })
                })
                .unwrap_or((1200.0, 80.0));
            let layout = children
                .iter()
                .find(|n| n.kind == Some(3) && n.part_type == Some(3140));
            let empty_props = HashMap::new();
            let layout_props = layout
                .and_then(|l| l.additional_data.as_ref())
                .unwrap_or(&empty_props);
            let layout_contrast = layout.and_then(|l| l.contrast.as_ref());
            let tube_child_props = layout
                .and_then(|l| l.children.as_deref())
                .and_then(|c| c.iter().find(|s| s.name.as_deref() == Some("换热管")))
                .and_then(|s| s.additional_data.as_ref());
            let layout_tube_od = tube_child_props.and_then(|p| {
                extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &["换热管直径", "管外径"])
            })
            .or_else(|| {
                extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_OD_KEYS, &["换热管直径"])
            });
            let layout_tube_pitch = tube_child_props
                .and_then(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &["管心距"]))
                .or_else(|| {
                    extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_PITCH_KEYS, &["管心距"])
                });
            let tube_od_mm = layout_tube_od
                .or_else(|| extract_f64_any(&props, contrast, &["tube_od"], &["换热管外径"]))
                .unwrap_or(19.05);
            let tube_pitch_mm = layout_tube_pitch
                .or_else(|| extract_f64_any(&props, contrast, &["tube_pitch"], &["管心距"]))
                .unwrap_or(25.0);
            let hole_count = extract_f64_any(&props, contrast, TUBESHEET_HOLE_COUNT_KEYS, &["孔数"])
                .filter(|v| *v > 0.0)
                .or_else(|| {
                    extract_f64_any(
                        layout_props,
                        layout_contrast,
                        TUBE_LAYOUT_TUBE_COUNT_KEYS,
                        &["换热管数"],
                    )
                })
                .or_else(|| extract_f64_any(&props, contrast, &["hole_count"], &["钻孔数量"]))
                .map_or(680u32, |v| (v.round() as u32).clamp(0, 100_000));
            MainComponentKind::Tubesheet {
                outer_diameter_mm: direct_od.unwrap_or(sub_od),
                thickness_mm: direct_thk.unwrap_or(sub_thk),
                tube_od_mm,
                tube_pitch_mm,
                hole_count,
            }
        }
        // 1020 / 1030: 封头 (EllipticalHead / SphericalDishedHead) 或球壳 (SphereShell)
        1020 | 1030 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["head_diameter", "f_HeadDia", "head_dia", "f_shelldiameter", "inner_dia", "Di"],
                &["椭圆封头直径", "封头直径", "封头内径", "筒体直径(mm)", "内径"],
            )
            .unwrap_or(1000.0);

            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["head_nominal_thk", "thk", "g_shellthickness", "head_min_thk", "headthkBFforming"],
                &["椭圆名义厚度", "名义厚度", "封头厚度", "厚度", "筒体厚度(mm)", "最小成型厚度", "投料厚度"],
            )
            .unwrap_or(16.0);

            let pv_kind = extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]);
            if pv_kind.as_deref() == Some("SphereShell") {
                let petal_bands = extract_f64_any(&props, contrast, &["petal_bands"], &["瓜瓣带数"])
                    .map_or(3u32, |v| (v.round() as u32).clamp(2, 12));
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    petal_bands,
                }
            } else {
                let straight_flange_mm = extract_f64_any(
                    &props,
                    contrast,
                    &["ellipskirtlen", "straight_h", "skirt_len"],
                    &["直边高度", "直边长", "直边高"],
                )
                .unwrap_or(if inner_diameter_mm <= 2000.0 { 25.0 } else { 40.0 });

                let standard = extract_str_any(
                    &props,
                    contrast,
                    &["ellipstandard", "stand", "standard"],
                    &["封头标准", "执行标准"],
                )
                .unwrap_or_else(|| "GB/T 25198-2023".to_string());

                // 核心：封头朝向（flipped）判别：优先显式 isOverturn / head_flipped，次选质心，最后按装配链位置
                let explicit_flipped = extract_str_any(&props, contrast, &["isOverturn", "head_flipped"], &["封头反向"])
                    .map(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                let cg = extract_f64_any(
                    &props,
                    contrast,
                    &["CentreOfMass", "ha_CentreOfMass", "ka_GravityCenter"],
                    &["质心(距焊缝线)", "质心(距起始点)", "质心"],
                );
                let flipped = if let Some(f) = explicit_flipped {
                    f
                } else if let Some(c) = cg {
                    c < -0.001
                } else {
                    idx == 0 || idx < total / 2
                };

                if pv_kind.as_deref() == Some("SphericalDishedHead") {
                    let head_kind = match extract_str_any(&props, contrast, &["head_kind"], &["封头型式"]).as_deref() {
                        Some("Hemispherical") => SphericalHeadKind::Hemispherical,
                        Some("SphericalCap") => SphericalHeadKind::SphericalCap,
                        _ => SphericalHeadKind::Torispherical,
                    };
                    let crown_radius_mm = extract_f64_any(&props, contrast, &["crown_radius_mm"], &["球面半径"])
                        .unwrap_or(inner_diameter_mm * 0.9);
                    let knuckle_radius_mm = extract_f64_any(&props, contrast, &["knuckle_radius_mm"], &["过渡半径"])
                        .unwrap_or(inner_diameter_mm * 0.1);
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        thickness_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        straight_flange_mm,
                        flipped,
                        standard,
                    }
                } else {
                    let blank_thickness_mm = extract_f64_any(
                        &props,
                        contrast,
                        &["headthkBFforming"],
                        &["投料厚度"],
                    )
                    .unwrap_or(thickness_mm + 2.0);

                    let min_formed_thickness_mm = extract_f64_any(
                        &props,
                        contrast,
                        &["head_min_thk"],
                        &["最小成型厚度"],
                    )
                    .unwrap_or(thickness_mm * 0.85);

                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        blank_thickness_mm,
                        min_formed_thickness_mm,
                        straight_flange_mm,
                        flipped,
                        standard,
                    }
                }
            }
        }
        // 1110: 波纹膨胀节 (ExpansionJoint)
        1110 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_dns", "k_expan_do", "expan_do"],
                &["公称直径", "外径"],
            )
            .unwrap_or(1000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_s", "l_expan_s", "thk"],
                &["壁厚", "厚度"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_total_length", "o_expan_total_length", "length"],
                &["总长", "膨胀节总长"],
            )
            .unwrap_or(320.0);
            let wave_count = extract_f64_any(&props, contrast, &["expan_nb", "h_expan_nb"], &["波数"])
                .map_or(2u32, |v| (v.round() as u32).clamp(1, 20));
            let wave_height_mm = extract_f64_any(&props, contrast, &["expan_h", "i_expan_h"], &["波高"])
                .unwrap_or(80.0);
            let wave_pitch_mm = extract_f64_any(&props, contrast, &["expan_p", "n_expan_p"], &["波距"])
                .unwrap_or(120.0);
            let standard = extract_str_any(&props, contrast, &["expan_standard", "p_expan_standard"], &["执行标准"])
                .unwrap_or_else(|| "GB/T 16749-2018".to_string());
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                wave_pitch_mm,
                ply_count: 1,
                standard,
            }
        }
        // 1210: 夹套筒体
        1210 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["h_dj", "f_ds", "InnerShellDsi"],
                &["夹套内径", "内筒直径"],
            )
            .unwrap_or(1200.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["i_tj", "g_ts", "InnerShellts"], &["夹套壁厚", "壁厚"])
                .unwrap_or(10.0);
            let length_mm = extract_f64_any(&props, contrast, &["ia_Hj", "length"], &["夹套长度", "长度"])
                .unwrap_or(2000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1280: 夹套椭圆封头
        1280 => {
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["Jkehab_dj", "Jkehab_di"], &["夹套封头直径", "封头直径"])
                .unwrap_or(1200.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["Jkehab_detn", "Jkehab_deti", "headthkBFforming"], &["名义厚度", "厚度"])
                .unwrap_or(10.0);
            let straight_flange_mm = extract_f64_any(&props, contrast, &["Jkehab_hj", "Jkehab_hi"], &["直边高度"])
                .unwrap_or(25.0);
            let min_formed_thickness_mm = extract_f64_any(&props, contrast, &["Jkehab_minthk"], &["最小成型厚度"])
                .unwrap_or(thickness_mm * 0.85);
            let flipped = extract_str_any(&props, contrast, &["isOverturn"], &["封头反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            let standard = extract_str_any(&props, contrast, &["ellipstandard"], &["执行标准"])
                .unwrap_or_else(|| "GB/T 25198-2023".to_string());
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm: thickness_mm,
                min_formed_thickness_mm,
                straight_flange_mm,
                flipped,
                standard,
            }
        }
        // 1260: 三通/四通管件
        1260 => {
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["id1", "Tees_d0", "DN", "Tees_dn"], &["公称直径", "内径"])
                .unwrap_or(100.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["thk1", "Tees_t0"], &["壁厚", "厚度"])
                .unwrap_or(6.0);
            let length_mm = extract_f64_any(&props, contrast, &["length1", "Tees_c1"], &["长度"])
                .unwrap_or(150.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1270: 虚拟筒体
        1270 => {
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["vshell_id"], &["内径"]).unwrap_or(300.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["vshell_thk"], &["厚度"]).unwrap_or(10.0);
            let length_mm = extract_f64_any(&props, contrast, &["vshell_length"], &["长度"]).unwrap_or(200.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        _ => MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 500.0,
        },
    };

    // R3：未识别 partType 保留占位几何，但构件名加可识别后缀（审计侧同步计入 UnknownPartType 告警）
    let name = if KNOWN_MAIN_PART_TYPES.contains(&part_type) {
        chain_name
    } else {
        format!(
            "{chain_name}{UNKNOWN_PART_NAME_MARK}{part_type} partKey={}]",
            main_sub_node.part_key.as_deref().unwrap_or("")
        )
    };

    let (cylinder_len, cylinder_radius) = match &kind {
        MainComponentKind::Cylinder {
            length_mm,
            inner_diameter_mm,
            thickness_mm,
        } => (
            Some(*length_mm),
            Some((*inner_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            ..
        } => (
            Some(*straight_flange_mm),
            Some((*inner_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::Skirt {
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => (
            Some(*height_mm),
            Some((*top_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => (
            Some(*length_mm),
            Some((*d1_mm + *d2_mm) * 0.25 + *thickness_mm),
        ),
        _ => (None, None),
    };
    let is_parent_head = matches!(
        kind,
        MainComponentKind::EllipticalHead { .. }
            | MainComponentKind::SphericalDishedHead { .. }
            | MainComponentKind::FlatCover { .. }
            | MainComponentKind::TankRoof { .. }
    );

    // 收集挂载在当前主构件链上的全部附属构件 (kind == 3)
    let mut attachments = Vec::new();
    let mut att_idx = 0;
    let empty_att_props = HashMap::new();
    for sub in children {
        if sub.kind == Some(3) {
            if let Some(pt) = sub.part_type
                && META_ATTACHMENT_PART_TYPES.contains(&pt)
            {
                collect_meta_attachment(sub, extracted_meta_extras);
                continue;
            }
            if let Some(att) = convert_attachment_node(
                sub,
                cylinder_len,
                cylinder_radius,
                is_parent_head,
                att_idx,
                alloc_id,
            ) {
                let a_props = sub.additional_data.as_ref().unwrap_or(&empty_att_props);
                if let Some(a_std) = extract_str_any(
                    a_props,
                    sub.contrast.as_ref(),
                    &["stand", "standard", "att_gbfl_stand", "flange_stand"],
                    &["执行标准", "法兰标准", "标准"],
                ) && !a_std.trim().is_empty()
                {
                    extracted_stds.push((att.id, a_std.trim().to_string()));
                }
                attachments.push(att);
                att_idx += 1;
            }
        }
    }

    let main_id = alloc_id();
    if let Some(m_std) = extract_str_any(
        &props,
        contrast,
        &["stand", "standard", "ellipstandard", "expan_standard", "p_expan_standard"],
        &["执行标准", "标准"],
    ) && !m_std.trim().is_empty()
    {
        extracted_stds.push((main_id, m_std.trim().to_string()));
    }
    let mfg = MfgStatus {
        remark: format_ghpv_metadata_summary(main_sub_node, &props, part_type),
        ..Default::default()
    };
    Some(MainComponent {
        id: main_id,
        name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg,
        attachments,
    })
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

