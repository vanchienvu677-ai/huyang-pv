//! 严格 1:1 GHPV V2.1 亮色浅蓝工业主题与跨平台中文字体注入

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::fs;
use std::sync::Arc;

/// 顶部菜单栏/状态栏浅灰底
pub const SURFACE_TOP: Color32 = Color32::from_rgb(245, 247, 250);
/// QAT 与视口快捷工具条浅白底
pub const SURFACE_QAT: Color32 = Color32::from_rgb(250, 252, 254);
/// Ribbon 主面板洁白底
pub const SURFACE_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
/// 9 大 Ribbon 页签条与三栏标题栏轻盈浅灰底（对齐 GHPV V2.1 实机清爽质感）
pub const SURFACE_SUBHEADER: Color32 = Color32::from_rgb(243, 246, 250);
/// 细工业边框色
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(221, 228, 238);
/// 次级柔和边框色
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(225, 232, 240);
/// 按钮悬停填充（淡天蓝）
pub const HOVER_FILL: Color32 = Color32::from_rgb(232, 243, 255);
/// 按钮悬停边框
pub const HOVER_BORDER: Color32 = Color32::from_rgb(144, 194, 244);
/// 选中/激活淡蓝底
pub const ACCENT_FILL: Color32 = Color32::from_rgb(214, 235, 255);
/// 高惠主品牌工业蓝
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(24, 128, 218);
/// 深蓝强调字色
pub const ACCENT_DARK: Color32 = Color32::from_rgb(14, 88, 162);
/// 高惠标志青蓝（图标主色）
pub const GH_TEAL: Color32 = Color32::from_rgb(22, 164, 186);
/// 车间完工翠绿（GHPV View 报工完成）
pub const WORKSHOP_GREEN: Color32 = Color32::from_rgb(32, 178, 86);
/// 主文字色
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(30, 41, 59);
/// 次文字色
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(71, 85, 105);
/// 弱提示色
pub const TEXT_MUTED: Color32 = Color32::from_rgb(122, 136, 154);
/// GHPV View 管口浅白半透明圆角标牌底色（premultiplied: 255×232/255 = 232）
pub const NOZZLE_PILL_FILL: Color32 = Color32::from_rgba_premultiplied(232, 232, 232, 232);
/// GHPV View 管口圆角标牌细描边色
pub const NOZZLE_PILL_BORDER: Color32 = Color32::from_rgb(168, 184, 202);

/// 应用 1:1 GHPV 亮色浅蓝主题并加载系统中文字体
pub fn apply_ghpv_light_theme(ctx: &Context) {
    install_cjk_fonts(ctx);

    let mut visuals = Visuals::light();
    visuals.panel_fill = SURFACE_WHITE;
    visuals.window_fill = SURFACE_WHITE;
    visuals.extreme_bg_color = Color32::from_rgb(250, 252, 255);
    visuals.faint_bg_color = Color32::from_rgb(244, 247, 251);
    visuals.window_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_BLUE);

    visuals.widgets.noninteractive.bg_fill = SURFACE_TOP;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_TOP;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    visuals.widgets.inactive.bg_fill = Color32::from_rgb(248, 250, 252);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(248, 250, 252);
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.9, BORDER_LIGHT);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = HOVER_FILL;
    visuals.widgets.hovered.weak_bg_fill = HOVER_FILL;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, HOVER_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ACCENT_DARK);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT_DARK);

    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.scroll.bar_width = 7.0;
    // 统一工业 CAD 中文排版字号阶梯（适配 macOS Retina / Windows 100%~150% DPI）
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(15.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Light, style);
}

/// 跨平台探测并注入系统中文字体与工程符号回退字体（macOS / Windows / Linux）
fn install_cjk_fonts(ctx: &Context) {
    let candidates = [
        // macOS 现代 UI 首选：苹方 / 冬青黑体 / 华文黑体
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/STHeiti Medium.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/System/Library/Fonts/Supplemental/Songti.ttc",
        // Windows 系统字体
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
        // Linux 常见 CJK 字体
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    ];
    // 系统符号与箭头回退字体（补全 ▸▾▴⚠✓✖✗↔⇄ 等在 CJK 字体中缺失的字形）
    let symbol_candidates = [
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/System/Library/Fonts/ZapfDingbats.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "C:\\Windows\\Fonts\\seguisym.ttf",
        "C:\\Windows\\Fonts\\segmdl2.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    let mut fonts = FontDefinitions::default();
    let mut loaded_any = false;

    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts.font_data.insert(
                "cjk_system".to_string(),
                Arc::new(FontData::from_owned(bytes)),
            );
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "cjk_system".to_string());
            }
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.push("cjk_system".to_string());
            }
            loaded_any = true;
            break;
        }
    }

    for (idx, path) in symbol_candidates.iter().enumerate() {
        if let Ok(bytes) = fs::read(path) {
            let key = format!("sys_sym_{idx}");
            fonts
                .font_data
                .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.push(key.clone());
            }
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.push(key);
            }
            loaded_any = true;
        }
    }

    if loaded_any {
        ctx.set_fonts(fonts);
    }
}
