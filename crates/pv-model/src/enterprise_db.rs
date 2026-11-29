//! 自定义企业数据库格式（`.pvedb`）：企业档案 + 焊评库（PQR/WPS）+ 持证库（焊工/NDT/审图）+ 自定义元件复用库
//!
//! - 采用带格式魔数（`PVSTUDIO_ENTERPRISE_DB`）与版本号（`schema_version`）的自描述 `.pvedb` 文本包格式；
//! - 支持一键保存/加载任意 `.pvedb` 企业库文件、自动兼容迁移旧版 `config/enterprise_profile.json`；
//! - 支持将当前 3D 文档选中构件（含复层、设计条件或 HG/T 21543 平台细部）一键存入复用库，并一键插入任意设备；
//! - 支持基于当前设备的承压构件材料与壁厚，自动校核焊评库（NB/T 47014-2023）与持证焊工（TSG Z6002）覆盖情况。

use crate::{
    AttachmentKind, CladSpec, ComponentDesignCondition, EnterpriseProfile, MainComponentKind,
    NodeId, PartVisual, PlatformDetailSpec, PvDocument, SaddleDetailSpec,
};
use pv_standards::{PwhtRule, gb150_pwht_rule};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 自定义企业数据库文件魔数标识
pub const PVEDB_FORMAT_MAGIC: &str = "PVSTUDIO_ENTERPRISE_DB";
/// 当前 `.pvedb` 模式版本
pub const PVEDB_SCHEMA_VERSION: u32 = 1;
/// 默认本地企业数据库文件路径
pub const DEFAULT_PVEDB_PATH: &str = "config/enterprise_db.pvedb";

/// 焊接工艺评定与规程记录（NB/T 47014-2023 焊评库）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldingPqrRecord {
    /// 焊接工艺评定报告编号（如 `PQR-2025-001`）
    #[serde(default)]
    pub pqr_no: String,
    /// 对应焊接工艺规程编号（如 `WPS-CS-01`）
    #[serde(default)]
    pub wps_no: String,
    /// 评定依据标准（如 `NB/T 47014-2023`）
    #[serde(default = "default_pqr_standard")]
    pub standard: String,
    /// 焊接方法（`SMAW` / `GTAW` / `SAW` / `GTAW+SMAW` / `GTAW+SAW`）
    #[serde(default)]
    pub welding_process: String,
    /// 母材 A 牌号与类别（如 `Q345R (Fe-1-2)`）
    #[serde(default)]
    pub base_metal_a: String,
    /// 母材 B 牌号与类别（同种钢可与 A 相同）
    #[serde(default)]
    pub base_metal_b: String,
    /// 评定覆盖最小母材厚度（mm）
    #[serde(default)]
    pub thickness_min_mm: f64,
    /// 评定覆盖最大母材厚度（mm）
    #[serde(default)]
    pub thickness_max_mm: f64,
    /// 焊材型号/牌号（如 `J507R / H10Mn2+SJ101`）
    #[serde(default)]
    pub filler_metal: String,
    /// 是否包含焊后热处理（PWHT）
    #[serde(default)]
    pub pwht_required: bool,
    /// 冲击试验温度（℃，`None` 表示免做冲击）
    #[serde(default)]
    pub impact_test_temp_c: Option<f64>,
    /// 状态（`有效` / `暂停` / `作废`）
    #[serde(default = "default_valid_status")]
    pub valid_status: String,
    /// 备注
    #[serde(default)]
    pub remarks: String,
}

fn default_pqr_standard() -> String {
    "NB/T 47014-2023".to_string()
}

fn default_valid_status() -> String {
    "有效".to_string()
}

impl Default for WeldingPqrRecord {
    fn default() -> Self {
        Self {
            pqr_no: "PQR-NEW-001".to_string(),
            wps_no: "WPS-NEW-001".to_string(),
            standard: default_pqr_standard(),
            welding_process: "SMAW+SAW".to_string(),
            base_metal_a: "Q345R (Fe-1-2)".to_string(),
            base_metal_b: "Q345R (Fe-1-2)".to_string(),
            thickness_min_mm: 6.0,
            thickness_max_mm: 36.0,
            filler_metal: "J507R / H10Mn2+SJ101".to_string(),
            pwht_required: false,
            impact_test_temp_c: Some(-20.0),
            valid_status: default_valid_status(),
            remarks: String::new(),
        }
    }
}

impl WeldingPqrRecord {
    /// 判断该焊评记录是否有效且覆盖指定材料牌号与壁厚
    #[must_use]
    pub fn covers(&self, material: &str, thickness_mm: f64, needs_pwht: bool) -> bool {
        if self.valid_status.trim() != "有效" {
            return false;
        }
        if thickness_mm < self.thickness_min_mm - 1e-6
            || thickness_mm > self.thickness_max_mm + 1e-6
        {
            return false;
        }
        if needs_pwht && !self.pwht_required {
            return false;
        }
        let mat_up = material.trim().to_uppercase();
        if mat_up.is_empty() {
            return false;
        }
        let a_up = self.base_metal_a.to_uppercase();
        let b_up = self.base_metal_b.to_uppercase();
        let side_has_grade = |side: &str, grade: &str| -> bool {
            side.split(|c: char| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '(' | ')' | '（' | '）' | '/' | ',' | '，' | '、' | ';' | '；' | '+'
                    )
            })
            .any(|tok| !tok.is_empty() && tok == grade)
        };
        // 复合板（如 Q345R+S30408）必须由同时覆盖基层与复层的复合板焊评匹配，禁止普通碳钢焊评误判放行
        if mat_up.contains('+') {
            let parts: Vec<&str> = mat_up
                .split('+')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() < 2 {
                return false;
            }
            (a_up.contains('+') && parts.iter().all(|p| side_has_grade(&a_up, p)))
                || (b_up.contains('+') && parts.iter().all(|p| side_has_grade(&b_up, p)))
        } else {
            let side_matches = |side: &str| !side.contains('+') && side_has_grade(side, &mat_up);
            side_matches(&a_up) || side_matches(&b_up)
        }
    }
}

