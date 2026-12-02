//! 构件细部规格模型（裙座螺栓座/鞍座/复层/设计条件/平台/企业档案/加强圈/接管法兰）

use crate::{ProjectMeta, attachments::default_true, default_flange_standard_str};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn default_flange_standard() -> String {
    default_flange_standard_str().to_string()
}

fn default_flange_type() -> String {
    "WN".to_string()
}

fn default_flange_facing() -> String {
    "RF".to_string()
}

fn default_skirt_chair_type() -> String {
    "圈座".to_string()
}

const fn default_skirt_rib_thk_mm() -> f64 {
    16.0
}

const fn default_skirt_rib_height_mm() -> f64 {
    300.0
}

const fn default_skirt_cap_thk_mm() -> f64 {
    24.0
}

const fn default_skirt_pad_thk_mm() -> f64 {
    20.0
}

/// 塔器裙座螺栓座细部规格（NB/T 47041-2014 / VCAD `skirt/qzlsz.dat`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkirtChairSpec {
    /// 螺栓座型式（"圈座" / "单环板" / "加筋座"）
    #[serde(default = "default_skirt_chair_type")]
    pub chair_type: String,
    /// 筋板厚度 δg（mm）
    #[serde(default = "default_skirt_rib_thk_mm")]
    pub rib_thickness_mm: f64,
    /// 筋板/螺栓座高度 A（mm）
    #[serde(default = "default_skirt_rib_height_mm")]
    pub rib_height_mm: f64,
    /// 盖板厚度 δc（mm）
    #[serde(default = "default_skirt_cap_thk_mm")]
    pub cap_thickness_mm: f64,
    /// 垫板厚度 δz（mm）
    #[serde(default = "default_skirt_pad_thk_mm")]
    pub pad_thickness_mm: f64,
    /// 盖板是否与基础环同宽
    #[serde(default = "default_true")]
    pub same_cap_width: bool,
    /// 顶部是否开设高温隔热槽（T > 300℃ 塔器推荐）
    #[serde(default)]
    pub has_thermal_slot: bool,
}

impl Default for SkirtChairSpec {
    fn default() -> Self {
        Self {
            chair_type: default_skirt_chair_type(),
            rib_thickness_mm: default_skirt_rib_thk_mm(),
            rib_height_mm: default_skirt_rib_height_mm(),
            cap_thickness_mm: default_skirt_cap_thk_mm(),
            pad_thickness_mm: default_skirt_pad_thk_mm(),
            same_cap_width: true,
            has_thermal_slot: false,
        }
    }
}

fn default_saddle_type() -> String {
    "BI".to_string()
}

fn default_saddle_repad_material() -> String {
    "Q345R".to_string()
}

const fn default_saddle_angle_deg() -> f64 {
    180.0
}

/// 卧式鞍座标准细部规格（NB/T 47065.1-2018，持久化并驱动 BOM/GHPV/二次编辑）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleDetailSpec {
    /// 鞍座系列代号（"A" / "BI" / "BII"）
    #[serde(default = "default_saddle_type")]
    pub saddle_type: String,
    /// 是否为滑动端 S（false=固定端 F，true=滑动端 S 带长圆孔）
    #[serde(default)]
    pub is_sliding: bool,
    /// 腹板偏置方向（true=居左，false=居右）
    #[serde(default = "default_true")]
    pub web_on_left: bool,
    /// 垫板材质（通常与壳体相同，如 Q345R）
    #[serde(default = "default_saddle_repad_material")]
    pub repad_material: String,
    /// 是否为立式塔器卧放时的临时运输鞍座
    #[serde(default)]
    pub is_transport_saddle: bool,
    /// 鞍座安装方位角（度，默认 180.0 为常规底部承重鞍座；双层叠放卧式容器顶部鞍座为 0.0）
    #[serde(default = "default_saddle_angle_deg")]
    pub angle_deg: f64,
}

impl Default for SaddleDetailSpec {
    fn default() -> Self {
        Self {
            saddle_type: default_saddle_type(),
            is_sliding: false,
            web_on_left: true,
            repad_material: default_saddle_repad_material(),
            is_transport_saddle: false,
            angle_deg: default_saddle_angle_deg(),
        }
    }
}

fn default_clad_process_kind() -> String {
    "复合板".to_string()
}

fn default_clad_material() -> String {
    "S30408".to_string()
}

const fn default_clad_density() -> f64 {
    7930.0
}

fn default_clad_standard() -> String {
    "GB/T 713.7".to_string()
}

fn default_clad_supply_state() -> String {
    "固溶热处理".to_string()
}

/// 承压壳体/封头复合板与堆焊复(覆)层规格（对齐高惠 PV 复层设置、3D 双色内复层、属性栏与 BOM `S.S=` 覆层计重）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CladSpec {
    /// 是否启用复合板或堆焊复层
    #[serde(default)]
    pub enabled: bool,
    /// 处理方式（"复合板" / "堆焊"）
    #[serde(default = "default_clad_process_kind")]
    pub process_kind: String,
    /// 复(覆)层厚度 δc（mm）
    #[serde(default)]
    pub clad_thickness_mm: f64,
    /// 复(覆)层材料牌号（如 "S30408" / "S31603" / "N08825"）
    #[serde(default = "default_clad_material")]
    pub clad_material: String,
    /// 复(覆)层材料密度（kg/m³，默认 7930）
    #[serde(default = "default_clad_density")]
    pub clad_density_kg_m3: f64,
    /// 复(覆)层材料规范（如 "GB/T 713.7"）
    #[serde(default = "default_clad_standard")]
    pub clad_standard: String,
    /// 复(覆)层供货状态（如 "固溶热处理"）
    #[serde(default = "default_clad_supply_state")]
    pub clad_supply_state: String,
}

impl Default for CladSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            process_kind: default_clad_process_kind(),
            clad_thickness_mm: 3.0,
            clad_material: default_clad_material(),
            clad_density_kg_m3: default_clad_density(),
            clad_standard: default_clad_standard(),
            clad_supply_state: default_clad_supply_state(),
        }
    }
}

impl CladSpec {
    /// 复层是否有效启用
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.enabled && self.clad_thickness_mm > 0.05 && !self.clad_material.trim().is_empty()
    }

    /// 组合牌号（高惠属性栏风格：`S30408+Q345R`）
    #[must_use]
    pub fn combined_material(&self, base_material: &str) -> String {
        if self.is_active() {
            format!("{}+{base_material}", self.clad_material.trim())
        } else {
            base_material.to_string()
        }
    }

    /// 组合密度标签（高惠属性栏风格：`7.93+7.85`）
    #[must_use]
    pub fn combined_density_label(&self, base_rho_kg_m3: f64) -> String {
        if self.is_active() {
            format!(
                "{:.2}+{:.2}",
                self.clad_density_kg_m3 / 1000.0,
                base_rho_kg_m3 / 1000.0
            )
        } else {
            format!("{:.2}", base_rho_kg_m3 / 1000.0)
        }
    }

    /// 依据内表面积（m²）计算复(覆)层金属净重（kg）
    #[must_use]
    pub fn clad_weight_kg(&self, inner_area_m2: f64) -> f64 {
        if !self.is_active() || inner_area_m2 <= 0.0 {
            return 0.0;
        }
        inner_area_m2 * (self.clad_thickness_mm / 1000.0) * self.clad_density_kg_m3.max(7000.0)
    }

    /// 高惠风格椭圆封头复合规格描述：`EHA2200×[3+48(42.42)],h=40`
    #[must_use]
    pub fn head_spec_description(
        &self,
        di_mm: f64,
        base_thk_mm: f64,
        min_formed_mm: f64,
        sf_mm: f64,
    ) -> String {
        if self.is_active() {
            format!(
                "EHA{di_mm:.0}×[{:.0}+{base_thk_mm:.0}({min_formed_mm:.2})],h={sf_mm:.0}",
                self.clad_thickness_mm
            )
        } else {
            format!("EHA{di_mm:.0}×{base_thk_mm:.0}({min_formed_mm:.2}),h={sf_mm:.0}")
        }
    }
}

