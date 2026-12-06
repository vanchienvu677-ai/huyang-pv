//! 特种内衬排板下料、焊缝避让、接管翻边减薄与整机衬胶/衬氟面积核算引擎
//!
//! 几何面积公式严格复用 L0 `pv-geom::formulas`（2:1 椭圆封头曲面面积 `1.084 * Di²`）。

use crate::LiningSystem;
use pv_geom::formulas::{cone_props, elliptical_head_2to1_surface_area_m2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 标准内衬卷材/板材定尺幅宽规格
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum LiningSheetWidth {
    /// 1200.0 mm 标准定尺板
    W1200,
    /// 1500.0 mm 加宽定尺板
    W1500,
    /// 自定义幅宽（mm）
    Custom(f64),
}

impl LiningSheetWidth {
    /// 返回幅宽（mm）
    #[must_use]
    pub fn width_mm(self) -> f64 {
        match self {
            Self::W1200 => 1200.0,
            Self::W1500 => 1500.0,
            Self::Custom(w) => w,
        }
    }
}

/// 内衬板材拼缝对缝与搭接形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum LiningJointType {
    /// PTFE 60° V型坡口热熔焊
    ButtVGroove,
    /// 橡胶 1:3~1:4 斜面搭接
    BeveledLap,
    /// 盖缝压条熔接
    CoverStrap,
    /// 整体无缝滚塑/模压
    Seamless,
}

/// 内衬拼缝下料几何参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiningJointParams {
    pub joint_type: LiningJointType,
    /// 搭接宽度（mm，对接为 0）
    pub lap_width_mm: f64,
    /// 坡口斜面角度（deg）
    pub bevel_angle_deg: f64,
    /// 切边与对缝修切余量（mm）
    pub trim_allowance_mm: f64,
    /// 盖缝压条宽度（mm，无压条为 0）
    pub cover_strip_width_mm: f64,
}

impl LiningJointParams {
    /// 单层橡胶板坡口搭接默认参数
    #[must_use]
    pub const fn default_rubber() -> Self {
        Self {
            joint_type: LiningJointType::BeveledLap,
            lap_width_mm: 40.0,
            bevel_angle_deg: 18.0,
            trim_allowance_mm: 10.0,
            cover_strip_width_mm: 0.0,
        }
    }

    /// 双层橡胶底层搭接默认参数
    #[must_use]
    pub const fn default_rubber_base() -> Self {
        Self {
            joint_type: LiningJointType::BeveledLap,
            lap_width_mm: 30.0,
            bevel_angle_deg: 18.0,
            trim_allowance_mm: 10.0,
            cover_strip_width_mm: 0.0,
        }
    }

    /// 双层橡胶面层搭接默认参数
    #[must_use]
    pub const fn default_rubber_top() -> Self {
        Self {
            joint_type: LiningJointType::BeveledLap,
            lap_width_mm: 50.0,
            bevel_angle_deg: 18.0,
            trim_allowance_mm: 10.0,
            cover_strip_width_mm: 0.0,
        }
    }

    /// PTFE 钠化板 60° V型对接焊默认参数
    #[must_use]
    pub const fn default_ptfe() -> Self {
        Self {
            joint_type: LiningJointType::ButtVGroove,
            lap_width_mm: 0.0,
            bevel_angle_deg: 60.0,
            trim_allowance_mm: 10.0,
            cover_strip_width_mm: 0.0,
        }
    }

    /// 整体滚塑/模压无焊缝
    #[must_use]
    pub const fn default_seamless() -> Self {
        Self {
            joint_type: LiningJointType::Seamless,
            lap_width_mm: 0.0,
            bevel_angle_deg: 0.0,
            trim_allowance_mm: 0.0,
            cover_strip_width_mm: 0.0,
        }
    }
}

/// 单节筒节排板输入参数（L1 解耦接口，不直接依赖 `pv-model`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShellCourseLiningInput {
    pub course_no: u32,
    pub inner_diameter_mm: f64,
    pub length_mm: f64,
    pub z_bottom_mm: f64,
    /// 母材纵向焊缝方位角（deg）
    pub metal_seam_angle_deg: f64,
}

/// 接管内衬与翻边计算输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleLiningInput {
    pub tag: String,
    pub pipe_od_mm: f64,
    pub pipe_thickness_mm: f64,
    pub projection_len_mm: f64,
    pub internal_projection_mm: f64,
    pub clock_angle_deg: f64,
    /// 法兰翻边密封面外径（mm；若 <= pipe_od_mm 则按 pipe_od_mm + 40mm 估算）
    pub flange_lining_lip_od_mm: f64,
    /// 管口根部内转角圆角半径 R（mm）
    pub internal_corner_radius_r_mm: f64,
}