/// 企业人员持证资格记录（TSG Z6002 焊工证 / NB/T 47013 无损检测证 / TSG 07 设计审批）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PersonnelCertRecord {
    /// 证书编号
    #[serde(default)]
    pub cert_no: String,
    /// 持证人姓名
    #[serde(default)]
    pub holder_name: String,
    /// 焊工钢印代号 / 签章编号
    #[serde(default)]
    pub stamp_code: String,
    /// 持证类别（`焊工 (TSG Z6002)` / `无损检测 (NB/T 47013)` / `设计审批 (TSG 07)` / `质保责任人`）
    #[serde(default = "default_cert_role")]
    pub cert_role: String,
    /// 合格项目代号（如 `SMAW-FeII-1G-12-Fef3J`、`RT-II / UT-II`）
    #[serde(default)]
    pub qualified_items: String,
    /// 对应焊接方法或检测方法（如 `SMAW+SAW`、`GTAW`、`RT/UT`）
    #[serde(default)]
    pub welding_process: String,
    /// 覆盖最大壁厚（mm，0 表示不限或非焊工证）
    #[serde(default)]
    pub max_thickness_mm: f64,
    /// 发证日期（`YYYY-MM-DD`）
    #[serde(default)]
    pub issue_date: String,
    /// 有效期至（`YYYY-MM-DD`）
    #[serde(default)]
    pub expiry_date: String,
    /// 状态（`在用` / `临期` / `过期`）
    #[serde(default = "default_cert_status")]
    pub status: String,
    /// 备注
    #[serde(default)]
    pub remarks: String,
}

fn default_cert_role() -> String {
    "焊工 (TSG Z6002)".to_string()
}

fn default_cert_status() -> String {
    "在用".to_string()
}

impl Default for PersonnelCertRecord {
    fn default() -> Self {
        Self {
            cert_no: "TSZ-6500-2025-001".to_string(),
            holder_name: "新焊工".to_string(),
            stamp_code: "HY-W01".to_string(),
            cert_role: default_cert_role(),
            qualified_items: "SMAW-FeII-1G-12-Fef3J".to_string(),
            welding_process: "SMAW".to_string(),
            max_thickness_mm: 32.0,
            issue_date: "2025-01-01".to_string(),
            expiry_date: "2029-01-01".to_string(),
            status: default_cert_status(),
            remarks: String::new(),
        }
    }
}

impl PersonnelCertRecord {
    /// 是否处于可用状态（在用或临期均允许作业，过期禁止）
    #[must_use]
    pub fn is_active(&self) -> bool {
        let st = self.status.trim();
        st == "在用" || st == "临期"
    }

    /// 校验 `YYYY-MM-DD` 日期字符串格式及公历大小月/闰年是否合法（fail-closed）
    #[must_use]
    pub fn is_valid_ymd(date: &str) -> bool {
        let bytes = date.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return false;
        }
        let Ok(year) = date[0..4].parse::<u16>() else {
            return false;
        };
        let Ok(month) = date[5..7].parse::<u8>() else {
            return false;
        };
        let Ok(day) = date[8..10].parse::<u8>() else {
            return false;
        };
        if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
            return false;
        }
        let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
        let max_day = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap => 29,
            2 => 28,
            _ => return false,
        };
        (1..=max_day).contains(&day)
    }

    /// 结合当前日期（`YYYY-MM-DD`）判断是否未过期且可用（空或非法有效期按失效 fail-closed 拦截）
    #[must_use]
    pub fn is_active_on(&self, today_ymd: &str) -> bool {
        if !self.is_active() {
            return false;
        }
        let exp = self.expiry_date.trim();
        let today = today_ymd.trim();
        if !Self::is_valid_ymd(exp) || !Self::is_valid_ymd(today) {
            return false;
        }
        exp >= today
    }

    /// 判断该持证焊工在指定日期下是否可承接单个焊接方法与壁厚
    #[must_use]
    pub fn matches_single_process(
        &self,
        single_proc: &str,
        thickness_mm: f64,
        today_ymd: &str,
    ) -> bool {
        if !self.is_active_on(today_ymd) || !self.cert_role.contains("焊工") {
            return false;
        }
        if self.max_thickness_mm > 0.0 && thickness_mm > self.max_thickness_mm + 1e-6 {
            return false;
        }
        let tok = single_proc.trim().to_uppercase();
        if tok.is_empty() {
            return false;
        }
        let cert_proc = self.welding_process.to_uppercase();
        let cert_items = self.qualified_items.to_uppercase();
        cert_proc.contains(&tok) || cert_items.contains(&tok)
    }

    /// 判断该持证焊工是否可承接指定焊接方法（组合工艺需全部子方法均覆盖）与壁厚
    #[must_use]
    pub fn matches_welding(&self, process: &str, thickness_mm: f64) -> bool {
        let today = current_ymd_string();
        let req_procs: Vec<&str> = process
            .split(['+', '/', ',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        !req_procs.is_empty()
            && req_procs
                .iter()
                .all(|tok| self.matches_single_process(tok, thickness_mm, &today))
    }
}

const fn default_steel_density() -> f64 {
    7850.0
}

/// 可复用企业自定义元件载荷（完整保存几何参数、材质、密度、配色及复层/设计条件/平台细部）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "item_type")]
pub enum ReusableComponentPayload {
    /// 主构件复用模板（筒体、封头、锥壳、法兰、裙座等）
    Main {
        name: String,
        material: String,
        #[serde(default = "default_steel_density")]
        density_kg_m3: f64,
        kind: MainComponentKind,
        #[serde(default)]
        visual: PartVisual,
        #[serde(default)]
        clad: Option<CladSpec>,
        #[serde(default)]
        design_cond: Option<ComponentDesignCondition>,
    },
    /// 附属件复用模板（接管、人孔、鞍座、吊耳、平台、梯子等）
    Attachment {
        name: String,
        material: String,
        #[serde(default = "default_steel_density")]
        density_kg_m3: f64,
        kind: AttachmentKind,
        #[serde(default)]
        visual: PartVisual,
        #[serde(default)]
        platform_spec: Option<PlatformDetailSpec>,
    },
    /// 多件组合子装配模板（如「人孔+吊柱+补强」或「液位计+伴热接管」，插入时按目标壳体内径自动补偿外伸）
    Composite {
        /// 打包时的基准父壳体内径（mm，用于插入不同直径设备时自动直径补偿）
        #[serde(default)]
        reference_parent_di_mm: f64,
        /// 组合模块包含的全部附属件成员
        attachments: Vec<ReusableAttachmentMember>,
    },
}

/// 组合子装配模板中的单个附属件成员
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReusableAttachmentMember {
    pub name: String,
    pub material: String,
    #[serde(default = "default_steel_density")]
    pub density_kg_m3: f64,
    pub kind: AttachmentKind,
    #[serde(default)]
    pub visual: PartVisual,
    #[serde(default)]
    pub platform_spec: Option<PlatformDetailSpec>,
}

/// 企业自定义可复用元件条目（支持自定义图号、分类标签与一键插入当前设备）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReusableComponentItem {
    /// 元件库唯一编码（如 `HY-COMP-001`）
    #[serde(default)]
    pub code: String,
    /// 元件显示名称
    #[serde(default)]
    pub name: String,
    /// 分类（`主构件` / `接管人孔` / `支座结构` / `梯台内件`）
    #[serde(default)]
    pub category: String,
    /// 企业图号或模块代号（如 `HY-MH500-PN16`）
    #[serde(default)]
    pub enterprise_drawing_no: String,
    /// 检索标签
    #[serde(default)]
    pub tags: Vec<String>,
    /// 工程说明与适用范围
    #[serde(default)]
    pub notes: String,
    /// 元件参数化载荷
    pub payload: ReusableComponentPayload,
}

