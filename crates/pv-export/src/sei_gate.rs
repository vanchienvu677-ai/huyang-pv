//! SEC-28：特检院（SEI）图审法定资质与责任闭环
//!
//! 落实 TSG 21-2016 与《中华人民共和国特种设备安全法》对压力容器设计文件的三项法定要求：
//!
//! 1. **设计许可电子资质标识与责任签署追溯栏** —— 正式施工图样必须带有特种设备设计许可编号，
//!    并完整记录设计/校核/审核/审定四级责任签署；
//! 2. **草图与蓝图的强制区分** —— 未完成四级签署的图纸，必须自动加盖不可移除的半透明防伪水印，
//!    文字为「仅供技术方案交流，严禁用于承压施工」；
//! 3. **设计修改电子存证追溯** —— 每一次签署均携带执行人、时间戳与 SHA-256 校验值，
//!    确保设计责任终身可溯源。
//!
//! # 关键安全属性
//!
//! **水印不可通过导出选项关闭。** [`SeiComplianceGate::watermark_text`] 仅由签署状态推导，
//! `DxfExportOptions` 中不存在任何可以抑制水印的开关。这是刻意的设计：
//! 若允许调用方关水印，则该"防伪"机制可被一行代码绕过，法定闭环即失效。
//!
//! # 适用范围
//!
//! 本门禁作用于**工程施工图**（`build_engineering_sheet`）。车间制造图
//! （`build_fabrication_sheet`）属企业内部下料文件，不直接对外承压施工，
//! 故不强制加水印；如需对制造图同样生效，复用同一机制即可。

use crate::sha256::sha256_hex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// SEC-28：防伪水印文字（未签署图纸强制叠加，不可配置、不可关闭）。
pub const SKETCH_WATERMARK_TEXT: &str = "仅供技术方案交流，严禁用于承压施工";

/// SEC-28：特检院设计许可编号的最小可接受长度（许可证号形如 `TS1710XXX-202X`）。
pub const MIN_LICENSE_NO_LEN: usize = 8;

/// SEC-28：设计文件四级责任签署角色（对应 GB/T 10609.1 标题栏签字格）。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum DesignSignRole {
    /// 设计（编制人）
    Design,
    /// 校核
    Check,
    /// 审核
    Review,
    /// 审定（批准）
    Approve,
}

impl DesignSignRole {
    /// 全部四级角色，按签署先后次序排列。
    pub const ALL: [Self; 4] = [Self::Design, Self::Check, Self::Review, Self::Approve];

    /// 图面签字格标签（与 GB/T 10609.1 标题栏既有四行一致）。
    #[must_use]
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Design => "设计",
            Self::Check => "校核",
            Self::Review => "审核",
            Self::Approve => "审定",
        }
    }

    /// 英文图面标签（与 `DrawingLanguage::English` 标题栏签字格一致）。
    #[must_use]
    pub fn label_en(self) -> &'static str {
        match self {
            Self::Design => "DSGN.",
            Self::Check => "CHK.",
            Self::Review => "REV.",
            Self::Approve => "APPR.",
        }
    }
}

/// SEC-28：单条责任签署记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignatureEntry {
    /// 签署角色
    pub role: DesignSignRole,
    /// 签署人姓名
    pub signer: String,
    /// 签署人注册编号（特种设备设计审批人员资格编号）
    pub cert_no: String,
    /// ISO-8601 时间戳，如 `2026-11-22T18:30:00+08:00`
    pub signed_at: String,
    /// 被签署内容的 SHA-256 校验值（64 位小写十六进制）
    pub content_hash: String,
}

impl SignatureEntry {
    /// 该条签署是否有效（三方要素齐全）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.signer.trim().is_empty()
            && !self.cert_no.trim().is_empty()
            && !self.signed_at.trim().is_empty()
            && self.content_hash.len() == 64
            && self.content_hash.chars().all(|c| c.is_ascii_hexdigit())
    }

    /// 序列化为可哈希的规范化文本（字段顺序固定，避免同义不同序导致哈希漂移）。
    #[must_use]
    pub fn canonical_text(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.role.label_zh(),
            self.signer.trim(),
            self.cert_no.trim(),
            self.signed_at.trim(),
            self.content_hash.to_lowercase()
        )
    }
}

/// SEC-28：特检院图审合规门禁。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeiComplianceGate {
    /// 特种设备设计许可证编号（如 `TS1710XXX-202X`）
    pub design_license_no: String,
    /// 四级责任签署记录（允许含重复角色，取每个角色最后一条有效签署）
    pub signatures: Vec<SignatureEntry>,
}

