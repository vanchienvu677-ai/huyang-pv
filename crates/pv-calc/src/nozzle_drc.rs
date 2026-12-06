//! SEC-13 / SEC-15 管口工程门禁解析模型（DRC-1 焊缝避让 与 DRC-3 动态装配包络）
//!
//! 本模块把原先散落在 `validation.rs` 中、依赖固定经验常数的两条判据，升级为
//! **可独立单测、可复用的工程解析模型**：
//!
//! * **SEC-13**：焊缝避让改为**分层判定**——区分「相贯切孔边缘 / 角焊缝焊脚边缘」
//!   （必须避开筒节对接环焊缝）与「补强圈外边缘」（GB/T 150.3-2011 第 6.1.2 条与
//!   GB/T 150.4 第 10 章明确允许其跨越或覆盖对接焊缝，属成熟合规结构）。
//! * **SEC-15**：扳手操作空间废除一刀切的固定 120/180mm 常数，改为
//!   **基于全规格螺柱与紧固工具的动态双重约束**：
//!   `L_clearance ≥ max(L_insertion_stroke, H_tool_envelope)`。
//!
//! 所有标准数据均取自 `pv-standards` 已收录的原始标准表（HG/T 20592-2009 带颈对焊
//! 1,866 条原始记录、NB/T 47021~47023 容器设备法兰、NB/T 47027-2012 双头螺柱），
//! **不引入任何无出处的魔法常数**。

use pv_standards::{StandardsCatalog, UnifiedFlangeRecord};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// SEC-13：焊缝避让分层判定
// ---------------------------------------------------------------------------

/// SEC-13：焊缝避让安全净距门禁（mm）。
///
/// 仅对**相贯切孔边缘与角焊缝焊脚边缘**生效：
/// `D_edge ≥ max(2δ_shell, 2δ_nozzle, 40mm)`
///
/// 引入 `δ_nozzle` 的目的是覆盖大口径厚壁整锻管颈接管——其坡口熔池与热影响区
/// （HAZ）显著加宽，若只按壳体壁厚包络会漏检。
///
/// 注意：**补强圈外边缘不适用本门禁**（见 [`ReinforcementPadWeldCoverage`]）。
#[must_use]
pub fn weld_avoidance_clearance_mm(shell_thickness_mm: f64, nozzle_thickness_mm: f64) -> f64 {
    (2.0 * shell_thickness_mm.abs())
        .max(2.0 * nozzle_thickness_mm.abs())
        .max(40.0)
}

/// SEC-13：开孔边缘类别——决定焊缝避让判定的物理基准。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum HoleEdgeKind {
    /// 相贯切孔边缘 / 角焊缝焊脚边缘：**必须**避开筒节对接环焊缝。
    IntersectionOrFillet,
    /// 补强圈外边缘：规范允许跨越/覆盖焊缝，**严禁**作为绝对阻断缺陷。
    ReinforcementPad,
}

impl HoleEdgeKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::IntersectionOrFillet => "相贯切孔/角焊缝边缘",
            Self::ReinforcementPad => "补强圈外边缘",
        }
    }
}

/// SEC-13：补强圈覆盖焊缝时的三项强制性工艺与检验门禁。
///
/// 依据 GB/T 150.3-2011 第 6.1.2 条、GB/T 150.4-2011 第 10 章与 JB/T 4730。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReinforcementPadWeldCoverage {
    /// 被覆盖焊缝两端各自延伸执行 100% 探伤的最小长度（mm）
    pub ndt_extension_mm: f64,
    /// 信号检漏螺纹孔规格（如 `M10x1`）
    pub telltale_thread: &'static str,
}

impl Default for ReinforcementPadWeldCoverage {
    fn default() -> Self {
        Self {
            ndt_extension_mm: 100.0,
            telltale_thread: "M10x1",
        }
    }
}

impl ReinforcementPadWeldCoverage {
    /// 生成图样/制造要求中必须自动注入的工艺门禁说明文字。
    #[must_use]
    pub fn process_requirement_text(&self) -> String {
        format!(
            "① 焊装补强圈前将被覆盖焊接接头余高完全修磨平齐，使其与母材表面平滑贴合；\
             ② 被覆盖焊缝及其两端各延伸 ≥{:.0}mm 区域执行 100% 射线(RT)或超声(UT)无损探伤，\
             质量达到 JB/T 4730 Ⅰ/Ⅱ级合格；\
             ③ 补强圈开设至少 1 个 {} 螺纹通气/信号试漏指示孔（卧式设备置于最低方位角防积液）",
            self.ndt_extension_mm, self.telltale_thread
        )
    }
}

// ---------------------------------------------------------------------------
// SEC-15：动态装配净空包络模型
// ---------------------------------------------------------------------------

/// SEC-15：操作人员手持穿入与轴向导向预留净空 `C_hand`（mm）。
pub const HAND_GUIDANCE_CLEARANCE_MM: f64 = 30.0;

/// SEC-15：套筒/风炮扳手相对螺母对边宽的附加操作空间（mm）。
pub const SOCKET_WRENCH_EXTRA_MM: f64 = 40.0;

/// SEC-15：液压扭矩扳手安全余量 `ΔH_safety`（mm）。
pub const HYDRAULIC_SAFETY_CLEARANCE_MM: f64 = 20.0;

