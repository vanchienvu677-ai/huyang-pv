//! SEC-28 图面落地点：标题栏资质签署栏 + 防伪水印调度
//!
//! 本模块把 [`crate::sei_gate::SeiComplianceGate`] 的判定结果落到 DXF 图面上：
//! 1. 标题栏签字区填入实际签署人/注册号/日期（而非空白格）；
//! 2. 图面叠加许可证编号与 SHA-256 存证校验行；
//! 3. 草图状态下强制绘制斜向防伪水印。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::sei_gate::{DesignSignRole, SeiComplianceGate};

/// 将签署链填入标题栏签字区。
///
/// # 参数
///
/// * `x` / `y` —— 签字区左上角（实体坐标系）
/// * `w` / `h` —— 签字区宽高
/// * `text_h` —— 基准字高
/// * `lang` —— 图纸语言
///
/// 未签署的角色在格内留空，并在其下方以浅色标注 `(待签)`，
/// 与 [`crate::sei_gate::SKETCH_WATERMARK_TEXT`] 共同构成防伪提示。
#[allow(clippy::too_many_arguments)]
pub fn draw_signature_column(
    sheet: &mut DrawingSheet,
    gate: &SeiComplianceGate,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text_h: f64,
    lang: crate::dxf::DrawingLanguage,
) {
    use crate::dxf::DrawingLanguage;
    let rows = DesignSignRole::ALL.len();
    if rows == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let row_h = h / rows as f64;
    // 每行三栏：角色标签 | 签署人 | 注册号/日期
    let col_role = w * 0.22;
    let col_signer = w * 0.46;
    let col_cert = w - col_role - col_signer;

    for (idx, role) in DesignSignRole::ALL.into_iter().enumerate() {
        let ry = y + idx as f64 * row_h;
        let cy = ry + row_h * 0.30;
        // 角色标签
        let role_lbl = match lang {
            DrawingLanguage::Chinese => role.label_zh(),
            DrawingLanguage::English => role.label_en(),
            DrawingLanguage::Bilingual => role.label_zh(),
        };
        sheet.add_text(
            "PV_TEXT",
            x + col_role * 0.5,
            cy,
            text_h
                * if lang == DrawingLanguage::Bilingual {
                    0.64
                } else {
                    0.82
                },
            0.0,
            TextAlign::Center,
            role_lbl,
        );

        // 签署人 / 注册号 / 日期
        let entry = gate
            .signatures
            .iter()
            .rev()
            .find(|e| e.role == role && e.is_valid());
        let signer_txt = entry.map_or_else(
            || match lang {
                DrawingLanguage::Chinese => "（待签）".to_string(),
                DrawingLanguage::English => "(pending)".to_string(),
                DrawingLanguage::Bilingual => "（待签）".to_string(),
            },
            |e| e.signer.trim().to_string(),
        );
        sheet.add_text(
            "PV_TEXT",
            x + col_role + col_signer * 0.5,
            cy,
            text_h * 0.82,
            0.0,
            TextAlign::Center,
            &signer_txt,
        );

        let cert_txt = entry.map_or_else(String::new, |e| {
            // 只取日期部分，避免长字符串溢出窄栏
            let date = e.signed_at.trim();
            let short = date.split('T').next().unwrap_or(date);
            format!("{} {}", e.cert_no.trim(), short)
        });
        if !cert_txt.trim().is_empty() {
            sheet.add_text(
                "PV_TEXT",
                x + col_role + col_signer + col_cert * 0.5,
                cy,
                text_h * 0.62,
                0.0,
                TextAlign::Center,
                &cert_txt,
            );
        }

        // 行分隔线（首行上方由标题栏外框承担）
        if idx > 0 {
            sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        }
    }

    // 栏间竖线
    sheet.add_line("PV_TABLE", x + col_role, y, x + col_role, y + h);
    sheet.add_line(
        "PV_TABLE",
        x + col_role + col_signer,
        y,
        x + col_role + col_signer,
        y + h,
    );
}