impl ReusableComponentItem {
    /// 从当前文档指定节点提取可复用元件条目（自动带出密度、复层、设计条件或平台细部）
    #[must_use]
    pub fn from_doc_node(
        doc: &PvDocument,
        node_id: NodeId,
        code: String,
        enterprise_drawing_no: String,
        notes: String,
    ) -> Option<Self> {
        if let Some(mc) = doc.find_main(node_id) {
            let clad = doc.get_clad(node_id);
            let dcond = doc.get_design_cond(node_id);
            return Some(Self {
                code,
                name: mc.name.clone(),
                category: "主构件".to_string(),
                enterprise_drawing_no,
                tags: vec![mc.material.clone(), mc.kind.type_label().to_string()],
                notes,
                payload: ReusableComponentPayload::Main {
                    name: mc.name.clone(),
                    material: mc.material.clone(),
                    density_kg_m3: mc.density_kg_m3,
                    kind: mc.kind.clone(),
                    visual: mc.visual,
                    clad: clad.enabled.then_some(clad),
                    design_cond: Some(dcond),
                },
            });
        }
        if let Some(att) = doc.find_attachment(node_id) {
            let category = match &att.kind {
                AttachmentKind::Nozzle { .. }
                | AttachmentKind::Handhole { .. }
                | AttachmentKind::SightGlass { .. }
                | AttachmentKind::LevelGauge { .. } => "接管人孔",
                AttachmentKind::Saddle { .. }
                | AttachmentKind::SupportLug { .. }
                | AttachmentKind::SupportLeg { .. }
                | AttachmentKind::BracketSupport { .. }
                | AttachmentKind::LiftingLug { .. } => "支座结构",
                _ => "梯台内件",
            };
            let pspec = matches!(att.kind, AttachmentKind::Platform { .. })
                .then(|| doc.get_platform_spec(node_id));
            return Some(Self {
                code,
                name: att.name.clone(),
                category: category.to_string(),
                enterprise_drawing_no,
                tags: vec![att.material.clone(), att.kind.type_label().to_string()],
                notes,
                payload: ReusableComponentPayload::Attachment {
                    name: att.name.clone(),
                    material: att.material.clone(),
                    density_kg_m3: att.density_kg_m3,
                    kind: att.kind.clone(),
                    visual: att.visual,
                    platform_spec: pspec,
                },
            });
        }
        None
    }

    /// 将指定主构件下挂的全部附属件打包为可复用「组合模块」（记录基准壳体内径以支持跨直径自动补偿）
    #[must_use]
    pub fn from_main_attachments(
        doc: &PvDocument,
        main_node_id: NodeId,
        code: String,
        enterprise_drawing_no: String,
        notes: String,
    ) -> Option<Self> {
        let mc = doc.find_main(main_node_id)?;
        if mc.attachments.is_empty() {
            return None;
        }
        let ref_di = mc.kind.end_diameter_mm();
        let members: Vec<ReusableAttachmentMember> = mc
            .attachments
            .iter()
            .map(|att| {
                let pspec = matches!(att.kind, AttachmentKind::Platform { .. })
                    .then(|| doc.get_platform_spec(att.id));
                ReusableAttachmentMember {
                    name: att.name.clone(),
                    material: att.material.clone(),
                    density_kg_m3: att.density_kg_m3,
                    kind: att.kind.clone(),
                    visual: att.visual,
                    platform_spec: pspec,
                }
            })
            .collect();
        let cnt = members.len();
        Some(Self {
            code,
            name: format!("{} 附属件组合模块({cnt}件)", mc.name),
            category: "组合模块".to_string(),
            enterprise_drawing_no,
            tags: vec!["组合模块".to_string(), format!("Di{ref_di:.0}")],
            notes,
            payload: ReusableComponentPayload::Composite {
                reference_parent_di_mm: ref_di,
                attachments: members,
            },
        })
    }