impl NozzleLiningInput {
    /// 接管在壳体上的开孔直径（mm，含 2mm 装配间隙）
    #[must_use]
    pub fn hole_cut_diameter_mm(&self) -> f64 {
        self.pipe_od_mm + 2.0
    }
}

/// 单块分块内衬板料下料毛坯数据
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiningStripBlank {
    pub strip_id: String,
    pub layer: u32,
    pub net_width_mm: f64,
    pub net_length_mm: f64,
    pub gross_width_mm: f64,
    pub gross_length_mm: f64,
    pub start_angle_deg: f64,
    pub end_angle_deg: f64,
    pub z_bottom_mm: f64,
    pub z_top_mm: f64,
}

/// 焊缝避让干涉与间距核算问题记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SeamClearanceIssue {
    pub lining_seam_id: String,
    pub metal_seam_desc: String,
    pub actual_clearance_mm: f64,
    pub required_min_mm: f64,
    pub is_critical: bool,
}

/// 单节筒节的内衬排版结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShellLiningLayout {
    pub course_no: u32,
    pub layer: u32,
    pub sheet_width_spec: LiningSheetWidth,
    pub strips_count: usize,
    pub strips: Vec<LiningStripBlank>,
    pub seam_angles_deg: Vec<f64>,
    pub clearance_issues: Vec<SeamClearanceIssue>,
    pub material_utilization_ratio: f64,
}

impl ShellLiningLayout {
    /// 检查排版是否通过全部强制避让门禁（无 critical 问题）
    #[must_use]
    pub fn is_all_clear(&self) -> bool {
        !self.clearance_issues.iter().any(|issue| issue.is_critical)
    }

    /// 获取与母材及开孔的最小实测净距（mm）
    #[must_use]
    pub fn min_clearance_mm(&self) -> f64 {
        self.clearance_issues
            .iter()
            .map(|issue| issue.actual_clearance_mm)
            .fold(f64::INFINITY, f64::min)
    }
}

/// 双层橡胶衬里复合排版计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TwoLayerLiningLayout {
    pub base_layer: ShellLiningLayout,
    pub top_layer: ShellLiningLayout,
    pub min_interlayer_stagger_mm: f64,
    pub layer_stagger_satisfied: bool,
    pub all_metal_avoidance_satisfied: bool,
}

/// 接管直管内衬展开长与法兰翻边成型几何参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleLiningFlaringBlank {
    pub nozzle_tag: String,
    pub pipe_inner_dia_mm: f64,
    pub pipe_lining_axial_len_mm: f64,
    pub flaring_lip_od_mm: f64,
    pub flaring_radial_width_mm: f64,
    pub corner_arc_len_mm: f64,
    pub lip_annular_area_m2: f64,
    pub total_lining_area_m2: f64,
    pub outer_edge_strain_pct: f64,
    pub thinned_thickness_mm: f64,
    pub thinning_ratio_pct: f64,
    pub is_thinning_acceptable: bool,
}

/// 球面 / 碟形 / 球冠封头内衬核算输入（支持直传精确几何内表面积或由球冠弧参数核算）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DishedHeadLiningInput {
    /// 封头公称内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 球冠内表面曲率半径 Ri / SR（mm）
    pub crown_radius_mm: f64,
    /// 折边内圆弧半径 r（mm，半球形或球冠形可为 0）
    pub knuckle_radius_mm: f64,
    /// 直边段高度 h_sf（mm）
    pub straight_flange_mm: f64,
    /// 上游按精确解析曲面算得的理论内表面积（m²，> 0 时优先使用）
    #[serde(default)]
    pub surface_area_m2: f64,
}

