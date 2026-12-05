//! HG/T 21574-2018 化工设备吊耳强度校核引擎（耳板拉伸/剪切/孔壁挤压、轴耳弯曲/剪切与焊缝校核）
//!
//! 采用显式经典材料力学与 HG/T 21574-2018 动载/不均衡载荷系数计算，
//! 可直接输出结构化 `FormulaReport` 供桌面端 `CalculateView` 展示与导出 Word/PDF。

use crate::silo::{FormulaReport, FormulaSection, FormulaStep};
use pv_model::LiftingLugKind;
use pv_standards::{SpLugDetailRecord, StandardsCatalog};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 吊索与铅垂线夹角的物理合理上限（度）
///
/// 起吊角超过 60° 时单只吊耳承载系数 cos(θ) < 0.5，起吊能力急剧下降，
/// 超出该角度的工况超出 HG/T 21574-2018 常规适用范围，须人工复核。
pub const MAX_SLING_ANGLE_DEG: f64 = 60.0;

/// 吊耳安装封头型式（决定 L₂ 计算公式，HG/T 21574-2018 表 9.0.2 注）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum LugHeadKind {
    /// 标准椭圆封头（2:1，曲面高度 h₁ = 0.25·DN）
    #[default]
    StandardElliptical,
    /// 半球形封头（曲面高度 h₁ = 0.5·DN）
    Hemispherical,
    /// 其他型式封头：L₂ 由设计者给出（表 9.0.2 注原文）
    Custom,
}

impl LugHeadKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StandardElliptical => "标准椭圆封头",
            Self::Hemispherical => "半球形封头",
            Self::Custom => "其他型式（L₂ 设计者给出）",
        }
    }
}

/// HG/T 21574-2018 吊耳强度校核输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugCalcInput {
    /// 吊耳位号/名称
    pub name: String,
    /// 吊耳型式（侧板吊耳 / 轴耳 / 顶板吊耳 / 尾耳）
    pub lug_kind: LiftingLugKind,
    /// 吊耳材料牌号
    pub material: String,
    /// 吊耳材料常温许用应力 [σ]（MPa）
    pub allowable_stress_mpa: f64,
    /// 吊耳材料屈服强度 σs（MPa）——挤压许用 [σcz] = 2σs
    pub yield_stress_mpa: f64,
    /// 吊耳数量（个）
    pub count: u32,
    /// 单只额定起重量 Q（t）
    pub rated_load_ton: f64,
    /// 吊耳外伸长度 L（mm）
    pub projection_mm: f64,
    /// 耳板厚度或轴耳直径（mm）
    pub thickness_or_dia_mm: f64,
    /// 销孔直径 d_pin（mm，轴耳为 0）
    pub pin_hole_dia_mm: f64,
    /// 销轴直径 d₁（mm，吊孔配合销轴；挤压校核用）
    pub pin_shaft_dia_mm: f64,
    /// 材料弹性模量 E（MPa，碳钢常温 206000）
    pub elastic_modulus_mpa: f64,
    /// 吊装设备公称直径 DN（mm）——计算 L₂ / C
    pub device_dn_mm: f64,
    /// 吊耳安装封头型式（决定 L₂ 公式）
    pub head_kind: LugHeadKind,
    /// 封头名义厚度 δ（mm）
    pub head_thk_mm: f64,
    /// 封头直边高度 h₂（mm）
    pub head_straight_mm: f64,
    /// 吊索与铅垂线夹角 θ（度，默认 0° 垂直起吊）
    pub sling_angle_deg: f64,
    /// 动载系数 K1（HG/T 21574 常规 1.2）
    pub dynamic_factor_k1: f64,
    /// 不均衡载荷系数 K2（双吊耳常规 1.1，单吊耳 1.0）
    pub unbalance_factor_k2: f64,
    /// 校核几何来源：HG/T 21574-2018 附录 A 侧壁板式吊耳细部几何真源
    ///
    /// 为 `Some` 时，所有校核几何（销孔径、力臂 L1/L3、净宽、焊脚高）一律取该记录，
    /// 不再按系数估算。为 `None` 时无法出具带标准依据的校核结论。
    pub sp_detail: Option<LiftingLugGeometry>,
}

/// HG/T 21574-2018 附录 A 侧壁板式吊耳细部几何（校核用）
///
/// 真源为 `pv-standards` 的 `SP_LUG_DETAIL_STANDARDS`（源自 VCAD `lug/splug.dat`），
/// 此处为本 crate 的可序列化投影，仅携带校核所需的几何量。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugGeometry {
    /// 标准细部系列代号（如 "SP-10"）
    pub code: String,
    /// 吊耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 加强环外径 D1（mm）
    pub boss_dia_mm: f64,
    /// 加强环厚度 S2（mm）——环板连接角焊缝焊脚基准（0.8·S2）
    pub boss_thk_mm: f64,
    /// 耳板边缘至销孔中心水平距离 F（mm）——净宽 B = 2F
    pub edge_f_mm: f64,
    /// 吊耳板总高 H（mm）
    pub plate_h_mm: f64,
    /// 销孔中心至耳板根部距离 L1（mm）
    pub arm_l1_mm: f64,
    /// 销孔中心至垫板上边缘距离 L3（mm，标准 B-B 截面弯曲力臂）
    pub arm_l3_mm: f64,
    /// 垫板长 Hsp（mm）
    pub pad_len_mm: f64,
    /// 垫板厚 S1（mm）——C = 0.0286·DN + S1 用
    pub pad_thk_mm: f64,
    /// 连接角焊缝焊脚高 r（mm）
    pub weld_leg_mm: f64,
}

impl LiftingLugGeometry {
    /// 由 `pv-standards` 标准细部记录转换为校核用几何
    #[must_use]
    pub fn from_standard(rec: &SpLugDetailRecord) -> Self {
        Self {
            code: rec.code.to_string(),
            plate_s_mm: rec.plate_s_mm,
            pin_hole_dia_mm: rec.pin_hole_dia_mm,
            boss_dia_mm: rec.boss_dia_mm,
            boss_thk_mm: rec.boss_thk_mm,
            edge_f_mm: rec.edge_f_mm,
            plate_h_mm: rec.plate_h_mm,
            arm_l1_mm: rec.arm_l1_mm,
            arm_l3_mm: rec.arm_l3_mm,
            pad_len_mm: rec.pad_len_mm,
            pad_thk_mm: rec.pad_thk_mm,
            weld_leg_mm: rec.weld_leg_mm,
        }
    }
}