    /// 生成列表展示用的一行工程规格摘要
    #[must_use]
    pub fn summary_spec(&self) -> String {
        match &self.payload {
            ReusableComponentPayload::Main {
                material,
                kind,
                clad,
                ..
            } => {
                let clad_tag = clad
                    .as_ref()
                    .filter(|c| c.enabled)
                    .map(|c| format!(" +{}({:.1}mm)", c.clad_material, c.clad_thickness_mm))
                    .unwrap_or_default();
                format!("{material}{clad_tag} | {}", kind.spec_description())
            }
            ReusableComponentPayload::Attachment { material, kind, .. } => {
                format!("{material} | {}", kind.spec_description())
            }
            ReusableComponentPayload::Composite {
                reference_parent_di_mm,
                attachments,
            } => {
                let names: Vec<&str> = attachments
                    .iter()
                    .take(4)
                    .map(|a| a.name.as_str())
                    .collect();
                let suffix = if attachments.len() > 4 { "…" } else { "" };
                format!(
                    "组合模块 ×{} 件 (基准Di={reference_parent_di_mm:.0}mm) | {}{suffix}",
                    attachments.len(),
                    names.join(" + ")
                )
            }
        }
    }
}

/// 单件承压主构件的企业焊评与持证焊工自动审计条目
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentComplianceItem {
    pub node_id: NodeId,
    pub component_name: String,
    pub material: String,
    pub thickness_mm: f64,
    pub matched_pqr_no: Option<String>,
    pub matched_welder: Option<String>,
    pub passed: bool,
    pub issue_note: String,
}

/// 当前设备对企业焊评库与持证库的自动合规审计报告
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EnterpriseAuditReport {
    pub items: Vec<ComponentComplianceItem>,
    pub pqr_covered_count: usize,
    pub welder_covered_count: usize,
    pub all_passed: bool,
}

/// 自定义 `.pvedb` 企业数据库根结构（单文件打包：企业档案 + 焊评库 + 持证库 + 自定义元件复用库）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EnterpriseDatabase {
    /// 文件格式魔数（固定为 `PVSTUDIO_ENTERPRISE_DB`）
    #[serde(default = "default_pvedb_magic")]
    pub format_magic: String,
    /// 格式版本号
    #[serde(default = "default_pvedb_version")]
    pub schema_version: u32,
    /// 企业库显示名称
    #[serde(default = "default_db_name")]
    pub db_name: String,
    /// 最近保存时间或修订标识
    #[serde(default)]
    pub updated_at: String,
    /// 一、企业基础档案与图纸/BOM 表头模板
    #[serde(default)]
    pub profile: EnterpriseProfile,
    /// 二、企业焊接工艺评定库（PQR / WPS）
    #[serde(default)]
    pub pqr_library: Vec<WeldingPqrRecord>,
    /// 三、企业人员持证资格库（焊工 / NDT / 设计审批）
    #[serde(default)]
    pub cert_library: Vec<PersonnelCertRecord>,
    /// 四、企业自定义可复用元件库
    #[serde(default)]
    pub custom_components: Vec<ReusableComponentItem>,
    /// 标记当前是否为内置示例种子库（示例库仅作演示，不作为正式制造准入依据）
    #[serde(default)]
    pub is_sample_seed: bool,
    /// 加载本地 `.pvedb` 失败时的告警信息（非空时禁止伪装为正式通过态）
    #[serde(skip)]
    pub load_warning: Option<String>,
}

fn default_pvedb_magic() -> String {
    PVEDB_FORMAT_MAGIC.to_string()
}

const fn default_pvedb_version() -> u32 {
    PVEDB_SCHEMA_VERSION
}

fn default_db_name() -> String {
    "企业工程数据库".to_string()
}

impl Default for EnterpriseDatabase {
    fn default() -> Self {
        Self::default_seed()
    }
}

