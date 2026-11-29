//! GB/T 985.1-2008 / GB/T 985.2-2008 坡口截面积与分层解析积分引擎
//!
//! - 提供精确的解析几何截面积公式框架（I形 / 单V形 / X形 / 单U形 / 双U形 / 角焊缝），
//!   并通过 `pv_standards::recommend_gb985_geometry` 查表获取 `assets/standards/gb985_grooves.json`
//!   中录入的 GB/T 985.1-2008 / GB/T 985.2-2008 官方推荐坡口参数。
//! - 所有坡口几何参数（根部间隙 b、钝边 p、坡口角度 α、余高 h、U 形根部半径 R 等）支持
//!   查表自动构造（`GrooveParams::from_gb985`）或由 `GrooveTemplateProfile` / 调用方显式传入。

use crate::error::FabQuoteError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 坡口型式（覆盖 GB/T 985.1 / GB/T 985.2 常用容器坡口与角焊缝）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum GrooveType {
    /// I 形对接坡口（不开坡口，薄壁）
    SquareI,
    /// 带钝边单 V 形坡口
    SingleV,
    /// 带钝边对称 / 非对称 X 形（双 V）坡口
    DoubleX,
    /// 带钝边单 U 形坡口
    SingleU,
    /// 带钝边双 U 形坡口
    DoubleU,
    /// 单面角焊缝（接管 / 补强圈 / 加强圈 / 鞍座）
    FilletSingle,
    /// 双面角焊缝
    FilletDouble,
}

impl GrooveType {
    /// 映射为 `assets/standards/gb985_grooves.json` 中的坡口标准检索键
    #[must_use]
    pub const fn gb985_key(self) -> &'static str {
        match self {
            Self::SquareI => "SquareI",
            Self::SingleV => "SingleV",
            Self::DoubleX => "DoubleX",
            Self::SingleU => "SingleU",
            Self::DoubleU => "DoubleU",
            Self::FilletSingle => "FilletSingle",
            Self::FilletDouble => "FilletDouble",
        }
    }
}

/// 坡口几何参数（mm / 度）
///
/// 坡口标准几何参数支持通过 `GrooveParams::from_gb985` 按厚度区间自动查 `assets/standards/gb985_grooves.json` 获取，
/// 也可由调用方或 `PricingProfile` 显式覆盖配置。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GrooveParams {
    /// 坡口型式
    pub groove_type: GrooveType,
    /// 母材名义厚度 δ（mm）
    pub thickness_mm: f64,
    /// 根部间隙 b（mm）
    pub root_gap_mm: f64,
    /// 钝边高度 p（mm）
    pub root_face_mm: f64,
    /// 坡口总夹角 α（deg，如单 V 60° 表示单边 30°；U 形表示双边坡口总角 2β）
    pub groove_angle_deg: f64,
    /// 正面余高 h_cap（mm）
    pub cap_height_mm: f64,
    /// 盖面单边增宽 e（mm，焊缝表面宽度 B = 坡口上口宽 + 2*e）
    pub cap_extra_width_per_side_mm: f64,
    /// 是否为双面焊（影响背面封底余高计算）
    pub double_sided: bool,
    /// 背面封底焊宽（mm，仅单 V / 单 U / I 形双面焊有效）
    pub back_cap_width_mm: f64,
    /// 背面封底余高（mm）
    pub back_cap_height_mm: f64,
    /// X 形 / 双 U 形正面深度占净坡口深度比例（0.5 = 对称，0.6 = 非对称 6:4）
    pub front_depth_ratio: f64,
    /// U 形坡口根部圆弧半径 R（mm）
    pub u_root_radius_mm: f64,
    /// 背清根槽深（mm，0 表示不清根）
    pub back_gouge_depth_mm: f64,
    /// 背清根槽宽（mm，0 表示不清根）
    pub back_gouge_width_mm: f64,
    /// 角焊缝焊脚尺寸 K（mm）
    pub fillet_leg_mm: f64,
    /// 角焊缝加强/凸度系数（平角焊 = 1.0，凸面角焊 > 1.0）
    pub fillet_convexity_factor: f64,
}