impl LiftingLugCalcInput {
    /// 按标准参数构造默认校核输入（自动补齐典型动载与不均衡系数）
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: impl Into<String>,
        lug_kind: LiftingLugKind,
        material: impl Into<String>,
        allowable_stress_mpa: f64,
        count: u32,
        rated_load_ton: f64,
        projection_mm: f64,
        thickness_or_dia_mm: f64,
        pin_hole_dia_mm: f64,
    ) -> Self {
        Self {
            name: name.into(),
            lug_kind,
            material: material.into(),
            allowable_stress_mpa: allowable_stress_mpa.max(80.0),
            yield_stress_mpa: 345.0,
            count: count.max(1),
            rated_load_ton: rated_load_ton.max(0.5),
            projection_mm: projection_mm.max(60.0),
            thickness_or_dia_mm: thickness_or_dia_mm.max(10.0),
            pin_hole_dia_mm: pin_hole_dia_mm.max(0.0),
            pin_shaft_dia_mm: 0.0,
            elastic_modulus_mpa: 206_000.0,
            device_dn_mm: 0.0,
            head_kind: LugHeadKind::StandardElliptical,
            head_thk_mm: 0.0,
            head_straight_mm: 40.0,
            sling_angle_deg: 0.0,
            dynamic_factor_k1: 1.2,
            unbalance_factor_k2: if count >= 2 { 1.1 } else { 1.0 },
            sp_detail: None,
        }
    }

    /// 按表 9.0.2 注计算 L₂（封头曲面段安装距离）
    ///
    /// `L₂ = (δ + h₁)/3 + 4·h₂`，仅适用标准椭圆封头（h₁=0.25·DN）与半球形封头
    /// （h₁=0.5·DN）；其他型式封头由设计者给出（表 9.0.2 注原文）。
    #[must_use]
    pub fn computed_l2_mm(&self) -> Option<f64> {
        if self.device_dn_mm <= 0.0 {
            return None;
        }
        let h1 = match self.head_kind {
            LugHeadKind::StandardElliptical => 0.25 * self.device_dn_mm,
            LugHeadKind::Hemispherical => 0.5 * self.device_dn_mm,
            LugHeadKind::Custom => return None,
        };
        Some((self.head_thk_mm + h1) / 3.0 + 4.0 * self.head_straight_mm)
    }

    /// 按表 9.0.2 注计算 C（加强板/垫板相关距离）
    ///
    /// `C = 0.0286·DN + S₁`（表 9.0.2 注；S₁ 为垫板厚度）。
    #[must_use]
    pub fn computed_c_mm(&self) -> Option<f64> {
        let s1 = self.sp_detail.as_ref().map_or(0.0, |g| g.pad_thk_mm);
        if self.device_dn_mm <= 0.0 {
            return None;
        }
        Some(0.0286 * self.device_dn_mm + s1)
    }

    /// 按额定起重量挂接 HG/T 21574-2018 侧壁板式吊耳细部几何真源
    ///
    /// 挂接后校核几何一律取标准表值；超表上限时保持 `None`（不出具校核结论）。
    #[must_use]
    pub fn with_sp_detail(mut self, rated_load_ton: f64) -> Self {
        self.sp_detail = StandardsCatalog::find_sp_lug_detail(rated_load_ton)
            .map(LiftingLugGeometry::from_standard);
        self
    }
}

/// HG/T 21574-2018 吊耳强度校核结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiftingLugCalcResult {
    /// 单只吊耳计算起吊载荷 F_d（kN）
    pub design_load_kn: f64,
    /// 主控应力（耳板拉应力或轴耳弯曲应力，MPa）
    pub primary_stress_mpa: f64,
    /// 主控许用应力（MPa）
    pub primary_allowable_mpa: f64,
    /// 销孔挤压应力（轴耳为 0，MPa）
    pub bearing_stress_mpa: f64,
    /// 销孔挤压许用应力（1.5[σ]，MPa）
    pub bearing_allowable_mpa: f64,
    /// 剪切应力（耳板冲剪或轴耳剪切，MPa）
    pub shear_stress_mpa: f64,
    /// 剪切许用应力（0.6[σ]，MPa）
    pub shear_allowable_mpa: f64,
    /// 连接角焊缝计算剪应力（MPa）
    pub weld_shear_mpa: f64,
    /// 连接角焊缝许用剪应力（0.6[σ]，MPa）
    pub weld_allowable_mpa: f64,
    /// 最大应力比（< 1.0 为合格）
    pub max_utilization_ratio: f64,
    /// 综合评定是否合格
    pub passed: bool,
    /// 简要评定结论
    pub summary: String,
    /// 实际采用的吊索角（度）——计算书须打印本值，不得打印用户输入值
    pub sling_angle_used_deg: f64,
    /// 校核几何来源说明（标准细部真源 / 估算声明）
    pub geometry_source: String,
    /// L₂ 安装距离（mm，表 9.0.2 注公式；None=封头型式不支持或未输入 DN）
    pub l2_mm: Option<f64>,
    /// C 加强板距离（mm，表 9.0.2 注公式）
    pub c_mm: Option<f64>,
    /// 头部净截面最大应力比（A.1.4-3/-5）
    pub head_net_ratio: f64,
    /// 吊孔挤压应力比（A.1.3-6，Hertz 接触式；销轴径未给时为 -1）
    pub bearing_ratio: f64,
    /// 环板焊接接头剪切比（A.1.4-6）
    pub pad_weld_ratio: f64,
    /// B-B 卧置组合应力比（A.2.5-3，√(σ_w²+τ_v²)）
    pub bb_comb_ratio: f64,
    /// B-B 竖直组合应力比（A.2.5-6，√(σ_v²+τ_h²)）
    pub vert_comb_ratio: f64,
    /// 连接角焊缝剪切比（A.2.6-1/-2 取大）
    pub weld_ratio: f64,
}

/// HG/T 21574 吊耳校核引擎
pub struct LiftingLugEngine;

/// 侧壁板式吊耳（SP）附录 A 全链路校核中间结果
struct SpCheckOut {
    bearing_ratio: f64,
    head_net_ratio: f64,
    pad_weld_ratio: f64,
    bb_comb_ratio: f64,
    vert_comb_ratio: f64,
    weld_ratio: f64,
}

