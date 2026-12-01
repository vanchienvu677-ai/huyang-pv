//! 高惠 `.ghpv` 参考工程库三维装配、偏心、液包、爬梯平台与全部内件批量保真校验测试

use pv_geom::Aabb;
use pv_kernel::{EvaluatedScene, GeometryCache, evaluate_document_cached};
use pv_model::{AttachmentKind, InternalBaffleKind, MainComponentKind, PvDocument};
use pv_storage::load_ghpv;
use std::path::{Path, PathBuf};

fn ref_dir_path() -> PathBuf {
    std::env::var_os("GHPV_REFERENCE_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../高惠资料/2.1模型参考"),
        PathBuf::from,
    )
}

fn eval_doc(doc: &PvDocument) -> EvaluatedScene {
    let mut cache = GeometryCache::default();
    evaluate_document_cached(doc, &mut cache)
}

fn check_aabb_finite(aabb: &Aabb, tag: &str) -> Result<(), String> {
    for i in 0..3 {
        if !aabb.min[i].is_finite() || !aabb.max[i].is_finite() {
            return Err(format!(
                "{tag} 存在非有限 AABB: min={:?}, max={:?}",
                aabb.min, aabb.max
            ));
        }
        if aabb.min[i] > aabb.max[i] + 1e-2 {
            return Err(format!(
                "{tag} 存在倒置 AABB: min={:?}, max={:?}",
                aabb.min, aabb.max
            ));
        }
    }
    Ok(())
}

fn check_scene_sane(scene: &EvaluatedScene, fname: &str) -> Result<(), String> {
    if scene.parts.is_empty() {
        return Err(format!("{fname}: EvaluatedScene 无任何RenderPart"));
    }
    if !scene.summary.dry_weight_kg.is_finite() || scene.summary.dry_weight_kg <= 0.0 {
        return Err(format!(
            "{fname}: 总干重异常 ({})",
            scene.summary.dry_weight_kg
        ));
    }
    check_aabb_finite(&scene.total_aabb, fname)?;
    for p in &scene.parts {
        check_aabb_finite(&p.aabb, &format!("{fname}::{}", p.name))?;
    }
    for b in &scene.instanced_batches {
        check_aabb_finite(&b.aabb, &format!("{fname}::TubeBatch({})", b.node_id))?;
    }
    for f in &scene.instanced_fasteners {
        check_aabb_finite(&f.aabb, &format!("{fname}::{}", f.name))?;
    }
    Ok(())
}

fn load_and_eval(dir: &Path, fname: &str) -> Result<(PvDocument, EvaluatedScene), String> {
    let p = dir.join(fname);
    let doc = load_ghpv(&p).map_err(|e| format!("读取 {fname} 失败: {e}"))?;
    let scene = eval_doc(&doc);
    check_scene_sane(&scene, fname)?;
    Ok((doc, scene))
}

#[test]
#[ignore = "全量参考库扫描仅在手动/夜间慢速工作流运行"]
fn verify_all_reference_ghpv_models_parse_and_evaluate() -> Result<(), String> {
    let dir = ref_dir_path();
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("ghpv"))
        })
        .collect();
    entries.sort();

    let mut valid_count = 0usize;
    for path in entries {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.ghpv");
        // 跳过明确损坏非 zip 文件（如 1000-E-308.ghpv / 4980反应器.ghpv / 双层.ghpv）
        let header = std::fs::read(&path).map_err(|e| format!("{fname}: {e}"))?;
        if header.len() < 4 || &header[..2] != b"PK" {
            continue;
        }
        let doc = load_ghpv(&path).map_err(|e| format!("{fname} 解析失败: {e}"))?;
        let scene = eval_doc(&doc);
        check_scene_sane(&scene, fname)?;
        valid_count += 1;
    }
    if valid_count < 50 {
        return Err(format!(
            "预期至少校验 50 个有效 .ghpv 工程，实际仅校验 {valid_count} 个"
        ));
    }
    Ok(())
}