impl GrooveParams {
    /// 依据 GB/T 985.1-2008 / GB/T 985.2-2008 标准厚度区间表自动构造坡口参数
    ///
    /// - `standard_filter`: 可选 `"985.1"`（手工焊/气保焊/TIG）或 `"985.2"`（埋弧焊），传 `None` 按默认优先级匹配；
    /// - 余高 `cap_height_mm` 与盖面增宽 `cap_extra_width_per_side_mm` 由工艺配置显式提供；
    /// - 当母材厚度超出该坡口型式标准适用区间时返回 `None`。
    #[must_use]
    pub fn from_gb985(
        standard_filter: Option<&str>,
        groove_type: GrooveType,
        thickness_mm: f64,
        cap_height_mm: f64,
        cap_extra_width_per_side_mm: f64,
        fillet_convexity_factor: f64,
    ) -> Option<Self> {
        if matches!(
            groove_type,
            GrooveType::FilletSingle | GrooveType::FilletDouble
        ) {
            return Some(Self::fillet(
                groove_type == GrooveType::FilletDouble,
                thickness_mm.max(3.0),
                fillet_convexity_factor,
            ));
        }
        let rec = pv_standards::recommend_gb985_geometry(
            standard_filter,
            groove_type.gb985_key(),
            thickness_mm,
        )?;
        let double_sided =
            matches!(groove_type, GrooveType::DoubleX | GrooveType::DoubleU) || rec.double_sided;
        Some(Self {
            groove_type,
            thickness_mm,
            root_gap_mm: rec.root_gap_mm,
            root_face_mm: rec.root_face_mm,
            groove_angle_deg: rec.total_groove_angle_deg,
            cap_height_mm,
            cap_extra_width_per_side_mm,
            double_sided,
            back_cap_width_mm: 0.0,
            back_cap_height_mm: if double_sided { cap_height_mm } else { 0.0 },
            front_depth_ratio: if matches!(groove_type, GrooveType::DoubleX | GrooveType::DoubleU) {
                0.5
            } else {
                1.0
            },
            u_root_radius_mm: rec.u_root_radius_mm,
            back_gouge_depth_mm: 0.0,
            back_gouge_width_mm: 0.0,
            fillet_leg_mm: 0.0,
            fillet_convexity_factor: 1.0,
        })
    }

    /// 构造标准单 V 坡口参数（所有几何参数显式传入）
    #[must_use]
    pub const fn single_v(
        thickness_mm: f64,
        root_gap_mm: f64,
        root_face_mm: f64,
        groove_angle_deg: f64,
        cap_height_mm: f64,
        cap_extra_width_per_side_mm: f64,
    ) -> Self {
        Self {
            groove_type: GrooveType::SingleV,
            thickness_mm,
            root_gap_mm,
            root_face_mm,
            groove_angle_deg,
            cap_height_mm,
            cap_extra_width_per_side_mm,
            double_sided: false,
            back_cap_width_mm: 0.0,
            back_cap_height_mm: 0.0,
            front_depth_ratio: 1.0,
            u_root_radius_mm: 0.0,
            back_gouge_depth_mm: 0.0,
            back_gouge_width_mm: 0.0,
            fillet_leg_mm: 0.0,
            fillet_convexity_factor: 1.0,
        }
    }

    /// 构造角焊缝参数
    #[must_use]
    pub const fn fillet(
        double_sided: bool,
        fillet_leg_mm: f64,
        fillet_convexity_factor: f64,
    ) -> Self {
        Self {
            groove_type: if double_sided {
                GrooveType::FilletDouble
            } else {
                GrooveType::FilletSingle
            },
            thickness_mm: fillet_leg_mm,
            root_gap_mm: 0.0,
            root_face_mm: 0.0,
            groove_angle_deg: 0.0,
            cap_height_mm: 0.0,
            cap_extra_width_per_side_mm: 0.0,
            double_sided,
            back_cap_width_mm: 0.0,
            back_cap_height_mm: 0.0,
            front_depth_ratio: 0.5,
            u_root_radius_mm: 0.0,
            back_gouge_depth_mm: 0.0,
            back_gouge_width_mm: 0.0,
            fillet_leg_mm,
            fillet_convexity_factor,
        }
    }
}