impl EnterpriseDatabase {
    /// 生成带湖阳工业典型压力容器焊评、持证及高频复用元件的默认种子库
    #[must_use]
    pub fn default_seed() -> Self {
        Self {
            format_magic: PVEDB_FORMAT_MAGIC.to_string(),
            schema_version: PVEDB_SCHEMA_VERSION,
            db_name: default_db_name(),
            updated_at: "2026-11-22".to_string(),
            profile: EnterpriseProfile::default(),
            is_sample_seed: true,
            load_warning: None,
            pqr_library: vec![
                WeldingPqrRecord {
                    pqr_no: "PQR-HY-2024-001".to_string(),
                    wps_no: "WPS-CS-SAW-01".to_string(),
                    standard: "NB/T 47014-2023".to_string(),
                    welding_process: "SMAW+SAW".to_string(),
                    base_metal_a: "Q345R (Fe-1-2)".to_string(),
                    base_metal_b: "Q345R (Fe-1-2)".to_string(),
                    thickness_min_mm: 6.0,
                    thickness_max_mm: 48.0,
                    filler_metal: "J507R / H10Mn2+SJ101".to_string(),
                    pwht_required: false,
                    impact_test_temp_c: Some(-20.0),
                    valid_status: "有效".to_string(),
                    remarks: "常规碳钢/低合金压力容器纵环焊缝主力评定".to_string(),
                },
                WeldingPqrRecord {
                    pqr_no: "PQR-HY-2024-008".to_string(),
                    wps_no: "WPS-CS-PWHT-02".to_string(),
                    standard: "NB/T 47014-2023".to_string(),
                    welding_process: "SMAW+SAW".to_string(),
                    base_metal_a: "Q345R (Fe-1-2)".to_string(),
                    base_metal_b: "16MnII / Q345R".to_string(),
                    thickness_min_mm: 24.0,
                    thickness_max_mm: 80.0,
                    filler_metal: "J507R / H10Mn2+SJ101".to_string(),
                    pwht_required: true,
                    impact_test_temp_c: Some(-20.0),
                    valid_status: "有效".to_string(),
                    remarks: "厚壁及需焊后消除应力热处理 (PWHT) 工况".to_string(),
                },
                WeldingPqrRecord {
                    pqr_no: "PQR-HY-2024-015".to_string(),
                    wps_no: "WPS-SS-304-01".to_string(),
                    standard: "NB/T 47014-2023".to_string(),
                    welding_process: "GTAW+SMAW".to_string(),
                    base_metal_a: "S30408 (Fe-8-1)".to_string(),
                    base_metal_b: "S30408 / S31603".to_string(),
                    thickness_min_mm: 3.0,
                    thickness_max_mm: 32.0,
                    filler_metal: "ER308 / A102 (E308-16)".to_string(),
                    pwht_required: false,
                    impact_test_temp_c: None,
                    valid_status: "有效".to_string(),
                    remarks: "奥氏体不锈钢壳体与接管耐蚀焊接".to_string(),
                },
                WeldingPqrRecord {
                    pqr_no: "PQR-HY-2025-003".to_string(),
                    wps_no: "WPS-CLAD-01".to_string(),
                    standard: "NB/T 47014-2023".to_string(),
                    welding_process: "SMAW+GTAW".to_string(),
                    base_metal_a: "Q345R+S30408 (复合板)".to_string(),
                    base_metal_b: "Q345R+S31603 (复合板)".to_string(),
                    thickness_min_mm: 10.0,
                    thickness_max_mm: 60.0,
                    filler_metal: "基层J507R / 过渡E309L / 复层ER308L".to_string(),
                    pwht_required: false,
                    impact_test_temp_c: Some(-20.0),
                    valid_status: "有效".to_string(),
                    remarks: "不锈钢复合板基层+过渡层+耐蚀复层三段焊评".to_string(),
                },
            ],
            cert_library: vec![
                PersonnelCertRecord {
                    cert_no: "TSZ-6500-2024-0102".to_string(),
                    holder_name: "张建国".to_string(),
                    stamp_code: "HY-W01".to_string(),
                    cert_role: "焊工 (TSG Z6002)".to_string(),
                    qualified_items: "SMAW-FeII-1G-12-Fef3J; SAW-FeII-1G(K)-07/09".to_string(),
                    welding_process: "SMAW+SAW".to_string(),
                    max_thickness_mm: 60.0,
                    issue_date: "2024-05-10".to_string(),
                    expiry_date: "2028-05-09".to_string(),
                    status: "在用".to_string(),
                    remarks: "压力容器筒体纵环缝主力埋弧/手弧焊工".to_string(),
                },
                PersonnelCertRecord {
                    cert_no: "TSZ-6500-2024-0118".to_string(),
                    holder_name: "李明辉".to_string(),
                    stamp_code: "HY-W02".to_string(),
                    cert_role: "焊工 (TSG Z6002)".to_string(),
                    qualified_items: "GTAW-FeIV-1G/5G-05-FefS; SMAW-FeIV-2G-12-Fef4".to_string(),
                    welding_process: "GTAW+SMAW".to_string(),
                    max_thickness_mm: 40.0,
                    issue_date: "2024-08-20".to_string(),
                    expiry_date: "2028-08-19".to_string(),
                    status: "在用".to_string(),
                    remarks: "不锈钢及复合板复层/接管打底专职焊工".to_string(),
                },
                PersonnelCertRecord {
                    cert_no: "TSN-6500-2023-0315".to_string(),
                    holder_name: "王志强".to_string(),
                    stamp_code: "NDT-01".to_string(),
                    cert_role: "无损检测 (NB/T 47013)".to_string(),
                    qualified_items: "RT-II / UT-II / MT-II / PT-II".to_string(),
                    welding_process: "RT/UT/MT/PT".to_string(),
                    max_thickness_mm: 0.0,
                    issue_date: "2023-06-01".to_string(),
                    expiry_date: "2027-05-31".to_string(),
                    status: "在用".to_string(),
                    remarks: "四项 II 级无损检测评片与报告签发".to_string(),
                },
                PersonnelCertRecord {
                    cert_no: "TSD-6500-2024-0006".to_string(),
                    holder_name: "陈海峰".to_string(),
                    stamp_code: "DES-A1".to_string(),
                    cert_role: "设计审批 (TSG 07)".to_string(),
                    qualified_items: "D类压力容器设计审核/审定".to_string(),
                    welding_process: "设计审图".to_string(),
                    max_thickness_mm: 0.0,
                    issue_date: "2024-01-15".to_string(),
                    expiry_date: "2028-01-14".to_string(),
                    status: "在用".to_string(),
                    remarks: "企业压力容器技术总工 / 审定签章".to_string(),
                },
            ],
            custom_components: vec![
                ReusableComponentItem {
                    code: "HY-COMP-001".to_string(),
                    name: "标准 DN500 回转盖人孔 (PN1.6)".to_string(),
                    category: "接管人孔".to_string(),
                    enterprise_drawing_no: "HY-MH500-PN16".to_string(),
                    tags: vec!["人孔".to_string(), "DN500".to_string(), "Q345R".to_string()],
                    notes: "HG/T 21517 回转盖带颈平焊常用 DN500 人孔模块，带补强圈".to_string(),
                    payload: ReusableComponentPayload::Attachment {
                        name: "M1".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 500.0,
                            pn_mpa: 1.6,
                            projection_mm: 280.0,
                            wall_thickness_mm: 12.0,
                            axial_offset_mm: 1000.0,
                            angle_deg: 0.0,
                            has_repad: true,
                            is_manhole: true,
                            flange_spec: crate::NozzleFlangeSpec::default(),
                        },
                        visual: PartVisual::rgb(176, 128, 72),
                        platform_spec: None,
                    },
                },
                ReusableComponentItem {
                    code: "HY-COMP-002".to_string(),
                    name: "标准 Ø1600×12×2000 筒节".to_string(),
                    category: "主构件".to_string(),
                    enterprise_drawing_no: "HY-SH1600-12".to_string(),
                    tags: vec![
                        "筒体".to_string(),
                        "Q345R".to_string(),
                        "DN1600".to_string(),
                    ],
                    notes: "常备 2000mm 幅宽钢板单幅卷制标准筒节".to_string(),
                    payload: ReusableComponentPayload::Main {
                        name: "标准筒节".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::Cylinder {
                            inner_diameter_mm: 1600.0,
                            thickness_mm: 12.0,
                            length_mm: 2000.0,
                        },
                        visual: PartVisual::rgb(78, 168, 224),
                        clad: None,
                        design_cond: None,
                    },
                },
                ReusableComponentItem {
                    code: "HY-COMP-003".to_string(),
                    name: "重型 120° 卧式双筋鞍座 (DN1600)".to_string(),
                    category: "支座结构".to_string(),
                    enterprise_drawing_no: "HY-SD1600-BII".to_string(),
                    tags: vec![
                        "鞍座".to_string(),
                        "NB/T 47065".to_string(),
                        "Q235B".to_string(),
                    ],
                    notes: "NB/T 47065.1 BII 型双筋带垫板卧式鞍座".to_string(),
                    payload: ReusableComponentPayload::Attachment {
                        name: "鞍座S1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: 600.0,
                            center_height_mm: 1150.0,
                            width_mm: 320.0,
                            wrap_angle_deg: 120.0,
                            spec: SaddleDetailSpec::default(),
                        },
                        visual: PartVisual::rgb(138, 152, 168),
                        platform_spec: None,
                    },
                },
            ],
        }
    }

    /// 序列化为标准 `.pvedb` 文件文本
    pub fn to_pvedb_string(&self) -> Result<String, String> {
        let mut copy = self.clone();
        copy.format_magic = PVEDB_FORMAT_MAGIC.to_string();
        copy.schema_version = PVEDB_SCHEMA_VERSION;
        serde_json::to_string_pretty(&copy).map_err(|e| format!("序列化 .pvedb 失败: {e}"))
    }

    /// 从 `.pvedb` 文本解析并校验格式魔数与版本兼容性
    pub fn from_pvedb_str(raw: &str) -> Result<Self, String> {
        let db: Self =
            serde_json::from_str(raw).map_err(|e| format!("解析 .pvedb JSON 失败: {e}"))?;
        if db.format_magic != PVEDB_FORMAT_MAGIC {
            return Err(format!(
                "无效的 .pvedb 文件魔数: '{}'（期望 '{PVEDB_FORMAT_MAGIC}'）",
                db.format_magic
            ));
        }
        if db.schema_version == 0 || db.schema_version > PVEDB_SCHEMA_VERSION {
            return Err(format!(
                "不支持的 .pvedb 版本 v{}（有效范围 v1..=v{PVEDB_SCHEMA_VERSION}）",
                db.schema_version
            ));
        }
        Ok(db)
    }

    /// 原子写出 `.pvedb` 文件至磁盘（自动创建父目录并刷新 `updated_at`）
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<usize, String> {
        let p = path.as_ref();
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录 {} 失败: {e}", parent.display()))?;
        }
        let mut copy = self.clone();
        copy.updated_at = current_ymd_string();
        let content = copy.to_pvedb_string()?;
        let tmp_name = format!(
            ".{}.tmp",
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("enterprise_db.pvedb")
        );
        let tmp_path = p.with_file_name(tmp_name);
        std::fs::write(&tmp_path, content.as_bytes())
            .map_err(|e| format!("写入临时文件 {} 失败: {e}", tmp_path.display()))?;
        std::fs::rename(&tmp_path, p).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            format!("原子替换 {} 失败: {e}", p.display())
        })?;
        Ok(content.len())
    }

    /// 从磁盘读取 `.pvedb` 文件
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let p = path.as_ref();
        let raw =
            std::fs::read_to_string(p).map_err(|e| format!("读取 {} 失败: {e}", p.display()))?;
        Self::from_pvedb_str(&raw)
    }

    /// 加载默认 `.pvedb` 文件；若不存在则自动尝试迁移旧版 `config/enterprise_profile.json` 到默认种子库
    #[must_use]
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        let p = path.as_ref();
        match Self::load_from_file(p) {
            Ok(db) => db,
            Err(err) => {
                let mut db = Self::default_seed();
                if p.exists() {
                    db.load_warning = Some(format!(
                        "企业库 {} 加载失败（{err}），已临时回退至示例种子库，不作为正式制造准入依据",
                        p.display()
                    ));
                }
                if let Ok(raw) = std::fs::read_to_string("config/enterprise_profile.json")
                    && let Ok(old_profile) = serde_json::from_str::<EnterpriseProfile>(&raw)
                {
                    db.profile = old_profile;
                }
                db
            }
        }
    }

    /// 基于当前设备全部承压主构件，自动审计企业焊评库（PQR）与持证焊工库覆盖状态
    #[must_use]
    pub fn audit_document(&self, doc: &PvDocument) -> EnterpriseAuditReport {
        let today = current_ymd_string();
        let mut items = Vec::new();
        let mut pqr_covered_count = 0_usize;
        let mut welder_covered_count = 0_usize;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let thickness_mm = match &mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::SphereShell { thickness_mm, .. }
                    | MainComponentKind::ExpansionJoint { thickness_mm, .. }
                    | MainComponentKind::Skirt { thickness_mm, .. } => *thickness_mm,
                    _ => continue,
                };
                let clad = doc.get_clad(mc.id);
                let mat_label = if clad.enabled && !clad.clad_material.is_empty() {
                    format!("{}+{}", mc.material, clad.clad_material)
                } else {
                    mc.material.clone()
                };
                // 与报价引擎 NdtPwhtEngine 同源：GB/T 150.4-2024 表 4 按基层牌号判定
                // （复合板由 gb150_pwht_rule 取基层；禁止再各自硬编码阈值）
                let pwht_rule = gb150_pwht_rule(&mc.material);
                // 先取判定布尔再 match（match 按值消费枚举，避免移动后使用）
                let pwht_unapproved = pwht_rule == PwhtRule::Unknown;
                let needs_pwht = match pwht_rule {
                    PwhtRule::RequiredByThickness(limit) => thickness_mm > limit,
                    PwhtRule::MandatoryAnyThickness => true,
                    PwhtRule::AvoidOrProhibited | PwhtRule::Unknown => false,
                };
                // 审核 P0-2：未收录表 4 的牌号不得自动判定——该项强制未通过并要求人工核定
                if pwht_unapproved {
                    // issue_note 先于结构体字面量计算（字面量里 mat_label 会被 move）
                    let issue_note = format!(
                        "材料「{mat_label}」未收录 GB/T 150.4-2024 表 4，PWHT 判定须人工核定（δ={thickness_mm:.0}mm）"
                    );
                    items.push(ComponentComplianceItem {
                        node_id: mc.id,
                        component_name: mc.name.clone(),
                        material: mat_label,
                        thickness_mm,
                        matched_pqr_no: None,
                        matched_welder: None,
                        passed: false,
                        issue_note,
                    });
                    continue;
                }
                let matched_pqr = self
                    .pqr_library
                    .iter()
                    .find(|p| p.covers(&mat_label, thickness_mm, needs_pwht));

                // 对组合焊接方法（如 SMAW+SAW），要求每个子方法均有在用且未过期持证焊工覆盖
                let (matched_welder_label, missing_procs): (Option<String>, Vec<String>) =
                    if let Some(pqr) = matched_pqr {
                        let req_procs: Vec<&str> = pqr
                            .welding_process
                            .split(['+', '/', ',', ' '])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        let mut covered_welders: Vec<String> = Vec::new();
                        let mut missing: Vec<String> = Vec::new();
                        for proc_tok in &req_procs {
                            if let Some(w) = self
                                .cert_library
                                .iter()
                                .find(|c| c.matches_single_process(proc_tok, thickness_mm, &today))
                            {
                                let label = format!("{}({})", w.holder_name, w.stamp_code);
                                if !covered_welders.contains(&label) {
                                    covered_welders.push(label);
                                }
                            } else {
                                missing.push((*proc_tok).to_string());
                            }
                        }
                        if !req_procs.is_empty() && missing.is_empty() {
                            (Some(covered_welders.join(" / ")), missing)
                        } else {
                            (None, missing)
                        }
                    } else {
                        (None, Vec::new())
                    };

                let has_pqr = matched_pqr.is_some();
                let has_welder = matched_welder_label.is_some();
                if has_pqr {
                    pqr_covered_count += 1;
                }
                if has_welder {
                    welder_covered_count += 1;
                }
                let issue_note = match (matched_pqr, &matched_welder_label) {
                    (Some(p), Some(w_lbl)) => {
                        format!("合规（{} · 焊工 {w_lbl}）", p.wps_no)
                    }
                    (Some(p), None) => {
                        let miss_desc = if missing_procs.is_empty() {
                            p.welding_process.clone()
                        } else {
                            missing_procs.join("+")
                        };
                        format!(
                            "已匹配 {}，但缺在用未过期 {} 持证焊工（δ={:.0}mm）",
                            p.pqr_no, miss_desc, thickness_mm
                        )
                    }
                    (None, _) => {
                        if needs_pwht {
                            format!("缺少含 PWHT 的 {mat_label} (δ={thickness_mm:.0}mm) 有效焊评")
                        } else {
                            format!("缺少覆盖 {mat_label} (δ={thickness_mm:.0}mm) 的有效焊评")
                        }
                    }
                };
                items.push(ComponentComplianceItem {
                    node_id: mc.id,
                    component_name: mc.name.clone(),
                    material: mat_label,
                    thickness_mm,
                    matched_pqr_no: matched_pqr.map(|p| p.pqr_no.clone()),
                    matched_welder: matched_welder_label,
                    passed: has_pqr && has_welder,
                    issue_note,
                });
            }
        }

        let all_passed = !self.is_sample_seed
            && self.load_warning.is_none()
            && !items.is_empty()
            && items.iter().all(|i| i.passed);
        EnterpriseAuditReport {
            items,
            pqr_covered_count,
            welder_covered_count,
            all_passed,
        }
    }
}

