//! 管板三区端面纯逻辑规则与校验门禁（分程隔板槽 / 配对容器法兰 / 拉杆盲孔穿透拦截）

use pv_model::{AssemblyPoint, MainComponentKind, NodeId, TubesheetFaceSpec};
use pv_standards::{StandardsCatalog, VesselFlangeType, find_gb29465_shell_flange};

/// 最小拉杆盲孔底部距管程面安全剩余壁厚（mm）
pub const MIN_BLIND_HOLE_REMAINING_WALL_MM: f64 = 5.0;

/// 管板分程隔板槽推荐尺寸（按管程数 1/2/4/6 程带出）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartitionGrooveRec {
    pub width_mm: f64,
    pub depth_mm: f64,
    pub layout_label: &'static str,
}

/// 按管程数返回 GB/T 151 常用分程隔板槽尺寸（1 程无槽）
#[must_use]
pub const fn partition_groove_for_passes(tube_passes: u32) -> PartitionGrooveRec {
    match tube_passes {
        2 => PartitionGrooveRec {
            width_mm: 10.0,
            depth_mm: 4.0,
            layout_label: "一字分程槽（2 程）",
        },
        4 => PartitionGrooveRec {
            width_mm: 12.0,
            depth_mm: 5.0,
            layout_label: "十字分程槽（4 程）",
        },
        6 => PartitionGrooveRec {
            width_mm: 12.0,
            depth_mm: 5.0,
            layout_label: "三道分程槽（6 程）",
        },
        _ => PartitionGrooveRec {
            width_mm: 0.0,
            depth_mm: 0.0,
            layout_label: "单程无隔板槽",
        },
    }
}

/// 配对容器法兰标准尺寸参考（D / K / L / n）
#[derive(Debug, Clone, PartialEq)]
pub struct PairedFlangeRef {
    pub standard: &'static str,
    pub dn_mm: u32,
    pub pn_bar: u32,
    pub d_mm: f64,
    pub k_mm: f64,
    pub l_mm: f64,
    pub bolt_count: u32,
}

/// 按管板外圈连接所选容器法兰标准检索配对法兰 `D / K / L / n`
#[must_use]
pub fn lookup_paired_vessel_flange_for_tubesheet(
    flange_standard_key: &str,
    approx_dn_mm: u32,
    pn_bar: u32,
) -> Option<PairedFlangeRef> {
    let key = flange_standard_key.trim();
    if key.contains("29465") {
        let rec = find_gb29465_shell_flange(pn_bar, approx_dn_mm)?;
        return Some(PairedFlangeRef {
            standard: rec.standard,
            dn_mm: rec.dn_mm,
            pn_bar: rec.pn_bar,
            d_mm: rec.flange_od_mm,
            k_mm: rec.bcd_mm,
            l_mm: rec.bolt_hole_dia_mm,
            bolt_count: rec.bolt_count,
        });
    }
    let vf_type = if key.contains("47021") {
        VesselFlangeType::TypeAFlatWeld
    } else if key.contains("47022") {
        VesselFlangeType::TypeBFlatWeld
    } else if key.contains("47023") {
        VesselFlangeType::LongWeldNeck
    } else {
        return None;
    };
    let rec = StandardsCatalog::find_vessel_flange(vf_type, pn_bar, approx_dn_mm)?;
    Some(PairedFlangeRef {
        standard: rec.standard,
        dn_mm: rec.dn_mm,
        pn_bar: rec.pn_bar,
        d_mm: rec.flange_od,
        k_mm: rec.bolt_circle,
        l_mm: rec.bolt_hole_dia,
        bolt_count: rec.bolt_count,
    })
}

/// 管板三区端面合法性校验结果（含拉杆盲孔穿透实时拦截）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TubesheetFaceValidation {
    /// 阻断保存的红色错误
    pub errors: Vec<String>,
    /// 提示性黄色警告
    pub warnings: Vec<String>,
    /// 启用拉杆盲孔时的剩余安全壁厚（mm）
    pub remaining_blind_wall_mm: Option<f64>,
    /// 拉杆盲孔是否触发打穿/不足 5 mm 红警
    pub blind_hole_penetrates: bool,
}