impl SeiComplianceGate {
    /// 空门禁（未配置任何签署）——导出时必然触发水印。
    #[must_use]
    pub fn unsigned() -> Self {
        Self::default()
    }

    /// 供同 crate 单测构造四级签署完备夹具
    #[cfg(test)]
    #[must_use]
    pub(crate) fn sample_fully_signed() -> Self {
        Self {
            design_license_no: "TS1710123-2026".to_string(),
            signatures: DesignSignRole::ALL
                .into_iter()
                .map(|role| SignatureEntry {
                    role,
                    signer: "张伟".to_string(),
                    cert_no: "A2".to_string(),
                    signed_at: "2026-11-22T18:30:00+08:00".to_string(),
                    content_hash: "a".repeat(64),
                })
                .collect(),
        }
    }

    /// 设计许可编号是否有效。
    #[must_use]
    pub fn has_valid_license(&self) -> bool {
        self.design_license_no.trim().len() >= MIN_LICENSE_NO_LEN
    }

    /// 取每个角色**最后一条**有效签署（后签覆盖先签，符合设计修订惯例）。
    fn effective_signatures(&self) -> Vec<&SignatureEntry> {
        let mut out: Vec<&SignatureEntry> = Vec::new();
        for role in DesignSignRole::ALL {
            if let Some(entry) = self
                .signatures
                .iter()
                .rev()
                .find(|e| e.role == role && e.is_valid())
            {
                out.push(entry);
            }
        }
        out
    }

    /// 缺失的签署角色（按签署次序）。
    #[must_use]
    pub fn missing_roles(&self) -> Vec<DesignSignRole> {
        let effective = self.effective_signatures();
        DesignSignRole::ALL
            .into_iter()
            .filter(|r| !effective.iter().any(|e| e.role == *r))
            .collect()
    }

    /// 是否构成**法定施工蓝图**：许可证号有效且四级签署齐全。
    #[must_use]
    pub fn is_blueprint(&self) -> bool {
        self.has_valid_license() && self.missing_roles().is_empty()
    }

    /// 图面法律状态。
    #[must_use]
    pub fn legal_status(&self) -> DrawingLegalStatus {
        if self.is_blueprint() {
            DrawingLegalStatus::Blueprint
        } else {
            DrawingLegalStatus::Sketch
        }
    }

    /// 图面防伪水印文字。
    ///
    /// **仅由签署状态推导**：蓝图返回 `None`，草图恒返回
    /// [`SKETCH_WATERMARK_TEXT`]。调用方无法通过任何选项抑制之。
    #[must_use]
    pub fn watermark_text(&self) -> Option<&'static str> {
        if self.is_blueprint() {
            None
        } else {
            Some(SKETCH_WATERMARK_TEXT)
        }
    }

    /// 整链审计哈希（SHA-256）。
    ///
    /// 覆盖许可证编号与全部有效签署的规范化文本；任一字段被篡改，哈希即变，
    /// 可供特检院复核时验算设计责任链的完整性。
    #[must_use]
    pub fn audit_hash(&self) -> String {
        let mut buf = String::new();
        buf.push_str("SEC-28|license=");
        buf.push_str(self.design_license_no.trim());
        for entry in self.effective_signatures() {
            buf.push('\n');
            buf.push_str(&entry.canonical_text());
        }
        sha256_hex(buf.as_bytes())
    }

    /// 图面资质与责任签署追溯栏的文本行（供标题栏签字区渲染）。
    ///
    /// 草图状态下额外附加一行说明，指明缺失项与水印法律含义。
    #[must_use]
    pub fn traceability_lines(&self, lang: crate::dxf::DrawingLanguage) -> Vec<String> {
        use crate::dxf::DrawingLanguage;
        let mut lines = Vec::new();
        let license = if self.has_valid_license() {
            self.design_license_no.trim().to_string()
        } else {
            match lang {
                DrawingLanguage::Chinese => "未登记".to_string(),
                DrawingLanguage::English => "N/A".to_string(),
                DrawingLanguage::Bilingual => "未登记/N/A".to_string(),
            }
        };
        match lang {
            DrawingLanguage::Chinese => {
                lines.push(format!("特种设备设计许可证 {license}"));
                lines.push(format!("存证校验 {}", self.audit_hash()));
            }
            DrawingLanguage::English => {
                lines.push(format!("SEI Design License {license}"));
                lines.push(format!("Audit Hash {}", self.audit_hash()));
            }
            DrawingLanguage::Bilingual => {
                lines.push(format!("设计许可证/License {license}"));
                lines.push(format!("存证校验/Audit {}", self.audit_hash()));
            }
        }

        let missing = self.missing_roles();
        if !missing.is_empty() {
            let (zh, en): (Vec<&str>, Vec<&str>) =
                missing.iter().map(|r| (r.label_zh(), r.label_en())).unzip();
            let joined_zh = zh.join("/");
            let joined_en = en.join("/");
            match lang {
                DrawingLanguage::Chinese => lines.push(format!(
                    "工程草图：缺 {joined_zh} 签署，已强制加盖防伪水印，严禁用于承压施工"
                )),
                DrawingLanguage::English => lines.push(format!(
                    "SKETCH: missing {joined_en} signature(s); anti-forgery watermark enforced"
                )),
                DrawingLanguage::Bilingual => lines.push(format!(
                    "草图/SKETCH：缺/Missing {joined_zh}/{joined_en}，水印已强制/Watermark enforced"
                )),
            }
        }
        lines
    }
}