impl DishedHeadLiningInput {
    /// 按精确分段旋转曲面积分计算半球 / 球冠 / 带折边碟形封头理论内表面积（m²）
    ///
    /// - `is_hemispherical == true`：半球 $2\pi r_i^2 + \pi D_i h_{\mathrm{sf}}$
    /// - `knuckle_radius_mm <= 1e-6`（球冠）：严格几何恒等式 $\pi(r_i^2 + h^2) + \pi D_i h_{\mathrm{sf}}$
    /// - `knuckle_radius_mm > 1e-6`（碟形）：球冠带 $2\pi R_i^2(1-\cos\varphi)$ + 折边环带 $2\pi r[(r_i-r)(\pi/2-\varphi)+r\cos\varphi]$ + 直边 $\pi D_i h_{\mathrm{sf}}$
    #[must_use]
    pub fn exact_inner_area_m2(
        inner_diameter_mm: f64,
        crown_radius_mm: f64,
        knuckle_radius_mm: f64,
        straight_flange_mm: f64,
        is_hemispherical: bool,
    ) -> f64 {
        let di = inner_diameter_mm.max(0.0);
        if !di.is_finite() || di <= 0.0 {
            return 0.0;
        }
        let r_i = di * 0.5;
        let sf = straight_flange_mm.max(0.0);
        let sf_area_mm2 = PI * di * sf;
        if is_hemispherical {
            return (2.0 * PI * r_i * r_i + sf_area_mm2) * 1e-6;
        }

        let kr = knuckle_radius_mm.max(0.0);
        if kr <= 1e-6 {
            // 球冠封头：与 pv-model 一致当未传有效 Ri 时按 cr >= r_i + 1.0 保底，避免 2π·Di·(Di/2) 翻倍为整球
            let cr = if crown_radius_mm > r_i {
                crown_radius_mm
            } else {
                r_i + 1.0
            };
            let h = (cr - (cr * cr - r_i * r_i).max(0.0).sqrt()).max(0.0);
            return (PI * (r_i * r_i + h * h) + sf_area_mm2) * 1e-6;
        }

        // 带折边碟形封头（缺省 Ri 回退常用 Di，同时约束 cr > r_i 且 kr < r_i）
        let r_k = kr.min(r_i * 0.49);
        let cr = if crown_radius_mm > r_i {
            crown_radius_mm
        } else {
            di
        };
        let sin_phi = ((r_i - r_k) / (cr - r_k).max(1.0)).clamp(0.0, 1.0);
        let phi = sin_phi.asin();
        let cos_phi = (1.0 - sin_phi * sin_phi).max(0.0).sqrt();
        let crown_area_mm2 = 2.0 * PI * cr * cr * (1.0 - cos_phi);
        let knuckle_area_mm2 =
            2.0 * PI * r_k * ((r_i - r_k) * (std::f64::consts::FRAC_PI_2 - phi) + r_k * cos_phi);
        ((crown_area_mm2 + knuckle_area_mm2 + sf_area_mm2) * 1e-6).max(PI * r_i * r_i * 1e-6)
    }

    /// 计算单个球面/碟形/球冠封头理论内表面积（m²）
    #[must_use]
    pub fn area_m2(&self) -> f64 {
        if self.surface_area_m2.is_finite() && self.surface_area_m2 > 0.0 {
            return self.surface_area_m2;
        }
        let r_i = self.inner_diameter_mm * 0.5;
        let is_hemi = self.knuckle_radius_mm <= 1e-3 && (self.crown_radius_mm - r_i).abs() <= 1e-3;
        Self::exact_inner_area_m2(
            self.inner_diameter_mm,
            self.crown_radius_mm,
            self.knuckle_radius_mm,
            self.straight_flange_mm,
            is_hemi,
        )
    }
}

/// 整机衬胶/衬氟内表面积核算输入
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VesselLiningAreaInput {
    /// 圆筒段 `(内径 mm, 长度 mm)`
    pub cylinders: Vec<(f64, f64)>,
    /// 2:1 标准椭圆封头 `(内径 mm, 直边高度 mm)`
    pub elliptical_heads: Vec<(f64, f64)>,
    /// 球面/碟形/球冠/半球封头列表
    #[serde(default)]
    pub dished_heads: Vec<DishedHeadLiningInput>,
    /// 球壳 `(内径 mm)` 列表（按 `π * Di²` 计算整球内表面积）
    #[serde(default)]
    pub sphere_shells_di_mm: Vec<f64>,
    /// 锥壳段 `(大端内径 mm, 小端内径 mm, 壁厚 mm, 轴向长度 mm)`
    pub cones: Vec<(f64, f64, f64, f64)>,
    /// 平盖 `(内径或翻边外径 mm)`
    pub flat_covers_dia_mm: Vec<f64>,
    /// 管板内衬/耐蚀覆层有效面积列表（m²，由 L2 桥接层按换热器管板核算后传入）
    #[serde(default)]
    pub tubesheet_areas_m2: Vec<f64>,
    /// 接管列表
    pub nozzles: Vec<NozzleLiningInput>,
}

/// 整机衬胶/衬氟内表面积与衬层重量汇总结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VesselLiningAreaSummary {
    /// 筒体理论内表面积（m²）
    pub cylinder_area_m2: f64,
    /// 封头理论内表面积（m²，含 2:1 椭圆封头及半球/碟形/球冠封头）
    pub head_area_m2: f64,
    /// 球壳理论内表面积（m²，π·Di²）
    #[serde(default)]
    pub sphere_shell_area_m2: f64,
    /// 锥壳理论内表面积（m²）
    pub cone_area_m2: f64,
    /// 平盖内衬面积（m²）
    pub flat_cover_area_m2: f64,
    /// 管板内衬/耐蚀覆层有效面积（m²，换热器管板端面扣孔后折算）
    #[serde(default)]
    pub tubesheet_area_m2: f64,
    /// 接管内壁与翻边环几何净面积（m²，不含 20% 成型下料余量）
    pub nozzle_area_m2: f64,
    /// 整机内衬净面积（m²）
    pub total_net_area_m2: f64,
    /// 计入工艺排板损耗系数后的采购毛面积（m²）
    pub total_gross_area_m2: f64,
    /// 损耗系数（如板衬 1.15、双层衬胶 1.18、无缝滚塑/鳞片 1.05）
    pub wastage_factor: f64,
    /// 估算衬层净重（kg）
    pub lining_weight_kg: f64,
    /// 各接管翻边减薄校验明细
    pub nozzle_flaring_blanks: Vec<NozzleLiningFlaringBlank>,
}

