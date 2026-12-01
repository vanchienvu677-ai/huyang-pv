//! 紧凑工业 CAD 亮色浅蓝主题与跨平台中文字体注入（支持 macOS TTC 字面索引解析与中粗字重）

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals,
};
use std::fs;
use std::path::{Path, PathBuf};

/// 语义字号：角标与次要说明（10.5px）
pub const FONT_CAPTION: f32 = 10.5;
/// 语义字号：标签、按钮与菜单项（11.0px）
pub const FONT_LABEL: f32 = 11.0;
/// 语义字号：正文与状态栏信息（11.5px）
pub const FONT_BODY: f32 = 11.5;
/// 语义字号：面板标题（12.0px）
pub const FONT_TITLE: f32 = 12.0;
/// 语义字号：等宽数值（11.0px，配合 Monospace 字族使用）
pub const FONT_NUMBER: f32 = 11.0;

/// 语义状态色：错误与严重告警（#c02222）
pub const ERROR: Color32 = Color32::from_rgb(192, 34, 34);
/// 语义状态色：警告与待处理（#ba6610）
pub const WARN: Color32 = Color32::from_rgb(186, 102, 16);
/// 语义状态色：合规与通过（#10843a）
pub const SUCCESS: Color32 = Color32::from_rgb(16, 132, 58);
/// 语义状态色：合规强调（#107a36）
pub const SUCCESS_STRONG: Color32 = Color32::from_rgb(16, 122, 54);

/// 顶部菜单栏/状态栏与弹窗底色（#f3f4f6）
pub const SURFACE_TOP: Color32 = Color32::from_rgb(243, 244, 246);
/// 快捷工具条浅白底
pub const SURFACE_QAT: Color32 = Color32::from_rgb(250, 252, 254);
/// 主面板与输入框洁白底
pub const SURFACE_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
/// 页签条与三栏标题栏轻盈浅灰蓝底（#eef1f5）
pub const SURFACE_SUBHEADER: Color32 = Color32::from_rgb(238, 241, 245);
/// 细工业边框色（#cbd5e1）
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(203, 213, 225);
/// 属性表/表格单元格细网格线色（#e5e7eb）
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(229, 231, 235);
/// 按钮与树行悬停填充（#f1f5f9）
pub const HOVER_FILL: Color32 = Color32::from_rgb(241, 245, 249);
/// 按钮悬停边框
pub const HOVER_BORDER: Color32 = Color32::from_rgb(147, 197, 253);
/// 选中/激活通栏浅蓝底（#cce4ff）
pub const ACCENT_FILL: Color32 = Color32::from_rgb(204, 228, 255);
/// 主品牌工业蓝（#2563eb）
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(37, 99, 235);
/// 深蓝强调字色（#1e3a8a）
pub const ACCENT_DARK: Color32 = Color32::from_rgb(30, 58, 138);
/// 标志青蓝（图标主色）
pub const GH_TEAL: Color32 = Color32::from_rgb(22, 164, 186);
/// 车间完工翠绿（制造报工完成）
pub const WORKSHOP_GREEN: Color32 = Color32::from_rgb(32, 178, 86);
/// 主文字色（#1f2937）
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(31, 41, 55);
/// 次文字色（#475569）
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(71, 85, 105);
/// 弱提示色（#64748b）
pub const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);
/// 管口浅白半透明圆角标牌底色（premultiplied: 255×232/255 = 232）
pub const NOZZLE_PILL_FILL: Color32 = Color32::from_rgba_premultiplied(232, 232, 232, 232);
/// 管口圆角标牌细描边色
pub const NOZZLE_PILL_BORDER: Color32 = Color32::from_rgb(168, 184, 202);

/// 中粗字族名称（用于标题栏、表头、高亮选中项）
const SEMIBOLD_FAMILY_NAME: &str = "pv_semibold";

/// 返回中粗字重字族（macOS 下对应 PingFang SC Medium/Semibold 或 Hiragino Sans GB W6）
#[must_use]
pub fn semibold_family() -> FontFamily {
    FontFamily::Name(SEMIBOLD_FAMILY_NAME.into())
}