fn default_mat_category() -> String {
    "板材".to_string()
}

fn default_mat_std() -> String {
    "GB/T 713.2".to_string()
}

fn default_supply_state() -> String {
    "正火".to_string()
}

const fn default_mill_tol() -> f64 {
    0.3
}

const fn default_weld_phi_one() -> f64 {
    1.0
}

/// 单构件设计条件（对齐高惠 PV 筒体/封头「设计条件」页签，支持覆盖项目总工况）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentDesignCondition {
    /// 是否启用构件级自定义工况（false 时默认继承 ProjectMeta）
    #[serde(default)]
    pub override_enabled: bool,
    /// 材料种类（"板材" / "钢管" / "锻件"）
    #[serde(default = "default_mat_category")]
    pub material_category: String,
    /// 材料执行规范（如 "GB/T 713.2" / "GB/T 713.7"）
    #[serde(default = "default_mat_std")]
    pub material_standard: String,
    /// 供货状态（如 "正火" / "正火加回火" / "固溶热处理"）
    #[serde(default = "default_supply_state")]
    pub supply_state: String,
    /// 液柱静压力（MPa）
    #[serde(default)]
    pub liquid_head_mpa: f64,
    /// 钢板负偏差 C1（mm）
    #[serde(default = "default_mill_tol")]
    pub mill_tolerance_mm: f64,
    /// 纵缝焊缝系数 φ
    #[serde(default = "default_weld_phi_one")]
    pub long_weld_phi: f64,
    /// 环缝焊缝系数 φ
    #[serde(default = "default_weld_phi_one")]
    pub circ_weld_phi: f64,
    /// 设计内压（MPa）
    #[serde(default)]
    pub design_internal_p_mpa: f64,
    /// 设计外压（MPa）
    #[serde(default)]
    pub design_external_p_mpa: f64,
    /// 内压设计温度（℃）
    #[serde(default)]
    pub design_internal_t_c: f64,
    /// 外压设计温度（℃）
    #[serde(default)]
    pub design_external_t_c: f64,
    /// 内部腐蚀裕量 C2（mm）
    #[serde(default)]
    pub inner_corr_mm: f64,
    /// 外部腐蚀裕量（mm）
    #[serde(default)]
    pub outer_corr_mm: f64,
}

impl Default for ComponentDesignCondition {
    fn default() -> Self {
        Self {
            override_enabled: false,
            material_category: default_mat_category(),
            material_standard: default_mat_std(),
            supply_state: default_supply_state(),
            liquid_head_mpa: 0.0,
            mill_tolerance_mm: default_mill_tol(),
            long_weld_phi: default_weld_phi_one(),
            circ_weld_phi: default_weld_phi_one(),
            design_internal_p_mpa: 0.6,
            design_external_p_mpa: 0.0,
            design_internal_t_c: 100.0,
            design_external_t_c: 20.0,
            inner_corr_mm: 2.0,
            outer_corr_mm: 0.0,
        }
    }
}

impl ComponentDesignCondition {
    /// 用项目总工况初始化未覆写的默认构件设计条件
    #[must_use]
    pub fn from_project_meta(meta: &ProjectMeta) -> Self {
        Self {
            override_enabled: false,
            long_weld_phi: meta.weld_joint_efficiency.clamp(0.6, 1.0),
            circ_weld_phi: meta.weld_joint_efficiency.clamp(0.6, 1.0),
            design_internal_p_mpa: meta.design_pressure_a_mpa,
            design_internal_t_c: meta.design_temp_a_c,
            inner_corr_mm: meta.corr_allow_a_mm,
            ..Self::default()
        }
    }
}

fn default_platform_kind() -> String {
    "部分平台-左侧进".to_string()
}

fn default_deck_type() -> String {
    "6mm花纹钢板".to_string()
}

fn default_pad_mat() -> String {
    "Q345R".to_string()
}

fn default_beam_mat() -> String {
    "Q235B".to_string()
}

/// HG/T 21543 圆形塔平台细部配置（托架方位角、槽钢开口方向、绝热层与预焊件比例）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlatformDetailSpec {
    /// 平台种类（"部分平台-左侧进" / "部分平台-右侧进" / "整圈平台" / "双侧进"）
    #[serde(default = "default_platform_kind")]
    pub platform_kind: String,
    /// 绝热层厚度（mm）
    #[serde(default)]
    pub insulation_thickness_mm: f64,
    /// 隔热块厚度（mm）
    #[serde(default)]
    pub thermal_block_mm: f64,
    /// 铺板类型（"6mm花纹钢板" / "钢格栅板(G325/30/100)"）
    #[serde(default = "default_deck_type")]
    pub deck_type: String,
    /// 平台活载荷（kN/m²，常用 2.0 / 4.0）
    #[serde(default = "default_plat_load")]
    pub load_kn_m2: f64,
    /// 布置图标注比例（如 20 / 50）
    #[serde(default = "default_plat_scale")]
    pub layout_scale: u32,
    /// 预焊件标注比例（如 20 / 25）
    #[serde(default = "default_plat_scale")]
    pub preweld_scale: u32,
    /// 垫板材料（如 Q345R）
    #[serde(default = "default_pad_mat")]
    pub pad_material: String,
    /// 梁材料（如 Q235B）
    #[serde(default = "default_beam_mat")]
    pub beam_material: String,
    /// 相邻托架方位线间夹角（度，常用 30 / 36）
    #[serde(default = "default_bracket_step")]
    pub bracket_step_deg: f64,
    /// 直梯与相邻托架方位线间夹角（度，常用 15 / 18）
    #[serde(default = "default_ladder_bracket_step")]
    pub ladder_bracket_deg: f64,
    /// 托架角度序列（`*` 分隔，如 `63*98*132*167*201*236*270`）
    #[serde(default)]
    pub bracket_angles: String,
    /// 槽钢开口方向序列（`*` 分隔，如 `顺*逆*逆*逆*逆*逆*逆`）
    #[serde(default)]
    pub channel_open_dirs: String,
    /// 是否为塔顶圆形环台（对应高惠 `3260`，依据 `top_inner_radius_mm` 确定内环边而非直接套紧封头）
    #[serde(default)]
    pub is_top_platform: bool,
    /// 塔顶平台内圈半径 R1（mm，`<= 0` 时退回紧邻壳体外侧常规偏移）
    #[serde(default)]
    pub top_inner_radius_mm: f64,
    /// 卧式平台是否携带精确三维轮廓包络（对应高惠 `3520` `HCP_platformInformation`）
    #[serde(default)]
    pub horiz_has_bounds: bool,
    /// 卧式平台轴向起点（mm，相对父壳体起点焊缝）
    #[serde(default)]
    pub horiz_axial_start_mm: f64,
    /// 卧式平台轴向终点（mm，相对父壳体起点焊缝）
    #[serde(default)]
    pub horiz_axial_end_mm: f64,
    /// 卧式平台横向 Y 最小偏移（mm）
    #[serde(default)]
    pub horiz_y_min_mm: f64,
    /// 卧式平台横向 Y 最大偏移（mm）
    #[serde(default)]
    pub horiz_y_max_mm: f64,
}