fn minimal_angle_diff_deg(a: f64, b: f64) -> f64 {
    let diff = (a - b).abs() % 360.0;
    if diff > 180.0 { 360.0 - diff } else { diff }
}

/// 特种内衬几何排版、焊缝避让与面积计算引擎
pub struct LiningLayoutEngine;

impl LiningLayoutEngine {
    /// 自动寻找最佳相位角，最大化内衬纵向拼缝与母材纵缝及接管开孔边缘的周向净弧长
    ///
    /// 返回 `(optimal_phase_deg, max_min_clearance_mm)`。
    #[must_use]
    pub fn find_optimal_phase_angle(
        inner_dia_mm: f64,
        strips_count: usize,
        metal_seam_angle_deg: f64,
        nozzles: &[NozzleLiningInput],
    ) -> (f64, f64) {
        if inner_dia_mm <= 0.0 || strips_count == 0 {
            return (0.0, 0.0);
        }

        let radius = inner_dia_mm * 0.5;

        if strips_count == 1 {
            let seam_angle = (metal_seam_angle_deg + 180.0) % 360.0;
            let arc_dist_metal =
                minimal_angle_diff_deg(seam_angle, metal_seam_angle_deg) * (PI / 180.0) * radius;
            let mut min_clearance = arc_dist_metal;
            for n in nozzles {
                let arc_noz_center =
                    minimal_angle_diff_deg(seam_angle, n.clock_angle_deg) * (PI / 180.0) * radius;
                let arc_noz_edge = (arc_noz_center - n.hole_cut_diameter_mm() * 0.5).max(0.0);
                if arc_noz_edge < min_clearance {
                    min_clearance = arc_noz_edge;
                }
            }
            return (seam_angle, min_clearance);
        }

        let delta_angle = 360.0 / (strips_count as f64);
        let mut best_phase = 0.0;
        let mut best_score = -f64::INFINITY;
        let steps = ((delta_angle / 0.5).ceil() as usize).max(1);

        for s in 0..steps {
            let phase = (s as f64) * (delta_angle / steps as f64);
            let mut min_clearance_for_phase = f64::INFINITY;

            for k in 0..strips_count {
                let seam_angle = (phase + (k as f64) * delta_angle) % 360.0;
                let arc_metal = minimal_angle_diff_deg(seam_angle, metal_seam_angle_deg)
                    * (PI / 180.0)
                    * radius;
                if arc_metal < min_clearance_for_phase {
                    min_clearance_for_phase = arc_metal;
                }

                for n in nozzles {
                    let arc_noz_center = minimal_angle_diff_deg(seam_angle, n.clock_angle_deg)
                        * (PI / 180.0)
                        * radius;
                    let arc_noz_edge = (arc_noz_center - n.hole_cut_diameter_mm() * 0.5).max(0.0);
                    if arc_noz_edge < min_clearance_for_phase {
                        min_clearance_for_phase = arc_noz_edge;
                    }
                }
            }

            if min_clearance_for_phase > best_score {
                best_score = min_clearance_for_phase;
                best_phase = phase;
            }
        }

        (best_phase, best_score)
    }

