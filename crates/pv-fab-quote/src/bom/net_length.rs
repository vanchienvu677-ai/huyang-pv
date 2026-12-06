//! 接管净长 `Lnet` 与管材重量唯一口径（第 2A 批接管净长铁证落地）
//!
//! # 缺陷根因（2026-12-06 法兰与接管 BOM 专项审核第三节）
//!
//! 历史 BOM/报价把接管切管长度直接写成外伸高度 `P`（从设备基准面量至密封面），
//! 导致管材采购量与管重虚高：DN1000 筒体 + DN100 PN16 WN(B 系) + P=700 mm 时
//! 真实净长仅 `148 mm`，而 BOM 文本标 `L=700`，管重按几何口径约 3.39 kg（超计 52%）。
//!
//! # 统一净长定义（对齐审核报告修复公式）
//!
//! 以管口安装轴为参数化方向：
//! - `P`：密封面坐标（外伸高度，径向口自壳体轴线、轴向口自切线焊缝面计量）；
//! - `s_i`：该轴与母壳**内表面**的交点坐标（筒体径向 `Ri`、切向偏心 `sqrt(Ri²-E²)`、
//!   锥壳局部半径、椭圆封头 `sf + Di/4 - t/2`、球形/碟形封头 `sf + Ri球面`、球壳 `Ri`）；
//! - `h_f`：法兰型式标准轴向尺寸：WN/LWN 取总高 `H`（查表缺失时回退盘厚 `C`，
//!   不得猜值）；SO/PL 与其他型式按管端抵法兰背面口径取 `C`；
//! - `L2`：接管内伸长度。
//!
//! ```text
//! Lnet = P - s_i - h_f + L2
//! ```
//!
//! 管材净重唯一式：`W = ρ · π/4 · (OD² - ID²) · Lnet`（OD 取 A/B 配管系列标准外径，
//! 查无表值时回退 `DN + 2t` 口径）。毛坯切割余量（相贯鱼嘴口弧高 + 坡口余量）
//! 作为独立工艺量展示，不混入净长与净重。

use pv_model::MainComponentKind;
use pv_standards::StandardsCatalog;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 接管净长统一计算入参（结构体聚合，避免超长参数列表）
#[derive(Debug, Clone, Copy)]
pub struct NozzleNetLengthInput<'a> {
    /// 母壳主构件型别（提供内表面几何上下文）
    pub parent_kind: &'a MainComponentKind,
    /// 接管在母壳上的轴向偏移（mm，锥壳/裙座变径取局部半径用）
    pub axial_offset_mm: f64,
    /// 母壳内半径兜底值（mm，非变径壳体直传 `Ri`）
    pub fallback_parent_inner_radius_mm: f64,
    /// 接管公称直径 DN（mm）
    pub dn_mm: f64,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: f64,
    /// 外伸高度 P（mm，密封面坐标）
    pub projection_mm: f64,
    /// 内伸长度 L2（mm）
    pub internal_projection_mm: f64,
    /// 切向偏心距 E（mm）
    pub eccentricity_mm: f64,
    /// 接管与壳体轴线夹角 α（度，90 为正交）
    pub tilt_angle_deg: f64,
    /// 法兰型式代号（WN/SO/PL/LWN 等；无法兰传 `None`）
    pub flange_type: Option<&'a str>,
    /// 法兰标准总高 H（mm；查无记录传 `None`）
    pub flange_total_height_h_mm: Option<f64>,
    /// 法兰盘厚 C（mm）
    pub flange_thickness_c_mm: f64,
    /// 是否 B 系列（II 系）配管外径
    pub pipe_series_b: bool,
    /// 管材密度（kg/m³；<=100 视为未知，净重回 0 由调用方兜底）
    pub density_kg_m3: f64,
}

/// 接管净长与管材重量统一计算结果
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleNetLengthResult {
    /// 设计切管净长 `Lnet`（mm，自母壳内壁齐平端到焊端/插入端的名义轴向长度）
    pub net_length_mm: f64,
    /// 按净长与实际系列截面计算的管材净重（kg，不含法兰/垫片/螺栓；密度未知时为 0）
    pub pipe_net_weight_kg: f64,
    /// 毛坯切割余量（mm，相贯鱼嘴口弧高 + 坡口余量，独立展示不进净重）
    pub blank_cutting_margin_mm: f64,
    /// 实际采用的接管外径 OD（mm，A/B 系列标准值或回退值）
    pub pipe_od_mm: f64,
    /// 净长扣减明细（供 BOM 备注与审计追溯）
    pub breakdown: NozzleNetLengthBreakdown,
}

/// 净长扣减明细（逐项展示 `Lnet = P - s_i - h_f + L2` 的来源）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleNetLengthBreakdown {
    /// 密封面坐标 `P`（外伸高度，mm）
    pub face_plane_mm: f64,
    /// 母壳内表面交点 `s_i`（mm）
    pub shell_inner_intersect_mm: f64,
    /// 法兰轴向占用 `h_f`（mm，WN/LWN 总高 H；SO/PL 为盘厚 C；无法兰为 0）
    pub flange_axial_mm: f64,
    /// 内伸长度 L2（mm）
    pub internal_projection_mm: f64,
}