const fn default_plat_load() -> f64 {
    2.0
}

const fn default_plat_scale() -> u32 {
    20
}

const fn default_bracket_step() -> f64 {
    36.0
}

const fn default_ladder_bracket_step() -> f64 {
    18.0
}

impl Default for PlatformDetailSpec {
    fn default() -> Self {
        Self {
            platform_kind: default_platform_kind(),
            insulation_thickness_mm: 100.0,
            thermal_block_mm: 0.0,
            deck_type: default_deck_type(),
            load_kn_m2: default_plat_load(),
            layout_scale: default_plat_scale(),
            preweld_scale: default_plat_scale(),
            pad_material: default_pad_mat(),
            beam_material: default_beam_mat(),
            bracket_step_deg: default_bracket_step(),
            ladder_bracket_deg: default_ladder_bracket_step(),
            bracket_angles: String::new(),
            channel_open_dirs: String::new(),
            is_top_platform: false,
            top_inner_radius_mm: 0.0,
            horiz_has_bounds: false,
            horiz_axial_start_mm: 0.0,
            horiz_axial_end_mm: 0.0,
            horiz_y_min_mm: 0.0,
            horiz_y_max_mm: 0.0,
        }
    }
}

impl PlatformDetailSpec {
    /// 按 HG/T 21543-2009 推荐相邻托架角度、槽钢开口方向与最大弦距（mm）
    #[must_use]
    pub fn recommend_brackets(
        &self,
        shell_outer_r_mm: f64,
        width_mm: f64,
        start_deg: f64,
        sweep_deg: f64,
    ) -> (String, String, f64) {
        let r_inner = shell_outer_r_mm + self.insulation_thickness_mm + 150.0;
        let r_outer = r_inner + width_mm.max(600.0);
        let step = self.bracket_step_deg.clamp(12.0, 60.0);
        let lead = self.ladder_bracket_deg.clamp(8.0, step);
        let span = sweep_deg.clamp(30.0, 360.0);
        let first = start_deg + lead;
        let end = start_deg + span;
        let usable = (end - first).max(0.0);
        let count = ((usable / step).ceil() as usize).clamp(1, 24);
        let actual_step = if count > 0 {
            usable / (count as f64)
        } else {
            step
        };
        let mut angles = Vec::with_capacity(count + 1);
        let mut dirs = Vec::with_capacity(count + 1);
        let is_right_in = self.platform_kind.contains("右侧进");
        for i in 0..=count {
            let a = (first + (i as f64) * actual_step).rem_euclid(360.0);
            angles.push(format!("{a:.0}"));
            let d = if is_right_in {
                if i == 0 { "逆" } else { "顺" }
            } else if i == 0 {
                "顺"
            } else {
                "逆"
            };
            dirs.push(d);
        }
        let max_chord_mm = 2.0 * r_outer * (actual_step.to_radians() * 0.5).sin();
        (angles.join("*"), dirs.join("*"), max_chord_mm)
    }
}

/// 企业基础数据与图纸/BOM 表头模板（全局持久化至本地 `enterprise_profile.json` 并可一键写入文档）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EnterpriseProfile {
    /// 公司名称（对应 BOM `$公司名称` 与图纸标题栏）
    #[serde(default)]
    pub company_name: String,
    /// 设计单位 / 制造资质编号（如 D1/D2 压力容器制造许可证号）
    #[serde(default)]
    pub design_unit: String,
    /// 特种设备制造/设计许可证号
    #[serde(default)]
    pub license_no: String,
    /// 项目名称（对应 BOM `$项目名称`）
    #[serde(default)]
    pub project_name: String,
    /// 装置或单元名称（对应 BOM `$装置或单元名称`）
    #[serde(default)]
    pub unit_name: String,
    /// 合同号（对应 BOM `$合同号`）
    #[serde(default)]
    pub contract_no: String,
    /// 图纸编号前缀/模板（对应 BOM `$图纸编号`）
    #[serde(default)]
    pub drawing_no: String,
    /// 默认图纸版本（如 `A` / `0`）
    #[serde(default)]
    pub revision: String,
    /// 默认编制人
    #[serde(default)]
    pub prepared_by: String,
    /// 默认校核人
    #[serde(default)]
    pub checked_by: String,
    /// 默认审核人
    #[serde(default)]
    pub reviewed_by: String,
    /// 默认审定人
    #[serde(default)]
    pub approved_by: String,
    /// 企业默认执行规范
    #[serde(default)]
    pub default_design_code: String,
    /// 企业默认腐蚀裕量（mm）
    #[serde(default = "default_ent_corr")]
    pub default_corrosion_mm: f64,
    /// 企业默认焊缝系数
    #[serde(default = "default_ent_phi")]
    pub default_weld_phi: f64,
}

const fn default_ent_corr() -> f64 {
    2.0
}

const fn default_ent_phi() -> f64 {
    0.85
}

impl Default for EnterpriseProfile {
    fn default() -> Self {
        Self {
            company_name: String::new(),
            design_unit: String::new(),
            license_no: String::new(),
            project_name: String::new(),
            unit_name: String::new(),
            contract_no: String::new(),
            drawing_no: String::new(),
            revision: "A".to_string(),
            prepared_by: String::new(),
            checked_by: String::new(),
            reviewed_by: String::new(),
            approved_by: String::new(),
            default_design_code: "GB/T 150.1~150.4-2024 《压力容器》".to_string(),
            default_corrosion_mm: 2.0,
            default_weld_phi: 0.85,
        }
    }
}

fn default_stiffening_profile_kind() -> String {
    "扁钢".to_string()
}

/// 外/内压加强圈型钢截面规格（GB/T 150.3-2024 / VCAD xg/*.dat，单一真源驱动 3D / 强度 / 投影 / 弹窗）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StiffeningRingSection {
    /// 型钢类型（"扁钢" / "等边角钢" / "槽钢" / "工字钢" / "T型钢"）
    #[serde(default = "default_stiffening_profile_kind")]
    pub profile_kind: String,
    /// 型钢标准规格型号（如 "∠100×10" / "[12.6" / "I16" / "-120×14"）
    #[serde(default)]
    pub section_model: String,
    /// 翼缘宽度 b（mm，扁钢为 0）
    #[serde(default)]
    pub flange_width_mm: f64,
    /// 翼缘厚度 t（mm，扁钢为 0）
    #[serde(default)]
    pub flange_thickness_mm: f64,
    /// 国标理论线重（kg/m，0 时按截面面积实时计算）
    #[serde(default)]
    pub kg_per_m: f64,
    /// 是否安装在筒体内侧（false=外加强圈，true=内加强圈）
    #[serde(default)]
    pub on_inside: bool,
}