#[test]
fn verify_towers_ladders_and_platforms_do_not_fly_or_lose_wings() -> Result<(), String> {
    let dir = ref_dir_path();
    if !dir.is_dir() {
        return Ok(());
    }

    // 1. 全量立式大型塔器：梯子和平台绝对不能按 Z=0 重叠父节点游标而飞到双倍高度
    for fname in [
        "C-1201.ghpv",
        "T104-1 2.1.ghpv",
        "22.F26022(C-3206) 2.1.ghpv",
        "C-1305 梯子平台.ghpv",
        "T-1404.ghpv",
        "立式test.ghpv",
    ] {
        let (doc, scene) = load_and_eval(&dir, fname)?;
        let main_ids: std::collections::HashSet<_> = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter().map(|m| m.id))
            .collect();
        let shell_z_max = scene
            .parts
            .iter()
            .filter(|p| p.is_shell || main_ids.contains(&p.node_id))
            .map(|p| p.aabb.max[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let shell_z_min = scene
            .parts
            .iter()
            .filter(|p| p.is_shell || main_ids.contains(&p.node_id))
            .map(|p| p.aabb.min[2])
            .fold(f32::INFINITY, f32::min);
        for part in scene
            .parts
            .iter()
            .filter(|p| matches!(p.type_label.as_str(), "直梯" | "螺旋盘梯" | "塔器平台"))
        {
            if part.aabb.max[2] > shell_z_max + 2000.0 {
                return Err(format!(
                    "{fname} {} 飞出塔顶! part.max.z={:.1}, shell_z_max={shell_z_max:.1}",
                    part.name, part.aabb.max[2]
                ));
            }
            if part.aabb.min[2] < shell_z_min - 800.0 {
                return Err(format!(
                    "{fname} {} 坠出塔底! part.min.z={:.1}, shell_z_min={shell_z_min:.1}",
                    part.name, part.aabb.min[2]
                ));
            }
        }
    }

    // 2. 双翼两侧进平台包角真值与 3260 顶平台内孔真值验证
    let (doc_c3206, _) = load_and_eval(&dir, "22.F26022(C-3206) 2.1.ghpv")?;
    let pf2 = doc_c3206
        .assemblies
        .iter()
        .flat_map(|a| &a.main_chain)
        .flat_map(|m| &m.attachments)
        .find(|a| a.name == "PF2")
        .ok_or_else(|| "缺少 PF2".to_string())?;
    if let AttachmentKind::Platform {
        start_angle_deg,
        sweep_angle_deg,
        ..
    } = pf2.kind
        && ((start_angle_deg - 345.0).abs() > 1.0 || (sweep_angle_deg - 150.0).abs() > 1.0)
    {
        return Err(format!(
            "22.F26022 PF2 两侧进角度异常: start={start_angle_deg}, sweep={sweep_angle_deg}"
        ));
    }
    let pf15 = doc_c3206
        .assemblies
        .iter()
        .flat_map(|a| &a.main_chain)
        .flat_map(|m| &m.attachments)
        .find(|a| a.name == "PF15")
        .ok_or_else(|| "缺少 PF15".to_string())?;
    let pf15_spec = doc_c3206.get_platform_spec(pf15.id);
    if !pf15_spec.is_top_platform || (pf15_spec.top_inner_radius_mm - 660.0).abs() > 1.0 {
        return Err(format!(
            "22.F26022 顶平台 PF15 规格异常: is_top={}, inner_r={}",
            pf15_spec.is_top_platform, pf15_spec.top_inner_radius_mm
        ));
    }

    // 3. 储罐盘梯 (3401)
    let (_doc_tk, scene_tk) = load_and_eval(&dir, "211-TK-010_011 NEW 2.1.ghpv")?;
    let tk_shell_max_z = scene_tk
        .parts
        .iter()
        .filter(|p| p.is_shell && p.name.contains("罐壁"))
        .map(|p| p.aabb.max[2])
        .fold(f32::NEG_INFINITY, f32::max);
    let tk_spiral = scene_tk
        .parts
        .iter()
        .find(|p| p.type_label == "螺旋盘梯")
        .ok_or_else(|| "缺少储罐盘梯1".to_string())?;
    if tk_spiral.aabb.max[2] > tk_shell_max_z + 1500.0 {
        return Err(format!(
            "211-TK 储罐盘梯飞出罐顶: ladder.max.z={:.1}, shell_max={tk_shell_max_z:.1}",
            tk_spiral.aabb.max[2]
        ));
    }
    Ok(())
}

#[test]
fn verify_horizontal_ladders_platforms_brackets_boots_and_eccentric_exchangers()
-> Result<(), String> {
    let dir = ref_dir_path();
    if !dir.is_dir() {
        return Ok(());
    }

    // 1. 卧式梯子与卧式平台与卧式托架梁
    let (_doc_hl, scene_hl) = load_and_eval(&dir, "卧式梯子测试2.ghpv")?;
    for lad in scene_hl.parts.iter().filter(|p| p.type_label == "直梯") {
        let vertical_span = lad.aabb.max[2] - lad.aabb.min[2];
        let axial_span = lad.aabb.max[0] - lad.aabb.min[0];
        if vertical_span < 2000.0 || axial_span > 900.0 {
            return Err(format!(
                "卧式梯子 {} 未竖直立起: dz={vertical_span:.1}, dx={axial_span:.1}",
                lad.name
            ));
        }
    }
    let plat_hl = scene_hl
        .parts
        .iter()
        .find(|p| p.type_label == "卧式平台")
        .ok_or_else(|| "缺少卧式容器平台1".to_string())?;
    // 中心高 HCP_H=1100，护栏+立柱高 1190，不应多加一个壳半径 760
    if plat_hl.aabb.max[2] > 2450.0 {
        return Err(format!(
            "卧式容器平台1 中心高多加了壳体半径: max.z={:.1}",
            plat_hl.aabb.max[2]
        ));
    }

    // 2. 卧式容器液包：上下液包伸出母壳并严密连接法兰及封头（DN1000 半径 500 -> 顶封头 ~1769）
    let (doc_boot, scene_boot) = load_and_eval(&dir, "卧式容器液包.ghpv")?;
    let boot_z_max = scene_boot.total_aabb.max[2];
    let boot_z_min = scene_boot.total_aabb.min[2];
    if boot_z_min > -1200.0 {
        return Err(format!(
            "卧式容器液包 AP3 下液包未完全向下穿出 DN1000 母壳: min.z={boot_z_min:.1}"
        ));
    }
    if !(1700.0..=1850.0).contains(&boot_z_max) {
        return Err(format!(
            "卧式容器液包 AP2 上液包顶封头高度异常: max.z={boot_z_max:.1}"
        ));
    }
    // 核验上/下液包各自的直立主链相邻零件首尾连续（无反向跳变或脱落）
    for ap in doc_boot.assemblies.iter().skip(1) {
        let mut prev_span: Option<(f32, f32)> = None;
        for m in &ap.main_chain {
            if let Some(part) = scene_boot.parts.iter().find(|p| p.node_id == m.id) {
                let (cur_min, cur_max) = (part.aabb.min[2], part.aabb.max[2]);
                if let Some((p_min, p_max)) = prev_span {
                    let disjoint_gap = (cur_min - p_max).max(p_min - cur_max);
                    if disjoint_gap > 5.0 {
                        return Err(format!(
                            "卧式容器液包 {} 零件 {} 与前序零件不连续: gap={disjoint_gap:.1}, prev=[{p_min:.1},{p_max:.1}], cur=[{cur_min:.1},{cur_max:.1}]",
                            ap.name, part.name
                        ));
                    }
                }
                prev_span = Some((cur_min, cur_max));
            }
        }
    }

    // 3. 3E-128 釜式偏心重沸器与 BKU 偏心壳体
    let (doc_ket, _scene_ket) = load_and_eval(&dir, "3E-128.ghpv")?;
    let cone2 = doc_ket.assemblies[0]
        .main_chain
        .iter()
        .find(|m| m.name == "锥壳2")
        .ok_or_else(|| "缺少 3E-128 锥壳2".to_string())?;
    let cone2_place = doc_ket.get_main_placement(cone2.id);
    if (cone2_place.end_radial_offset_mm[0] - 335.0).abs() > 2.0 {
        return Err(format!(
            "3E-128 锥壳2 偏心端面过渡缺失: end_radial_offset={:?}",
            cone2_place.end_radial_offset_mm
        ));
    }
    // 校验法兰方向一致：设备法兰2 (flange_overturn=0 -> flipped=true) 与 设备法兰3 (flange_overturn=1 -> flipped=false)
    let fl2 = doc_ket.assemblies[0]
        .main_chain
        .iter()
        .find(|m| m.name == "设备法兰2")
        .ok_or_else(|| "缺少 3E-128 设备法兰2".to_string())?;
    let fl3 = doc_ket.assemblies[0]
        .main_chain
        .iter()
        .find(|m| m.name == "设备法兰3")
        .ok_or_else(|| "缺少 3E-128 设备法兰3".to_string())?;
    if !matches!(
        fl2.kind,
        MainComponentKind::EquipmentFlange { flipped: true, .. }
    ) || !matches!(
        fl3.kind,
        MainComponentKind::EquipmentFlange { flipped: false, .. }
    ) {
        return Err(format!(
            "3E-128 设备法兰朝向仍错误: fl2={:?}, fl3={:?}",
            fl2.kind, fl3.kind
        ));
    }

    // 4. 大连日立 & 塔+换热器（跳跃主链 + 双管板挂后管板管排不穿封头）
    let (_doc_hitachi, _scene_hitachi) = load_and_eval(&dir, "大连日立.ghpv")?;
    for fname in [
        "27.ghpv",
        "28.ghpv",
        "3E-106AB_2.0兼容.ghpv",
        "塔+换热器.ghpv",
        "真空闪蒸冷凝器.ghpv",
    ] {
        let (_doc_hx, scene_hx) = load_and_eval(&dir, fname)?;
        let ap_shell_min = scene_hx
            .parts
            .iter()
            .filter(|p| p.is_shell)
            .map(|p| {
                if fname == "28.ghpv" || fname == "3E-106AB_2.0兼容.ghpv" {
                    p.aabb.min[0]
                } else {
                    p.aabb.min[2]
                }
            })
            .fold(f32::INFINITY, f32::min);
        let ap_shell_max = scene_hx
            .parts
            .iter()
            .filter(|p| p.is_shell)
            .map(|p| {
                if fname == "28.ghpv" || fname == "3E-106AB_2.0兼容.ghpv" {
                    p.aabb.max[0]
                } else {
                    p.aabb.max[2]
                }
            })
            .fold(f32::NEG_INFINITY, f32::max);
        for batch in &scene_hx.instanced_batches {
            let (b_min, b_max) = if fname == "28.ghpv" || fname == "3E-106AB_2.0兼容.ghpv" {
                (batch.aabb.min[0], batch.aabb.max[0])
            } else {
                (batch.aabb.min[2], batch.aabb.max[2])
            };
            if b_min < ap_shell_min - 50.0 || b_max > ap_shell_max + 50.0 {
                return Err(format!(
                    "{fname} 换热管束飞出整机壳程两端: bundle=[{b_min:.1}, {b_max:.1}], shell=[{ap_shell_min:.1}, {ap_shell_max:.1}]"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn verify_coils_and_special_internals_accurate_geometry() -> Result<(), String> {
    let dir = ref_dir_path();
    if !dir.is_dir() {
        return Ok(());
    }

    // 1. 盘管 ine > oute 应置于母壳以内不飞出
    for fname in ["25.ghpv", "40.ghpv", "19.ghpv", "盘管避让案例.ghpv"] {
        let (_doc, scene) = load_and_eval(&dir, fname)?;
        let shell_z_min = scene
            .parts
            .iter()
            .filter(|p| p.is_shell)
            .map(|p| p.aabb.min[2])
            .fold(f32::INFINITY, f32::min);
        let shell_z_max = scene
            .parts
            .iter()
            .filter(|p| p.is_shell)
            .map(|p| p.aabb.max[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let coil = scene
            .parts
            .iter()
            .find(|p| p.name.contains("盘管"))
            .ok_or_else(|| format!("{fname} 缺少盘管"))?;
        if coil.aabb.min[2] < shell_z_min - 150.0 || coil.aabb.max[2] > shell_z_max + 150.0 {
            return Err(format!(
                "{fname} 盘管越出壳体高度范围: coil=[{:.1}, {:.1}], shell=[{shell_z_min:.1}, {shell_z_max:.1}]",
                coil.aabb.min[2], coil.aabb.max[2]
            ));
        }
    }

    // 2. 纵向分程隔板 3670 贯穿壳程长（>= 5000mm），同时保留管箱分程隔板 3200
    let (doc_lb, scene_lb) = load_and_eval(&dir, "纵向隔板换热器.ghpv")?;
    let all_lb_atts: Vec<_> = doc_lb.assemblies[0]
        .main_chain
        .iter()
        .flat_map(|m| &m.attachments)
        .filter(|a| a.name.contains("分程隔板"))
        .collect();
    let has_channel_pass = all_lb_atts.iter().any(|a| {
        matches!(
            a.kind,
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ChannelPassPartition,
                ..
            }
        )
    });
    if !has_channel_pass {
        return Err("纵向隔板换热器 缺少 3200 管箱分程隔板 (ChannelPassPartition)".to_string());
    }
    let lb_att = all_lb_atts
        .iter()
        .copied()
        .find(|a| {
            matches!(
                a.kind,
                AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: InternalBaffleKind::LongitudinalBaffle,
                    ..
                }
            )
        })
        .ok_or_else(|| "缺少 3670 纵向分程隔板 (LongitudinalBaffle)".to_string())?;
    let lb_part = scene_lb
        .parts
        .iter()
        .find(|p| p.node_id == lb_att.id)
        .ok_or_else(|| "缺少纵向分程隔板渲染件".to_string())?;
    if (lb_part.aabb.max[0] - lb_part.aabb.min[0]) < 5000.0 {
        return Err(format!(
            "纵向分程隔板长度异常（未按 ltb_L1 延伸）: dx={:.1}",
            lb_part.aabb.max[0] - lb_part.aabb.min[0]
        ));
    }

    // 3. 夹套外螺旋导流板 3550
    let (doc_jhb, scene_jhb) = load_and_eval(&dir, "卧式夹套.ghpv")?;
    let jhb_part = scene_jhb
        .parts
        .iter()
        .find(|p| p.name.contains("螺旋板"))
        .ok_or_else(|| "缺少螺旋板1".to_string())?;
    if (jhb_part.aabb.max[0] - jhb_part.aabb.min[0]) < 3000.0 {
        return Err(format!(
            "卧式夹套螺旋板未沿全长 SpiralBaffle_L 展开: dx={:.1}",
            jhb_part.aabb.max[0] - jhb_part.aabb.min[0]
        ));
    }
    let _ = doc_jhb;

    // 4. 浮头勾圈组件 3150 与 管箱分程隔板 3200
    let (doc_ft, scene_ft) = load_and_eval(&dir, "浮头投影_2.1.ghpv")?;
    let hook_att = doc_ft.assemblies[0]
        .main_chain
        .iter()
        .flat_map(|m| &m.attachments)
        .find(|a| a.name.contains("浮头勾圈"))
        .ok_or_else(|| "缺少浮头勾圈1".to_string())?;
    if !matches!(
        hook_att.kind,
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
            ..
        }
    ) {
        return Err(format!("浮头勾圈类型错误: {:?}", hook_att.kind));
    }
    let hook_part = scene_ft
        .parts
        .iter()
        .find(|p| p.node_id == hook_att.id)
        .ok_or_else(|| "缺少浮头勾圈渲染件".to_string())?;
    if hook_part.aabb.min[0] < 8500.0 {
        return Err(format!(
            "浮头勾圈1 未到达管束尾端浮头壳位置: min.x={:.1}",
            hook_part.aabb.min[0]
        ));
    }

    // 5. 内部斜梯 3460 & 筒体隔板 3640 & 封头防涡流 3120
    let (_doc_t1, scene_t1) = load_and_eval(&dir, "test1.ghpv")?;
    let in_lad = scene_t1
        .parts
        .iter()
        .find(|p| p.name.contains("内部斜梯"))
        .ok_or_else(|| "test1 缺少内部斜梯".to_string())?;
    if in_lad.aabb.max[2] > 1150.0 {
        return Err(format!(
            "内部斜梯穿出 DN2200 壳壁: max.z={:.1}",
            in_lad.aabb.max[2]
        ));
    }
    let (_doc_te, scene_te) = load_and_eval(&dir, "塔+换热器.ghpv")?;
    let vb = scene_te
        .parts
        .iter()
        .find(|p| p.name.contains("防涡流挡板"))
        .ok_or_else(|| "塔+换热器 缺少防涡流挡板".to_string())?;
    if (vb.aabb.max[0] - vb.aabb.min[0]) > 400.0 {
        return Err(format!(
            "防涡流挡板跨径超出管口中心尺寸过多: dx={:.1}",
            vb.aabb.max[0] - vb.aabb.min[0]
        ));
    }
    Ok(())
}

#[test]
#[ignore = "全量参考库扫描仅在手动/夜间慢速工作流运行"]
fn verify_all_reference_ghpv_models_native_export_preview_and_geometry_roundtrip()
-> Result<(), String> {
    let dir = ref_dir_path();
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("ghpv"))
        })
        .collect();
    entries.sort();

    let mut checked = 0usize;
    let mut preview_verified = 0usize;
    let mut max_aabb_diff_mm = 0.0_f32;
    let mut max_aabb_file = String::new();
    let mut mismatch_reports: Vec<String> = Vec::new();

    for path in entries {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.ghpv");
        let header = std::fs::read(&path).map_err(|e| format!("{fname}: {e}"))?;
        if header.len() < 4 || &header[..2] != b"PK" {
            continue;
        }
        let doc_orig = load_ghpv(&path).map_err(|e| format!("{fname} 解析失败: {e}"))?;
        let scene_orig = eval_doc(&doc_orig);
        check_scene_sane(&scene_orig, fname)?;

        // 对代表性机型（前 5 个及核心塔/换热/储罐/卧式测试件）真实无头渲染 1024×597 PNG 缩略图并打包校验
        let need_preview = preview_verified < 5
            || fname.contains("3E-128")
            || fname.contains("C-3206")
            || fname.contains("卧式梯子测试2")
            || fname.contains("211-TK");
        let preview_png = if need_preview {
            let mut vp = pv_viewport::ViewportState::default();
            vp.camera
                .set_standard_view(pv_viewport::StandardView::Isometric);
            vp.camera.fit_aabb(&scene_orig.total_aabb);
            let png = pv_viewport::render_headless_png_bytes(
                &scene_orig,
                &vp,
                doc_orig.work_mode,
                None,
                1024,
                597,
            )
            .map_err(|e| format!("{fname} 无头渲染缩略图失败: {e}"))?;
            if png.len() < 1024 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
                return Err(format!("{fname} 渲染得到的 PNG 字节格式或大小异常"));
            }
            preview_verified += 1;
            Some(png)
        } else {
            None
        };

        let exported =
            pv_storage::export_ghpv_bytes_with_preview(&doc_orig, preview_png.as_deref())
                .map_err(|e| format!("{fname} 导出原生 .ghpv 失败: {e}"))?;
        if preview_png.is_some()
            && !exported
                .windows(b"preview/viewport.png".len())
                .any(|w| w == b"preview/viewport.png")
        {
            return Err(format!("{fname} 导出 ZIP 未写入 preview/viewport.png 条目"));
        }

        let (doc_rt, _) = pv_storage::parse_ghpv_bytes_with_report(&exported, fname)
            .map_err(|e| format!("{fname} 导出后再导入失败: {e}"))?;
        if doc_rt.assemblies.len() != doc_orig.assemblies.len() {
            mismatch_reports.push(format!(
                "{fname} 往返后 Assembly 数量不一致: {} -> {}",
                doc_orig.assemblies.len(),
                doc_rt.assemblies.len()
            ));
            checked += 1;
            continue;
        }
        let mut count_mismatch = false;
        for (ap_idx, (ap_o, ap_r)) in doc_orig
            .assemblies
            .iter()
            .zip(doc_rt.assemblies.iter())
            .enumerate()
        {
            if ap_o.main_chain.len() != ap_r.main_chain.len() {
                mismatch_reports.push(format!(
                    "{fname} Assembly[{ap_idx}] 主链构件数量不一致: {} -> {}",
                    ap_o.main_chain.len(),
                    ap_r.main_chain.len()
                ));
                count_mismatch = true;
            }
            let att_o: usize = ap_o.main_chain.iter().map(|m| m.attachments.len()).sum();
            let att_r: usize = ap_r.main_chain.iter().map(|m| m.attachments.len()).sum();
            if att_o != att_r {
                mismatch_reports.push(format!(
                    "{fname} Assembly[{ap_idx}] 附件总数不一致: {att_o} -> {att_r}"
                ));
                count_mismatch = true;
            }
        }
        if count_mismatch {
            checked += 1;
            continue;
        }

        let scene_rt = eval_doc(&doc_rt);
        check_scene_sane(&scene_rt, &format!("{fname}[roundtrip]"))?;
        let mut local_diff = 0.0_f32;
        for axis in 0..3 {
            local_diff = local_diff
                .max((scene_rt.total_aabb.min[axis] - scene_orig.total_aabb.min[axis]).abs())
                .max((scene_rt.total_aabb.max[axis] - scene_orig.total_aabb.max[axis]).abs());
        }
        if local_diff > max_aabb_diff_mm {
            max_aabb_diff_mm = local_diff;
            max_aabb_file = fname.to_string();
        }
        if local_diff > 15.0 {
            let mut detail_parts = Vec::new();
            for (po, pr) in scene_orig.parts.iter().zip(scene_rt.parts.iter()) {
                let mut pdiff = 0.0_f32;
                for axis in 0..3 {
                    pdiff = pdiff
                        .max((po.aabb.min[axis] - pr.aabb.min[axis]).abs())
                        .max((po.aabb.max[axis] - pr.aabb.max[axis]).abs());
                }
                if pdiff > 5.0 {
                    detail_parts.push(format!(
                        "{}({}): diff={pdiff:.1} orig=({:?},{:?}) rt=({:?},{:?})",
                        po.name, po.type_label, po.aabb.min, po.aabb.max, pr.aabb.min, pr.aabb.max
                    ));
                    if detail_parts.len() >= 3 {
                        break;
                    }
                }
            }
            mismatch_reports.push(format!(
                "{fname} diff={local_diff:.1}mm orig=({:?},{:?}) rt=({:?},{:?}) parts=[{}]",
                scene_orig.total_aabb.min,
                scene_orig.total_aabb.max,
                scene_rt.total_aabb.min,
                scene_rt.total_aabb.max,
                detail_parts.join(" | ")
            ));
        }
        checked += 1;
    }

    if !mismatch_reports.is_empty() {
        return Err(format!(
            "共 {} 个工程往返出现偏差:\n{}",
            mismatch_reports.len(),
            mismatch_reports.join("\n")
        ));
    }

    if checked < 50 || preview_verified < 5 {
        return Err(format!(
            "全库往返校验数量不足: checked={checked}, preview_verified={preview_verified}"
        ));
    }
    eprintln!(
        "[GHPV 全库往返验收] 已完成 {checked} 份参考模型双向导出/导入及 {preview_verified} 份 Isometric 缩略图验证，三维 AABB 最大偏差: {max_aabb_diff_mm:.3} mm ({max_aabb_file})"
    );
    Ok(())
}
