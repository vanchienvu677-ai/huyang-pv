//! 构件细部规格模型（裙座螺栓座/鞍座/复层/设计条件/平台/企业档案/加强圈/接管法兰）

use crate::{ProjectMeta, attachments::default_true, default_flange_standard_str};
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
            format!("{:.2}+{:.2}", self.clad_density_kg_m3 / 1000.0, base_rho_kg_m3 / 1000.0)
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
        }
    }
}

impl PlatformDetailSpec {
    /// 按 HG/T 21543-2009/2018 推荐相邻托架角度、槽钢开口方向与最大弦距（mm）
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
        let actual_step = if count > 0 { usable / (count as f64) } else { step };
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
            company_name: "新疆湖阳工业设备有限公司".to_string(),
            design_unit: "新疆湖阳工业设备有限公司压力容器技术部".to_string(),
            license_no: "TS2265000-2028 (D类压力容器)".to_string(),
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
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                h * t + (b - t).max(0.0) * tf
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.48).max(40.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.3).min(24.0) };
                (h - 2.0 * tf).max(10.0) * t + 2.0 * bf * tf
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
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
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let a = a1 + a2;
                if a > 0.0 { (a1 * (h * 0.5) + a2 * (tf * 0.5)) / a } else { h * 0.3 }
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
                let wh = (h - tf).max(10.0);
                let a1 = wh * t;
                let a2 = bf * tf;
                let a = a1 + a2;
                if a > 0.0 { (a1 * (wh * 0.5) + a2 * (wh + tf * 0.5)) / a } else { h * 0.65 }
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
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let i1 = t * h.powi(3) / 12.0 + a1 * (h * 0.5 - c).powi(2);
                let i2 = (b - t).max(0.0) * tf.powi(3) / 12.0 + a2 * (tf * 0.5 - c).powi(2);
                i1 + i2
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.48).max(40.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.3).min(24.0) };
                let wh = (h - 2.0 * tf).max(10.0);
                let i_web = t * wh.powi(3) / 12.0;
                let i_flange = 2.0 * (bf * tf.powi(3) / 12.0 + bf * tf * (0.5 * h - 0.5 * tf).powi(2));
                i_web + i_flange
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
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
            circumference_m * self.kg_per_m * (rho_kg_m3 / 7850.0)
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
            has_elbow: false,
            service_purpose: String::new(),
            reinforce_type: String::new(),
            tilt_angle_deg: default_tilt_angle_deg(),
            elbow_radius_kind: default_elbow_radius_kind(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: String::new(),
        }
    }
}

impl NozzleFlangeSpec {
    /// 是否为 Class 美标系列管法兰（HG/T 20615 / 20623）
    #[must_use]
    pub fn is_class_series(&self) -> bool {
        self.standard.contains("20615") || self.standard.contains("20623")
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

    /// 2D 管口表用精简标准 + 型式标签（如 `HG/T20592 WN` / `HG/T20615 WN`）
    #[must_use]
    pub fn short_standard_label(&self) -> String {
        let short_std = if self.standard.contains("20623A") {
            "HG/T20623A"
        } else if self.standard.contains("20623B") {
            "HG/T20623B"
        } else if self.standard.contains("20615") {
            "HG/T20615"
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