impl Default for StiffeningRingSection {
    fn default() -> Self {
        Self {
            profile_kind: default_stiffening_profile_kind(),
            section_model: String::new(),
            flange_width_mm: 0.0,
            flange_thickness_mm: 0.0,
            kg_per_m: 0.0,
            on_inside: false,
        }
    }
}

impl StiffeningRingSection {
    /// 计算加强圈型钢截面积 A（mm²）
    #[must_use]
    pub fn area_mm2(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    h
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    t
                };
                h * t + (b - t).max(0.0) * tf
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    (h * 0.48).max(40.0)
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    (t * 1.3).min(24.0)
                };
                (h - 2.0 * tf).max(10.0) * t + 2.0 * bf * tf
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    (h * 0.8).max(50.0)
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    (t * 1.2).min(24.0)
                };
                (h - tf).max(10.0) * t + bf * tf
            }
            _ => h * t,
        }
    }

    /// 计算截面形心距筒壁贴合面距离 C（mm）
    #[must_use]
    pub fn centroid_mm(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    h
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    t
                };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let a = a1 + a2;
                if a > 0.0 {
                    (a1 * (h * 0.5) + a2 * (tf * 0.5)) / a
                } else {
                    h * 0.3
                }
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    (h * 0.8).max(50.0)
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    (t * 1.2).min(24.0)
                };
                let wh = (h - tf).max(10.0);
                let a1 = wh * t;
                let a2 = bf * tf;
                let a = a1 + a2;
                if a > 0.0 {
                    (a1 * (wh * 0.5) + a2 * (wh + tf * 0.5)) / a
                } else {
                    h * 0.65
                }
            }
            _ => h * 0.5,
        }
    }

    /// 计算加强圈自身截面惯性矩 I（mm⁴）
    #[must_use]
    pub fn moment_of_inertia_mm4(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        let c = self.centroid_mm(h, t);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    h
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    t
                };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let i1 = t * h.powi(3) / 12.0 + a1 * (h * 0.5 - c).powi(2);
                let i2 = (b - t).max(0.0) * tf.powi(3) / 12.0 + a2 * (tf * 0.5 - c).powi(2);
                i1 + i2
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    (h * 0.48).max(40.0)
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    (t * 1.3).min(24.0)
                };
                let wh = (h - 2.0 * tf).max(10.0);
                let i_web = t * wh.powi(3) / 12.0;
                let i_flange =
                    2.0 * (bf * tf.powi(3) / 12.0 + bf * tf * (0.5 * h - 0.5 * tf).powi(2));
                i_web + i_flange
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 {
                    self.flange_width_mm
                } else {
                    (h * 0.8).max(50.0)
                };
                let tf = if self.flange_thickness_mm > 0.5 {
                    self.flange_thickness_mm
                } else {
                    (t * 1.2).min(24.0)
                };
                let wh = (h - tf).max(10.0);
                let a1 = wh * t;
                let a2 = bf * tf;
                let i1 = t * wh.powi(3) / 12.0 + a1 * (wh * 0.5 - c).powi(2);
                let i2 = bf * tf.powi(3) / 12.0 + a2 * (wh + tf * 0.5 - c).powi(2);
                i1 + i2
            }
            _ => t * h.powi(3) / 12.0,
        }
    }

    /// 单圈理论净重（kg，优先采用国标型钢 kg/m 线重，否则由截面积与密度计算）
    #[must_use]
    pub fn ring_weight_kg(
        &self,
        parent_di_mm: f64,
        height_mm: f64,
        thickness_mm: f64,
        rho_kg_m3: f64,
    ) -> f64 {
        let c = self.centroid_mm(height_mm, thickness_mm);
        let mean_d_mm = if self.on_inside {
            (parent_di_mm - 2.0 * c).max(100.0)
        } else {
            parent_di_mm + 2.0 * c
        };
        let circumference_m = std::f64::consts::PI * (mean_d_mm / 1000.0);
        if self.kg_per_m > 0.0 {
            circumference_m * self.kg_per_m * (rho_kg_m3 / CARBON_STEEL_DENSITY_KG_M3)
        } else {
            let area_m2 = self.area_mm2(height_mm, thickness_mm) / 1_000_000.0;
            circumference_m * area_m2 * rho_kg_m3
        }
    }
}

const fn default_tilt_angle_deg() -> f64 {
    90.0
}

fn default_elbow_radius_kind() -> String {
    "LR".to_string()
}