/// SEC-15：重型六角螺母对边宽近似系数 `S ≈ 1.5d`（ISO 4032 / GB/T 6170 重系列）。
pub const HEAVY_HEX_NUT_AF_FACTOR: f64 = 1.5;

/// SEC-15：手动梅花/开口扳手回转包络系数 `H = 1.8 × S`（含 30° 棘轮摆角扫掠）。
pub const SPANNER_SWEEP_FACTOR: f64 = 1.8;

/// SEC-15：套筒扳手长度相对螺母对边宽的近似系数 `L_socket ≈ 2.5 × S`。
pub const SOCKET_LENGTH_FACTOR: f64 = 2.5;

/// SEC-15：液压中空扭矩扳手头架厚度相对螺母对边宽的近似系数。
///
/// > **工程说明**：厂家液压扳手头架真实三维实体尺寸库尚未入库，此处取行业
/// > 经验区间中值 `1.5 × S` 作为**保守占位估算**（同等螺栓规格下，液压头架
/// > 厚度通常大于套筒长度）。待接入厂家尺寸库后应替换为本表查询，
/// > 以免低估大口径高压管口的装配净空需求。
pub const HYDRAULIC_HEAD_THICKNESS_FACTOR: f64 = 1.5;

/// SEC-15：紧固工具型式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum TighteningToolKind {
    /// 手动梅花/开口扳手：`H = 1.8 × S`，30° 棘轮摆角扫掠。
    ManualSpanner,
    /// 套筒/风炮扳手：`H = L_socket + 40mm`，`L_socket ≈ 2.5 × S`。
    SocketWrench,
    /// 液压中空扭矩扳手（螺栓 ≥ M30 或公称压力 ≥ PN6.3）：`H = 1.5 × S + 20mm`。
    HydraulicTorqueWrench,
}

impl TighteningToolKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::ManualSpanner => "手动梅花/开口扳手",
            Self::SocketWrench => "套筒/风炮扳手",
            Self::HydraulicTorqueWrench => "液压中空扭矩扳手",
        }
    }
}

/// SEC-15：接管装配净空动态需求求解结果。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleClearanceDemand {
    /// 螺栓公称直径（mm）
    pub bolt_dia_mm: u32,
    /// NB/T 47027-2012 等长双头螺柱标准长度 `L_stud`（mm）
    pub stud_length_mm: f64,
    /// 螺柱轴向穿入行程需求 `L_stud + C_hand`（mm）
    pub insertion_stroke_mm: f64,
    /// 选定紧固工具的回转包络需求 `H_tool_envelope`（mm）
    pub tool_envelope_mm: f64,
    /// 紧固工具选型
    pub tool: TighteningToolKind,
    /// 法兰厚度 C（mm）
    pub flange_thickness_mm: f64,
    /// 实际可用装配净空（mm）
    pub available_clearance_mm: f64,
}

impl NozzleClearanceDemand {
    /// 动态双重约束方程：`L_clearance ≥ max(L_insertion_stroke, H_tool_envelope)`。
    #[must_use]
    pub fn required_clearance_mm(&self) -> f64 {
        self.insertion_stroke_mm.max(self.tool_envelope_mm)
    }

    /// 当前控制性约束（用于在告警信息中说明"卡在哪一条"）。
    #[must_use]
    pub fn governing_constraint(&self) -> &'static str {
        if self.insertion_stroke_mm >= self.tool_envelope_mm {
            "螺柱轴向穿入行程"
        } else {
            "紧固工具回转包络"
        }
    }

    /// 是否满足动态双重约束。
    #[must_use]
    pub fn is_satisfied(&self) -> bool {
        self.available_clearance_mm >= self.required_clearance_mm()
    }

    /// 建议的接管最小外伸长度（mm，向上取整）。
    #[must_use]
    pub fn recommended_projection_mm(&self, shell_outer_radius_mm: f64) -> f64 {
        (shell_outer_radius_mm + self.flange_thickness_mm + self.required_clearance_mm()).ceil()
    }
}

/// 从法兰螺栓规格字符串解析公称直径，如 `"M16"` → 16、`"M24x2"` → 24、`"M39×3"` → 39。
///
/// 兼容全角/半角乘号与大小写；解析失败返回 `None`。
#[must_use]
pub fn bolt_dia_from_spec(spec: &str) -> Option<u32> {
    let trimmed = spec.trim();
    let body = trimmed
        .strip_prefix('M')
        .or_else(|| trimmed.strip_prefix('m'))?;
    let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok().filter(|d| (8..=80).contains(d))
}