/// 纯函数：校核管板基础尺寸 + 三区端面合法性 + 拉杆螺纹盲孔防打穿拦截
#[must_use]
pub fn validate_tubesheet_face(
    name: &str,
    outer_diameter_mm: f64,
    thickness_mm: f64,
    tube_od_mm: f64,
    tube_pitch_mm: f64,
    face: &TubesheetFaceSpec,
    groove_depth_mm: f64,
) -> TubesheetFaceValidation {
    let mut out = TubesheetFaceValidation::default();
    if name.trim().is_empty() {
        out.errors.push("元件名称不能为空".to_string());
    }
    if outer_diameter_mm <= 100.0 {
        out.errors.push("管板外径 D 必须大于 100 mm".to_string());
    }
    if thickness_mm < 10.0 {
        out.errors.push("管板厚度 δ 不能小于 10 mm".to_string());
    }
    if tube_pitch_mm <= tube_od_mm {
        out.errors.push("管心距必须大于换热管外径".to_string());
    } else if tube_pitch_mm - tube_od_mm < 4.5 {
        out.warnings.push(format!(
            "名义孔桥净距 {:.1} mm 偏窄，注意 GB/T 151 最小管桥要求",
            tube_pitch_mm - tube_od_mm
        ));
    }

    let total_clad = face.tubeside_clad_thk_mm.max(0.0) + face.shellside_clad_thk_mm.max(0.0);
    if total_clad >= thickness_mm {
        out.errors.push(format!(
            "管程+壳程覆层总厚 ({total_clad:.1} mm) 必须小于管板厚度 ({thickness_mm:.1} mm)"
        ));
    }

    if face.shellside_neck_kind.eq_ignore_ascii_case("wn") {
        if face.neck_height_mm <= 0.0 {
            out.errors
                .push("壳程侧选择「带对接焊颈」时，焊颈高度必须大于 0 mm".to_string());
        }
        if face.neck_fillet_r_mm < 0.0 || face.neck_fillet_r_mm > face.neck_height_mm.max(50.0) {
            out.errors.push("焊颈根部圆角 R 超出合理范围".to_string());
        }
    }

    if face.tie_rod_blind_hole_depth_mm > 0.0 {
        let eff_groove = if face.tubeside_partition_groove {
            groove_depth_mm.max(0.0)
        } else {
            0.0
        };
        let remaining = thickness_mm - eff_groove - face.tie_rod_blind_hole_depth_mm;
        out.remaining_blind_wall_mm = Some(remaining);
        if remaining <= 0.0 {
            out.blind_hole_penetrates = true;
            out.errors.push(format!(
                "拉杆盲孔深 {:.1} mm 已打穿管程端面/分程隔板槽（管板厚 {:.1} mm，槽深 {:.1} mm），阻断保存",
                face.tie_rod_blind_hole_depth_mm, thickness_mm, eff_groove
            ));
        } else if remaining < MIN_BLIND_HOLE_REMAINING_WALL_MM {
            out.blind_hole_penetrates = true;
            out.errors.push(format!(
                "拉杆盲孔剩余壁厚 {:.1} mm 低于安全底线 {:.1} mm（存在打穿管程面风险），阻断保存",
                remaining, MIN_BLIND_HOLE_REMAINING_WALL_MM
            ));
        }
    }

    if face.tube_projection_mm < 0.0 || face.tube_projection_mm > 30.0 {
        out.errors
            .push("管端伸出长度须在 0~30 mm 范围内".to_string());
    }
    out
}

// ---------------------------------------------------------------------------
// 新建管板端面落库目标定位（修复：新建时绝不回退提交前毫不相干的选区节点）
// ---------------------------------------------------------------------------

/// 收集全部装配点上管板主构件的节点 ID（新建管板提交前的定位快照）
#[must_use]
pub fn collect_tubesheet_node_ids(assemblies: &[AssemblyPoint]) -> Vec<NodeId> {
    assemblies
        .iter()
        .flat_map(|ap| ap.main_chain.iter())
        .filter(|mc| matches!(mc.kind, MainComponentKind::Tubesheet { .. }))
        .map(|mc| mc.id)
        .collect()
}

/// 从提交前快照中定位提交后新生成的管板节点 ID。
///
/// 无新增管板（命令失败或本次并非管板新增）时返回 `None`，调用方必须跳过端面落库，
/// 绝不回退使用提交前选中的其它零件节点。
#[must_use]
pub fn find_new_tubesheet_node_id(
    before_ids: &[NodeId],
    assemblies: &[AssemblyPoint],
) -> Option<NodeId> {
    collect_tubesheet_node_ids(assemblies)
        .into_iter()
        .find(|id| !before_ids.contains(id))
}