/// 工艺接管配对管法兰选型与复合附件规格（HG/T 20592 / 20615 / 20623，持久化至 .pvdoc 并驱动 3D / 2D 管口表与 BOM）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlangeSpec {
    /// 管法兰标准代号（如 `HG/T 20592-2009` / `HG/T 20615-2009` / `HG/T 20623A-2009` / `HG/T 20623B-2009`）
    #[serde(default = "default_flange_standard")]
    pub standard: String,
    /// 法兰结构型式代号（如 `WN` / `SO` / `PL` / `BL` / `IF` / `SW` / `Th` / `LWN`）
    #[serde(default = "default_flange_type")]
    pub flange_type: String,
    /// 密封面代号（如 `RF` / `MFM` / `TG` / `RJ` / `FF`）
    #[serde(default = "default_flange_facing")]
    pub facing: String,
    /// Class 美标压力等级（HG/T 20615 / 20623 时有效，如 `Some(150)` / `Some(300)`；PN 系列为 `None`）
    #[serde(default)]
    pub class_rating: Option<u32>,
    /// 法兰独立锻件材料（为空时沿用接管材质，如 `16MnIII` / `S30408`）
    #[serde(default)]
    pub flange_material: String,
    /// 补强圈独立板材材料（为空时沿用接管/壳体材质，如 `Q345R`）
    #[serde(default)]
    pub repad_material: String,
    /// 接管伸入壳体内腔长度 L2（mm，0 表示与内壁平齐）
    #[serde(default)]
    pub internal_projection_mm: f64,
    /// 接管切向偏心距 E（mm，0 表示径向对中）
    #[serde(default)]
    pub eccentricity_mm: f64,
    /// 是否配对法兰盖（盲板 BL）
    #[serde(default)]
    pub has_blind_flange: bool,
    /// 是否单配密封垫片与螺柱/螺母（无盲板但需随设备供货配对紧固件/垫片时启用）
    #[serde(default)]
    pub has_mating_fasteners: bool,
    /// 是否配对 90° 弯头（GB/T 12459-2017）
    #[serde(default)]
    pub has_elbow: bool,
    /// 管口工艺用途（如 "物料入口" / "气相出口" / "人孔"，驱动管口表用途列）
    #[serde(default)]
    pub service_purpose: String,
    /// 补强型式（"" / "补强圈" / "整体锻管"）
    #[serde(default)]
    pub reinforce_type: String,
    /// 接管与壳体中心线夹角 α（度，默认 90° 正交）
    #[serde(default = "default_tilt_angle_deg")]
    pub tilt_angle_deg: f64,
    /// 90° 弯头曲率半径型式（"LR"=1.5D 长半径 / "SR"=1.0D 短半径）
    #[serde(default = "default_elbow_radius_kind")]
    pub elbow_radius_kind: String,
    /// 90° 弯头出口转向方位角 U（度）
    #[serde(default)]
    pub elbow_orient_deg: f64,
    /// 人孔回转盖开盖方向（"垂直左开" / "垂直右开" / "水平转臂"）
    #[serde(default)]
    pub manhole_open_dir: String,
    /// 人孔开盖动态预览角度（度，`0.0` 为闭合状态，范围 `0.0..=120.0`，同步驱动 3D 运动学与碰撞干涉校核）
    #[serde(default)]
    pub manhole_open_angle_deg: f64,
    /// 人孔选用具体行业标准号（如 `HG/T 21515-2014` / `HG/T 21518-2014` / `HG/T 21596-2014`）
    #[serde(default)]
    pub manhole_standard: String,
    /// 人孔密封面型式（`FF` / `RF` / `MFM` / `TG` / `GF`）
    #[serde(default)]
    pub manhole_facing: String,
    /// 人孔公称外伸高度 H1（mm，0 表示采用标准默认高度）
    #[serde(default)]
    pub manhole_h1_mm: f64,
    /// 是否为该管口/人孔生成独立 2D 部件详图（`None` 时人孔默认生成、普通接管默认不生成）
    #[serde(default)]
    pub generate_part_drawing: Option<bool>,
    /// 接管外径配管系列（`""` 随法兰自动推断，`"A"` 为 I 系列/美标大外径，`"B"` 为 II 系列/国内公制）
    #[serde(default)]
    pub pipe_series: String,
    /// 接管壁厚系列标号（如 `"SCH20"` / `"SCH40 / STD"` / `"SCH80 / XS"` / `"SCH160"` / `"自定义"`）
    #[serde(default)]
    pub pipe_schedule: String,
    /// 补强圈外径 D2 覆写值（mm，`<= 0.0` 时按 NB/T 11025-2022 标准表或启发式自动推导）
    #[serde(default)]
    pub repad_od_mm: f64,
    /// 补强圈厚度 δn 覆写值（mm，`<= 0.0` 时按 NB/T 11025-2022 标准表或启发式自动推导）
    #[serde(default)]
    pub repad_thickness_mm: f64,
    /// 配对 90° 弯头独立材料（为空时沿用接管材质，如 `"20#"` / `"S30408"`）
    #[serde(default)]
    pub elbow_material: String,
    /// 配对 90° 弯头执行标准（为空时默认 `"GB/T 12459-2017"`）
    #[serde(default)]
    pub elbow_standard: String,
}

impl Default for NozzleFlangeSpec {
    fn default() -> Self {
        Self {
            standard: default_flange_standard(),
            flange_type: default_flange_type(),
            facing: default_flange_facing(),
            class_rating: None,
            flange_material: String::new(),
            repad_material: String::new(),
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: false,
            has_mating_fasteners: false,
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: String::new(),
            tilt_angle_deg: default_tilt_angle_deg(),
            elbow_radius_kind: default_elbow_radius_kind(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: String::new(),
            manhole_open_angle_deg: 0.0,
            manhole_standard: String::new(),
            manhole_facing: String::new(),
            manhole_h1_mm: 0.0,
            generate_part_drawing: None,
            pipe_series: String::new(),
            pipe_schedule: String::new(),
            repad_od_mm: 0.0,
            repad_thickness_mm: 0.0,
            elbow_material: String::new(),
            elbow_standard: String::new(),
        }
    }
}

impl NozzleFlangeSpec {
    /// 是否应为该管口/人孔生成独立 2D 部件详图（未显式设置时：人孔默认 true，普通接管默认 false）
    #[must_use]
    pub const fn should_generate_part_drawing(&self, is_manhole: bool) -> bool {
        match self.generate_part_drawing {
            Some(v) => v,
            None => is_manhole,
        }
    }
    /// 是否为 Class 美标系列管法兰（HG/T 20615 / 20623 / GB/T 9124.2 / ASME B16.5 / B16.47 / SH/T 3406 Class）
    #[must_use]
    pub fn is_class_series(&self) -> bool {
        self.standard.contains("20615")
            || self.standard.contains("20623")
            || self.standard.contains("9124.2")
            || self.standard.contains("B16.5")
            || self.standard.contains("B16.47")
            || ((self.standard.contains("3406") || self.standard.contains("ASME"))
                && self.class_rating.is_some())
    }

    /// 接管实际上是否应装配配对法兰盖（盲板 BL）
    ///
    /// 启用 90° 弯头时与盲板互斥；否则取决于显式勾选盲板或人孔默认带盲板。
    #[must_use]
    pub const fn has_effective_blind_flange(&self, is_manhole: bool) -> bool {
        !self.has_elbow && (self.has_blind_flange || is_manhole)
    }

    /// 接管实际上是否应装配配对密封垫片与螺柱/螺母组
    ///
    /// - 启用 90° 弯头时直接对接管道，不生成悬空垫片和单端锁死螺柱；
    /// - 普通敞口工艺接管仅随设备供货管口法兰，不配垫片与螺柱；
    /// - 仅在带盲板、人孔或显式勾选单配垫片螺柱时成套输出。
    #[must_use]
    pub const fn has_effective_gasket_and_bolts(&self, is_manhole: bool) -> bool {
        !self.has_elbow && (self.has_blind_flange || is_manhole || self.has_mating_fasteners)
    }

    /// 实际生效的管法兰材料（未单独指定时回落至接管材料）
    #[must_use]
    pub fn effective_flange_material<'a>(&'a self, fallback: &'a str) -> &'a str {
        let m = self.flange_material.trim();
        if m.is_empty() { fallback } else { m }
    }

    /// 实际生效的补强圈材料（未单独指定时回落至接管/壳体材料）
    #[must_use]
    pub fn effective_repad_material<'a>(&'a self, fallback: &'a str) -> &'a str {
        let m = self.repad_material.trim();
        if m.is_empty() { fallback } else { m }
    }

    /// 解析显式指定的 A/B 配管系列（未显式指定返回 `None`）
    #[must_use]
    pub fn explicit_pipe_series(&self) -> Option<pv_standards::PipeSeries> {
        let s = self.pipe_series.trim().to_ascii_uppercase();
        if s == "A" || s == "I" || s.contains("SERIESA") || s.contains("I系列") {
            Some(pv_standards::PipeSeries::SeriesA)
        } else if s == "B" || s == "II" || s.contains("SERIESB") || s.contains("II系列") {
            Some(pv_standards::PipeSeries::SeriesB)
        } else {
            None
        }
    }

    /// 实际生效的 A/B 配管系列（未显式指定时按 Class 法兰取 A 系列、PN 法兰取 B 系列）
    #[must_use]
    pub fn effective_pipe_series(&self) -> pv_standards::PipeSeries {
        self.explicit_pipe_series().unwrap_or_else(|| {
            if self.is_class_series() {
                pv_standards::PipeSeries::SeriesA
            } else {
                pv_standards::PipeSeries::SeriesB
            }
        })
    }