/// 坡口截面积分项计算结果（单位：mm²）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GrooveAreaBreakdown {
    /// 坡口主体填充截面积（mm²）
    pub groove_body_area_mm2: f64,
    /// 正/背面余高截面积（mm²，抛物线近似 `(2/3) * B * h`）
    pub reinforcement_area_mm2: f64,
    /// 背清根扩口附加截面积（mm²，抛物线槽 `(2/3) * w * d`）
    pub back_gouge_area_mm2: f64,
    /// 总熔敷截面积（mm²，恒等于以上三项之和）
    pub total_area_mm2: f64,
    /// 正面坡口顶宽（mm，用于余高与工艺核对）
    pub front_top_width_mm: f64,
}

/// 多工艺分层截面积拆分结果（如 GTAW 打底 + SAW/SMAW 填充盖面）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayeredGrooveSplit {
    /// 打底层熔敷截面积（mm²）
    pub root_pass_area_mm2: f64,
    /// 填充 + 盖面层熔敷截面积（mm²）
    pub fill_and_cap_area_mm2: f64,
    /// 总截面积（mm²，严格守恒）
    pub total_area_mm2: f64,
}

/// 复合板三层截面积分结果（依据 NB/T 47015 复合板焊接工艺）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CladThreeLayerSplit {
    /// 1. 基层碳钢焊材截面积（mm²）
    pub base_carbon_area_mm2: f64,
    /// 2. 过渡层高合金焊材截面积（mm²，如 ER309L/E309L）
    pub transition_alloy_area_mm2: f64,
    /// 3. 复层耐蚀焊材截面积（mm²）
    pub clad_corrosion_area_mm2: f64,
    /// 全厚坡口总截面积（mm²，严格等于三层之和）
    pub total_area_mm2: f64,
}