/// 应用紧凑亮色浅蓝 CAD 主题并注入跨平台中文字体（含中粗字族）
pub fn apply_ghpv_light_theme(ctx: &Context) {
    install_cjk_fonts(ctx);

    let mut visuals = Visuals::light();
    visuals.panel_fill = SURFACE_WHITE;
    visuals.window_fill = SURFACE_TOP;
    visuals.extreme_bg_color = SURFACE_WHITE;
    visuals.faint_bg_color = Color32::from_rgb(248, 250, 252);
    visuals.window_stroke = Stroke::new(1.0, Color32::from_rgb(100, 116, 139));
    visuals.window_corner_radius = CornerRadius::same(3);
    visuals.selection.bg_fill = ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_BLUE);
    visuals.slider_trailing_fill = true;

    visuals.widgets.noninteractive.bg_fill = SURFACE_TOP;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_TOP;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    // 使用淡冷灰蓝作为 inactive 控件轨道底色，避免纯白面板上 Slider 滑槽与底色同色隐身
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(226, 232, 240);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(248, 250, 252);
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.9, BORDER_LIGHT);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(2);

    visuals.widgets.hovered.bg_fill = HOVER_FILL;
    visuals.widgets.hovered.weak_bg_fill = HOVER_FILL;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, HOVER_BORDER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ACCENT_DARK);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(2);

    visuals.widgets.active.bg_fill = ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT_DARK);
    visuals.widgets.active.corner_radius = CornerRadius::same(2);

    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Light)).clone();
    style.spacing.item_spacing = egui::vec2(5.0, 3.0);
    style.spacing.button_padding = egui::vec2(6.0, 2.0);
    style.spacing.interact_size.y = 21.0;
    style.spacing.window_margin = egui::Margin::same(8);
    style.spacing.indent = 14.0;
    style.spacing.scroll.bar_width = 7.0;

    // 统一紧凑 CAD 中文排版字号阶梯（对齐 Web CAD 10.5~12px 视觉密度）
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(10.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(12.0, semibold_family()),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(11.0, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Light, style);
}

/// 从 TrueType Collection (.ttc) 二进制字节中按 PostScript 名称精确查找子字面索引
#[must_use]
pub fn find_ttc_face_index(bytes: &[u8], target_ps_name: &str) -> Option<u32> {
    if bytes.get(..4) != Some(b"ttcf") || target_ps_name.is_empty() {
        return None;
    }
    let num_fonts = read_be_u32(bytes, 8)?;
    if num_fonts == 0 || num_fonts > 128 {
        return None;
    }

    let mut fallback: Option<u32> = None;
    for face_idx in 0..num_fonts {
        let offset_pos = 12usize.checked_add((face_idx as usize).checked_mul(4)?)?;
        let face_off = read_be_u32(bytes, offset_pos)? as usize;
        let num_tables = read_be_u16(bytes, face_off.checked_add(4)?)? as usize;
        if num_tables == 0 || num_tables > 64 {
            continue;
        }

        let Some((name_off, _name_len)) = find_sfnt_table(bytes, face_off, num_tables, b"name")
        else {
            continue;
        };

        let Some(rec_count) = read_be_u16(bytes, name_off.checked_add(2)?) else {
            continue;
        };
        let Some(str_base) = read_be_u16(bytes, name_off.checked_add(4)?) else {
            continue;
        };
        let str_area = name_off.checked_add(str_base as usize)?;
        let max_records = (rec_count as usize).min(1024);

        for r in 0..max_records {
            let rec_off = name_off.checked_add(6)?.checked_add(r.checked_mul(12)?)?;
            let Some(pid) = read_be_u16(bytes, rec_off) else {
                break;
            };
            let Some(lid) = read_be_u16(bytes, rec_off + 4) else {
                break;
            };
            let Some(nid) = read_be_u16(bytes, rec_off + 6) else {
                break;
            };
            let Some(len) = read_be_u16(bytes, rec_off + 8) else {
                break;
            };
            let Some(soff) = read_be_u16(bytes, rec_off + 10) else {
                break;
            };

            // nameID=6 为 PostScript 唯一字面名称（如 PingFangSC-Regular / HiraginoSansGB-W6）
            if nid != 6 || (pid != 0 && pid != 3) || len == 0 || len % 2 != 0 {
                continue;
            }
            let Some(raw) = str_area
                .checked_add(soff as usize)
                .and_then(|start| start.checked_add(len as usize).map(|end| (start, end)))
                .and_then(|(start, end)| bytes.get(start..end))
            else {
                continue;
            };
            if utf16be_equals_ascii(raw, target_ps_name) {
                if pid == 3 && lid == 0x0409 {
                    return Some(face_idx);
                }
                if fallback.is_none() {
                    fallback = Some(face_idx);
                }
            }
        }
    }
    fallback
}