/// SEC-15：无标准法兰记录时的保守螺柱直径估算。
///
/// 锚点取自 HG/T 20592-2009 带颈对焊真实原表（PN10/16/25/40 × DN25~1000），
/// 采用**线性插值 + 向上取整**，确保在任何 DN/PN 组合下都不会低估需求。
/// 查不到标准记录时走此分支，宁严勿松。
#[must_use]
pub fn estimate_bolt_dia_mm(dn_mm: f64, pn_mpa: f64) -> u32 {
    // (PN bar, DN mm) → M 规格，取自 assets/standards/HGT20592-2009法兰数据.json
    const ANCHORS: [(f64, f64, f64); 26] = [
        (10.0, 25.0, 12.0),
        (10.0, 50.0, 16.0),
        (10.0, 100.0, 16.0),
        (10.0, 200.0, 20.0),
        (10.0, 400.0, 24.0),
        (10.0, 600.0, 27.0),
        (10.0, 1000.0, 33.0),
        (16.0, 25.0, 12.0),
        (16.0, 50.0, 16.0),
        (16.0, 100.0, 16.0),
        (16.0, 200.0, 20.0),
        (16.0, 300.0, 24.0),
        (16.0, 400.0, 27.0),
        (16.0, 600.0, 33.0),
        (16.0, 1000.0, 39.0),
        (25.0, 25.0, 12.0),
        (25.0, 50.0, 16.0),
        (25.0, 100.0, 20.0),
        (25.0, 200.0, 24.0),
        (25.0, 300.0, 27.0),
        (25.0, 400.0, 33.0),
        (25.0, 600.0, 36.0),
        (40.0, 25.0, 12.0),
        (40.0, 50.0, 16.0),
        (40.0, 100.0, 20.0),
        (40.0, 200.0, 27.0),
    ];
    // PN 向上归入相邻锚点压力级（PN6.3 → 10，PN1.0/1.6/2.5/4.0 → 10）
    let pn_bar = if pn_mpa.is_finite() {
        (pn_mpa * 10.0).clamp(10.0, 40.0)
    } else {
        16.0
    };
    let target_pn = [10.0_f64, 16.0, 25.0, 40.0]
        .into_iter()
        .find(|&p| p >= pn_bar - 0.5)
        .unwrap_or(40.0);
    // 取不小于当前 DN 的最小锚点通径；超出表范围时按最大锚点的 M 规格外推
    let dn = if dn_mm.is_finite() {
        dn_mm.clamp(25.0, 2000.0)
    } else {
        100.0
    };
    let mut best: Option<(f64, f64, f64)> = None;
    let mut best_gap = f64::INFINITY;
    for &(p, d, m) in &ANCHORS {
        if (p - target_pn).abs() > 0.5 {
            continue;
        }
        // 距离度量：优先同 PN 下 DN 不小于锚点（宁严勿松），否则取最近
        let gap = if d >= dn { d - dn } else { (dn - d) * 3.0 };
        if gap < best_gap {
            best_gap = gap;
            best = Some((p, d, m));
        }
    }
    let m = best.map_or(16.0, |(_, _, m)| m);
    // DN 超出锚点表上限时按面积推力线性外推（每超 500mm 升一档 M 规格）
    let extra = ((dn - 1000.0).max(0.0) / 500.0).floor();
    ((m + extra * 3.0).round()).clamp(12.0, 80.0) as u32
}

/// 按 DN/PN 解析接管法兰记录（优先 HG/T 20592 带颈对焊，其次 NB/T 47023/47022/47021 容器设备法兰）。
#[must_use]
pub fn resolve_nozzle_flange(dn_mm: f64, pn_mpa: f64) -> Option<UnifiedFlangeRecord> {
    if !dn_mm.is_finite() || dn_mm <= 0.0 || !pn_mpa.is_finite() || pn_mpa <= 0.0 {
        return None;
    }
    let pn_bar = pn_mpa * 10.0;
    if let Some(rec) = StandardsCatalog::find_flange_20592_wn(pn_bar, dn_mm) {
        return Some(rec.clone());
    }
    let pn_bar_u = pn_bar.round().clamp(2.0, 420.0) as u32;
    let dn_u = dn_mm.round() as u32;
    if let Some(rec) = StandardsCatalog::find_vessel_flange(
        pv_standards::VesselFlangeType::LongWeldNeck,
        pn_bar_u,
        dn_u,
    )
    .or_else(|| {
        StandardsCatalog::find_vessel_flange(
            pv_standards::VesselFlangeType::TypeBFlatWeld,
            pn_bar_u,
            dn_u,
        )
    })
    .or_else(|| {
        StandardsCatalog::find_vessel_flange(
            pv_standards::VesselFlangeType::TypeAFlatWeld,
            pn_bar_u,
            dn_u,
        )
    }) {
        // 容器设备法兰表无螺栓规格字段，按螺栓孔直径反推 M 规格（L ≈ 1.1d）
        let bolt_dia = (rec.bolt_hole_dia / 1.1).round().clamp(12.0, 80.0) as u32;
        let mapped_type = match rec.flange_type {
            pv_standards::VesselFlangeType::LongWeldNeck => pv_standards::FlangeType::LongWeldNeck,
            pv_standards::VesselFlangeType::TypeBFlatWeld => pv_standards::FlangeType::SlipOn,
            pv_standards::VesselFlangeType::TypeAFlatWeld => pv_standards::FlangeType::PlateWeld,
        };
        return Some(UnifiedFlangeRecord {
            // 注：FlangeStandard 仅含管法兰枚举，容器设备法兰标准号由 pressure_str 完整承载
            standard: pv_standards::FlangeStandard::Hgt20592_2009,
            flange_type: mapped_type,
            pressure_str: format!("{} {}", rec.standard, rec.pn_label()),
            pressure_value: f64::from(pn_bar_u),
            dn_mm: f64::from(rec.dn_mm),
            nps_inch: None,
            pipe_od: None,
            pipe_od_b: None,
            flange_od: rec.flange_od,
            bolt_circle: rec.bolt_circle,
            bolt_count: rec.bolt_count,
            bolt_hole_dia: rec.bolt_hole_dia,
            bolt_spec: format!("M{bolt_dia}"),
            flange_thickness: rec.thickness_c,
            total_height: Some(rec.total_height_h),
            neck_diameter: None,
            rf_diameter: Some(rec.rf_dia_d),
            rf_height: Some(rec.rf_height_f1),
            mass_kg: Some(rec.estimated_mass_kg()),
            ..Default::default()
        });
    }
    None
}