    /// 求解单节筒节的内衬定尺板材分块排版及母材焊缝避让
    #[must_use]
    pub fn layout_shell_course(
        course: &ShellCourseLiningInput,
        nozzles_in_course: &[NozzleLiningInput],
        sheet_width: LiningSheetWidth,
        joint_params: &LiningJointParams,
        layer: u32,
        preferred_phase_deg: Option<f64>,
    ) -> ShellLiningLayout {
        let c_in = PI * course.inner_diameter_mm.max(0.0);
        let effective_sheet_w = (sheet_width.width_mm()
            - joint_params.lap_width_mm
            - 2.0 * joint_params.trim_allowance_mm)
            .max(100.0);

        let strips_count = ((c_in / effective_sheet_w).ceil() as usize).max(1);
        let strip_net_w = c_in / (strips_count as f64);
        let delta_angle = 360.0 / (strips_count as f64);
        let radius = course.inner_diameter_mm * 0.5;

        let start_phase = match preferred_phase_deg {
            Some(phase) => phase.rem_euclid(delta_angle),
            None => {
                let (opt_phase, _) = Self::find_optimal_phase_angle(
                    course.inner_diameter_mm,
                    strips_count,
                    course.metal_seam_angle_deg,
                    nozzles_in_course,
                );
                opt_phase
            }
        };

        let mut strips = Vec::with_capacity(strips_count);
        let mut seam_angles = Vec::with_capacity(strips_count);
        let mut clearance_issues = Vec::new();

        let net_len = course.length_mm.max(0.0);
        let gross_len = net_len + 2.0 * joint_params.trim_allowance_mm.max(10.0);
        let gross_w =
            strip_net_w + joint_params.lap_width_mm + 2.0 * joint_params.trim_allowance_mm;
        let z_top = course.z_bottom_mm + net_len;

        const REQ_MIN_MM: f64 = 50.0;
        const PREF_MIN_MM: f64 = 100.0;

        for k in 0..strips_count {
            let seam_angle = (start_phase + (k as f64) * delta_angle) % 360.0;
            let end_angle = (seam_angle + delta_angle) % 360.0;
            seam_angles.push(seam_angle);

            strips.push(LiningStripBlank {
                strip_id: format!("C{}-L{}-B{}", course.course_no, layer, k + 1),
                layer,
                net_width_mm: strip_net_w,
                net_length_mm: net_len,
                gross_width_mm: gross_w,
                gross_length_mm: gross_len,
                start_angle_deg: seam_angle,
                end_angle_deg: end_angle,
                z_bottom_mm: course.z_bottom_mm,
                z_top_mm: z_top,
            });

            let clearance_metal = minimal_angle_diff_deg(seam_angle, course.metal_seam_angle_deg)
                * (PI / 180.0)
                * radius;
            if clearance_metal < PREF_MIN_MM {
                clearance_issues.push(SeamClearanceIssue {
                    lining_seam_id: format!("C{}-L{}-Seam{}", course.course_no, layer, k + 1),
                    metal_seam_desc: format!(
                        "筒节 {} 母材纵焊缝 ({:.1}°)",
                        course.course_no, course.metal_seam_angle_deg
                    ),
                    actual_clearance_mm: clearance_metal,
                    required_min_mm: REQ_MIN_MM,
                    is_critical: clearance_metal < REQ_MIN_MM,
                });
            }

            for n in nozzles_in_course {
                let arc_noz_center =
                    minimal_angle_diff_deg(seam_angle, n.clock_angle_deg) * (PI / 180.0) * radius;
                let clearance_noz_edge = (arc_noz_center - n.hole_cut_diameter_mm() * 0.5).max(0.0);
                if clearance_noz_edge < PREF_MIN_MM {
                    clearance_issues.push(SeamClearanceIssue {
                        lining_seam_id: format!("C{}-L{}-Seam{}", course.course_no, layer, k + 1),
                        metal_seam_desc: format!(
                            "管口 {} 开孔边缘 (方位 {:.1}°)",
                            n.tag, n.clock_angle_deg
                        ),
                        actual_clearance_mm: clearance_noz_edge,
                        required_min_mm: REQ_MIN_MM,
                        is_critical: clearance_noz_edge < REQ_MIN_MM,
                    });
                }
            }
        }

        let total_net_area = c_in * net_len;
        let total_gross_area = (strips_count as f64) * gross_w * gross_len;
        let util_ratio = (total_net_area / total_gross_area.max(1.0)).min(1.0);

        ShellLiningLayout {
            course_no: course.course_no,
            layer,
            sheet_width_spec: sheet_width,
            strips_count,
            strips,
            seam_angles_deg: seam_angles,
            clearance_issues,
            material_utilization_ratio: util_ratio,
        }
    }