/// 锥壳/裙座变径母壳在给定轴向偏移处的局部内半径（mm，与内核同式只读推导）
#[must_use]
fn local_parent_inner_radius_mm(
    kind: &MainComponentKind,
    axial_offset_mm: f64,
    fallback_r: f64,
) -> f64 {
    match kind {
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            length_mm,
            ..
        } => {
            let t = (axial_offset_mm / length_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (d1_mm + (d2_mm - d1_mm) * t)
        }
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            height_mm,
            ..
        } => {
            let t = (axial_offset_mm / height_mm.max(1.0)).clamp(0.0, 1.0);
            0.5 * (bottom_diameter_mm + (top_diameter_mm - bottom_diameter_mm) * t)
        }
        _ => fallback_r,
    }
}

/// 母壳内半径兜底值（mm）：按主构件型别取内径一半，供净长计算入口调用
#[must_use]
pub fn parent_fallback_inner_radius_mm(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm, ..
        }
        | MainComponentKind::SphereShell {
            inner_diameter_mm, ..
        }
        | MainComponentKind::EllipticalHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm, ..
        }
        | MainComponentKind::ExpansionJoint {
            inner_diameter_mm, ..
        } => inner_diameter_mm * 0.5,
        MainComponentKind::TankRoof { diameter_mm, .. }
        | MainComponentKind::TankBottom { diameter_mm, .. } => diameter_mm * 0.5,
        MainComponentKind::FlatCover {
            outer_diameter_mm, ..
        } => outer_diameter_mm * 0.5,
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm, ..
        } => inner_diameter_mm * 0.5,
        MainComponentKind::Gasket {
            inner_diameter_mm, ..
        } => inner_diameter_mm * 0.5,
        MainComponentKind::Tubesheet {
            outer_diameter_mm, ..
        } => outer_diameter_mm * 0.5,
        _ => 0.0,
    }
}

/// 母壳内表面沿接管安装轴的交点 `s_i`（mm）
///
/// 以「从壳体中心轴（径向口）/切线焊缝面（轴向口）到内壁沿接管轴向距离」表达：
/// - 筒体/锥壳/裙座径向口：`Ri`；切向偏心 E 时 `sqrt(Ri² - E²)`；
/// - 椭圆封头轴向口（2:1 标准型）：内曲面顶点深度 `sf + Di/4`，偏心口曲面段
///   按 `hi·sqrt(1-(2E/Di)²)` 缩短（直边段不扣）；
/// - 球形/碟形封头轴向口：`sf + 曲面净高`（与 pv-model 封头体积公式同源）；
/// - 球壳径向/轴向口：`Ri`；
/// - 平盖轴向口：`t`；
/// - 斜交口（α≠90°）：内壁交点沿斜轴放大 `1/sin(α)`。
#[must_use]
pub fn shell_inner_intersect_mm(
    parent_kind: &MainComponentKind,
    axial_offset_mm: f64,
    eccentricity_mm: f64,
    tilt_angle_deg: f64,
    fallback_parent_radius_mm: f64,
) -> f64 {
    // 母壳局部内半径（锥壳/裙座按轴向位置取变径值；与内核同式只读推导，
    // 不消费 pv-kernel pub(crate) 内部函数，避免跨批改动内核接口）
    let local_r =
        local_parent_inner_radius_mm(parent_kind, axial_offset_mm, fallback_parent_radius_mm);
    // 斜交修正：安装轴与内壁法向夹角 → 交点距离放大 1/sin(α)
    let tilt_rad = tilt_angle_deg.clamp(30.0, 150.0).to_radians();
    let sin_t = tilt_rad.sin().max(0.25);
    let base = match parent_kind {
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            straight_flange_mm,
            ..
        } => {
            // 2:1 标准椭圆封头：内曲面高度 hi = Di/4（内壁口径，不再扣 t/2——名义
            // 厚度是成形补偿量，内曲面深度以 Di/4 为准）；切向偏心 E 只缩曲面段、
            // 不动直边段：h(E) = hi·sqrt(1-(2E/Di)²)，杜绝弦长式 sqrt(R²-E²)
            // 误扣直边段导致净长虚短
            let hi = inner_diameter_mm * 0.25;
            let e = eccentricity_mm.abs();
            let k = if *inner_diameter_mm > 0.0 {
                let q = 2.0 * e / *inner_diameter_mm;
                (1.0 - q * q).max(0.0).sqrt()
            } else {
                0.0
            };
            (straight_flange_mm + hi * k).max(0.0)
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            ..
        } => {
            // 球形/碟形/球冠封头：内曲面净高与 pv-model 封头体积公式同源
            // （半球 Di/2 / 碟形折边几何 / 球冠矢高），禁止直代球面内半径
            // `crown_radius_mm`——其量纲是曲率半径（≈Di/2~Di），直代会把
            // 顶点深度放大数倍、净长被扣成 0
            let dome_h = pv_model::spherical_head_dome_height_mm(
                *head_kind,
                *inner_diameter_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            (straight_flange_mm + dome_h).max(0.0)
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm, ..
        } => inner_diameter_mm * 0.5,
        MainComponentKind::FlatCover { thickness_mm, .. } => thickness_mm.max(0.0),
        _ => local_r,
    };
    // 切向偏心 E 使径向交点缩短为 sqrt(R² - E²)（仅回转壳径向口）
    let ecc = eccentricity_mm.abs();
    let chord = if base > ecc
        && matches!(
            parent_kind,
            MainComponentKind::Cylinder { .. }
                | MainComponentKind::Cone { .. }
                | MainComponentKind::Skirt { .. }
                | MainComponentKind::SphereShell { .. }
        ) {
        (base * base - ecc * ecc).sqrt()
    } else {
        base
    };
    (chord / sin_t).max(0.0)
}