    /// 若显式指定了 A/B 配管系列且非人孔，按标准表返回真实接管外径（mm），否则回退 `None`
    #[must_use]
    pub fn explicit_standard_pipe_od_mm(&self, dn_mm: f64, is_manhole: bool) -> Option<f64> {
        if is_manhole {
            return None;
        }
        let series = self.explicit_pipe_series()?;
        let dn_u = dn_mm.round().max(0.0) as u32;
        if (dn_mm - f64::from(dn_u)).abs() > 1e-3 {
            return None;
        }
        pv_standards::lookup_pipe_od_by_series(dn_u, series)
    }

    /// 接管实际内外半径 `(r_in_mm, r_out_mm)`（显式指定 A/B 系列且非人孔时按标准管外径反算内径，否则按 `DN/2` 与壁厚）
    #[must_use]
    pub fn effective_pipe_radii_mm(
        &self,
        dn_mm: f64,
        wall_thickness_mm: f64,
        is_manhole: bool,
    ) -> (f64, f64) {
        let wt = wall_thickness_mm.max(1.0);
        if let Some(std_od) = self.explicit_standard_pipe_od_mm(dn_mm, is_manhole) {
            let ro = (std_od * 0.5).max(3.0);
            let ri = (ro - wt).max(2.0);
            (ri, ro)
        } else {
            let ri = (dn_mm * 0.5).max(2.0);
            (ri, ri + wt)
        }
    }

    /// 接管补强圈有效尺寸 `(内径 pad_id_mm, 外径 pad_od_mm, 厚度 pad_thk_mm)` 单一真源
    ///
    /// 优先级：用户显式覆写（`repad_od_mm` / `repad_thickness_mm > 0.5`）> `NB/T 11025-2022` 标准原表 > 启发式回退。
    #[must_use]
    pub fn effective_repad_dims_mm(
        &self,
        dn_mm: f64,
        pipe_od_mm: f64,
        shell_thk_mm: f64,
    ) -> (f64, f64, f64) {
        let dn_u32 = dn_mm.round().max(15.0) as u32;
        let std_pad = pv_standards::find_reinforcing_pad(dn_u32)
            .filter(|r| (f64::from(r.dn_mm) - dn_mm).abs() <= (dn_mm * 0.12).max(5.0));
        let pad_id = std_pad
            .map(|r| r.pad_id_mm.max(pipe_od_mm + 1.0))
            .unwrap_or(pipe_od_mm + 3.0);
        let pad_od = if self.repad_od_mm > 0.5 {
            self.repad_od_mm.max(pad_id + 10.0)
        } else {
            std_pad
                .map(|r| r.pad_od_mm.max(pad_id + 20.0))
                .unwrap_or_else(|| (pad_id * 1.48).max(pad_id + 90.0))
        };
        let pad_thk = if self.repad_thickness_mm > 0.5 {
            self.repad_thickness_mm.clamp(4.0, 80.0)
        } else {
            std_pad
                .map(|r| r.typical_thk_mm.clamp(6.0, 28.0))
                .unwrap_or_else(|| shell_thk_mm.clamp(8.0, 20.0))
        };
        (pad_id, pad_od, pad_thk)
    }

    /// 实际生效的配对 90° 弯头材料（未单独指定时回落至接管材料）
    #[must_use]
    pub fn effective_elbow_material<'a>(&'a self, fallback: &'a str) -> &'a str {
        let m = self.elbow_material.trim();
        if m.is_empty() { fallback } else { m }
    }

    /// 实际生效的配对 90° 弯头执行标准（未指定时默认 `"GB/T 12459-2017"`）
    #[must_use]
    pub fn effective_elbow_standard(&self) -> &str {
        let s = self.elbow_standard.trim();
        if s.is_empty() { "GB/T 12459-2017" } else { s }
    }

    /// 2D 管口表用精简标准 + 型式标签（如 `HG/T20592 WN` / `GB/T9124.1 WN` / `SH/T3406 WN`）
    #[must_use]
    pub fn short_standard_label(&self) -> String {
        let short_std = if self.standard.contains("20623A") {
            "HG/T20623A"
        } else if self.standard.contains("20623B") {
            "HG/T20623B"
        } else if self.standard.contains("20615") {
            "HG/T20615"
        } else if self.standard.contains("9124.1") {
            "GB/T9124.1"
        } else if self.standard.contains("9124.2") {
            "GB/T9124.2"
        } else if self.standard.contains("3406") {
            "SH/T3406"
        } else {
            "HG/T20592"
        };
        let ft = if self.flange_type.trim().is_empty() {
            "WN"
        } else {
            self.flange_type.trim()
        };
        format!("{short_std} {ft}")
    }

    /// 技术要求 / BOM 用完整国家/行业标准引用（含年号与标准全称）
    #[must_use]
    pub fn full_standard_citation(&self) -> &'static str {
        if self.standard.contains("20623") {
            "HG/T 20623-2009 《大直径钢制管法兰（Class系列）》"
        } else if self.standard.contains("20615") {
            "HG/T 20615-2009 《钢制管法兰（Class系列）》"
        } else if self.standard.contains("9124.1") {
            "GB/T 9124.1-2019 《钢制管法兰 第1部分：PN系列》"
        } else if self.standard.contains("9124.2") {
            "GB/T 9124.2-2019 《钢制管法兰 第2部分：Class系列》"
        } else if self.standard.contains("3406") {
            "SH/T 3406-2022 《石油化工钢制管法兰》"
        } else {
            "HG/T 20592-2009 《钢制管法兰（PN系列）》"
        }
    }

    /// 压力等级展示文本（Class 系列显示 `CL150`，PN 系列显示 `1.6`）
    #[must_use]
    pub fn pressure_display(&self, pn_mpa: f64) -> String {
        if self.is_class_series()
            && let Some(cl) = self.class_rating
        {
            return format!("CL{cl}");
        }
        if pn_mpa > 0.0 {
            format!("{pn_mpa:.1}")
        } else {
            "常压".to_string()
        }
    }
}