    /// 双层复合橡胶衬里上下层错缝排版求解（要求上下层错开 >= 100mm 且各层避让母材 >= 50mm）
    #[must_use]
    pub fn layout_two_layer_rubber(
        course: &ShellCourseLiningInput,
        nozzles_in_course: &[NozzleLiningInput],
        sheet_width: LiningSheetWidth,
    ) -> TwoLayerLiningLayout {
        let base_joint = LiningJointParams::default_rubber_base();
        let base_layout =
            Self::layout_shell_course(course, nozzles_in_course, sheet_width, &base_joint, 1, None);

        let delta_angle = 360.0 / (base_layout.strips_count as f64);
        let base_phase = base_layout.seam_angles_deg.first().copied().unwrap_or(0.0);
        let radius = (course.inner_diameter_mm * 0.5).max(1.0);

        let half_shift = delta_angle * 0.5;
        let min_stagger_angle = (100.0 / (radius * (PI / 180.0))).max(5.0);

        let mut best_top_phase = (base_phase + half_shift) % delta_angle;
        let mut best_top_score = -f64::INFINITY;

        let search_start = (base_phase + min_stagger_angle) % delta_angle;
        let search_end = (base_phase + delta_angle - min_stagger_angle).rem_euclid(delta_angle);

        let steps = 30usize;
        let span = if search_end >= search_start {
            search_end - search_start
        } else {
            search_end + delta_angle - search_start
        };

        for s in 0..=steps {
            let cand_phase = (search_start + (s as f64) * (span / steps as f64)) % delta_angle;
            let mut min_metal_dist = f64::INFINITY;

            for k in 0..base_layout.strips_count {
                let seam_angle = (cand_phase + (k as f64) * delta_angle) % 360.0;
                let arc_metal = minimal_angle_diff_deg(seam_angle, course.metal_seam_angle_deg)
                    * (PI / 180.0)
                    * radius;
                if arc_metal < min_metal_dist {
                    min_metal_dist = arc_metal;
                }
                for n in nozzles_in_course {
                    let arc_noz = ((minimal_angle_diff_deg(seam_angle, n.clock_angle_deg)
                        * (PI / 180.0)
                        * radius)
                        - n.hole_cut_diameter_mm() * 0.5)
                        .max(0.0);
                    if arc_noz < min_metal_dist {
                        min_metal_dist = arc_noz;
                    }
                }
            }

            if min_metal_dist > best_top_score {
                best_top_score = min_metal_dist;
                best_top_phase = cand_phase;
            }
        }

        let top_joint = LiningJointParams::default_rubber_top();
        let top_layout = Self::layout_shell_course(
            course,
            nozzles_in_course,
            sheet_width,
            &top_joint,
            2,
            Some(best_top_phase),
        );

        let mut min_stagger_arc = f64::INFINITY;
        for &b_angle in &base_layout.seam_angles_deg {
            for &t_angle in &top_layout.seam_angles_deg {
                let arc = minimal_angle_diff_deg(b_angle, t_angle) * (PI / 180.0) * radius;
                if arc < min_stagger_arc {
                    min_stagger_arc = arc;
                }
            }
        }

        let layer_stagger_satisfied = min_stagger_arc >= 99.9;
        let all_metal_avoidance_satisfied = base_layout.is_all_clear() && top_layout.is_all_clear();

        TwoLayerLiningLayout {
            base_layer: base_layout,
            top_layer: top_layout,
            min_interlayer_stagger_mm: min_stagger_arc,
            layer_stagger_satisfied,
            all_metal_avoidance_satisfied,
        }
    }

    /// 计算接管内衬直管轴向展开长与法兰翻边成型几何参数（含外缘拉伸减薄率 ≤ 20% 门禁）
    #[must_use]
    pub fn compute_nozzle_flaring_blank(
        nozzle: &NozzleLiningInput,
        lining_thickness_mm: f64,
    ) -> Option<NozzleLiningFlaringBlank> {
        let d_i = nozzle.pipe_od_mm - 2.0 * nozzle.pipe_thickness_mm;
        if d_i <= 0.0 || lining_thickness_mm <= 0.0 {
            return None;
        }

        let flaring_lip_od = if nozzle.flange_lining_lip_od_mm > nozzle.pipe_od_mm {
            nozzle.flange_lining_lip_od_mm
        } else {
            nozzle.pipe_od_mm + 40.0
        };
        if flaring_lip_od <= d_i {
            return None;
        }

        let corner_r = nozzle.internal_corner_radius_r_mm.max(6.0);
        let radial_flange_w = ((flaring_lip_od - d_i) * 0.5 - corner_r).max(0.0);
        let corner_arc_len = 0.5 * PI * (corner_r + 0.35 * lining_thickness_mm);
        let trim_allowance = 15.0;

        let pipe_axial_len = nozzle.projection_len_mm
            + nozzle.internal_projection_mm
            + radial_flange_w
            + corner_arc_len
            + trim_allowance;

        let lip_annular_area = 0.25 * PI * (flaring_lip_od * flaring_lip_od - d_i * d_i) * 1e-6;
        let cyl_area = PI * d_i * (nozzle.projection_len_mm + nozzle.internal_projection_mm) * 1e-6;
        // 1.20 成型下料余量只计入采购毛面积，不进净面积（否则会被 wastage_factor 二次放大）
        let total_area = lip_annular_area + cyl_area;

        let strain = (flaring_lip_od - d_i) / d_i;
        let thinned_thickness = lining_thickness_mm / (1.0 + strain).sqrt();
        let thinning_ratio_pct = (1.0 - 1.0 / (1.0 + strain).sqrt()) * 100.0;
        let is_thinning_acceptable = thinning_ratio_pct <= 20.0;

        Some(NozzleLiningFlaringBlank {
            nozzle_tag: nozzle.tag.clone(),
            pipe_inner_dia_mm: d_i,
            pipe_lining_axial_len_mm: pipe_axial_len,
            flaring_lip_od_mm: flaring_lip_od,
            flaring_radial_width_mm: radial_flange_w,
            corner_arc_len_mm: corner_arc_len,
            lip_annular_area_m2: lip_annular_area,
            total_lining_area_m2: total_area,
            outer_edge_strain_pct: strain * 100.0,
            thinned_thickness_mm: thinned_thickness,
            thinning_ratio_pct,
            is_thinning_acceptable,
        })
    }