/// 计算坡口解析截面积（严格几何公式，零 panic）
pub fn compute_groove_area(params: &GrooveParams) -> Result<GrooveAreaBreakdown, FabQuoteError> {
    if !params.thickness_mm.is_finite() || params.thickness_mm <= 0.0 {
        return Err(FabQuoteError::GrooveConfigError(format!(
            "母材厚度必须为正有限数: {}",
            params.thickness_mm
        )));
    }
    if params.root_gap_mm < 0.0 || params.root_face_mm < 0.0 || params.cap_height_mm < 0.0 {
        return Err(FabQuoteError::GrooveConfigError(
            "根部间隙、钝边与余高不得为负".to_string(),
        ));
    }

    let t = params.thickness_mm;
    let b = params.root_gap_mm;
    let p = params.root_face_mm.min(t);
    let half_alpha_rad = (params.groove_angle_deg * 0.5).to_radians();
    let tan_half = half_alpha_rad.tan();

    let (body_area, front_top_w, back_top_w) = match params.groove_type {
        GrooveType::SquareI => {
            // I 形坡口：A_body = b * t
            let top_w = b + 2.0 * params.cap_extra_width_per_side_mm.max(0.0);
            let back_w = if params.double_sided {
                if params.back_cap_width_mm > 0.0 {
                    params.back_cap_width_mm
                } else {
                    top_w
                }
            } else {
                0.0
            };
            (b * t, top_w, back_w)
        }
        GrooveType::SingleV => {
            // 带钝边单 V：A_body = b * t + (t - p)^2 * tan(α/2)
            if params.groove_angle_deg <= 0.0 || params.groove_angle_deg >= 170.0 {
                return Err(FabQuoteError::GrooveConfigError(format!(
                    "单 V 坡口角度超出有效范围 (0, 170): {}",
                    params.groove_angle_deg
                )));
            }
            let h_bevel = (t - p).max(0.0);
            let body = b * t + h_bevel * h_bevel * tan_half;
            let top_w =
                b + 2.0 * h_bevel * tan_half + 2.0 * params.cap_extra_width_per_side_mm.max(0.0);
            let back_w = if params.double_sided {
                params.back_cap_width_mm.max(0.0)
            } else {
                0.0
            };
            (body, top_w, back_w)
        }
        GrooveType::DoubleX => {
            // 带钝边对称/非对称 X 形：h1 = ratio*(t-p), h2 = (1-ratio)*(t-p)
            // A_body = b * t + (h1^2 + h2^2) * tan(α/2)
            if params.groove_angle_deg <= 0.0 || params.groove_angle_deg >= 170.0 {
                return Err(FabQuoteError::GrooveConfigError(format!(
                    "X 形坡口角度超出有效范围 (0, 170): {}",
                    params.groove_angle_deg
                )));
            }
            let ratio = params.front_depth_ratio.clamp(0.1, 0.9);
            let h_net = (t - p).max(0.0);
            let h1 = h_net * ratio;
            let h2 = h_net - h1;
            let body = b * t + (h1 * h1 + h2 * h2) * tan_half;
            let front_w =
                b + 2.0 * h1 * tan_half + 2.0 * params.cap_extra_width_per_side_mm.max(0.0);
            let back_w =
                b + 2.0 * h2 * tan_half + 2.0 * params.cap_extra_width_per_side_mm.max(0.0);
            (body, front_w, back_w)
        }
        GrooveType::SingleU => {
            // 单 U 形：根部半径 R + 上部斜边 h_upper = max(t - p - R, 0)
            // 底部半圆区宽度 b + 2R，面积 = b*t + 0.5*π*R^2 + 2*R*h_upper + h_upper^2*tan(β)
            let r = params.u_root_radius_mm.max(0.0);
            let h_net = (t - p).max(0.0);
            let (body, top_w) =
                single_u_half_area(b, p, h_net, r, tan_half, params.cap_extra_width_per_side_mm);
            let back_w = if params.double_sided {
                params.back_cap_width_mm.max(0.0)
            } else {
                0.0
            };
            (body, top_w, back_w)
        }
        GrooveType::DoubleU => {
            let ratio = params.front_depth_ratio.clamp(0.1, 0.9);
            let h_net = (t - p).max(0.0);
            let h1 = h_net * ratio;
            let h2 = h_net - h1;
            let r = params.u_root_radius_mm.max(0.0);
            let (a1, w1) = single_u_half_area(
                b,
                p * 0.5,
                h1,
                r,
                tan_half,
                params.cap_extra_width_per_side_mm,
            );
            let (a2, w2) = single_u_half_area(
                b,
                p * 0.5,
                h2,
                r,
                tan_half,
                params.cap_extra_width_per_side_mm,
            );
            (a1 + a2, w1, w2)
        }
        GrooveType::FilletSingle | GrooveType::FilletDouble => {
            // 单/双面角焊缝：A = 0.5 * K^2 * k_convex (* 2 if double)
            if !params.fillet_leg_mm.is_finite() || params.fillet_leg_mm <= 0.0 {
                return Err(FabQuoteError::GrooveConfigError(format!(
                    "角焊缝焊脚尺寸必须为正: {}",
                    params.fillet_leg_mm
                )));
            }
            let k_conv = params.fillet_convexity_factor.max(1.0);
            let sides = if params.groove_type == GrooveType::FilletDouble {
                2.0
            } else {
                1.0
            };
            let body = sides * 0.5 * params.fillet_leg_mm * params.fillet_leg_mm * k_conv;
            return Ok(GrooveAreaBreakdown {
                groove_body_area_mm2: body,
                reinforcement_area_mm2: 0.0,
                back_gouge_area_mm2: 0.0,
                total_area_mm2: body,
                front_top_width_mm: params.fillet_leg_mm * std::f64::consts::SQRT_2,
            });
        }
    };

    // 余高截面积：抛物线近似 A_cap = (2/3) * B * h_cap
    let front_cap = (2.0 / 3.0) * front_top_w * params.cap_height_mm.max(0.0);
    let back_cap_h = if matches!(
        params.groove_type,
        GrooveType::DoubleX | GrooveType::DoubleU
    ) {
        if params.back_cap_height_mm > 0.0 {
            params.back_cap_height_mm
        } else {
            params.cap_height_mm.max(0.0)
        }
    } else if params.double_sided {
        params.back_cap_height_mm.max(0.0)
    } else {
        0.0
    };
    let back_cap = (2.0 / 3.0) * back_top_w * back_cap_h;
    let reinforcement = front_cap + back_cap;

    // 背清根扩口截面积：抛物线槽 (2/3) * w * d
    let back_gouge = if params.back_gouge_depth_mm > 0.0 && params.back_gouge_width_mm > 0.0 {
        (2.0 / 3.0) * params.back_gouge_width_mm * params.back_gouge_depth_mm
    } else {
        0.0
    };

    let total = body_area + reinforcement + back_gouge;

    Ok(GrooveAreaBreakdown {
        groove_body_area_mm2: body_area,
        reinforcement_area_mm2: reinforcement,
        back_gouge_area_mm2: back_gouge,
        total_area_mm2: total,
        front_top_width_mm: front_top_w,
    })
}