/// 主构件工艺扩展元数据（持久化存储于文档侧表 `__main_extra.{node_id}`，保持枚举零破坏向后兼容）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct MainPartExtraMeta {
    /// 封头型式（"EHA" / "EHB"）
    #[serde(default)]
    pub head_type: String,
    /// 封头成形方法（"冷冲压法" / "热冲压法" / "冷旋压法"）
    #[serde(default)]
    pub forming_method: String,
    /// 封头成形减薄率（%，0 表示沿用默认值）
    #[serde(default)]
    pub thinning_pct: f64,
    /// 筒体制造类型（"卷制筒体" / "无缝钢管" / "锻焊筒体"）
    #[serde(default)]
    pub shell_kind: String,
    /// 锥壳型式与折边型式（"正锥" / "偏心锥" / "单折边" / "双折边"）
    #[serde(default)]
    pub cone_kind: String,
    /// 锥壳小端折边半径 r1（mm）
    #[serde(default)]
    pub cone_r1_mm: f64,
    /// 锥壳大端折边半径 r2（mm）
    #[serde(default)]
    pub cone_r2_mm: f64,
    /// 锥壳小端直边高度 h1（mm；`None` = 未设置沿用弹窗默认，`Some(0.0)` = 用户显式选择无直边，往返不得漂移为默认值）
    #[serde(default)]
    pub cone_h1_mm: Option<f64>,
    /// 锥壳大端直边高度 h2（mm；`None` = 未设置沿用弹窗默认，`Some(0.0)` = 用户显式选择无直边，往返不得漂移为默认值）
    #[serde(default)]
    pub cone_h2_mm: Option<f64>,
    /// 锥壳偏心方位角 θ（度，0°~360°；`None` = 正锥同心或未配置）
    #[serde(default)]
    pub cone_eccentric_azimuth_deg: Option<f64>,
    /// 锥壳上下/左右翻转朝向标记（`None` = 默认正放）
    #[serde(default)]
    pub cone_flipped: Option<bool>,
    /// 设备法兰型式标签（"长颈对焊(WN)" / "乙型平焊" / "甲型平焊"）
    #[serde(default)]
    pub flange_type_label: String,
    /// 设备法兰螺栓孔中心圆 BCD（mm）
    #[serde(default)]
    pub flange_bcd_mm: f64,
    /// 设备法兰配对螺柱规格（如 "M24"）
    #[serde(default)]
    pub flange_bolt_spec: String,
    /// 设备法兰执行标准（如 "NB/T 47023-2012"）
    #[serde(default)]
    pub flange_standard: String,
    /// 设备法兰创建时是否勾选「法兰+垫片+配对法兰」组合（`None` = 未设置视同未勾选）
    #[serde(default)]
    pub flange_paired_with_gasket: Option<bool>,
    /// 设备法兰配对垫片厚度（mm；`None` = 未设置沿用弹窗默认 4.5）
    #[serde(default)]
    pub flange_gasket_thickness_mm: Option<f64>,
    /// 设备法兰螺柱公称直径 M（mm；`None` = 未设置按 NB/T 标准表由螺栓孔反推）
    #[serde(default)]
    pub flange_bolt_dia_mm: Option<f64>,
    /// 设备法兰法兰盘厚度 δ / C（mm；`None` = 未设置按标准表或几何估算）
    #[serde(default)]
    pub flange_ring_thickness_mm: Option<f64>,
    /// 设备法兰锥颈高度 h2（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_neck_height_h2_mm: Option<f64>,
    /// 设备法兰直边/焊接端高度 h1（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_straight_height_h1_mm: Option<f64>,
    /// 设备法兰颈部过渡圆弧半径 R（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_fillet_r_mm: Option<f64>,
    /// 设备法兰密封面外径 d（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_facing_d_mm: Option<f64>,
    /// 设备法兰密封面突台高度 f1（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_facing_f1_mm: Option<f64>,
    /// 设备法兰凹凸/榫槽面凸台/榫高 f2（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_facing_f2_mm: Option<f64>,
    /// 设备法兰凹凸/榫槽面凹槽深 f3（mm；`None` = 未设置）
    #[serde(default)]
    pub flange_facing_f3_mm: Option<f64>,
    /// 设备法兰双头螺柱标准长度 L（mm；`None` = 未设置按 NB/T 47027 计算）
    #[serde(default)]
    pub flange_stud_length_mm: Option<f64>,
    /// 筒体始端不等厚对焊削边长度 L1（mm，GB/T 150.4 推荐 1:3 斜度；`None` = 未配置削边）
    #[serde(default)]
    pub cyl_trim_start_len_mm: Option<f64>,
    /// 筒体始端削边后对接厚度 δ1（mm，通常削薄至相邻件壁厚；`None` = 未配置）
    #[serde(default)]
    pub cyl_trim_start_thk_mm: Option<f64>,
    /// 筒体末端不等厚对焊削边长度 L2（mm；`None` = 未配置）
    #[serde(default)]
    pub cyl_trim_end_len_mm: Option<f64>,
    /// 筒体末端削边后对接厚度 δ2（mm；`None` = 未配置）
    #[serde(default)]
    pub cyl_trim_end_thk_mm: Option<f64>,
    /// 管板结构型式（`""`=自动推断，`"兼作法兰"` / `"焊接式"` / `"夹持式"` / `"浮头式"`）
    #[serde(default)]
    pub tubesheet_kind: String,
    /// 管板管程侧密封面型式（`""`=自动跟随相邻法兰，`"RF"` / `"MFM"` / `"TG"` / `"FF"`）
    #[serde(default)]
    pub tubesheet_facing: String,
    /// 管束制造级别（`""` / `"I"` / `"II"`，驱动 GB/T 151 管孔公差标注）
    #[serde(default)]
    pub tubesheet_grade: String,
    /// 分程隔板槽宽（mm，`<= 0` 默认 12.0 mm）
    #[serde(default)]
    pub tubesheet_groove_width_mm: f64,
    /// 分程隔板槽深（mm，`<= 0` 默认 5.0 mm）
    #[serde(default)]
    pub tubesheet_groove_depth_mm: f64,
    /// 管板壳程侧对接焊颈高度（mm，`> 0` 时按 GB/T 151 附录生成壳程对接缩颈）
    #[serde(default)]
    pub tubesheet_shell_hub_height_mm: f64,
}

impl MainPartExtraMeta {
    /// 判断所有扩展字段是否均为空/零值（全空时从侧表移除键以保持文档精简）
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.head_type.trim().is_empty()
            && self.forming_method.trim().is_empty()
            && self.thinning_pct <= 0.0
            && self.shell_kind.trim().is_empty()
            && self.cone_kind.trim().is_empty()
            && self.cone_r1_mm <= 0.0
            && self.cone_r2_mm <= 0.0
            && self.cone_h1_mm.is_none_or(|v| v <= 0.0)
            && self.cone_h2_mm.is_none_or(|v| v <= 0.0)
            && self.cone_eccentric_azimuth_deg.is_none()
            && !self.cone_flipped.unwrap_or(false)
            && self.flange_type_label.trim().is_empty()
            && self.flange_bcd_mm <= 0.0
            && self.flange_bolt_spec.trim().is_empty()
            && self.flange_standard.trim().is_empty()
            && !self.flange_paired_with_gasket.unwrap_or(false)
            && self.flange_gasket_thickness_mm.is_none_or(|v| v <= 0.0)
            && self.flange_bolt_dia_mm.is_none_or(|v| v <= 0.0)
            && self.flange_ring_thickness_mm.is_none_or(|v| v <= 0.0)
            && self.flange_neck_height_h2_mm.is_none_or(|v| v <= 0.0)
            && self.flange_straight_height_h1_mm.is_none_or(|v| v <= 0.0)
            && self.flange_fillet_r_mm.is_none_or(|v| v <= 0.0)
            && self.flange_facing_d_mm.is_none_or(|v| v <= 0.0)
            && self.flange_facing_f1_mm.is_none_or(|v| v <= 0.0)
            && self.flange_facing_f2_mm.is_none_or(|v| v <= 0.0)
            && self.flange_facing_f3_mm.is_none_or(|v| v <= 0.0)
            && self.flange_stud_length_mm.is_none_or(|v| v <= 0.0)
            && self.cyl_trim_start_len_mm.is_none_or(|v| v <= 0.0)
            && self.cyl_trim_start_thk_mm.is_none_or(|v| v <= 0.0)
            && self.cyl_trim_end_len_mm.is_none_or(|v| v <= 0.0)
            && self.cyl_trim_end_thk_mm.is_none_or(|v| v <= 0.0)
            && self.tubesheet_kind.trim().is_empty()
            && self.tubesheet_facing.trim().is_empty()
            && self.tubesheet_grade.trim().is_empty()
            && self.tubesheet_groove_width_mm <= 0.0
            && self.tubesheet_groove_depth_mm <= 0.0
            && self.tubesheet_shell_hub_height_mm <= 0.0
    }
}