    /// 核算整台设备的衬胶/衬氟内表面积、工艺毛面积与衬层重量
    #[must_use]
    pub fn compute_vessel_lining_area(
        input: &VesselLiningAreaInput,
        lining: &LiningSystem,
    ) -> VesselLiningAreaSummary {
        let cylinder_area_m2: f64 = input
            .cylinders
            .iter()
            .map(|&(di, len)| PI * (di.max(0.0) / 1000.0) * (len.max(0.0) / 1000.0))
            .sum();

        let ellip_head_area_m2: f64 = input
            .elliptical_heads
            .iter()
            .map(|&(di, h)| elliptical_head_2to1_surface_area_m2(di.max(0.0), h.max(0.0)))
            .sum();
        let dished_head_area_m2: f64 = input
            .dished_heads
            .iter()
            .map(DishedHeadLiningInput::area_m2)
            .sum();
        let head_area_m2 = ellip_head_area_m2 + dished_head_area_m2;

        let sphere_shell_area_m2: f64 = input
            .sphere_shells_di_mm
            .iter()
            .map(|&di| {
                let d_m = di.max(0.0) / 1000.0;
                PI * d_m * d_m
            })
            .sum();

        let cone_area_m2: f64 = input
            .cones
            .iter()
            .map(|&(d1, d2, thk, len)| {
                cone_props(d1.max(0.0), d2.max(0.0), thk.max(0.0), len.max(0.0)).3
            })
            .sum();

        let flat_cover_area_m2: f64 = input
            .flat_covers_dia_mm
            .iter()
            .map(|&d| {
                let r = (d.max(0.0) * 0.5) / 1000.0;
                PI * r * r
            })
            .sum();

        let thk_mm = lining.thickness_mm();
        let mut nozzle_flaring_blanks = Vec::new();
        let mut nozzle_area_m2 = 0.0;
        if thk_mm > 0.0 {
            for n in &input.nozzles {
                if let Some(blank) = Self::compute_nozzle_flaring_blank(n, thk_mm) {
                    nozzle_area_m2 += blank.total_lining_area_m2;
                    nozzle_flaring_blanks.push(blank);
                }
            }
        }

        // 管板内衬/覆层面积由上游按换热管孔布局精确核算后逐台传入（非法值钳制为 0）
        let tubesheet_area_m2: f64 = input
            .tubesheet_areas_m2
            .iter()
            .map(|&a| if a.is_finite() && a > 0.0 { a } else { 0.0 })
            .sum();

        let total_net_area_m2 = cylinder_area_m2
            + head_area_m2
            + sphere_shell_area_m2
            + cone_area_m2
            + flat_cover_area_m2
            + tubesheet_area_m2
            + nozzle_area_m2;

        // 工艺备料损耗系数（湖阳厂内排板经验值；后续可接入车间定额表微调）
        let wastage_factor = match lining {
            LiningSystem::None => 1.0,
            LiningSystem::DualLayerCompositeRubber { .. } => 1.18,
            LiningSystem::SingleLayerAcidRubber { .. }
            | LiningSystem::ButylRubberIir { .. }
            | LiningSystem::PtfeSheetBonded { .. }
            | LiningSystem::FepLined {
                is_welded_sheet: true,
                ..
            } => 1.15,
            LiningSystem::PfaMolded { .. }
            | LiningSystem::PtfeMoldedTight { .. }
            | LiningSystem::FepLined {
                is_welded_sheet: false,
                ..
            } => 1.10,
            LiningSystem::RotomoldedPolyolefin { .. }
            | LiningSystem::GlassFlakeVinylEster { .. } => 1.05,
        };

        // 接管成型余量 20% 只作用于接管净面积，并在通用备料损耗系数之前叠加一次
        let total_gross_area_m2 = (total_net_area_m2 + nozzle_area_m2 * 0.20) * wastage_factor;
        let lining_weight_kg = total_net_area_m2 * (thk_mm / 1000.0) * lining.density_kg_m3();

        VesselLiningAreaSummary {
            cylinder_area_m2,
            head_area_m2,
            sphere_shell_area_m2,
            cone_area_m2,
            flat_cover_area_m2,
            tubesheet_area_m2,
            nozzle_area_m2,
            total_net_area_m2,
            total_gross_area_m2,
            wastage_factor,
            lining_weight_kg,
            nozzle_flaring_blanks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_nozzle(tag: &str, angle: f64) -> NozzleLiningInput {
        NozzleLiningInput {
            tag: tag.to_string(),
            pipe_od_mm: 114.3,
            pipe_thickness_mm: 6.0,
            projection_len_mm: 200.0,
            internal_projection_mm: 0.0,
            clock_angle_deg: angle,
            flange_lining_lip_od_mm: 135.0,
            internal_corner_radius_r_mm: 8.0,
        }
    }

    #[test]
    fn sheet_width_tiling_1200_and_1500() {
        let course = ShellCourseLiningInput {
            course_no: 1,
            inner_diameter_mm: 1600.0,
            length_mm: 1200.0,
            z_bottom_mm: 0.0,
            metal_seam_angle_deg: 0.0,
        };
        let ptfe = LiningJointParams::default_ptfe();

        let l1200 = LiningLayoutEngine::layout_shell_course(
            &course,
            &[],
            LiningSheetWidth::W1200,
            &ptfe,
            1,
            None,
        );
        assert_eq!(l1200.strips_count, 5);
        assert!(l1200.material_utilization_ratio > 0.80);

        let l1500 = LiningLayoutEngine::layout_shell_course(
            &course,
            &[],
            LiningSheetWidth::W1500,
            &ptfe,
            1,
            None,
        );
        assert_eq!(l1500.strips_count, 4);
    }

    #[test]
    fn seam_avoidance_and_two_layer_rubber_stagger() {
        let course = ShellCourseLiningInput {
            course_no: 1,
            inner_diameter_mm: 1600.0,
            length_mm: 1800.0,
            z_bottom_mm: 0.0,
            metal_seam_angle_deg: 45.0,
        };
        let nozzles = [sample_nozzle("N1", 90.0)];
        let two_layer =
            LiningLayoutEngine::layout_two_layer_rubber(&course, &nozzles, LiningSheetWidth::W1200);
        assert!(two_layer.layer_stagger_satisfied);
        assert!(two_layer.min_interlayer_stagger_mm >= 100.0);
        assert!(two_layer.all_metal_avoidance_satisfied);
    }

    #[test]
    fn nozzle_flaring_thinning_gate() -> Result<(), String> {
        let ok_nozzle = sample_nozzle("N1", 0.0);
        let ok_blank = LiningLayoutEngine::compute_nozzle_flaring_blank(&ok_nozzle, 4.0)
            .ok_or("正常接管翻边计算失败")?;
        assert!(ok_blank.is_thinning_acceptable);
        assert!(ok_blank.thinning_ratio_pct < 20.0);

        let mut bad_nozzle = sample_nozzle("N_WIDE", 0.0);
        bad_nozzle.pipe_od_mm = 114.0;
        bad_nozzle.pipe_thickness_mm = 7.0;
        bad_nozzle.flange_lining_lip_od_mm = 180.0;
        let bad_blank = LiningLayoutEngine::compute_nozzle_flaring_blank(&bad_nozzle, 4.0)
            .ok_or("大翻边接管计算失败")?;
        assert!(!bad_blank.is_thinning_acceptable);
        assert!(bad_blank.thinning_ratio_pct > 20.0);
        Ok(())
    }

    #[test]
    fn vessel_lining_area_uses_1084_head_formula_redline() {
        let input = VesselLiningAreaInput {
            cylinders: vec![(1000.0, 2000.0)],
            elliptical_heads: vec![(1000.0, 0.0), (1000.0, 0.0)],
            nozzles: vec![sample_nozzle("N1", 0.0)],
            ..Default::default()
        };
        let ptfe = LiningSystem::PtfeSheetBonded {
            thickness_mm: 4.0,
            adhesive_type: "高温环氧".to_string(),
            spark_voltage_kv: 15.0,
        };
        let summary = LiningLayoutEngine::compute_vessel_lining_area(&input, &ptfe);
        assert!((summary.head_area_m2 - 2.168).abs() < 1e-6);
        assert!((summary.cylinder_area_m2 - 2.0 * PI).abs() < 1e-6);
        assert!(summary.nozzle_area_m2 > 0.05);
        // 接管净面积必须是几何值（d_i=102.3, lip=135 → 约 0.0704 m²），不含 1.20 成型余量
        assert!(
            (summary.nozzle_area_m2 - 0.0704).abs() < 1e-3,
            "接管净面积不应含 20% 下料余量，实际 {}",
            summary.nozzle_area_m2
        );
        assert!(summary.total_gross_area_m2 > summary.total_net_area_m2);
        assert!(summary.lining_weight_kg > 50.0);
    }
}