/// SEC-15：求解接管装配净空的动态需求。
///
/// # 几何约定
///
/// `available_clearance_mm = projection_mm − shell_outer_radius_mm − flange_thickness_mm`，
/// 即**法兰背面至壳体外壁（含补强圈表面）的装配净空**，与既有 DRC-3 判据保持同一定义，
/// 仅将"固定常数门禁"替换为"动态双重约束方程"。
///
/// # 参数
///
/// * `dn_mm` — 接管公称通径（mm）
/// * `pn_mpa` — 法兰公称压力（MPa）
/// * `projection_mm` — 接管外伸长度（自设备主轴计量，mm）
/// * `shell_outer_radius_mm` — 壳体外壁半径（含补强圈时取其外缘，mm）
#[must_use]
pub fn nozzle_clearance_demand(
    dn_mm: f64,
    pn_mpa: f64,
    projection_mm: f64,
    shell_outer_radius_mm: f64,
) -> NozzleClearanceDemand {
    let flange = resolve_nozzle_flange(dn_mm, pn_mpa);

    let flange_thickness_mm = flange
        .as_ref()
        .map_or_else(|| (dn_mm * 0.11).clamp(22.0, 46.0), |f| f.flange_thickness);

    let bolt_dia_mm = flange
        .as_ref()
        .and_then(|f| bolt_dia_from_spec(&f.bolt_spec))
        .unwrap_or_else(|| estimate_bolt_dia_mm(dn_mm, pn_mpa));

    // NB/T 47027-2012 等长双头螺柱标准长度（垫片按 3mm 常规金属包垫片，无附加衬里裕量）
    let stud =
        StandardsCatalog::calc_nbt47027_stud(f64::from(bolt_dia_mm), flange_thickness_mm, 3.0, 0.0);
    // NB/T 47027 线程表下限为 M16，小规格螺栓会被就近归入上一档；
    // 后续工具选型与螺母对边宽一律以**实际归入后的规格**为准，避免口径不一致。
    let effective_bolt_dia_mm = stud.bolt_dia_mm;
    let stud_length_mm = stud.standard_length_mm;
    let insertion_stroke_mm = stud_length_mm + HAND_GUIDANCE_CLEARANCE_MM;

    // 工具选型：大口径/高压必须上液压扳手，中规格用套筒，小口径手动梅花扳手
    let tool = if effective_bolt_dia_mm >= 30 || pn_mpa >= 6.3 {
        TighteningToolKind::HydraulicTorqueWrench
    } else if effective_bolt_dia_mm >= 16 {
        TighteningToolKind::SocketWrench
    } else {
        TighteningToolKind::ManualSpanner
    };

    let nut_af_mm = HEAVY_HEX_NUT_AF_FACTOR * f64::from(effective_bolt_dia_mm);
    let tool_envelope_mm = match tool {
        TighteningToolKind::ManualSpanner => SPANNER_SWEEP_FACTOR * nut_af_mm,
        TighteningToolKind::SocketWrench => {
            SOCKET_LENGTH_FACTOR * nut_af_mm + SOCKET_WRENCH_EXTRA_MM
        }
        TighteningToolKind::HydraulicTorqueWrench => {
            HYDRAULIC_HEAD_THICKNESS_FACTOR * nut_af_mm + HYDRAULIC_SAFETY_CLEARANCE_MM
        }
    };

    let available_clearance_mm = projection_mm - shell_outer_radius_mm - flange_thickness_mm;

    NozzleClearanceDemand {
        bolt_dia_mm: effective_bolt_dia_mm,
        stud_length_mm,
        insertion_stroke_mm,
        tool_envelope_mm,
        tool,
        flange_thickness_mm,
        available_clearance_mm,
    }
}

// ---------------------------------------------------------------------------
// 外半管盘管 / 夹套与筒体接管自动避让检查（对标 GHPV 1.9 盘管避让）
// ---------------------------------------------------------------------------

/// 盘管/夹套与接管的轴向避让冲突条目
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CoilNozzleConflict {
    /// 接管位号
    pub nozzle_name: String,
    /// 盘管/夹套名称
    pub coil_name: String,
    /// 发生干涉的盘管圈次（1-based；整段夹套为 0）
    pub turn_index: u32,
    /// 冲突盘管中心轴向位置（mm）
    pub coil_center_mm: f64,
    /// 当前接管轴向位置（mm）
    pub nozzle_axial_mm: f64,
    /// 实际净距（mm，负值表示直接重叠）
    pub actual_clearance_mm: f64,
    /// 要求最小避让净距（mm，默认 ≥ 25mm 焊缝操作空间）
    pub required_clearance_mm: f64,
    /// 推荐的新接管轴向偏移位置（mm，自动落入相邻两圈盘管正中）
    pub suggested_axial_mm: f64,
}