/// 计算当前 UTC 日期字符串（`YYYY-MM-DD`，零外部时间库依赖）
fn current_ymd_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Howard Hinnant civil-from-days 算法
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pvedb_roundtrip_and_magic_validation() -> Result<(), String> {
        let db = EnterpriseDatabase::default_seed();
        let text = db.to_pvedb_string()?;
        let parsed = EnterpriseDatabase::from_pvedb_str(&text)?;
        if parsed.pqr_library.len() != db.pqr_library.len()
            || parsed.cert_library.len() != db.cert_library.len()
            || parsed.custom_components.len() != db.custom_components.len()
        {
            return Err("反序列化后子库条目数量不一致".to_string());
        }
        let bad = EnterpriseDatabase::from_pvedb_str(r#"{"format_magic":"WRONG"}"#);
        if bad.is_ok() {
            return Err("非法魔数不应通过 .pvedb 校验".to_string());
        }
        let bad_ver = EnterpriseDatabase::from_pvedb_str(
            r#"{"format_magic":"PVSTUDIO_ENTERPRISE_DB","schema_version":0}"#,
        );
        if bad_ver.is_ok() {
            return Err("schema_version=0 不应通过 .pvedb 校验".to_string());
        }
        Ok(())
    }

    #[test]
    fn clad_pqr_and_combined_welding_process_checks() -> Result<(), String> {
        let db = EnterpriseDatabase::default_seed();
        let plain_cs = &db.pqr_library[0];
        let clad_pqr = &db.pqr_library[3];
        if plain_cs.covers("Q345R+S30408", 20.0, false) {
            return Err("普通碳钢焊评不应误判覆盖复合板".to_string());
        }
        if !clad_pqr.covers("Q345R+S30408", 20.0, false) {
            return Err("复合板焊评应正确覆盖 Q345R+S30408".to_string());
        }
        if clad_pqr.covers("Q345R", 20.0, false) {
            return Err("复合板焊评不应覆盖单层碳钢".to_string());
        }
        let smaw_only = PersonnelCertRecord {
            welding_process: "SMAW".to_string(),
            qualified_items: "SMAW-FeII-1G".to_string(),
            expiry_date: "2099-12-31".to_string(),
            ..Default::default()
        };
        if smaw_only.matches_welding("SMAW+SAW", 16.0) {
            return Err("仅持 SMAW 证的焊工不应单独覆盖 SMAW+SAW 组合工艺".to_string());
        }
        Ok(())
    }

    #[test]
    fn pvedb_audit_and_reusable_component_capture() -> Result<(), String> {
        let db = EnterpriseDatabase::default_seed();
        let doc = crate::presets::preset_3e_128_kettle_exchanger();
        let audit = db.audit_document(&doc);
        if audit.items.is_empty() {
            return Err("3E-128 审计结果不应为空".to_string());
        }
        if audit.pqr_covered_count == 0 {
            return Err("默认种子库应能覆盖常规 Q345R 筒体焊评".to_string());
        }
        let first_id = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "缺少主构件".to_string())?;
        let captured = ReusableComponentItem::from_doc_node(
            &doc,
            first_id,
            "HY-TEST-01".to_string(),
            "HY-DWG-01".to_string(),
            "测试提取".to_string(),
        );
        if captured.is_none() {
            return Err("应能从文档主构件提取可复用元件".to_string());
        }
        Ok(())
    }

    #[test]
    fn h6_cert_expiry_is_fail_closed_and_m9_pqr_uses_exact_tokens() {
        let mut cert = PersonnelCertRecord {
            cert_no: "W-001".to_string(),
            holder_name: "测试焊工".to_string(),
            cert_role: "焊工".to_string(),
            welding_process: "SMAW".to_string(),
            qualified_items: "FeII-1G".to_string(),
            max_thickness_mm: 30.0,
            expiry_date: String::new(),
            status: "在用".to_string(),
            ..Default::default()
        };
        assert!(!cert.is_active_on("2026-11-23"), "空有效期必须按失效拦截");
        cert.expiry_date = "2027/01/01".to_string();
        assert!(
            !cert.is_active_on("2026-11-23"),
            "非法日期格式必须按失效拦截"
        );
        cert.expiry_date = "2026-02-29".to_string();
        assert!(
            !cert.is_active_on("2026-02-28"),
            "非闰年 2 月 29 日必须按非法日期拦截"
        );
        cert.expiry_date = "2026-04-31".to_string();
        assert!(
            !cert.is_active_on("2026-04-30"),
            "小月 31 日必须按非法日期拦截"
        );
        assert!(
            PersonnelCertRecord::is_valid_ymd("2028-02-29"),
            "闰年 2 月 29 日应判定合法"
        );
        cert.expiry_date = "2026-11-22".to_string();
        assert!(!cert.is_active_on("2026-11-23"), "已过期证书必须拦截");
        cert.expiry_date = "2026-11-23".to_string();
        assert!(cert.is_active_on("2026-11-23"), "当日有效证书应放行");

        let pqr = WeldingPqrRecord {
            pqr_no: "PQR-001".to_string(),
            wps_no: "WPS-001".to_string(),
            welding_process: "SMAW/SAW".to_string(),
            base_metal_a: "Q345R (Fe-1-2)".to_string(),
            base_metal_b: "16MnDR (Fe-1-2)".to_string(),
            thickness_min_mm: 6.0,
            thickness_max_mm: 40.0,
            pwht_required: false,
            valid_status: "有效".to_string(),
            ..Default::default()
        };
        assert!(pqr.covers("Q345R", 16.0, false));
        assert!(pqr.covers("16MnDR", 16.0, false));
        assert!(!pqr.covers("Q345", 16.0, false), "Q345 不得误匹配 Q345R");
        assert!(!pqr.covers("16Mn", 16.0, false), "16Mn 不得误匹配 16MnDR");
    }
}