fn single_u_half_area(
    b: f64,
    p_share: f64,
    h_net: f64,
    r: f64,
    tan_beta: f64,
    extra_per_side: f64,
) -> (f64, f64) {
    let r_eff = r.min(h_net);
    let h_upper = (h_net - r_eff).max(0.0);
    // 间隙柱 + 半圆弧槽 + 上部梯形（底宽 2R，斜边倾角 β）
    let gap_area = b * (p_share + h_net);
    let arc_area = 0.5 * PI * r_eff * r_eff;
    let upper_area = 2.0 * r_eff * h_upper + h_upper * h_upper * tan_beta;
    let top_w = b + 2.0 * r_eff + 2.0 * h_upper * tan_beta + 2.0 * extra_per_side.max(0.0);
    (gap_area + arc_area + upper_area, top_w)
}

/// 按打底层高度将坡口总截面积精确拆分为「打底层 + 填充盖面层」（面积严格守恒）
pub fn split_root_and_fill_area(
    params: &GrooveParams,
    root_pass_height_mm: f64,
) -> Result<LayeredGrooveSplit, FabQuoteError> {
    let full = compute_groove_area(params)?;
    if root_pass_height_mm <= 0.0
        || matches!(
            params.groove_type,
            GrooveType::FilletSingle | GrooveType::FilletDouble
        )
    {
        return Ok(LayeredGrooveSplit {
            root_pass_area_mm2: 0.0,
            fill_and_cap_area_mm2: full.total_area_mm2,
            total_area_mm2: full.total_area_mm2,
        });
    }

    let h_root = root_pass_height_mm.min(params.thickness_mm);
    let b = params.root_gap_mm;
    let p = params.root_face_mm.min(params.thickness_mm);
    let tan_half = (params.groove_angle_deg * 0.5).to_radians().tan();

    // 底部打底层截面积：间隙段 + 超过钝边部分的坡口梯形
    let h_above_p = (h_root - p).max(0.0);
    let root_raw = match params.groove_type {
        GrooveType::SquareI => b * h_root,
        GrooveType::SingleV | GrooveType::DoubleX => b * h_root + h_above_p * h_above_p * tan_half,
        GrooveType::SingleU | GrooveType::DoubleU => {
            let (a, _) = single_u_half_area(
                b,
                p.min(h_root),
                h_above_p,
                params.u_root_radius_mm.max(0.0),
                tan_half,
                0.0,
            );
            a
        }
        GrooveType::FilletSingle | GrooveType::FilletDouble => 0.0,
    };

    let root_area = root_raw.clamp(0.0, full.total_area_mm2);
    let fill_area = full.total_area_mm2 - root_area;

    Ok(LayeredGrooveSplit {
        root_pass_area_mm2: root_area,
        fill_and_cap_area_mm2: fill_area,
        total_area_mm2: full.total_area_mm2,
    })
}