impl LiftingLugEngine {
    /// 执行 HG/T 21574-2018 吊耳本体与连接焊缝强度校核
    #[must_use]
    pub fn calculate(inp: &LiftingLugCalcInput) -> LiftingLugCalcResult {
        let sigma = inp.allowable_stress_mpa.max(80.0);

        // —— 吊索角：按真实值计算，不再截断至 45°（原截断导致 60° 工况载荷被低估约 29%）——
        let theta_used_deg = inp.sling_angle_deg.clamp(0.0, 90.0);
        let theta_rad = theta_used_deg.to_radians();
        let cos_t = theta_rad.cos().max(0.05);
        // 单只吊耳竖直计算载荷 F_v 与吊索拉力 F_L = F_d = F_v / cos(θ) (kN)
        let f_v_kn = inp.dynamic_factor_k1 * inp.unbalance_factor_k2 * inp.rated_load_ton * 9.80665;
        let f_d_kn = f_v_kn / cos_t;
        let f_v_n = f_v_kn * 1000.0;
        let f_d_n = f_d_kn * 1000.0;

        let primary_allow = sigma;
        let shear_allow = 0.6 * sigma;
        let weld_allow = 0.6 * sigma;

        let mut sp_checks: Option<SpCheckOut> = None;
        let mut bearing_allow = 1.5 * sigma;

        let (primary_stress, bearing_stress, shear_stress, weld_shear, geometry_source) = if matches!(
            inp.lug_kind,
            LiftingLugKind::TrunnionShaft
        ) {
            // 轴耳（AX）：查 HG/T 21574-2018 表 10.0.2/10.0.4 空心钢管标准规格 (D0, S)
            let exact_ax = if inp.thickness_or_dia_mm > 0.0 {
                pv_standards::AX_LUG_DETAIL_STANDARDS
                    .iter()
                    .find(|r| (r.shaft_od_d0_mm - inp.thickness_or_dia_mm).abs() < 1.0)
            } else {
                pv_standards::AX_LUG_DETAIL_STANDARDS
                    .iter()
                    .find(|r| r.rated_load_ton + 1e-6 >= inp.rated_load_ton)
                    .or_else(|| pv_standards::AX_LUG_DETAIL_STANDARDS.last())
            };
            let (d0, s_wall, l_std, code) = if let Some(rec) = exact_ax {
                (
                    rec.shaft_od_d0_mm,
                    rec.shaft_thk_s_mm,
                    rec.projection_l_mm,
                    rec.code,
                )
            } else {
                let d0 = inp.thickness_or_dia_mm.max(40.0);
                let s_wall = (d0 * 0.08).clamp(6.0, 24.0);
                (d0, s_wall, 120.0, "AX-CUSTOM")
            };
            let di = (d0 - 2.0 * s_wall).max(0.0);
            let proj = if inp.projection_mm > 0.0 {
                inp.projection_mm
            } else {
                l_std
            };
            let l_arm = (proj * 0.55).max(30.0);
            let w_z = PI * (d0.powi(4) - di.powi(4)) / (32.0 * d0.max(1.0));
            let a_shaft = PI * 0.25 * (d0 * d0 - di * di);
            let sigma_bend = (f_d_n * l_arm) / w_z.max(1.0);
            let tau_shaft = f_d_n / a_shaft.max(1.0);
            let weld_len = PI * d0;
            let weld_leg = (s_wall * 0.7).clamp(6.0, 22.0);
            let tau_w = f_d_n / (0.7 * weld_leg * weld_len).max(1.0);
            (
                sigma_bend,
                0.0,
                tau_shaft,
                tau_w,
                format!("HG/T 21574-2018 {code} 空心管轴 Φ{d0:.0}×{s_wall:.0}"),
            )
        } else if let Some(sp) = inp.sp_detail.as_ref() {
            // ══ 侧壁板式吊耳（SP）：HG/T 21574-2018 附录 A 全公式链 ══
            // 公式出处（标准 PDF 书页 43-48 / 表 9.0.2，逐式 OCR 视觉核对）：
            //   A.1.3-6  吊孔挤压 σ_cz = 0.591·√[F_L·E·(D−d₁)/((S+2S₂)·D·d₁)] ≤ 2σs
            //   A.1.4-3  头部拉   σ_L = F_L/[(2R−D)·S + 2(D₁−D)·S₂]（2R=D₁）
            //   A.1.4-5  头部剪   τ_L = F_L/[(2R−D)·S + 2(D₁−D)·S₂]
            //   A.1.4-6  环板焊缝 τ_p = F_L/(4.39·S₂·D₁)
            //   A.2.5-1  B-B 卧置剪  τ_v = F_v/[(H−F)·S]
            //   A.2.5-2  B-B 卧置弯  σ_w = 6F_v·(100+L₂+S+L₃)·10³/(H²·S)
            //   A.2.5-3  卧置组合    σ_e = √(σ_w²+τ_v²)
            //   A.2.5-4  B-B 竖直拉  σ_v = F_v/[(H−F)·S]
            //   A.2.5-5  B-B 竖直剪  τ_h = F_h/[(H−F)·S]
            //   A.2.5-6  竖直组合    σ_cv = √(σ_v²+τ_h²)
            //   A.2.6-1/2 焊缝 τ = F/[(2L₁+2S+0.5πF+H−F−8r+2πr)·0.8·S₂]
            //   表 9.0.2 注：L₂=(δ+h₁)/3+4h₂（椭圆/半球封头）；C=0.0286·DN+S₁
            let s = sp.plate_s_mm;
            let d_hole = sp.pin_hole_dia_mm;
            let d1 = sp.boss_dia_mm;
            let s2 = sp.boss_thk_mm;
            let f_e = sp.edge_f_mm;
            let h_w = sp.plate_h_mm;
            let l1 = sp.arm_l1_mm;
            let l3 = sp.arm_l3_mm;
            let r_w = sp.weld_leg_mm;

            // 载荷分解（A.1.3-3/-4、A.1.4-1）：F_v 竖直；F_L=吊索载荷=F_v/cosθ=F_d；F_h=F_L·sinθ
            // （审核A2复核：与并行会话 3e63884 在 main 的修复同解——f_v_n=K₁K₂Qg 基准竖直、
            //   f_d_n=吊索向，本分支保留 60° 全链手算锚点测试作防回退断言）
            let f_v = f_v_n;
            let f_l = f_d_n;
            let f_h = f_l * theta_rad.sin();

            // A.1.3-6 吊孔挤压（有系缆环板；销轴径未给时如实披露不判）
            let (sigma_cz, bearing_ratio) =
                if inp.pin_shaft_dia_mm > 1.0 && d_hole > inp.pin_shaft_dia_mm {
                    let ds = inp.pin_shaft_dia_mm;
                    let cz = 0.591
                        * (f_l * inp.elastic_modulus_mpa * (d_hole - ds)
                            / ((s + 2.0 * s2) * d_hole * ds))
                            .sqrt();
                    let brg_allow = 2.0 * inp.yield_stress_mpa.max(sigma);
                    bearing_allow = brg_allow;
                    (cz, cz / brg_allow)
                } else {
                    (0.0, -1.0)
                };

            // A.1.4-3/-5 头部净截面（有系缆环板）
            let a_net = ((d1 - d_hole) * s + 2.0 * (d1 - d_hole) * s2).max(1.0);
            let sigma_l = f_l / a_net;
            let tau_l = f_l / a_net;
            let head_net_ratio = (sigma_l / sigma).max(tau_l / shear_allow);

            // A.1.4-6 环板焊接接头剪切
            let tau_p = f_l / (4.39 * s2 * d1).max(1.0);
            let pad_weld_ratio = tau_p / shear_allow;

            // A.2.5 B-B 截面（力臂构成逐项列出，透明可查）
            let bb_a = ((h_w - f_e) * s).max(1.0);
            let l2 = inp.computed_l2_mm();
            let l2_val = l2.unwrap_or(0.0);
            let arm = 100.0 + l2_val + s + l3;
            let tau_v = f_v / bb_a;
            let sigma_w = 6.0 * f_v * arm / (h_w * h_w * s).max(1.0);
            let bb_comb = (sigma_w * sigma_w + tau_v * tau_v).sqrt();
            let bb_comb_ratio = bb_comb / sigma;
            let sigma_v = f_v / bb_a;
            let tau_h = f_h / bb_a;
            let vert_comb = (sigma_v * sigma_v + tau_h * tau_h).sqrt();
            let vert_comb_ratio = vert_comb / sigma;

            // A.2.6 连接角焊缝（焊缝长度为耳板根部轮廓解析式）
            let w_len =
                2.0 * l1 + 2.0 * s + 0.5 * PI * f_e + h_w - f_e - 8.0 * r_w + 2.0 * PI * r_w;
            let throat = (0.8 * s2 * w_len).max(1.0);
            let tau_es = f_v / throat;
            let tau_et = f_h / throat;
            let weld_ratio = tau_es.max(tau_et) / weld_allow;

            sp_checks = Some(SpCheckOut {
                bearing_ratio,
                head_net_ratio,
                pad_weld_ratio,
                bb_comb_ratio,
                vert_comb_ratio,
                weld_ratio,
            });
            (
                sigma_w.max(sigma_l),
                sigma_cz,
                tau_v.max(tau_l),
                tau_es.max(tau_et),
                format!(
                    "HG/T 21574-2018 附录 A 全公式链 {}（板厚{:.0}/销孔Φ{:.0}/板宽H={:.0}/环板Φ{:.0}×{:.0}/F={:.0}/L₁={:.0}/L₃={:.0}/r={:.0}；力臂100+{:.0}+{:.0}+{:.0}={:.0}）",
                    sp.code, s, d_hole, h_w, d1, s2, f_e, l1, l3, r_w, l2_val, s, l3, arm
                ),
            )
        } else {
            // —— 无标准细部真源：不出具带标准依据的校核结论（如实披露，不编造几何）——
            // 按最不利假设给出上限应力，仅用于提示"必须人工核定"，不作为合格/超限判定依据。
            let t = inp.thickness_or_dia_mm.max(10.0);
            let d_pin = if inp.pin_hole_dia_mm > 1.0 {
                inp.pin_hole_dia_mm
            } else {
                (t * 2.2).clamp(24.0, 120.0)
            };
            let net_width = (2.0 * d_pin * 0.95).max(60.0);
            let sigma_t = f_d_n / (net_width * t).max(1.0);
            let sigma_b = f_d_n / (d_pin * t).max(1.0);
            let tau_s = f_d_n / (2.0 * d_pin * 0.95 * t).max(1.0);
            let weld_len = (inp.projection_mm * 2.2).max(200.0);
            let weld_leg = (t * 0.7).clamp(6.0, 18.0);
            let tau_w = f_d_n / (0.7 * weld_leg * weld_len).max(1.0);
            (
                sigma_t,
                sigma_b,
                tau_s,
                tau_w,
                "缺 HG/T 21574-2018 附录 A 细部真源，几何按最不利假设估算——不可作为校核依据"
                    .to_string(),
            )
        };

        let r_pri = primary_stress / primary_allow;
        let r_brg = bearing_stress / bearing_allow;
        let r_shr = shear_stress / shear_allow;
        let r_wld = weld_shear / weld_allow;
        // 全部分项比值取最大（SP 分支的六项比值已含在 primary/bearing/shear/weld 对应项中，
        // 另将组合应力与环板焊缝等独立项一并纳入主控判定）
        let max_ratio = if let Some(chk) = sp_checks.as_ref() {
            r_pri
                .max(chk.head_net_ratio)
                .max(if chk.bearing_ratio >= 0.0 {
                    chk.bearing_ratio
                } else {
                    0.0
                })
                .max(chk.pad_weld_ratio)
                .max(chk.bb_comb_ratio)
                .max(chk.vert_comb_ratio)
                .max(chk.weld_ratio)
        } else {
            r_pri.max(r_brg).max(r_shr).max(r_wld)
        };

        // 校核几何缺真源时不得给出"合格/超限"结论（与受压元件未校核披露同一约定）
        let geometry_verified =
            inp.sp_detail.is_some() || matches!(inp.lug_kind, LiftingLugKind::TrunnionShaft);
        // P0 回归：SP 分支缺销轴直径（或销轴径不小于销孔）时挤压比为 -1，属「未校核」，
        // 不得因负值被换成 0 就判为全项合格。
        let bearing_unchecked = sp_checks.as_ref().is_some_and(|c| c.bearing_ratio < 0.0);
        let angle_out_of_range = inp.sling_angle_deg > MAX_SLING_ANGLE_DEG;
        let checks_complete = geometry_verified && !bearing_unchecked;
        let passed = checks_complete && !angle_out_of_range && max_ratio <= 1.0;

        let summary = if !geometry_verified {
            format!(
                "未校核（缺标准细部真源，按最不利假设估算得最大应力比 {:.2}，须人工核定，不得据此判合格）",
                max_ratio
            )
        } else if angle_out_of_range {
            format!(
                "超限（吊索角 {:.1}° 超出 HG/T 21574 常规适用范围 {:.0}°，最大应力比 {:.2}，须人工复核起吊方案）",
                inp.sling_angle_deg, MAX_SLING_ANGLE_DEG, max_ratio
            )
        } else if bearing_unchecked {
            format!(
                "未校核（缺销轴直径或销轴径不小于销孔，吊孔挤压项无法计算，最大应力比 {:.2}，须补齐销轴参数后复核，不得据此判全项合格）",
                max_ratio
            )
        } else if passed {
            format!(
                "合格 (附录A全项最大应力比 {:.2} ≤ 1.0，F_d={:.1} kN)",
                max_ratio, f_d_kn
            )
        } else {
            // 主控项提示，便于升档决策
            let master = if let Some(chk) = sp_checks.as_ref() {
                let items = [
                    ("头部净截面", chk.head_net_ratio),
                    (
                        "吊孔挤压",
                        if chk.bearing_ratio < 0.0 {
                            0.0
                        } else {
                            chk.bearing_ratio
                        },
                    ),
                    ("环板焊缝", chk.pad_weld_ratio),
                    ("B-B卧置组合", chk.bb_comb_ratio),
                    ("B-B竖直组合", chk.vert_comb_ratio),
                    ("连接焊缝", chk.weld_ratio),
                ];
                items
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or_else(String::new, |(name, ratio)| {
                        format!("，主控项：{name}({ratio:.2})")
                    })
            } else {
                String::new()
            };
            format!(
                "超限 (最大应力比 {:.2} > 1.0，F_d={:.1} kN{}，建议升档型号或加大DN复核)",
                max_ratio, f_d_kn, master
            )
        };

        let (l2_out, c_out, head_r, brg_r, pw_r, bb_r, vt_r, w_r) =
            if let Some(chk) = sp_checks.as_ref() {
                (
                    inp.computed_l2_mm(),
                    inp.computed_c_mm(),
                    chk.head_net_ratio,
                    chk.bearing_ratio,
                    chk.pad_weld_ratio,
                    chk.bb_comb_ratio,
                    chk.vert_comb_ratio,
                    chk.weld_ratio,
                )
            } else {
                (None, None, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0)
            };

        LiftingLugCalcResult {
            design_load_kn: f_d_kn,
            primary_stress_mpa: primary_stress,
            primary_allowable_mpa: primary_allow,
            bearing_stress_mpa: bearing_stress,
            bearing_allowable_mpa: bearing_allow,
            shear_stress_mpa: shear_stress,
            shear_allowable_mpa: shear_allow,
            weld_shear_mpa: weld_shear,
            weld_allowable_mpa: weld_allow,
            max_utilization_ratio: max_ratio,
            passed,
            summary,
            sling_angle_used_deg: theta_used_deg,
            geometry_source,
            l2_mm: l2_out,
            c_mm: c_out,
            head_net_ratio: head_r,
            bearing_ratio: brg_r,
            pad_weld_ratio: pw_r,
            bb_comb_ratio: bb_r,
            vert_comb_ratio: vt_r,
            weld_ratio: w_r,
        }
    }