/// SEC-28：图面法律状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum DrawingLegalStatus {
    /// 法定施工蓝图（许可有效 + 四级签署齐全）
    Blueprint,
    /// 工程草图（任意一项缺失，强制水印）
    Sketch,
}

/// SEC-28：在图面上绘制斜向防伪水印。
///
/// DXF R12（AC1009）不支持真正的透明度，故采用等效工程手段：
/// 1. 独立图层 `PV_WATERMARK`，出图时可对该层单独设置浅色笔宽（CTB）以逼近"半透明"观感；
/// 2. 45° 斜向大字重复排布，覆盖图幅主要区域，无法通过删除单个图元去除；
/// 3. 该函数**无任何开关参数**——是否绘制完全由 [`SeiComplianceGate::watermark_text`] 决定。
///
/// # 参数
///
/// * `frame_w` / `frame_h` —— 图面在实体坐标系中的宽与高（即 `pw * scale` / `ph * scale`）。
pub fn draw_sketch_watermark(
    sheet: &mut crate::dxf::sheet::DrawingSheet,
    gate: &SeiComplianceGate,
    frame_w: f64,
    frame_h: f64,
    text_h: f64,
) {
    let Some(text) = gate.watermark_text() else {
        return; // 蓝图：绝不加水印
    };
    let (w, h) = (frame_w.max(0.0), frame_h.max(0.0));
    if w <= 0.0 || h <= 0.0 || text_h <= 0.0 {
        return;
    }
    // 45° 斜向网格排布：行距约 1.6 倍字高，列距按文字长度估算
    let step_y = (text_h * 1.6).max(30.0);
    let step_x = (text_h * 14.0).max(220.0);
    let mut row = 0usize;
    let mut y = step_y * 0.5;
    while y < h + step_y {
        let x_off = if row.is_multiple_of(2) {
            0.0
        } else {
            step_x * 0.5
        };
        let mut x = x_off;
        while x < w + step_x {
            sheet.add_text(
                "PV_WATERMARK",
                x,
                y,
                text_h,
                45.0,
                crate::dxf::sheet::TextAlign::Left,
                text,
            );
            x += step_x;
        }
        y += step_y;
        row += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_entry(role: DesignSignRole, signer: &str) -> SignatureEntry {
        SignatureEntry {
            role,
            signer: signer.to_string(),
            cert_no: format!("A{}", signer.len()),
            signed_at: "2026-11-22T18:30:00+08:00".to_string(),
            content_hash: "a".repeat(64),
        }
    }

    fn fully_signed() -> SeiComplianceGate {
        SeiComplianceGate {
            design_license_no: "TS1710123-2026".to_string(),
            signatures: DesignSignRole::ALL
                .into_iter()
                .map(|r| signed_entry(r, "张伟"))
                .collect(),
        }
    }

    /// 安全属性：未签署时水印必须出现，且不存在任何关闭途径。
    #[test]
    fn watermark_is_forced_when_unsigned() {
        let gate = SeiComplianceGate::unsigned();
        assert_eq!(gate.legal_status(), DrawingLegalStatus::Sketch);
        assert_eq!(gate.watermark_text(), Some(SKETCH_WATERMARK_TEXT));
        assert_eq!(gate.missing_roles().len(), 4);
    }

    /// 安全属性：四级签署 + 许可证齐全时才免除水印。
    #[test]
    fn watermark_cleared_only_when_fully_signed() {
        let gate = fully_signed();
        assert!(gate.is_blueprint());
        assert_eq!(gate.watermark_text(), None);
        assert_eq!(gate.legal_status(), DrawingLegalStatus::Blueprint);

        // 抽掉任一角色即退回草图
        for role in DesignSignRole::ALL {
            let mut partial = gate.clone();
            partial.signatures.retain(|e| e.role != role);
            assert!(!partial.is_blueprint(), "缺少 {role:?} 签署时不得判为蓝图");
            assert_eq!(partial.watermark_text(), Some(SKETCH_WATERMARK_TEXT));
        }
        // 许可证缺失同样退回草图
        let mut no_license = gate.clone();
        no_license.design_license_no = String::new();
        assert!(!no_license.is_blueprint());
        assert_eq!(no_license.watermark_text(), Some(SKETCH_WATERMARK_TEXT));
    }

    /// 许可证编号过短不得视为有效（防止占位符蒙混）。
    #[test]
    fn short_license_no_is_rejected() {
        let mut gate = fully_signed();
        gate.design_license_no = "TS1710".to_string(); // 仅 6 位
        assert!(!gate.has_valid_license());
        assert!(!gate.is_blueprint());
    }

    /// 签署条目三要素不全不得计入（防止空签名蒙混）。
    #[test]
    fn incomplete_signature_entry_is_ignored() {
        let mut gate = fully_signed();
        // 把"审核"条的注册号清空
        for e in &mut gate.signatures {
            if e.role == DesignSignRole::Review {
                e.cert_no = "  ".to_string();
            }
        }
        assert_eq!(gate.missing_roles(), vec![DesignSignRole::Review]);
        assert!(!gate.is_blueprint());
    }

    /// 后签覆盖先签：同一角色多次签署应取最后一条。
    #[test]
    fn later_signature_supersedes_earlier_one() {
        let mut gate = fully_signed();
        gate.signatures
            .push(signed_entry(DesignSignRole::Design, "李娜"));
        let effective = gate.effective_signatures();
        let design = effective.iter().find(|e| e.role == DesignSignRole::Design);
        assert!(design.is_some(), "应有设计签署");
        let signer = design.map(|e| e.signer.as_str()).unwrap_or_default();
        assert_eq!(signer, "李娜", "应取最后一条设计签署");
    }

    /// 防篡改：任一字段被改动，审计哈希必须变化。
    #[test]
    fn audit_hash_is_tamper_evident() {
        let base = fully_signed();
        let h0 = base.audit_hash();
        assert_eq!(h0.len(), 64);

        let mut t1 = base.clone();
        t1.design_license_no = "TS1710999-2026".to_string();
        assert_ne!(h0, t1.audit_hash(), "许可证号改动应改变哈希");

        let mut t2 = base.clone();
        t2.signatures[0].signer = "王五".to_string();
        assert_ne!(h0, t2.audit_hash(), "签署人改动应改变哈希");

        let mut t3 = base.clone();
        t3.signatures[0].content_hash = "b".repeat(64);
        assert_ne!(h0, t3.audit_hash(), "内容哈希改动应改变审计哈希");

        // 规范化：字段顺序不同但语义相同，哈希应稳定
        let mut reordered = base.clone();
        reordered.signatures.reverse();
        assert_eq!(h0, reordered.audit_hash(), "签署顺序不应影响审计哈希");
    }

    /// 追溯栏文本必须包含许可证号、审计哈希，草图状态还须说明缺失项。
    #[test]
    fn traceability_lines_cover_license_hash_and_gaps() {
        let signed = fully_signed().traceability_lines(crate::dxf::DrawingLanguage::Chinese);
        assert!(signed.iter().any(|l| l.contains("TS1710123-2026")));
        assert!(signed.iter().any(|l| l.contains("存证校验")));
        assert!(!signed.iter().any(|l| l.contains("工程草图")));

        let sketch =
            SeiComplianceGate::unsigned().traceability_lines(crate::dxf::DrawingLanguage::Chinese);
        assert!(sketch.iter().any(|l| l.contains("未登记")));
        assert!(
            sketch
                .iter()
                .any(|l| l.contains("工程草图") && l.contains("防伪水印"))
        );
    }

    /// 双语与英文标签不应出现中文-only 串，避免图面乱码。
    #[test]
    fn traceability_lines_respect_language() {
        let en =
            SeiComplianceGate::unsigned().traceability_lines(crate::dxf::DrawingLanguage::English);
        assert!(en.iter().any(|l| l.contains("SEI Design License")));
        assert!(
            !en.iter()
                .any(|l| l.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
        );
    }
}