fn find_sfnt_table(
    bytes: &[u8],
    face_off: usize,
    num_tables: usize,
    target_tag: &[u8; 4],
) -> Option<(usize, usize)> {
    let dir_start = face_off.checked_add(12)?;
    for t in 0..num_tables {
        let entry = dir_start.checked_add(t.checked_mul(16)?)?;
        let tag = bytes.get(entry..entry.checked_add(4)?)?;
        if tag == target_tag {
            let t_off = read_be_u32(bytes, entry + 8)? as usize;
            let t_len = read_be_u32(bytes, entry + 12)? as usize;
            return Some((t_off, t_len));
        }
    }
    None
}

fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn utf16be_equals_ascii(raw: &[u8], target: &str) -> bool {
    let t_bytes = target.as_bytes();
    if raw.len() != t_bytes.len().saturating_mul(2) {
        return false;
    }
    raw.as_chunks::<2>()
        .0
        .iter()
        .zip(t_bytes.iter())
        .all(|(pair, &b)| pair[0] == 0 && pair[1] == b)
}

/// 探测 macOS `PingFang.ttc` 路径（兼容 `/System/Library/Fonts` 与新版 `AssetsV2` 资产目录）
fn discover_pingfang_ttc_path() -> Option<PathBuf> {
    let legacy = Path::new("/System/Library/Fonts/PingFang.ttc");
    if legacy.is_file() {
        return Some(legacy.to_path_buf());
    }
    let assets_root = Path::new("/System/Library/AssetsV2");
    let entries = fs::read_dir(assets_root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .starts_with("com_apple_MobileAsset_Font")
        {
            continue;
        }
        let Ok(sub_entries) = fs::read_dir(entry.path()) else {
            continue;
        };
        for sub in sub_entries.flatten() {
            let candidate = sub.path().join("AssetData/PingFang.ttc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// 跨平台探测并注入系统中文字体（优先 macOS PingFang SC Regular/Medium、Noto Sans SC、Hiragino Sans GB、微软雅黑）
fn install_cjk_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let base_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut installed_regular = false;
    let mut installed_semibold = false;

    // 1. 首选 macOS 苹方 TTC（共享单份 Blob 并按 index 精确切换 PingFangSC-Regular / Medium）
    if let Some(pf_path) = discover_pingfang_ttc_path()
        && let Ok(bytes) = fs::read(pf_path)
    {
        let reg_idx = find_ttc_face_index(&bytes, "PingFangSC-Regular").unwrap_or(0);
        let semi_idx = find_ttc_face_index(&bytes, "PingFangSC-Medium")
            .or_else(|| find_ttc_face_index(&bytes, "PingFangSC-Semibold"))
            .unwrap_or(reg_idx);

        let reg_data = FontData::from_blob(FontData::from_owned(bytes).font, reg_idx);
        let shared_blob = reg_data.font.clone();
        fonts
            .font_data
            .insert("cjk_system".to_string(), reg_data.into());
        installed_regular = true;

        if semi_idx != reg_idx {
            let semi_data = FontData::from_blob(shared_blob, semi_idx);
            fonts
                .font_data
                .insert("cjk_semibold".to_string(), semi_data.into());
            installed_semibold = true;
        }
    }

    // 2. 若未命中 PingFang.ttc，按优先表加载轻量用户字体 / 其他系统 CJK 字体
    if !installed_regular {
        let mut candidates: Vec<(PathBuf, Option<&'static str>)> = Vec::new();
        if let Some(home) = user_home_dir() {
            candidates.push((home.join("Library/Fonts/notosanssc-regular.ttf"), None));
        }
        candidates.extend([
            (
                PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
                Some("HiraginoSansGB-W3"),
            ),
            (
                PathBuf::from("/System/Library/Fonts/STHeiti Medium.ttc"),
                None,
            ),
            (
                PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"),
                None,
            ),
            (PathBuf::from("C:\\Windows\\Fonts\\msyh.ttc"), None),
            (PathBuf::from("C:\\Windows\\Fonts\\simhei.ttf"), None),
            (PathBuf::from("C:\\Windows\\Fonts\\simsun.ttc"), None),
            (
                PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
                None,
            ),
            (
                PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"),
                None,
            ),
        ]);

        for (path, ps_hint) in candidates {
            if let Ok(bytes) = fs::read(&path) {
                let face_idx = ps_hint
                    .and_then(|ps| find_ttc_face_index(&bytes, ps))
                    .unwrap_or(0);
                let data = FontData::from_blob(FontData::from_owned(bytes).font, face_idx);
                fonts
                    .font_data
                    .insert("cjk_system".to_string(), data.into());
                installed_regular = true;
                break;
            }
        }
    }

    // 3. 若常规未配到独立中粗（例如回退分支），尝试探测独立 Medium/Bold 字体或 Hiragino W6
    if !installed_semibold {
        let mut bold_candidates: Vec<(PathBuf, Option<&'static str>)> = Vec::new();
        if let Some(home) = user_home_dir() {
            bold_candidates.push((home.join("Library/Fonts/notosanssc-medium.ttf"), None));
            bold_candidates.push((home.join("Library/Fonts/notosanssc-bold.ttf"), None));
        }
        bold_candidates.push((
            PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            Some("HiraginoSansGB-W6"),
        ));
        bold_candidates.push((PathBuf::from("C:\\Windows\\Fonts\\msyhbd.ttc"), None));

        for (path, ps_hint) in bold_candidates {
            if let Ok(bytes) = fs::read(&path) {
                let face_idx = ps_hint
                    .and_then(|ps| find_ttc_face_index(&bytes, ps))
                    .unwrap_or(0);
                let data = FontData::from_blob(FontData::from_owned(bytes).font, face_idx);
                fonts
                    .font_data
                    .insert("cjk_semibold".to_string(), data.into());
                installed_semibold = true;
                break;
            }
        }
    }

    if installed_regular {
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "cjk_system".to_string());
        }
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.push("cjk_system".to_string());
        }
    }

    let mut semibold_list = Vec::new();
    if installed_semibold {
        semibold_list.push("cjk_semibold".to_string());
    }
    if installed_regular {
        semibold_list.push("cjk_system".to_string());
    }
    semibold_list.extend(base_prop);
    fonts.families.insert(semibold_family(), semibold_list);

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_ttc_face_index_rejects_invalid_bytes() {
        assert_eq!(find_ttc_face_index(b"", "PingFangSC-Regular"), None);
        assert_eq!(
            find_ttc_face_index(b"not_ttc_header", "PingFangSC-Regular"),
            None
        );
        assert_eq!(
            find_ttc_face_index(b"ttcf\x00\x02\x00\x00\x00\x00\x00\x01", ""),
            None
        );
    }

    #[test]
    fn discovers_and_resolves_system_cjk_ttc_when_present() -> Result<(), String> {
        if let Some(pf_path) = discover_pingfang_ttc_path() {
            let bytes = fs::read(&pf_path)
                .map_err(|e| format!("读取 PingFang.ttc 失败 ({}): {e}", pf_path.display()))?;
            let reg = find_ttc_face_index(&bytes, "PingFangSC-Regular")
                .ok_or_else(|| "PingFang.ttc 中应包含 PingFangSC-Regular 字面".to_string())?;
            let med = find_ttc_face_index(&bytes, "PingFangSC-Medium")
                .ok_or_else(|| "PingFang.ttc 中应包含 PingFangSC-Medium 字面".to_string())?;
            assert_ne!(reg, med);
        }

        let hiragino = Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc");
        if hiragino.is_file() {
            let bytes =
                fs::read(hiragino).map_err(|e| format!("读取 Hiragino Sans GB.ttc 失败: {e}"))?;
            let w3 = find_ttc_face_index(&bytes, "HiraginoSansGB-W3")
                .ok_or_else(|| "Hiragino Sans GB.ttc 中应包含 W3".to_string())?;
            let w6 = find_ttc_face_index(&bytes, "HiraginoSansGB-W6")
                .ok_or_else(|| "Hiragino Sans GB.ttc 中应包含 W6".to_string())?;
            assert_ne!(w3, w6);
        }
        Ok(())
    }
}