    /// 转换为可视化公式计算书（供 CalculateView 展示及导出 Word/HTML/PDF）
    #[must_use]
    pub fn to_formula_report(
        inp: &LiftingLugCalcInput,
        res: &LiftingLugCalcResult,
    ) -> FormulaReport {
        let is_ax = matches!(inp.lug_kind, LiftingLugKind::TrunnionShaft);
        let load_sec = FormulaSection {
            heading: "一、起吊计算载荷 (HG/T 21574-2018)".to_string(),
            steps: vec![FormulaStep {
                title: format!(
                    "单只吊耳计算载荷 ({} ×{}，材料 {}，[σ]={:.1} MPa)",
                    inp.lug_kind.label(),
                    inp.count,
                    inp.material,
                    inp.allowable_stress_mpa
                ),
                symbol_lhs: "F_d".to_string(),
                symbol_rhs: "K_1 · K_2 · Q · g / cos(θ)".to_string(),
                // 打印实际采用的角度（与 F_d 的计算一致），不打印用户输入值
                substituted_rhs: format!(
                    "{:.2} × {:.2} × {:.1} × 9.80665 / cos({:.1}°)",
                    inp.dynamic_factor_k1,
                    inp.unbalance_factor_k2,
                    inp.rated_load_ton,
                    res.sling_angle_used_deg
                ),
                result_value: res.design_load_kn,
                unit: "kN".to_string(),
                status_ok: None,
            }],
        };

        let mut stress_steps = Vec::new();
        if is_ax {
            stress_steps.push(FormulaStep {
                title: "轴耳悬臂弯曲应力校核".to_string(),
                symbol_lhs: "σ_b".to_string(),
                symbol_rhs: "F_d · L_arm / (π·d³/32)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ × {:.1} / (π×{:.0}³/32) ≤ {:.1}",
                    res.design_load_kn,
                    inp.projection_mm * 0.55,
                    inp.thickness_or_dia_mm,
                    res.primary_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.primary_stress_mpa <= res.primary_allowable_mpa),
            });
            stress_steps.push(FormulaStep {
                title: "轴耳截面剪切应力校核".to_string(),
                symbol_lhs: "τ".to_string(),
                symbol_rhs: "F_d / (π·d²/4)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (π×{:.0}²/4) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.shear_allowable_mpa
                ),
                result_value: res.shear_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.shear_stress_mpa <= res.shear_allowable_mpa),
            });
        } else if let Some(sp) = inp.sp_detail.as_ref() {
            // —— 侧壁板式吊耳（SP）：HG/T 21574-2018 附录 A 全公式链代入真源数值 ——
            let s = sp.plate_s_mm;
            let d_hole = sp.pin_hole_dia_mm;
            let d1 = sp.boss_dia_mm;
            let s2 = sp.boss_thk_mm;
            let f_e = sp.edge_f_mm;
            let h_w = sp.plate_h_mm;
            let l1 = sp.arm_l1_mm;
            let l3 = sp.arm_l3_mm;
            let r_w = sp.weld_leg_mm;
            let l2_val = inp.computed_l2_mm().unwrap_or(0.0);
            let c_val = inp.computed_c_mm().unwrap_or(0.0);
            let arm = 100.0 + l2_val + s + l3;
            let w_len =
                2.0 * l1 + 2.0 * s + 0.5 * PI * f_e + h_w - f_e - 8.0 * r_w + 2.0 * PI * r_w;
            let a_net = ((d1 - d_hole) * s + 2.0 * (d1 - d_hole) * s2).max(1.0);

            let f_v_kn_disp =
                res.design_load_kn * res.sling_angle_used_deg.to_radians().cos().max(0.05);
            stress_steps.push(FormulaStep {
                title: "吊孔挤压应力校核（A.1.3-6 Hertz 接触式，[σcz]=2σs）".to_string(),
                symbol_lhs: "σ_cz".to_string(),
                symbol_rhs: "0.591·√[F_L·E·(D−d₁)/((S+2S₂)·D·d₁)]".to_string(),
                substituted_rhs: format!(
                    "F_L={:.1}kN、E={:.0}、D={:.0}、d₁={:.0}、S+2S₂={:.0} ≤ 2σs={:.1}",
                    res.design_load_kn,
                    inp.elastic_modulus_mpa,
                    d_hole,
                    inp.pin_shaft_dia_mm,
                    s + 2.0 * s2,
                    res.bearing_allowable_mpa
                ),
                result_value: res.bearing_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: if res.bearing_ratio < 0.0 {
                    None
                } else {
                    Some(res.bearing_ratio <= 1.0)
                },
            });
            stress_steps.push(FormulaStep {
                title: "吊耳头部净截面拉伸/剪切校核（A.1.4-3/-5，耳板+两侧系缆环板）".to_string(),
                symbol_lhs: "σ_L / τ_L".to_string(),
                symbol_rhs: "F_L / [(2R−D)·S + 2(D₁−D)·S₂]  （2R=D₁）".to_string(),
                substituted_rhs: format!(
                    "F_L={:.1}kN / A_net={:.0}mm² ≤ [σ]={:.1} / [τ]={:.1}",
                    res.design_load_kn, a_net, res.primary_allowable_mpa, res.shear_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.head_net_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "系缆环板焊接接头剪切校核（A.1.4-6）".to_string(),
                symbol_lhs: "τ_p".to_string(),
                symbol_rhs: "F_L / (4.39·S₂·D₁)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (4.39 × {:.0} × {:.0}) ≤ {:.1}",
                    res.design_load_kn, s2, d1, res.shear_allowable_mpa
                ),
                result_value: res.pad_weld_ratio * res.shear_allowable_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.pad_weld_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "B-B 截面卧置弯曲应力校核（A.2.5-2）".to_string(),
                symbol_lhs: "σ_w".to_string(),
                symbol_rhs: "6·F_v·(100+L₂+S+L₃)·10³ / (H²·S)".to_string(),
                substituted_rhs: format!(
                    "6×{:.1}×10³×({:.0})/({:.0}²×{:.0}) ≤ {:.1}　[100+L₂({:.1})+S({:.0})+L₃({:.0})={:.0}]",
                    f_v_kn_disp,
                    arm,
                    h_w,
                    s,
                    res.primary_allowable_mpa,
                    l2_val,
                    s,
                    l3,
                    arm
                ),
                result_value: res.bb_comb_ratio * res.primary_allowable_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.bb_comb_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "B-B 截面剪切与卧置组合应力校核（A.2.5-1/-3）".to_string(),
                symbol_lhs: "τ_v / σ_e".to_string(),
                symbol_rhs: "F_v/[(H−F)·S]，σ_e=√(σ_w²+τ_v²)".to_string(),
                substituted_rhs: format!(
                    "(H−F)·S=({:.0}−{:.0})×{:.0}={:.0}mm²；组合比 {:.2} ≤ 1",
                    h_w,
                    f_e,
                    s,
                    (h_w - f_e) * s,
                    res.bb_comb_ratio
                ),
                result_value: res.bb_comb_ratio * res.primary_allowable_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.bb_comb_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "B-B 截面竖直组合应力校核（A.2.5-4/-5/-6）".to_string(),
                symbol_lhs: "σ_cv".to_string(),
                symbol_rhs: "√(σ_v² + τ_h²)，σ_v=F_v/[(H−F)S]、τ_h=F_h/[(H−F)S]".to_string(),
                substituted_rhs: format!(
                    "吊索角 θ={:.1}°，竖直组合比 {:.2} ≤ 1",
                    res.sling_angle_used_deg, res.vert_comb_ratio
                ),
                result_value: res.vert_comb_ratio * res.primary_allowable_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.vert_comb_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "吊耳与垫板连接角焊缝剪切校核（A.2.6-1/-2）".to_string(),
                symbol_lhs: "τ_es / τ_et".to_string(),
                symbol_rhs: "F / [(2L₁+2S+0.5πF+H−F−8r+2πr)·0.8·S₂]".to_string(),
                substituted_rhs: format!(
                    "焊缝长 {:.0}mm（L₁={:.0}/S={:.0}/F={:.0}/H={:.0}/r={:.0}），焊脚 0.8×{:.0} ≤ [τ]={:.1}",
                    w_len, l1, s, f_e, h_w, r_w, s2, res.weld_allowable_mpa
                ),
                result_value: res.weld_ratio * res.weld_allowable_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(res.weld_ratio <= 1.0),
            });
            stress_steps.push(FormulaStep {
                title: "安装距离 L₂ / C（表 9.0.2 注公式，随设备 DN 与封头参数变化）".to_string(),
                symbol_lhs: "L₂ / C".to_string(),
                symbol_rhs: "L₂=(δ+h₁)/3+4·h₂；C=0.0286·DN+S₁".to_string(),
                substituted_rhs: format!(
                    "DN={:.0}、{}、δ={:.0}、h₂={:.0} → L₂={:.1}、C={:.1}",
                    inp.device_dn_mm,
                    inp.head_kind.label(),
                    inp.head_thk_mm,
                    inp.head_straight_mm,
                    l2_val,
                    c_val
                ),
                result_value: l2_val,
                unit: "mm".to_string(),
                status_ok: None,
            });
        } else {
            stress_steps.push(FormulaStep {
                title: "耳板净截面拉伸应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "σ_t".to_string(),
                symbol_rhs: "F_d / (B_net · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (B_net × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.primary_allowable_mpa
                ),
                result_value: res.primary_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            stress_steps.push(FormulaStep {
                title: "销孔局部挤压应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "σ_c".to_string(),
                symbol_rhs: "F_d / (d_pin · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / ({:.0} × {:.0}) ≤ {:.1}",
                    res.design_load_kn,
                    inp.pin_hole_dia_mm,
                    inp.thickness_or_dia_mm,
                    res.bearing_allowable_mpa
                ),
                result_value: res.bearing_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            stress_steps.push(FormulaStep {
                title: "耳板端部双面剪切应力校核（几何为估算，不可作为校核依据）".to_string(),
                symbol_lhs: "τ_s".to_string(),
                symbol_rhs: "F_d / (2 · a · δ)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (2 × a × {:.0}) ≤ {:.1}",
                    res.design_load_kn, inp.thickness_or_dia_mm, res.shear_allowable_mpa
                ),
                result_value: res.shear_stress_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
        }

        if inp.sp_detail.is_none() {
            stress_steps.push(FormulaStep {
                title: if is_ax {
                    "吊耳与壳体/垫板连接角焊缝剪应力校核".to_string()
                } else {
                    "吊耳与壳体/垫板连接角焊缝剪应力校核（几何为估算，不可作为校核依据）"
                        .to_string()
                },
                symbol_lhs: "τ_w".to_string(),
                symbol_rhs: "F_d / (0.7 · K · L_w)".to_string(),
                substituted_rhs: format!(
                    "{:.1}×10³ / (0.7·K·L_w) ≤ {:.1}",
                    res.design_load_kn, res.weld_allowable_mpa
                ),
                result_value: res.weld_shear_mpa,
                unit: "MPa".to_string(),
                status_ok: if is_ax {
                    Some(res.weld_shear_mpa <= res.weld_allowable_mpa)
                } else {
                    None
                },
            });
        }

        FormulaReport {
            title: format!("吊耳强度计算书 — {}", inp.name),
            standard_ref: "HG/T 21574-2018《化工设备吊耳设计选用规范》 / GB/T 150.2-2024"
                .to_string(),
            summary_line: format!(
                "{} | 材料 {} ([σ]={:.1} MPa) | 几何来源：{} | {}",
                inp.name, inp.material, inp.allowable_stress_mpa, res.geometry_source, res.summary
            ),
            sections: vec![
                load_sec,
                FormulaSection {
                    heading: "二、吊耳本体与连接焊缝强度评定".to_string(),
                    steps: stress_steps,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一个挂接了标准细部真源的侧吊耳输入
    fn sp_input(rated_ton: f64) -> LiftingLugCalcInput {
        assert!(
            StandardsCatalog::find_sp_lug_detail(rated_ton).is_some(),
            "SP-{rated_ton}t 细部真源应存在"
        );
        let sp = StandardsCatalog::find_sp_lug_detail(rated_ton)
            .unwrap_or(&pv_standards::SP_LUG_DETAIL_STANDARDS[0]);
        LiftingLugCalcInput::new(
            format!("侧吊耳 SP-{rated_ton:.0}t"),
            LiftingLugKind::PlateSide,
            "Q345R",
            189.0,
            2,
            rated_ton,
            sp.arm_l1_mm + sp.arm_l3_mm,
            sp.plate_s_mm,
            sp.pin_hole_dia_mm,
        )
        .with_sp_detail(rated_ton)
    }

    /// SP-4（10t）真源：S=12、D=80、D1=160、S2=8、F=70、H=200、L1=140、L3=110、r=20、S1=10
    #[test]
    fn sp4_truth_table_values() {
        let sp = StandardsCatalog::find_sp_lug_detail(10.0)
            .unwrap_or(&pv_standards::SP_LUG_DETAIL_STANDARDS[0]);
        assert_eq!(sp.code, "SP-4"); // 标准系列号（VCAD 命名 SP-10=10t 档）
        assert_eq!(sp.plate_s_mm, 12.0);
        assert_eq!(sp.pin_hole_dia_mm, 80.0);
        assert_eq!(sp.boss_dia_mm, 160.0);
        assert_eq!(sp.boss_thk_mm, 8.0);
        assert_eq!(sp.edge_f_mm, 70.0);
        assert_eq!(sp.plate_h_mm, 200.0);
        assert_eq!(sp.arm_l1_mm, 140.0);
        assert_eq!(sp.arm_l3_mm, 110.0);
        assert_eq!(sp.weld_leg_mm, 20.0);
        assert_eq!(sp.pad_thk_mm, 10.0);
    }

    /// 表 9.0.2 注公式：L₂=(δ+h₁)/3+4h₂（椭圆 h₁=0.25DN）、C=0.0286·DN+S₁
    #[test]
    fn l2_and_c_match_table_note() {
        let mut inp = sp_input(10.0);
        inp.device_dn_mm = 2000.0;
        inp.head_kind = LugHeadKind::StandardElliptical;
        inp.head_thk_mm = 16.0;
        inp.head_straight_mm = 40.0;
        // h₁ = 0.25×2000 = 500 → L₂ = (16+500)/3 + 160 = 332.0
        let l2 = inp.computed_l2_mm().unwrap_or(f64::NAN);
        assert!((l2 - 332.0).abs() < 0.5, "L₂={l2}");
        // C = 0.0286×2000 + S₁(10) = 67.2
        let c = inp.computed_c_mm().unwrap_or(f64::NAN);
        assert!((c - 67.2).abs() < 0.1, "C={c}");
        // 半球形：h₁ = 0.5×2000 = 1000 → L₂ = (16+1000)/3 + 160 = 498.67
        inp.head_kind = LugHeadKind::Hemispherical;
        let l2h = inp.computed_l2_mm().unwrap_or(f64::NAN);
        assert!((l2h - 498.67).abs() < 0.5, "L₂半球={l2h}");
        // 其他型式封头：L₂ 由设计者给出 → None
        inp.head_kind = LugHeadKind::Custom;
        assert!(inp.computed_l2_mm().is_none());
    }

    /// A.2 全公式链忠实性（手算锚定 SP-4/10t，θ=0，DN=2000，δ=16，h₂=40，d₁=72，E=206000）：
    /// F_v = 1.2×1.1×10×9810 = 129 447.78 N；F_L = F_v（θ=0）；F_h = 0
    /// L₂=332 → 力臂=100+332+12+110=554
    /// σ_w = 6×129447.78×554/(200²×12) = 896.4 MPa（B-B 弯曲主控，如实判超限）
    /// τ_v = 129447.78/((200−70)×12) = 83.1 MPa
    /// 头部 A_net = (160−80)×12 + 2×(160−80)×8 = 2240 → σ_L = 57.8 MPa
    /// 环板焊缝 τ_p = 129447.78/(4.39×8×160) = 23.0 MPa
    /// 焊缝长 = 2×140+2×12+0.5π×70+200−70−8×20+2π×20 = 509.6 → τ_es = 129447.78/(0.8×8×509.6) = 39.7
    /// 挤压 σ_cz = 0.591×√[129447.78×206000×8/(28×80×72)] = 679.7 ≤ 2σs=690
    #[test]
    fn sp4_full_chain_matches_hand_calculation() {
        let mut inp = sp_input(10.0);
        inp.device_dn_mm = 2000.0;
        inp.head_thk_mm = 16.0;
        inp.head_straight_mm = 40.0;
        inp.pin_shaft_dia_mm = 72.0;
        inp.yield_stress_mpa = 345.0;
        let res = LiftingLugEngine::calculate(&inp);

        assert!(
            (res.design_load_kn - 129.44778).abs() < 0.1,
            "F_d={}",
            res.design_load_kn
        );
        assert!((res.l2_mm.unwrap_or(f64::NAN) - 332.0).abs() < 0.5);
        // B-B 弯曲主控（超限如实披露）
        assert!(
            (res.bb_comb_ratio * 189.0 - 900.0).abs() < 6.0,
            "B-B组合应力={}",
            res.bb_comb_ratio * 189.0
        );
        assert!(
            !res.passed,
            "SP-4@DN2000 满额 B-B 弯曲超限应如实报超限: {}",
            res.summary
        );
        assert!(
            res.summary.contains("B-B卧置组合"),
            "主控项提示: {}",
            res.summary
        );
        // 头部净截面 57.8/189 ≈ 0.306
        // σ_L/σ=0.306、τ_L/τ=0.510 → 取大 0.510
        assert!(
            (res.head_net_ratio - 0.5096).abs() < 0.01,
            "head={}",
            res.head_net_ratio
        );
        // 环板焊缝 23.0/113.4 ≈ 0.203
        assert!(
            (res.pad_weld_ratio - 23.03 / 113.4).abs() < 0.02,
            "pad={}",
            res.pad_weld_ratio
        );
        // 挤压 679.7/690 ≈ 0.985
        assert!(
            (res.bearing_ratio - 679.7 / 690.0).abs() < 0.05,
            "brg={}",
            res.bearing_ratio
        );
    }

    /// 审核 A2：θ=60° 载荷分解手算锚点（几何同 sp4_full_chain，吊索角取 60°）。
    ///
    /// 依据 HG/T 21574 附录 A 载荷体系（代码自注释 A.1.3-3/-4）：
    /// F_L=K₁K₂Qg/cosθ（吊索向）、F_v=K₁K₂Qg（竖直）、F_h=F_v·tanθ。
    /// 手算（10t、K₁K₂=1.32、g=9.80665 → 基准 F_v=129.44778 kN）：
    /// - θ=60°：F_L=258.89556 kN、F_v=129.44778 kN、F_h=224.21947 kN
    /// - B-B 截面（竖直系）：bb_a=(200−70)×12=1560、力臂=100+332+12+110=554；
    ///   σ_w=6×129447.78×554/480000=896.43、τ_v=82.98、组合=900.26 MPa（与 θ=0 相同）
    /// - 头部净截面（吊索向）：A_net=(160−80)×12+2×(160−80)×8=2240；
    ///   σ_L=τ_L=258895.56/2240=115.58 → 比值 115.58/113.4=1.0192（θ=0 的一半）
    /// - 吊孔挤压（∝√F_L）：θ=0 的 679.7 → 961.2 MPa，比值 ×√2=1.3930
    ///
    /// 旧实现把 F_L 再当竖直分量二次除 cosθ：竖直系应力 ×1/cos（60° 时 ×2）、
    /// 吊索向 ×1/cos²（×4）、挤压 ×2——本测试全链防回退。
    #[test]
    fn sp4_sling_angle_60_load_decomposition_matches_hand_calc() {
        let mut inp0 = sp_input(10.0);
        inp0.device_dn_mm = 2000.0;
        inp0.head_thk_mm = 16.0;
        inp0.head_straight_mm = 40.0;
        inp0.pin_shaft_dia_mm = 72.0;
        inp0.yield_stress_mpa = 345.0;
        let mut inp60 = inp0.clone();
        inp60.sling_angle_deg = 60.0;
        let r0 = LiftingLugEngine::calculate(&inp0);
        let r60 = LiftingLugEngine::calculate(&inp60);

        // 吊索向设计载荷：F_d(60°)=F_v/cos60°=258.89556 kN（×2 于 θ=0）
        assert!(
            (r60.design_load_kn - 258.89556).abs() < 0.1,
            "F_d(60°)={}",
            r60.design_load_kn
        );
        assert!((r60.design_load_kn - 2.0 * r0.design_load_kn).abs() < 1e-6);

        // B-B 竖直系（F_v=K₁K₂Qg 与 θ 无关）：组合应力与 θ=0 完全一致，非旧实现的 ×2
        assert!(
            (r60.bb_comb_ratio - r0.bb_comb_ratio).abs() < 1e-9,
            "bb 60°={} vs 0°={}（旧实现会 ×2）",
            r60.bb_comb_ratio,
            r0.bb_comb_ratio
        );
        // 手算锚点：σ_w=896.43、τ_v=82.98 → 组合 900.26 MPa
        assert!(
            (r60.bb_comb_ratio * 189.0 - 900.26).abs() < 1.0,
            "B-B组合应力(60°)={}",
            r60.bb_comb_ratio * 189.0
        );

        // 头部净截面（F_L 竖直→水平方向投影已含在 F_L 内）：×1/cosθ=×2，非旧实现 ×4
        assert!(
            (r60.head_net_ratio - 2.0 * r0.head_net_ratio).abs() < 1e-6,
            "head 60°={} vs 0°={}",
            r60.head_net_ratio,
            r0.head_net_ratio
        );
        assert!(
            (r60.head_net_ratio - 115.578 / 113.4).abs() < 0.01,
            "head_net_ratio(60°)={}（手算 115.578/113.4=1.0192）",
            r60.head_net_ratio
        );

        // 吊孔挤压 ∝ √F_L：×√2
        assert!(
            (r60.bearing_ratio - r0.bearing_ratio * 2.0f64.sqrt()).abs() < 1e-6,
            "brg 60°={} vs 0°={}",
            r60.bearing_ratio,
            r0.bearing_ratio
        );

        // 竖直组合（σ_v 同 θ=0、τ_h=F_v·tan60°/bb_a）：×2
        assert!(
            (r60.vert_comb_ratio - 2.0 * r0.vert_comb_ratio).abs() < 1e-6,
            "vert 60°={} vs 0°={}",
            r60.vert_comb_ratio,
            r0.vert_comb_ratio
        );

        // 焊缝（τ_es ∝ F_v 不变、τ_et ∝ F_h=tan60°·F_v 且 60° 时主控）：×tan60°
        assert!(
            (r60.weld_ratio - r0.weld_ratio * 60f64.to_radians().tan()).abs() < 1e-6,
            "weld 60°={} vs 0°={}",
            r60.weld_ratio,
            r0.weld_ratio
        );
    }

    /// 吊索角 60° 载荷加倍且计算书打印实际角度（P0-1 回归）
    #[test]
    fn sling_angle_60deg_is_not_truncated() {
        let base = sp_input(10.0);
        let mut inp60 = base.clone();
        inp60.sling_angle_deg = 60.0;
        let res60 = LiftingLugEngine::calculate(&inp60);
        let mut inp0 = base.clone();
        inp0.sling_angle_deg = 0.0;
        let res0 = LiftingLugEngine::calculate(&inp0);
        assert!((res60.design_load_kn / res0.design_load_kn - 2.0).abs() < 0.01);
        assert!((res60.sling_angle_used_deg - 60.0).abs() < 1e-9);
        let rep = LiftingLugEngine::to_formula_report(&inp60, &res60);
        assert!(
            rep.sections[0].steps[0]
                .substituted_rhs
                .contains("cos(60.0°)")
        );
    }

    /// 缺真源不出合格结论（P0-2 回归）
    #[test]
    fn missing_standard_geometry_must_not_report_pass() {
        let mut inp = sp_input(10.0);
        inp.sp_detail = None;
        let res = LiftingLugEngine::calculate(&inp);
        assert!(!res.passed);
        assert!(res.summary.contains("未校核"));
    }

    /// P0 回归：SP 吊耳缺销轴直径（挤压项未校核）时不得报「附录 A 全项合格」
    #[test]
    fn sp_lug_missing_pin_shaft_must_not_report_all_pass() {
        let mut missing = sp_input(10.0);
        missing.device_dn_mm = 2000.0;
        missing.head_thk_mm = 16.0;
        missing.head_straight_mm = 40.0;
        missing.yield_stress_mpa = 345.0;
        // 未给销轴直径 → 挤压比 -1（未校核）
        missing.pin_shaft_dia_mm = 0.0;
        let res_missing = LiftingLugEngine::calculate(&missing);
        assert!(
            res_missing.bearing_ratio < 0.0,
            "缺销轴直径时挤压比应为负（未校核），实际 {}",
            res_missing.bearing_ratio
        );
        assert!(
            !res_missing.passed,
            "挤压项未校核时绝不能判合格: {}",
            res_missing.summary
        );
        assert!(
            !res_missing.summary.contains("附录A全项"),
            "挤压项未校核时不得出现「附录A全项」合格文案: {}",
            res_missing.summary
        );
        assert!(
            res_missing.summary.contains("挤压"),
            "summary 应指出挤压未校核: {}",
            res_missing.summary
        );

        // 销轴径不小于销孔，同样无法计算挤压 → 仍为未校核
        let mut oversized = missing.clone();
        oversized.pin_shaft_dia_mm = 200.0;
        let res_oversized = LiftingLugEngine::calculate(&oversized);
        assert!(res_oversized.bearing_ratio < 0.0);
        assert!(!res_oversized.passed);

        // 补齐合规销轴径后挤压项可算（挤压比转正），证明拦截条件是缺参而非恒假
        let mut ok = missing.clone();
        ok.pin_shaft_dia_mm = 72.0;
        let res_ok = LiftingLugEngine::calculate(&ok);
        assert!(
            res_ok.bearing_ratio > 0.0,
            "补齐销轴径后挤压比应可计算，实际 {}",
            res_ok.bearing_ratio
        );
    }

    /// 超表上限不得静默降级
    #[test]
    fn sp_detail_lookup_rejects_over_capacity() {
        assert!(StandardsCatalog::find_sp_lug_detail(200.0).is_some());
        assert!(StandardsCatalog::find_sp_lug_detail(500.0).is_none());
    }

    /// 吊索角超范围阻断合格
    #[test]
    fn excessive_sling_angle_blocks_pass() {
        let mut inp = sp_input(10.0);
        inp.sling_angle_deg = 75.0;
        let res = LiftingLugEngine::calculate(&inp);
        assert!(!res.passed);
        assert!(res.summary.contains("超出"));
    }

    /// 轴耳分支回归
    #[test]
    fn trunnion_shaft_undersized_fails_check() {
        let inp = LiftingLugCalcInput::new(
            "轴耳 AX-40t",
            LiftingLugKind::TrunnionShaft,
            "Q345R",
            189.0,
            2,
            40.0,
            300.0,
            60.0,
            0.0,
        );
        let res = LiftingLugEngine::calculate(&inp);
        assert!(!res.passed);
        assert!(res.max_utilization_ratio > 1.0);
    }

    /// 回归：SP 吊耳在 θ=60° 时 F_L = 2·F_v（不得二次除以 cosθ 变成 4 倍），且 B-B 卧置弯矩仅随竖直载荷 F_v
    #[test]
    fn sp_lug_60deg_does_not_double_divide_cos_theta() {
        let mut inp0 = sp_input(10.0);
        inp0.device_dn_mm = 2000.0;
        inp0.sling_angle_deg = 0.0;
        let res0 = LiftingLugEngine::calculate(&inp0);

        let mut inp60 = inp0.clone();
        inp60.sling_angle_deg = 60.0;
        let res60 = LiftingLugEngine::calculate(&inp60);

        // 头部净截面按 F_L = F_v / cos(60°) = 2·F_v，比值应严格为 2.0
        assert!((res60.head_net_ratio / res0.head_net_ratio - 2.0).abs() < 0.02);
        // B-B 卧置组合组合应力按 F_v，与吊索角无关，应与 θ=0° 一致
        assert!((res60.bb_comb_ratio - res0.bb_comb_ratio).abs() < 1e-6);
    }

    #[test]
    fn test_ax_lug_uses_hollow_pipe_modulus() {
        let inp = LiftingLugCalcInput::new(
            "轴耳 AXA-1",
            LiftingLugKind::TrunnionShaft,
            "Q345R",
            189.0,
            2,
            10.0,
            120.0,
            159.0,
            0.0,
        );
        let res = LiftingLugEngine::calculate(&inp);
        assert!(res.geometry_source.contains("空心管轴"));
        assert!(res.geometry_source.contains("AXA-1"));
        // 159x12 空心管截面积明显小于实心圆截面，弯曲应力应大于实心假设
        let solid_w = PI * 159.0_f64.powi(3) / 32.0;
        let f_d_n = 1.2 * 1.1 * (10.0 * 0.5) * 9.80665 * 1000.0;
        let l_arm = 120.0 * 0.55;
        let solid_sigma = (f_d_n * l_arm) / solid_w;
        assert!(res.primary_stress_mpa > solid_sigma);
    }
}