/// 主构件三维偏心与轴向跳变定位覆写（持久化于文档侧表 `__mc_place.{node_id}`）
///
/// - `radial_offset_mm`: 起始横截面相对装配点中心线的局部径向偏心 `[du, dv]`（mm）
/// - `axial_gap_mm`: 起点相对连续游标 `seg_cursor_mm` 的轴向偏差/伸出增量（mm，用于液包跨越母壳半径或偏置段对齐）
/// - `end_radial_offset_mm`: 变径锥壳终点截面的附加局部径向偏心 `[du_end, dv_end]`（mm），构造斜圆台光滑衔接
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct MainPlacementOverride {
    #[serde(default)]
    pub radial_offset_mm: [f64; 2],
    #[serde(default)]
    pub axial_gap_mm: f64,
    #[serde(default)]
    pub end_radial_offset_mm: [f64; 2],
}

impl MainPlacementOverride {
    /// 判断所有三维偏置量是否均在零容差以内
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.radial_offset_mm[0].abs() <= 1e-4
            && self.radial_offset_mm[1].abs() <= 1e-4
            && self.axial_gap_mm.abs() <= 1e-4
            && self.end_radial_offset_mm[0].abs() <= 1e-4
            && self.end_radial_offset_mm[1].abs() <= 1e-4
    }
}

/// 梯子三维几何增强细部规格（持久化于文档侧表 `__ladder.{node_id}`，兼容立/卧/变径直梯与储罐盘梯）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct LadderDetailSpec {
    /// 是否为卧式容器独立直梯（GHPV `3270`，沿世界竖直方向/+X_local 爬升）
    #[serde(default)]
    pub is_horizontal_vessel: bool,
    /// 卧式直梯沿容器轴向位置 Xp（mm，相对父主构件起点）
    #[serde(default)]
    pub horiz_z_mm: f64,
    /// 卧式直梯横向侧偏位置 Yp（mm，相对容器中心轴）
    #[serde(default)]
    pub horiz_y_mm: f64,
    /// 卧式直梯朝向标识（`1` = 正向背离筒体，`-1` = 反向）
    #[serde(default)]
    pub horiz_dir: i32,
    /// 起爬端所在壳体外径半径（mm，`<= 0` 时沿用父构件半径；用于跨变径段/锥壳直梯）
    #[serde(default)]
    pub start_shell_radius_mm: f64,
    /// 终爬端所在壳体外径半径（mm，`<= 0` 时同起爬端半径）
    #[serde(default)]
    pub end_shell_radius_mm: f64,
    /// 储罐盘梯终点方位角（度，仅 `has_custom_end_angle=true` 时生效）
    #[serde(default)]
    pub end_angle_deg: f64,
    /// 是否显式指定盘梯终点方位角（高惠 `3401` `stairEndAngle`）
    #[serde(default)]
    pub has_custom_end_angle: bool,
    /// 盘梯旋向是否为逆时针上升（`false`=顺时针，`true`=逆时针）
    #[serde(default)]
    pub ccw_spiral: bool,
    /// 盘梯坡度角或附加跨度提示（度 / mm）
    #[serde(default)]
    pub slope_or_span_hint: f64,
}

impl LadderDetailSpec {
    /// 判断细部配置是否全为默认值
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.is_horizontal_vessel
            && self.horiz_z_mm.abs() <= 1e-4
            && self.horiz_y_mm.abs() <= 1e-4
            && self.horiz_dir == 0
            && self.start_shell_radius_mm <= 0.0
            && self.end_shell_radius_mm <= 0.0
            && !self.has_custom_end_angle
            && !self.ccw_spiral
            && self.slope_or_span_hint.abs() <= 1e-4
    }
}

/// 附属件/内件/外盘管精细三维参数（持久化于文档侧表 `__att_extra.{node_id}`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct AttachmentExtraSpec {
    /// 盘管是否布置于容器内腔（`true`=内盘管，`false`=外贴合盘管/半管）
    #[serde(default)]
    pub coil_inside: bool,
    /// 盘管截面是否为半圆弧贴壳半管（`true`=半圆半管，`false`=完整圆管）
    #[serde(default)]
    pub coil_half_pipe: bool,
    /// 盘管中心轨迹半径 R（mm，`<= 0` 时自动贴合父壳体）
    #[serde(default)]
    pub coil_radius_mm: f64,
    /// 盘管进口方位角（度）
    #[serde(default)]
    pub coil_inlet_angle_deg: f64,
    /// 盘管出口方位角（度）
    #[serde(default)]
    pub coil_outlet_angle_deg: f64,
    /// 内部斜梯倾斜角 α（度）
    #[serde(default)]
    pub slope_deg: f64,
    /// 踏步数量 / 分程隔板数 / 螺旋头数提示
    #[serde(default)]
    pub count_hint: u32,
    /// 流道宽度 B（mm，外夹套螺旋导流板等）
    #[serde(default)]
    pub channel_width_mm: f64,
    /// 螺距或间距 p（mm）
    #[serde(default)]
    pub pitch_mm: f64,
    /// 次级曲面半径（mm，如浮头盖球冠半径 SR）
    #[serde(default)]
    pub secondary_radius_mm: f64,
    /// 次级外径（mm，如浮头法兰外径 / 夹套螺旋外径）
    #[serde(default)]
    pub secondary_od_mm: f64,
    /// 分程/结构细分代号（如 `"2"` 四管程、`"1"` 两管程）
    #[serde(default)]
    pub sub_mode: String,
    /// 卧式托架梁/支耳横向偏移（mm）
    #[serde(default)]
    pub bracket_y_mm: f64,
    /// 卧式托架梁/支耳顶面标高（mm）
    #[serde(default)]
    pub bracket_height_mm: f64,
}

impl AttachmentExtraSpec {
    /// 判断细部配置是否全为默认值
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.coil_inside
            && !self.coil_half_pipe
            && self.coil_radius_mm <= 0.0
            && self.coil_inlet_angle_deg.abs() <= 1e-4
            && self.coil_outlet_angle_deg.abs() <= 1e-4
            && self.slope_deg.abs() <= 1e-4
            && self.count_hint == 0
            && self.channel_width_mm <= 0.0
            && self.pitch_mm <= 0.0
            && self.secondary_radius_mm <= 0.0
            && self.secondary_od_mm <= 0.0
            && self.sub_mode.trim().is_empty()
            && self.bracket_y_mm.abs() <= 1e-4
            && self.bracket_height_mm.abs() <= 1e-4
    }
}