/// 法兰轴向占用 `h_f`（mm）：WN/LWN 取标准总高 H；查表缺失与其他型式（SO/PL 等）
/// 按管端抵法兰背面口径取盘厚 C（保守，不多扣，禁止猜值）。
#[must_use]
pub fn flange_axial_occupancy_mm(
    flange_type: &str,
    flange_total_height_h_mm: Option<f64>,
    flange_thickness_c_mm: f64,
) -> f64 {
    let t = flange_type.trim();
    let is_weld_neck = t.eq_ignore_ascii_case("WN") || t.eq_ignore_ascii_case("LWN");
    if is_weld_neck
        && let Some(h) = flange_total_height_h_mm
        && h > 0.0
    {
        return h;
    }
    flange_thickness_c_mm.max(0.0)
}

/// 统一接管净长与管材净重计算入口（BOM 明细 / 采购汇总 / 14 列报价共用唯一口径）
#[must_use]
pub fn nozzle_net_length_and_weight(input: &NozzleNetLengthInput<'_>) -> NozzleNetLengthResult {
    let s_i = shell_inner_intersect_mm(
        input.parent_kind,
        input.axial_offset_mm,
        input.eccentricity_mm,
        input.tilt_angle_deg,
        input.fallback_parent_inner_radius_mm,
    );
    let h_f = input
        .flange_type
        .map(|ft| {
            flange_axial_occupancy_mm(
                ft,
                input.flange_total_height_h_mm,
                input.flange_thickness_c_mm,
            )
        })
        .unwrap_or(0.0);
    let l2 = input.internal_projection_mm.max(0.0);
    let lnet = (input.projection_mm - s_i - h_f + l2).max(0.0);

    // 实际接管外径：优先 A/B 系列标准表（法兰标准原表），回退 DN+2t 几何口径
    let dn_u = input.dn_mm.round().max(0.0) as u32;
    let series = if input.pipe_series_b {
        pv_standards::PipeSeries::SeriesB
    } else {
        pv_standards::PipeSeries::SeriesA
    };
    let std_od = StandardsCatalog::lookup_pipe_od_by_series(dn_u, series);
    let od = std_od.unwrap_or(input.dn_mm + 2.0 * input.wall_thickness_mm);
    let id = (od - 2.0 * input.wall_thickness_mm).max(1.0);

    // 管材净重：ρ · π/4 · (OD² - ID²) · Lnet（mm² → m²，mm → m；密度未知时净重 0）
    let rho = if input.density_kg_m3 > 100.0 {
        input.density_kg_m3
    } else {
        0.0
    };
    let area_m2 = std::f64::consts::FRAC_PI_4 * ((od * od - id * id) / 1.0e6);
    let wt = area_m2 * (lnet / 1000.0) * rho;

    // 毛坯切割余量：相贯鱼嘴口弧高（鞍口落差）+ 5 mm 坡口余量（独立展示，不进净重）
    let margin = if matches!(
        input.parent_kind,
        MainComponentKind::Cylinder { .. } | MainComponentKind::Cone { .. }
    ) && (input.tilt_angle_deg - 90.0).abs() < 1.0
    {
        let r_nozzle = input.dn_mm * 0.5;
        let saddle_drop = s_i - (s_i * s_i - r_nozzle * r_nozzle).max(0.0).sqrt();
        saddle_drop.max(0.0) + 5.0
    } else {
        5.0
    };

    NozzleNetLengthResult {
        net_length_mm: lnet,
        pipe_net_weight_kg: wt.max(0.0),
        blank_cutting_margin_mm: margin,
        pipe_od_mm: od,
        breakdown: NozzleNetLengthBreakdown {
            face_plane_mm: input.projection_mm,
            shell_inner_intersect_mm: s_i,
            flange_axial_mm: h_f,
            internal_projection_mm: l2,
        },
    }
}