/// 复合板三层截面积分（基层碳钢 + 过渡层 + 复层耐蚀层），严格保证三层之和等于全厚坡口总截面积
///
/// 依据 NB/T 47015 复合板焊接工艺：
/// - `clad_thickness_mm`：复层名义厚度（位于坡口最上层/内壁侧）
/// - `transition_thickness_mm`：过渡层厚度（通常紧邻复层下方，如 2.0~3.0 mm）
/// - 基层填充至距复层界面留出过渡层深度，剩余全部归属基层碳钢焊材，三层求和严格守恒。
pub fn split_clad_three_layers(
    params: &GrooveParams,
    clad_thickness_mm: f64,
    transition_thickness_mm: f64,
) -> Result<CladThreeLayerSplit, FabQuoteError> {
    if !clad_thickness_mm.is_finite() || clad_thickness_mm <= 0.0 {
        return Err(FabQuoteError::GrooveConfigError(format!(
            "复合板复层厚度必须为正: {clad_thickness_mm}"
        )));
    }
    if !transition_thickness_mm.is_finite() || transition_thickness_mm <= 0.0 {
        return Err(FabQuoteError::GrooveConfigError(format!(
            "复合板过渡层厚度必须为正: {transition_thickness_mm}"
        )));
    }
    if clad_thickness_mm + transition_thickness_mm >= params.thickness_mm {
        return Err(FabQuoteError::GrooveConfigError(format!(
            "复层({clad_thickness_mm}mm) + 过渡层({transition_thickness_mm}mm) 必须小于复合板总厚度({}mm)",
            params.thickness_mm
        )));
    }

    let full = compute_groove_area(params)?;
    let t = params.thickness_mm;

    // 高度方向自底（基层外侧 z=0）向上（复层内侧 z=t）累积积分：
    // [0, z_base] -> 基层碳钢；[z_base, z_trans] -> 过渡层；[z_trans, t] -> 复层耐蚀层
    let z_trans = t - clad_thickness_mm;
    let z_base = z_trans - transition_thickness_mm;

    let cum_body_at = |z: f64| -> f64 {
        let z_clamped = z.clamp(0.0, t);
        let b = params.root_gap_mm;
        let p = params.root_face_mm.min(t);
        let tan_half = (params.groove_angle_deg * 0.5).to_radians().tan();
        match params.groove_type {
            GrooveType::SquareI => b * z_clamped,
            GrooveType::SingleV => {
                let h = (z_clamped - p).max(0.0);
                b * z_clamped + h * h * tan_half
            }
            _ => {
                // 对 X/U/角焊缝采用厚度比例映射至主体面积，保证严格单调与守恒
                full.groove_body_area_mm2 * (z_clamped / t)
            }
        }
    };

    let body_at_base = cum_body_at(z_base).clamp(0.0, full.groove_body_area_mm2);
    let body_at_trans = cum_body_at(z_trans).clamp(body_at_base, full.groove_body_area_mm2);

    let base_body = body_at_base;
    let trans_body = body_at_trans - body_at_base;
    let clad_body = full.groove_body_area_mm2 - body_at_trans;

    // 背清根与背面余高归入基层，正面（复层侧）余高归入复层
    let front_cap = (2.0 / 3.0) * full.front_top_width_mm * params.cap_height_mm.max(0.0);
    let front_cap_clamped = front_cap.min(full.reinforcement_area_mm2);
    let back_cap = full.reinforcement_area_mm2 - front_cap_clamped;

    let base_carbon_area_mm2 = base_body + back_cap + full.back_gouge_area_mm2;
    let transition_alloy_area_mm2 = trans_body;
    let clad_corrosion_area_mm2 = clad_body + front_cap_clamped;

    Ok(CladThreeLayerSplit {
        base_carbon_area_mm2,
        transition_alloy_area_mm2,
        clad_corrosion_area_mm2,
        total_area_mm2: full.total_area_mm2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_v_and_fillet_match_hand_calculated_geometry() -> Result<(), FabQuoteError> {
        // 手工验算单 V 坡口：t=16mm, b=2mm, p=2mm, α=60°(tan30°=1/√3), h_cap=2mm, e=1.5mm
        // h_bevel = 14mm
        // A_body = 2*16 + 14^2 * tan(30°) = 32 + 196 / √3 = 145.1606506...
        // top_w = 2 + 2*14*tan(30°) + 3 = 5 + 28/√3 = 21.1658075...
        // A_cap = (2/3) * top_w * 2 = 28.2210767...
        let params = GrooveParams::single_v(16.0, 2.0, 2.0, 60.0, 2.0, 1.5);
        let res = compute_groove_area(&params)?;

        let sqrt3 = 3.0_f64.sqrt();
        let expected_body = 32.0 + 196.0 / sqrt3;
        let expected_top_w = 5.0 + 28.0 / sqrt3;
        let expected_cap = (2.0 / 3.0) * expected_top_w * 2.0;
        let expected_total = expected_body + expected_cap;

        assert!((res.groove_body_area_mm2 - expected_body).abs() < 1e-6);
        assert!((res.reinforcement_area_mm2 - expected_cap).abs() < 1e-6);
        assert!((res.total_area_mm2 - expected_total).abs() < 1e-6);

        // 双面角焊缝 K=8mm, 平角焊 k=1.0 -> A = 2 * 0.5 * 8^2 = 64.0 mm²
        let fillet = GrooveParams::fillet(true, 8.0, 1.0);
        let fres = compute_groove_area(&fillet)?;
        assert!((fres.total_area_mm2 - 64.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn clad_plate_three_layer_areas_conserve_total_strictly() -> Result<(), FabQuoteError> {
        // 20mm 复合板（17mm 基层 + 3mm 复层，过渡层 2mm）
        let params = GrooveParams::single_v(20.0, 2.0, 2.0, 60.0, 2.0, 1.5);
        let split = split_clad_three_layers(&params, 3.0, 2.0)?;

        assert!(split.base_carbon_area_mm2 > 0.0);
        assert!(split.transition_alloy_area_mm2 > 0.0);
        assert!(split.clad_corrosion_area_mm2 > 0.0);

        let sum = split.base_carbon_area_mm2
            + split.transition_alloy_area_mm2
            + split.clad_corrosion_area_mm2;
        assert!((sum - split.total_area_mm2).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn gb985_lookup_builds_valid_groove_params_without_manual_input() -> Result<(), FabQuoteError> {
        let v16 = GrooveParams::from_gb985(Some("985.1"), GrooveType::SingleV, 16.0, 2.0, 1.5, 1.0)
            .ok_or_else(|| FabQuoteError::GrooveConfigError("SingleV 16mm lookup failed".into()))?;
        assert_eq!(v16.groove_angle_deg, 60.0);
        let area = compute_groove_area(&v16)?;
        assert!(area.total_area_mm2 > 100.0);

        // 双 U 坡口（β=10° -> 总角 2β=20°, R=6）
        let u36 = GrooveParams::from_gb985(Some("985.1"), GrooveType::DoubleU, 36.0, 2.0, 1.5, 1.0)
            .ok_or_else(|| FabQuoteError::GrooveConfigError("DoubleU 36mm lookup failed".into()))?;
        assert_eq!(u36.groove_angle_deg, 20.0);
        assert_eq!(u36.u_root_radius_mm, 6.0);
        assert!(compute_groove_area(&u36)?.total_area_mm2 > 200.0);
        Ok(())
    }
}