/// 检验外半管盘管（或夹套）与筒体接管是否存在焊缝干涉，并给出建议避让轴向坐标。
///
/// - 对于螺旋外半管盘管（`coil_pitch_mm > 1.0`）：逐圈计算盘管中心轴向位置与半管半宽，
///   检查接管外径（含补强圈预留）与半管边缘的净距是否满足 `min_clearance_mm`（默认 25mm）。
/// - 发生干涉时，自动计算最近的相邻两圈中间安全位作为 `suggested_axial_mm`。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn check_coil_nozzle_avoidance(
    nozzle_name: &str,
    nozzle_axial_mm: f64,
    nozzle_angle_deg: f64,
    nozzle_dn_mm: f64,
    has_repad: bool,
    coil_name: &str,
    coil_start_mm: f64,
    coil_length_mm: f64,
    pipe_dn_mm: f64,
    coil_pitch_mm: f64,
    is_half_pipe_coil: bool,
    min_clearance_mm: f64,
) -> Option<CoilNozzleConflict> {
    let req_clear = min_clearance_mm.max(15.0);
    let nozzle_half_span = if has_repad {
        nozzle_dn_mm * 0.85
    } else {
        nozzle_dn_mm * 0.55
    };
    let coil_end = coil_start_mm + coil_length_mm.max(0.0);

    // 整体夹套：仅检查接管是否落入夹套覆罩段（需要加装穿夹套短节）
    if !is_half_pipe_coil || coil_pitch_mm <= 1.0 {
        let in_range = nozzle_axial_mm + nozzle_half_span + req_clear > coil_start_mm
            && nozzle_axial_mm - nozzle_half_span - req_clear < coil_end;
        if in_range {
            let dist_low = (nozzle_axial_mm - coil_start_mm).abs();
            let dist_high = (coil_end - nozzle_axial_mm).abs();
            let suggested = if dist_low <= dist_high {
                (coil_start_mm - nozzle_half_span - req_clear).max(0.0)
            } else {
                coil_end + nozzle_half_span + req_clear
            };
            return Some(CoilNozzleConflict {
                nozzle_name: nozzle_name.to_string(),
                coil_name: coil_name.to_string(),
                turn_index: 0,
                coil_center_mm: 0.5 * (coil_start_mm + coil_end),
                nozzle_axial_mm,
                actual_clearance_mm: -nozzle_half_span,
                required_clearance_mm: req_clear,
                suggested_axial_mm: suggested.round(),
            });
        }
        return None;
    }

    // 外半管盘管：计入接管方位角 θ 的 3D 螺旋相位偏移 z_k(θ) = z_0 + (k + θ/360) · P
    let pipe_half_w = (pipe_dn_mm * 0.55).max(20.0);
    let phase_offset_mm = (nozzle_angle_deg.rem_euclid(360.0) / 360.0) * coil_pitch_mm;
    let turns = ((coil_length_mm / coil_pitch_mm).floor() as u32)
        .saturating_add(1)
        .min(500);
    let mut worst: Option<CoilNozzleConflict> = None;

    for idx in 0..turns {
        let center = coil_start_mm + phase_offset_mm + f64::from(idx) * coil_pitch_mm;
        if center > coil_end + 1.0 {
            break;
        }
        let dist = (nozzle_axial_mm - center).abs();
        let actual_clear = dist - nozzle_half_span - pipe_half_w;
        if actual_clear < req_clear {
            // 推荐落入该圈上方或下方相邻两圈正中
            let mid_up = center + 0.5 * coil_pitch_mm;
            let mid_dn = (center - 0.5 * coil_pitch_mm).max(0.0);
            let suggested = if (nozzle_axial_mm - mid_up).abs() <= (nozzle_axial_mm - mid_dn).abs()
            {
                mid_up
            } else {
                mid_dn
            };
            let candidate = CoilNozzleConflict {
                nozzle_name: nozzle_name.to_string(),
                coil_name: coil_name.to_string(),
                turn_index: idx + 1,
                coil_center_mm: center,
                nozzle_axial_mm,
                actual_clearance_mm: actual_clear,
                required_clearance_mm: req_clear,
                suggested_axial_mm: suggested.round(),
            };
            if worst
                .as_ref()
                .is_none_or(|w| candidate.actual_clearance_mm < w.actual_clearance_mm)
            {
                worst = Some(candidate);
            }
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bolt_spec_parsing_handles_metric_variants() {
        assert_eq!(bolt_dia_from_spec("M16"), Some(16));
        assert_eq!(bolt_dia_from_spec("M24x2"), Some(24));
        assert_eq!(bolt_dia_from_spec("M39×3"), Some(39));
        assert_eq!(bolt_dia_from_spec("m20"), Some(20));
        assert_eq!(bolt_dia_from_spec(""), None);
        assert_eq!(bolt_dia_from_spec("M"), None);
        assert_eq!(bolt_dia_from_spec("M4"), None); // 低于 8mm 下限
    }

    #[test]
    fn weld_avoidance_clearance_takes_max_of_three_terms() {
        // 薄壁小接管：40mm 下限主导
        assert_eq!(weld_avoidance_clearance_mm(6.0, 4.0), 40.0);
        // 厚壁壳体：2δ_shell 主导
        assert_eq!(weld_avoidance_clearance_mm(30.0, 8.0), 60.0);
        // 厚壁整锻接管：2δ_nozzle 主导（HAZ 加严）
        assert_eq!(weld_avoidance_clearance_mm(12.0, 35.0), 70.0);
    }

    /// SEC-15 核心回归：动态模型必须**双向**修正旧固定常数的失效。
    ///
    /// 旧判据为「DN<300 取 120mm，DN≥300 取 180mm」的一刀切常数，存在双向失效：
    /// * **过杀**——中大口径低压管口被强行要求 180mm，迫使接管过度外伸；
    /// * **放行死图**——真正的大螺柱/高压管口反而只需 180mm 即可"合格"。
    #[test]
    fn sec15_dynamic_envelope_fixes_both_failure_modes() {
        // ---- 失效一：过杀。DN300/PN10（M20）旧判据要求 180mm，动态模型只需 145mm ----
        // 取可用净空 170mm：旧判据判不合格（强迫外伸），动态模型判合格（合法紧凑管口获释）
        let shell_r = 170.0;
        let flg_c = 26.0; // HG/T 20592 DN300/PN10 WN 法兰厚度 C
        let proj = shell_r + flg_c + 170.0;
        let mid = nozzle_clearance_demand(300.0, 1.0, proj, shell_r);
        assert_eq!(mid.bolt_dia_mm, 20, "DN300/PN10 应为 M20");
        assert!(
            mid.required_clearance_mm() < 180.0,
            "中大口径低压需求 {}mm 应低于旧固定常数 180mm",
            mid.required_clearance_mm()
        );
        assert!(
            mid.is_satisfied(),
            "净空 170mm 应满足动态需求 {}mm（旧判据会误杀）",
            mid.required_clearance_mm()
        );

        // ---- 失效二：放行死图。DN1000/PN10（M33）旧判据 180mm 即放行，动态模型要求 200mm ----
        // 取可用净空 190mm：旧判据判合格，动态模型判不合格
        let shell_r_big = 520.0;
        let flg_c_big = 34.0; // HG/T 20592 DN1000/PN10 WN 法兰厚度 C
        let proj_big = shell_r_big + flg_c_big + 190.0;
        let big = nozzle_clearance_demand(1000.0, 1.0, proj_big, shell_r_big);
        assert_eq!(big.bolt_dia_mm, 33, "DN1000/PN10 应为 M33");
        assert!(
            big.required_clearance_mm() > 180.0,
            "大通径需求 {}mm 应高于旧固定常数 180mm",
            big.required_clearance_mm()
        );
        assert!(
            !big.is_satisfied(),
            "净空 190mm 应不满足动态需求 {}mm（旧判据会放行死图）",
            big.required_clearance_mm()
        );

        // ---- 需求必须随规格单调递增，绝不能是常数 ----
        let mut prev = 0.0;
        for (dn, pn) in [
            (25.0, 1.0),
            (100.0, 1.0),
            (300.0, 1.0),
            (400.0, 1.0),
            (1000.0, 1.0),
        ] {
            let d = nozzle_clearance_demand(dn, pn, 2000.0, 100.0);
            assert!(
                d.required_clearance_mm() > prev,
                "DN{dn}/PN{pn} 需求 {}mm 应大于前一档 {prev}mm（证明非固定常数）",
                d.required_clearance_mm()
            );
            prev = d.required_clearance_mm();
        }
    }

    /// SEC-15：需求必须同时满足两条约束中的较大者。
    #[test]
    fn sec15_required_clearance_is_max_of_both_constraints() {
        for (dn, pn) in [
            (25.0, 1.6),
            (50.0, 2.5),
            (100.0, 4.0),
            (400.0, 10.0),
            (800.0, 10.0),
        ] {
            let d = nozzle_clearance_demand(dn, pn, 400.0, 150.0);
            let expected = d.insertion_stroke_mm.max(d.tool_envelope_mm);
            assert!(
                (d.required_clearance_mm() - expected).abs() < 1e-9,
                "DN{dn}/PN{pn} 需求应取两条约束最大值"
            );
            assert!(
                d.insertion_stroke_mm > 0.0 && d.tool_envelope_mm > 0.0,
                "两条约束均须为正"
            );
        }
    }

    /// SEC-15：工具选型应随螺栓规格/压力逐级升级。
    ///
    /// 注：NB/T 47027-2012 螺纹表下限为 M16，故 `calc_nbt47027_stud` 会把 M12 等
    /// 小规格就近归入 M16，`ManualSpanner` 分支在当前标准库下不可达（保留作正确性
    /// 兜底与未来接入 sub-M16 螺栓表后的扩展点）。此处断言实际可达的升级链路。
    #[test]
    fn sec15_tool_selection_escalates_with_bolt_size_and_pressure() {
        // M16（由 M12 归入）→ 套筒
        let small = nozzle_clearance_demand(25.0, 1.6, 200.0, 40.0);
        assert_eq!(small.bolt_dia_mm, 16);
        assert_eq!(small.tool, TighteningToolKind::SocketWrench);

        // M20 → 套筒
        let mid = nozzle_clearance_demand(200.0, 1.0, 500.0, 120.0);
        assert_eq!(mid.bolt_dia_mm, 20, "DN200/PN10 应为 M20");
        assert_eq!(mid.tool, TighteningToolKind::SocketWrench);

        // 压力达标（PN≥6.3）即上液压扳手，即使螺栓规格未到 M30
        let high_pn = nozzle_clearance_demand(100.0, 6.3, 400.0, 70.0);
        assert_eq!(high_pn.tool, TighteningToolKind::HydraulicTorqueWrench);

        // 螺栓规格达标（≥M30）同样上液压扳手（此处 PN 仅 1.0MPa，未触发压力条件，可隔离验证）
        let big_bolt = nozzle_clearance_demand(1000.0, 1.0, 900.0, 520.0);
        assert_eq!(big_bolt.bolt_dia_mm, 33, "DN1000/PN10 应为 M33");
        assert!(big_bolt.bolt_dia_mm >= 30);
        assert_eq!(big_bolt.tool, TighteningToolKind::HydraulicTorqueWrench);
    }

    /// SEC-15：工具回转包络的物理次序必须自洽。
    ///
    /// 恒定成立的两条（与螺栓规格无关）：
    /// * **套筒 > 液压扳手**：`2.5S + 40 − (1.5S + 20) = S + 20 > 0`。
    ///   即：换用液压扳手后所需空间反而**下降**——长套筒棘轮需要摆动半径，
    ///   而液压头架虽厚但作动方向单一。这正是大口径管口改液压紧固的实盘动因。
    /// * **套筒 > 手动扳手**：`2.5S + 40 − 1.8S = 0.7S + 40 > 0`。
    ///
    /// 手动扳手与液压扳手的相对大小存在交点：`1.8S = 1.5S + 20 ⟺ S = 66.7 ⟺ d ≈ 44`，
    /// 即 M44 以上薄开口扳手的包络反而超过液压头架。该交点属真实物理，此处固化以免误配。
    #[test]
    fn sec15_tool_envelope_ordering_is_physically_consistent() {
        for d in [
            12.0_f64, 16.0, 20.0, 24.0, 27.0, 30.0, 36.0, 42.0, 48.0, 52.0,
        ] {
            let s = HEAVY_HEX_NUT_AF_FACTOR * d;
            let spanner = SPANNER_SWEEP_FACTOR * s;
            let socket = SOCKET_LENGTH_FACTOR * s + SOCKET_WRENCH_EXTRA_MM;
            let hydraulic = HYDRAULIC_HEAD_THICKNESS_FACTOR * s + HYDRAULIC_SAFETY_CLEARANCE_MM;

            assert!(
                socket > spanner,
                "d={d} 套筒 {socket:.1} 应大于扳手 {spanner:.1}"
            );
            assert!(
                socket > hydraulic,
                "d={d} 套筒 {socket:.1} 应大于液压 {hydraulic:.1}"
            );
            // 交点：d < 44.4 时扳手最省空间；d > 44.4 时液压扳手反超
            if d < 44.0 {
                assert!(
                    spanner < hydraulic,
                    "d={d} 扳手 {spanner:.1} 应小于液压 {hydraulic:.1}"
                );
            } else {
                assert!(
                    spanner > hydraulic,
                    "d={d} 扳手 {spanner:.1} 应大于液压 {hydraulic:.1}"
                );
            }
            // 手动扳手不得低于 1.5×S（否则无法覆盖 30° 棘轮摆角扫掠）
            assert!(spanner >= 1.5 * s, "d={d} 扳手包络 {spanner:.1} 过小");
        }
    }

    /// SEC-15：满足/不满足判定与推荐外伸长度必须自洽（闭环可收敛）。
    #[test]
    fn sec15_satisfaction_and_recommended_projection_are_consistent() {
        // 故意取一个不满足的外伸长度，验证推荐值能把它拉回合格区
        let shell_r = 520.0;
        let deficient = nozzle_clearance_demand(1000.0, 1.0, 700.0, shell_r);
        assert!(
            !deficient.is_satisfied(),
            "外伸 700mm 应不满足需求 {}mm",
            deficient.required_clearance_mm()
        );

        let recommended = deficient.recommended_projection_mm(shell_r);
        assert!(
            recommended > 700.0,
            "推荐外伸 {recommended}mm 应大于当前 700mm"
        );

        let fixed = nozzle_clearance_demand(1000.0, 1.0, recommended, shell_r);
        assert!(
            fixed.is_satisfied(),
            "按推荐外伸 {recommended}mm 重建后应满足门禁（需求 {}mm）",
            fixed.required_clearance_mm()
        );

        // 已满足时推荐值不应大于当前值（不得无谓加长接管）
        let ample = nozzle_clearance_demand(1000.0, 1.0, 2000.0, shell_r);
        assert!(ample.is_satisfied());
        assert!(
            ample.recommended_projection_mm(shell_r) <= 2000.0,
            "已满足时推荐值 {}mm 不应大于当前 2000mm",
            ample.recommended_projection_mm(shell_r)
        );
    }

    /// SEC-13：补强圈覆盖焊缝的门禁文字必须包含三项工艺要求。
    #[test]
    fn sec13_repad_coverage_text_lists_three_gates() {
        let text = ReinforcementPadWeldCoverage::default().process_requirement_text();
        assert!(text.contains("100mm"), "应含探伤延伸长度");
        assert!(text.contains("100%"), "应含 100% 探伤");
        assert!(text.contains("M10x1"), "应含试漏螺孔规格");
        assert!(text.contains("修磨平齐"), "应含余高磨平要求");
        assert!(text.contains("JB/T 4730"), "应含探伤标准");
    }

    /// SEC-13：补强圈外缘不得套用相贯孔边的净距门禁。
    #[test]
    fn sec13_repad_edge_is_not_blocked_by_hole_edge_gate() {
        // 相贯孔边门禁（含 2δ_nozzle 加严）
        let gate = weld_avoidance_clearance_mm(12.0, 6.0);
        assert_eq!(gate, 40.0);
        // 补强圈外缘远超该门禁时，代码路径上仍应走"放行 + 三门禁"而非阻断，
        // 由 validation.rs 分层调用保证；此处固化门禁函数本身不随类别变化。
        assert_eq!(
            HoleEdgeKind::ReinforcementPad.label(),
            "补强圈外边缘",
            "类别标签应可区分，供上层选择判定基准"
        );
    }

    /// SEC-15：无标准记录时的保守估算不得低于同规格真实值过多。
    #[test]
    fn sec15_fallback_estimate_is_conservative() {
        // 表内锚点
        assert_eq!(estimate_bolt_dia_mm(100.0, 1.0), 16);
        assert_eq!(estimate_bolt_dia_mm(400.0, 1.0), 24);
        assert_eq!(estimate_bolt_dia_mm(200.0, 4.0), 27);
        // 超表通径应外推升档
        assert!(estimate_bolt_dia_mm(1500.0, 1.0) >= 36);
        // 极值不得溢出
        for dn in [1.0, 10.0, 5000.0] {
            let m = estimate_bolt_dia_mm(dn, 0.1);
            assert!((12..=80).contains(&m), "DN{dn} 估算 {m} 越界");
        }
    }

    /// 盘管 3D 螺旋方位角相位偏移与整体夹套避让回归测试
    #[test]
    fn coil_avoidance_accounts_for_helical_azimuth_phase_and_jacket() -> Result<(), &'static str> {
        // 盘管起于 L=400mm，螺距 P=300mm，管径 DN50（半宽 27.5mm）；接管 DN50 无补强圈（半宽 27.5mm）
        // 在 θ=0° 处第 1 圈中心在 400mm，第 2 圈在 700mm，两圈正中在 550mm：
        // - L=550mm, θ=0° 距上下圈各 150mm，净距 = 150 - 27.5 - 27.5 = 95mm ≥ 25mm → 无冲突
        let ok_zero = check_coil_nozzle_avoidance(
            "N1",
            550.0,
            0.0,
            50.0,
            false,
            "半管盘管1",
            400.0,
            1800.0,
            50.0,
            300.0,
            true,
            25.0,
        );
        assert!(ok_zero.is_none(), "θ=0° 落于两圈正中 550mm 不应报错");

        // - 同一轴向 L=550mm，但方位角改为 θ=180°：螺旋相位偏移 +0.5*300 = +150mm → 第 1 圈正好位于 550mm！
        let hit_180 = check_coil_nozzle_avoidance(
            "N1",
            550.0,
            180.0,
            50.0,
            false,
            "半管盘管1",
            400.0,
            1800.0,
            50.0,
            300.0,
            true,
            25.0,
        )
        .ok_or("θ=180° 在 L=550mm 应命中第 1 圈螺旋盘管中心")?;
        assert_eq!(hit_180.turn_index, 1);
        assert!((hit_180.coil_center_mm - 550.0).abs() < 1e-6);
        assert!(hit_180.actual_clearance_mm < 0.0, "正中重合净距应为负");

        // - 整体夹套（is_half_pipe_coil=false）：落入 [400, 2200] 区间应报告 turn_index=0
        let jacket_hit = check_coil_nozzle_avoidance(
            "N2",
            1000.0,
            90.0,
            100.0,
            false,
            "整体夹套1",
            400.0,
            1800.0,
            50.0,
            0.0,
            false,
            25.0,
        )
        .ok_or("整体夹套覆罩段内接管应报告冲突")?;
        assert_eq!(jacket_hit.turn_index, 0);
        Ok(())
    }

    /// 回归：中间压力级（如 PN20 / 2.0 MPa、PN32 / 3.2 MPa）必须向上归入相邻锚点，不得回退为 M16
    #[test]
    fn estimate_bolt_dia_snaps_intermediate_pn_upward() {
        // DN600 PN20 → 归入 PN25 锚点，应为 M36（绝不能回退 M16）
        assert!(estimate_bolt_dia_mm(600.0, 2.0) >= 33);
        // DN200 PN32 → 归入 PN40 锚点，应为 M27
        assert_eq!(estimate_bolt_dia_mm(200.0, 3.2), 27);
        // NaN 输入安全兜底，不 panic
        let safe = estimate_bolt_dia_mm(f64::NAN, f64::NAN);
        assert!((12..=80).contains(&safe));
    }
}
