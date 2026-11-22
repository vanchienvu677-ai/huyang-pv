//! 1:1 高惠 PV (GHPV V2.1 + GHPV View) 纯矢量工业 CAD 图标引擎
//!
//! 视觉体系严格对齐高惠官方界面三大分区配色与几何语言（Retina 屏无损锐利，零字体符号依赖）：
//! 1. **快速访问栏 (QAT)**：克制的工业石板灰细线风格（`#526072`）+ 极淡灰蓝填充
//! 2. **Ribbon 主/附属构件**：高惠标志性青蓝 3D 立体着色（主色 `#1092A8` / 高光 `#72DCEB` / 暗部 `#0B6175` / 轮廓 `#0D4A5E`）
//! 3. **视口快捷工具条**：统一钢蓝线框 + 冰蓝淡彩风格（`#3A6EA5` / `#D6E8FA` / `#4A5C70`）

use crate::theme;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2};
use std::f32::consts::{PI, TAU};

/// 全软件矢量图标枚举（覆盖 QAT、9 大 Ribbon 与视口工具条）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadIcon {
    // 文件与通用 (QAT 石板灰细线系)
    NewDoc,
    OpenDoc,
    SaveDoc,
    SaveAs,
    Undo,
    Redo,
    Delete,
    Refresh,
    OrientationFlip,
    CommandSearch,
    Checkpoint,
    FormatBrush,
    Settings,
    PanelLeft,
    PanelRight,
    HomeView,
    // 主构件 (GHPV 青蓝 3D 立体着色系)
    TechTable,
    Cylinder,
    EllipticalHead,
    SphereHead,
    Cone,
    EquipmentFlange,
    Gasket,
    Tubesheet,
    Skirt,
    Lining,
    // 附属件 (GHPV 青蓝 3D 立体着色系)
    Nozzle,
    Manhole,
    Saddle,
    SupportLug,
    StiffeningRing,
    TubeBundle,
    LadderPlatform,
    Silo,
    StorageTank,
    SpherePetal,
    SphereColumn,
    PreWeld,
    CalcTool,
    // 视口与检验 (GHPV 钢蓝/冰蓝统一工具条系)
    ZoomFit,
    ViewCube,
    ViewFront,
    ViewBack,
    ViewLeft,
    ViewRight,
    ViewTop,
    ViewBottom,
    ViewIso,
    Shaded,
    Wireframe,
    HiddenLine,
    Xray,
    Clip,
    Explode,
    Measure,
    OriginAxis,
    NozzleText,
    CenterMass,
    ClashCheck,
    EyeAll,
    EyeHide,
    AutoColor,
    // 输出与业务 (工程蓝图 + 克制语义点缀)
    ExportStep,
    ExportDxf,
    BomExcel,
    QuotePrice,
    WorkshopMode,
    CappCard,
    FeaMesh,
    ServerSync,
}

/// 高惠色板结构体（支持 dimmed 禁用态统一降饱和）
struct GhPalette {
    /// GHPV 青蓝主面
    teal: Color32,
    /// GHPV 青蓝亮部高光
    teal_hi: Color32,
    /// GHPV 青蓝暗部阴影
    teal_lo: Color32,
    /// GHPV 青蓝深色轮廓线
    teal_ink: Color32,
    /// 视口钢蓝主色
    steel: Color32,
    /// 视口冰蓝淡填充
    ice: Color32,
    /// QAT 石板灰线色
    slate: Color32,
    /// 柔和底白
    paper: Color32,
    /// 点缀语义色（暖橙 / 完工绿 / 警示红）
    amber: Color32,
    green: Color32,
    crimson: Color32,
}

impl GhPalette {
    fn new(dimmed: bool) -> Self {
        if dimmed {
            Self {
                teal: Color32::from_rgb(162, 188, 196),
                teal_hi: Color32::from_rgb(200, 218, 224),
                teal_lo: Color32::from_rgb(138, 162, 172),
                teal_ink: Color32::from_rgb(122, 138, 150),
                steel: Color32::from_rgb(150, 168, 188),
                ice: Color32::from_rgb(228, 236, 244),
                slate: Color32::from_rgb(154, 164, 176),
                paper: Color32::from_rgb(248, 250, 252),
                amber: Color32::from_rgb(198, 182, 162),
                green: Color32::from_rgb(160, 192, 172),
                crimson: Color32::from_rgb(196, 152, 152),
            }
        } else {
            Self {
                teal: Color32::from_rgb(16, 146, 168),
                teal_hi: Color32::from_rgb(114, 220, 235),
                teal_lo: Color32::from_rgb(11, 97, 117),
                teal_ink: Color32::from_rgb(13, 74, 94),
                steel: Color32::from_rgb(58, 110, 165),
                ice: Color32::from_rgb(214, 232, 250),
                slate: Color32::from_rgb(82, 96, 114),
                paper: Color32::from_rgb(252, 254, 255),
                amber: Color32::from_rgb(224, 132, 36),
                green: theme::WORKSHOP_GREEN,
                crimson: Color32::from_rgb(206, 56, 54),
            }
        }
    }
}

/// 生成椭圆采样点（用于 3D 圆柱顶底面、封头穹顶与法兰透视圆）
fn ellipse_points(center: Pos2, rx: f32, ry: f32, segs: usize) -> Vec<Pos2> {
    (0..segs)
        .map(|i| {
            let a = (i as f32 / segs as f32) * TAU;
            pos2(center.x + rx * a.cos(), center.y + ry * a.sin())
        })
        .collect()
}

/// 生成椭圆弧采样点（角度单位：弧度）
fn arc_points(center: Pos2, rx: f32, ry: f32, a0: f32, a1: f32, segs: usize) -> Vec<Pos2> {
    (0..=segs)
        .map(|i| {
            let t = i as f32 / segs.max(1) as f32;
            let a = a0 + (a1 - a0) * t;
            pos2(center.x + rx * a.cos(), center.y + ry * a.sin())
        })
        .collect()
}

/// 绘制实心+描边椭圆
fn paint_ellipse(painter: &Painter, center: Pos2, rx: f32, ry: f32, fill: Color32, stroke: Stroke) {
    let pts = ellipse_points(center, rx, ry, 20);
    painter.add(Shape::convex_polygon(pts, fill, stroke));
}

/// 用 `egui::Painter` 绘制 1:1 高惠 PV 风格矢量工业图标
pub fn paint_icon(painter: &Painter, rect: Rect, icon: CadIcon, dimmed: bool) {
    let p = GhPalette::new(dimmed);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let u = w.min(h);
    let ink = Stroke::new((u * 0.048).clamp(1.0, 1.45), p.teal_ink);
    let qat_stroke = Stroke::new((u * 0.068).clamp(1.15, 1.55), p.slate);
    let vp_stroke = Stroke::new((u * 0.062).clamp(1.1, 1.45), p.steel);

    match icon {
        // =====================================================================
        // 一、主构件与附属件：高惠标志性 3D 青蓝立体着色机械图标
        // =====================================================================
        CadIcon::Cylinder => {
            // 3D 立式圆筒（上下椭圆端面 + 高光竖带）
            let rx = u * 0.28;
            let ry = u * 0.11;
            let top_y = c.y - u * 0.27;
            let bot_y = c.y + u * 0.27;
            // 筒身轮廓（底半椭圆 + 左右母线）
            let mut body = arc_points(pos2(c.x, bot_y), rx, ry, 0.0, PI, 12);
            body.push(pos2(c.x - rx, top_y));
            body.push(pos2(c.x + rx, top_y));
            painter.add(Shape::convex_polygon(body, p.teal, ink));
            // 左侧柱面高光条
            let hi = Rect::from_min_max(
                pos2(c.x - rx * 0.65, top_y + ry * 0.5),
                pos2(c.x - rx * 0.15, bot_y + ry * 0.35),
            );
            painter.rect_filled(hi, CornerRadius::same(1), Color32::from_rgba_unmultiplied(180, 240, 248, 120));
            // 顶部内孔端面椭圆
            paint_ellipse(painter, pos2(c.x, top_y), rx, ry, p.teal_hi, ink);
            paint_ellipse(painter, pos2(c.x, top_y), rx * 0.68, ry * 0.62, p.teal_lo, Stroke::new(0.8, p.teal_ink));
        }
        CadIcon::EllipticalHead => {
            // 2:1 标准椭圆封头（真实椭圆穹顶 + 直边 + 底部透视开口）
            let rx = u * 0.40;
            let dome_ry = u * 0.26;
            let base_y = c.y + u * 0.14;
            let mut dome = arc_points(pos2(c.x, base_y - u * 0.06), rx, dome_ry, PI, TAU, 16);
            dome.push(pos2(c.x + rx, base_y));
            dome.push(pos2(c.x - rx, base_y));
            painter.add(Shape::convex_polygon(dome, p.teal, ink));
            // 穹顶高光弧
            let hi_arc = arc_points(pos2(c.x - rx * 0.12, base_y - u * 0.06), rx * 0.62, dome_ry * 0.66, PI * 1.15, PI * 1.62, 10);
            painter.add(Shape::line(hi_arc, Stroke::new(1.8, p.teal_hi)));
            // 底部端口透视椭圆
            paint_ellipse(painter, pos2(c.x, base_y), rx, u * 0.10, p.teal_lo, ink);
        }
        CadIcon::SphereHead | CadIcon::SpherePetal => {
            // 1:1 复刻高惠 V2.1 截图「球壳板」青蓝经纬瓜瓣球体
            let r = u * 0.40;
            painter.circle_filled(c, r, p.teal);
            painter.circle_filled(pos2(c.x - r * 0.28, c.y - r * 0.28), r * 0.42, p.teal_hi);
            painter.circle_stroke(c, r, ink);
            // 经纬分瓣白线（赤道 + 两条经线椭圆 + 上下温带线）
            let seam = Stroke::new(0.95, Color32::from_rgba_unmultiplied(245, 252, 255, 220));
            painter.add(Shape::line(arc_points(c, r, r * 0.28, 0.0, PI, 14), seam));
            painter.add(Shape::line(arc_points(pos2(c.x, c.y - r * 0.48), r * 0.86, r * 0.20, 0.0, PI, 12), seam));
            painter.add(Shape::line(arc_points(pos2(c.x, c.y + r * 0.48), r * 0.86, r * 0.20, 0.0, PI, 12), seam));
            painter.add(Shape::line(arc_points(c, r * 0.42, r, -PI * 0.5, PI * 0.5, 14), seam));
            painter.add(Shape::line(arc_points(c, r * 0.42, r, PI * 0.5, PI * 1.5, 14), seam));
        }
        CadIcon::Cone => {
            // 3D 变径锥壳（上小下大双椭圆端面）
            let r1 = u * 0.19;
            let r2 = u * 0.38;
            let y1 = c.y - u * 0.28;
            let y2 = c.y + u * 0.26;
            let mut body = arc_points(pos2(c.x, y2), r2, u * 0.10, 0.0, PI, 12);
            body.push(pos2(c.x - r1, y1));
            body.push(pos2(c.x + r1, y1));
            painter.add(Shape::convex_polygon(body, p.teal, ink));
            paint_ellipse(painter, pos2(c.x, y1), r1, u * 0.07, p.teal_hi, ink);
            paint_ellipse(painter, pos2(c.x, y1), r1 * 0.65, u * 0.045, p.teal_lo, Stroke::new(0.8, p.teal_ink));
        }
        CadIcon::EquipmentFlange | CadIcon::Gasket => {
            // 3D 透视设备法兰盘（含厚度边与 8 螺栓孔）/ 垫片
            let rx = u * 0.40;
            let ry = u * 0.28;
            let thk = u * 0.10;
            let fill = if icon == CadIcon::Gasket { p.amber } else { p.teal };
            let hi = if icon == CadIcon::Gasket { Color32::from_rgb(248, 198, 126) } else { p.teal_hi };
            paint_ellipse(painter, pos2(c.x, c.y + thk * 0.5), rx, ry, p.teal_lo, ink);
            paint_ellipse(painter, pos2(c.x, c.y - thk * 0.5), rx, ry, fill, ink);
            paint_ellipse(painter, pos2(c.x, c.y - thk * 0.5), rx * 0.52, ry * 0.52, p.paper, ink);
            if icon == CadIcon::EquipmentFlange {
                for i in 0..8 {
                    let a = (i as f32 / 8.0) * TAU;
                    let pt = pos2(c.x + rx * 0.76 * a.cos(), (c.y - thk * 0.5) + ry * 0.76 * a.sin());
                    painter.circle_filled(pt, (u * 0.045).max(1.2), hi);
                }
            }
        }
        CadIcon::Tubesheet | CadIcon::TubeBundle => {
            // 3D 管板 / 换热管束（三角形排布管孔阵列）
            let r = u * 0.39;
            let fill = if icon == CadIcon::TubeBundle { p.amber } else { p.teal };
            painter.circle_filled(pos2(c.x + u * 0.04, c.y + u * 0.04), r, p.teal_lo);
            painter.circle_filled(c, r, fill);
            painter.circle_stroke(c, r, ink);
            let step = r * 0.42;
            for row in -1_i32..=1 {
                for col in -1_i32..=1 {
                    let dx = col as f32 * step + if row % 2 != 0 { step * 0.35 } else { 0.0 };
                    let dy = row as f32 * step * 0.86;
                    if dx * dx + dy * dy <= (r * 0.70).powi(2) {
                        painter.circle_filled(pos2(c.x + dx, c.y + dy), (u * 0.055).max(1.3), p.paper);
                    }
                }
            }
        }
        CadIcon::Skirt | CadIcon::Silo => {
            // 锥形支承裙座 / 工业料仓
            let top_rx = u * 0.24;
            let bot_rx = u * 0.34;
            let y_top = c.y - u * 0.34;
            let y_mid = c.y - u * 0.02;
            let y_bot = c.y + u * 0.32;
            // 上部筒体
            let top_body = Rect::from_min_max(pos2(c.x - top_rx, y_top), pos2(c.x + top_rx, y_mid));
            painter.rect_filled(top_body, CornerRadius::same(1), p.steel);
            painter.rect_stroke(top_body, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            // 下部锥裙/锥斗
            let cone = if icon == CadIcon::Silo {
                vec![
                    pos2(c.x - top_rx, y_mid),
                    pos2(c.x + top_rx, y_mid),
                    pos2(c.x + u * 0.09, y_bot),
                    pos2(c.x - u * 0.09, y_bot),
                ]
            } else {
                vec![
                    pos2(c.x - top_rx, y_mid),
                    pos2(c.x + top_rx, y_mid),
                    pos2(c.x + bot_rx, y_bot),
                    pos2(c.x - bot_rx, y_bot),
                ]
            };
            painter.add(Shape::convex_polygon(cone, p.teal, ink));
            paint_ellipse(painter, pos2(c.x, y_top), top_rx, u * 0.07, p.teal_hi, ink);
        }
        CadIcon::Lining => {
            // 湖阳特种防腐内衬双层剖面（外碳钢青蓝 + 内衬层金黄）
            let outer = rect.shrink(u * 0.13);
            painter.rect_filled(outer, CornerRadius::same(4), p.teal);
            painter.rect_stroke(outer, CornerRadius::same(4), ink, egui::StrokeKind::Inside);
            let inner = outer.shrink(u * 0.13);
            painter.rect_filled(inner, CornerRadius::same(2), Color32::from_rgb(245, 206, 66));
            painter.rect_stroke(inner, CornerRadius::same(2), ink, egui::StrokeKind::Inside);
            let cavity = inner.shrink(u * 0.11);
            painter.rect_filled(cavity, CornerRadius::same(1), p.paper);
        }
        CadIcon::Nozzle | CadIcon::Manhole => {
            // 3D 带颈法兰接管 / 人孔（圆筒颈 + 椭圆法兰盖 + 补强底弧）
            let flg_rx = u * 0.34;
            let flg_ry = u * 0.11;
            let neck_rx = u * 0.16;
            let y_top = c.y - u * 0.24;
            let y_bot = c.y + u * 0.28;
            // 接管颈部
            let neck = Rect::from_min_max(pos2(c.x - neck_rx, y_top + flg_ry), pos2(c.x + neck_rx, y_bot));
            painter.rect_filled(neck, CornerRadius::same(1), p.teal);
            painter.rect_stroke(neck, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            // 底部壳体相贯弧
            painter.add(Shape::line(
                arc_points(pos2(c.x, y_bot + u * 0.06), u * 0.34, u * 0.12, PI * 1.15, PI * 1.85, 10),
                Stroke::new(1.5, p.teal_ink),
            ));
            // 顶部法兰盘
            let flg_col = if icon == CadIcon::Manhole { p.amber } else { p.steel };
            paint_ellipse(painter, pos2(c.x, y_top + u * 0.06), flg_rx, flg_ry, p.teal_lo, ink);
            paint_ellipse(painter, pos2(c.x, y_top), flg_rx, flg_ry, flg_col, ink);
            paint_ellipse(painter, pos2(c.x, y_top), neck_rx * 0.78, flg_ry * 0.55, p.paper, Stroke::new(0.8, p.teal_ink));
        }
        CadIcon::Saddle => {
            // 卧式双筋板鞍座（底板 + 腹板 + 120° 弧形包角）
            let base = Rect::from_min_max(
                pos2(c.x - u * 0.40, c.y + u * 0.24),
                pos2(c.x + u * 0.40, c.y + u * 0.36),
            );
            painter.rect_filled(base, CornerRadius::same(1), p.teal_lo);
            painter.rect_stroke(base, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            let web = Rect::from_min_max(
                pos2(c.x - u * 0.32, c.y - u * 0.06),
                pos2(c.x + u * 0.32, c.y + u * 0.24),
            );
            painter.rect_filled(web, CornerRadius::same(1), p.teal);
            painter.rect_stroke(web, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            // 顶部 120° 筒体切口弧
            painter.circle_filled(pos2(c.x, c.y - u * 0.18), u * 0.26, p.paper);
            painter.add(Shape::line(
                arc_points(pos2(c.x, c.y - u * 0.18), u * 0.26, u * 0.26, PI * 0.18, PI * 0.82, 12),
                Stroke::new(1.5, p.teal_ink),
            ));
        }
        CadIcon::SupportLug | CadIcon::PreWeld => {
            // 1:1 复刻高惠 V2.1 截图「预焊件」深青 T 形悬臂支架
            let top_cap = Rect::from_center_size(pos2(c.x, c.y - u * 0.24), Vec2::new(u * 0.62, u * 0.16));
            let stem = Rect::from_center_size(pos2(c.x, c.y + u * 0.04), Vec2::new(u * 0.24, u * 0.44));
            let foot = Rect::from_center_size(pos2(c.x, c.y + u * 0.28), Vec2::new(u * 0.56, u * 0.14));
            painter.rect_filled(stem, CornerRadius::same(1), p.teal);
            painter.rect_stroke(stem, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            painter.rect_filled(top_cap, CornerRadius::same(1), p.teal_lo);
            painter.rect_stroke(top_cap, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            painter.rect_filled(foot, CornerRadius::same(1), p.teal_lo);
            painter.rect_stroke(foot, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
        }
        CadIcon::StiffeningRing => {
            // 3D 透视外加强圈
            paint_ellipse(painter, c, u * 0.38, u * 0.24, Color32::TRANSPARENT, Stroke::new(u * 0.13, p.amber));
            paint_ellipse(painter, c, u * 0.41, u * 0.27, Color32::TRANSPARENT, Stroke::new(0.9, p.teal_ink));
        }
        CadIcon::LadderPlatform => {
            // 1:1 复刻高惠 V2.1 截图「梯子平台」弧形盘梯走道
            let arc_outer = arc_points(pos2(c.x - u * 0.10, c.y), u * 0.34, u * 0.36, -PI * 0.42, PI * 0.46, 14);
            let arc_inner = arc_points(pos2(c.x - u * 0.10, c.y), u * 0.20, u * 0.24, -PI * 0.42, PI * 0.46, 14);
            painter.add(Shape::line(arc_outer.clone(), Stroke::new(2.0, p.teal_lo)));
            painter.add(Shape::line(arc_inner.clone(), Stroke::new(1.6, p.teal)));
            for i in (1..arc_outer.len()).step_by(3) {
                painter.line_segment([arc_inner[i], arc_outer[i]], Stroke::new(1.2, p.teal_ink));
            }
        }
        CadIcon::StorageTank => {
            // 立式拱顶常压储罐
            let rx = u * 0.36;
            let y_eave = c.y - u * 0.12;
            let y_bot = c.y + u * 0.30;
            let body = Rect::from_min_max(pos2(c.x - rx, y_eave), pos2(c.x + rx, y_bot));
            painter.rect_filled(body, CornerRadius::same(1), p.teal);
            painter.rect_stroke(body, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            let roof = vec![
                pos2(c.x - rx - u * 0.04, y_eave),
                pos2(c.x, c.y - u * 0.36),
                pos2(c.x + rx + u * 0.04, y_eave),
            ];
            painter.add(Shape::convex_polygon(roof, p.teal_hi, ink));
        }
        CadIcon::SphereColumn => {
            // 1:1 复刻高惠 V2.1 截图「支柱」多根竖向赤道支柱 + 底座
            for fx in [-0.24_f32, 0.0, 0.24] {
                let x = c.x + u * fx;
                painter.line_segment(
                    [pos2(x, c.y - u * 0.30), pos2(x, c.y + u * 0.32)],
                    Stroke::new(2.0, p.teal),
                );
                painter.line_segment(
                    [pos2(x - u * 0.06, c.y + u * 0.32), pos2(x + u * 0.06, c.y + u * 0.32)],
                    Stroke::new(1.6, p.teal_ink),
                );
            }
            painter.add(Shape::line(
                arc_points(pos2(c.x, c.y - u * 0.10), u * 0.34, u * 0.12, PI * 1.1, PI * 1.9, 10),
                Stroke::new(1.2, p.teal_lo),
            ));
        }
        CadIcon::CalcTool | CadIcon::TechTable | CadIcon::CappCard => {
            // 1:1 复刻高惠 V2.1 截图「球罐计算」工程蓝图卡片
            let card = rect.shrink(u * 0.13);
            painter.rect_filled(card, CornerRadius::same(2), p.paper);
            painter.rect_stroke(card, CornerRadius::same(2), Stroke::new(1.2, p.steel), egui::StrokeKind::Inside);
            let hdr = Rect::from_min_max(card.min, pos2(card.right(), card.top() + card.height() * 0.24));
            painter.rect_filled(hdr, CornerRadius::same(1), p.steel);
            for i in 1..=3 {
                let y = hdr.bottom() + (card.height() - hdr.height()) * (i as f32 / 4.0);
                painter.line_segment([pos2(card.left() + 3.0, y), pos2(card.right() - 3.0, y)], Stroke::new(1.0, p.teal));
            }
        }

        // =====================================================================
        // 二、视口快捷工具条：高惠统一钢蓝线框 + 冰蓝淡彩系
        // =====================================================================
        CadIcon::ZoomFit => {
            let r = rect.shrink(u * 0.14);
            let k = u * 0.22;
            painter.line_segment([r.left_top(), pos2(r.left() + k, r.top())], vp_stroke);
            painter.line_segment([r.left_top(), pos2(r.left(), r.top() + k)], vp_stroke);
            painter.line_segment([r.right_top(), pos2(r.right() - k, r.top())], vp_stroke);
            painter.line_segment([r.right_top(), pos2(r.right(), r.top() + k)], vp_stroke);
            painter.line_segment([r.left_bottom(), pos2(r.left() + k, r.bottom())], vp_stroke);
            painter.line_segment([r.left_bottom(), pos2(r.left(), r.bottom() - k)], vp_stroke);
            painter.line_segment([r.right_bottom(), pos2(r.right() - k, r.bottom())], vp_stroke);
            painter.line_segment([r.right_bottom(), pos2(r.right(), r.bottom() - k)], vp_stroke);
            painter.circle_filled(c, (u * 0.08).max(1.5), p.steel);
        }
        CadIcon::ExportStep | CadIcon::ViewCube | CadIcon::Shaded => {
            let s = u * 0.36;
            let top = vec![pos2(c.x, c.y - s), pos2(c.x + s * 0.88, c.y - s * 0.46), pos2(c.x, c.y + s * 0.08), pos2(c.x - s * 0.88, c.y - s * 0.46)];
            let left = vec![pos2(c.x - s * 0.88, c.y - s * 0.46), pos2(c.x, c.y + s * 0.08), pos2(c.x, c.y + s), pos2(c.x - s * 0.88, c.y + s * 0.46)];
            let right = vec![pos2(c.x + s * 0.88, c.y - s * 0.46), pos2(c.x + s * 0.88, c.y + s * 0.46), pos2(c.x, c.y + s), pos2(c.x, c.y + s * 0.08)];
            let edge = Stroke::new(1.0, p.teal_ink);
            painter.add(Shape::convex_polygon(top, p.ice, edge));
            painter.add(Shape::convex_polygon(left, p.steel, edge));
            painter.add(Shape::convex_polygon(right, p.teal, edge));
        }
        CadIcon::ViewFront
        | CadIcon::ViewBack
        | CadIcon::ViewLeft
        | CadIcon::ViewRight
        | CadIcon::ViewTop
        | CadIcon::ViewBottom
        | CadIcon::ViewIso => {
            paint_view_cube_icon(painter, rect, icon, p.steel, p.teal, p.slate);
        }
        CadIcon::Wireframe => {
            let r = rect.shrink(u * 0.16);
            painter.rect_stroke(r, CornerRadius::same(2), vp_stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(r.left(), c.y), pos2(r.right(), c.y)], Stroke::new(0.9, p.steel));
            painter.line_segment([pos2(c.x, r.top()), pos2(c.x, r.bottom())], Stroke::new(0.9, p.steel));
            painter.line_segment([r.left_top(), r.right_bottom()], Stroke::new(0.85, p.slate));
        }
        CadIcon::HiddenLine => {
            let body = Rect::from_center_size(pos2(c.x, c.y + u * 0.04), Vec2::new(u * 0.62, u * 0.62));
            painter.rect_filled(body, CornerRadius::same(2), p.paper);
            painter.rect_stroke(body, CornerRadius::same(2), vp_stroke, egui::StrokeKind::Inside);
            paint_ellipse(painter, pos2(c.x, body.top() + u * 0.06), u * 0.31, u * 0.09, p.ice, Stroke::new(1.0, p.steel));
        }
        CadIcon::Xray => {
            let r = rect.shrink(u * 0.16);
            painter.rect_filled(r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(92, 162, 224, 95));
            painter.rect_stroke(r, CornerRadius::same(3), vp_stroke, egui::StrokeKind::Inside);
            painter.circle_filled(c, u * 0.14, p.amber);
        }
        CadIcon::Clip => {
            let r = rect.shrink(u * 0.16);
            let left = Rect::from_min_max(r.min, pos2(c.x, r.bottom()));
            painter.rect_filled(left, CornerRadius::same(1), p.ice);
            painter.rect_stroke(r, CornerRadius::same(1), vp_stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, rect.top() + 1.5), pos2(c.x, rect.bottom() - 1.5)], Stroke::new(1.8, p.crimson));
        }
        CadIcon::Explode => {
            let sz = (u * 0.27).max(4.5);
            for (fx, fy, col) in [(-0.22, -0.18, p.steel), (0.22, -0.18, p.teal), (0.0, 0.22, p.ice)] {
                let b = Rect::from_center_size(pos2(c.x + u * fx, c.y + u * fy), Vec2::splat(sz));
                painter.rect_filled(b, CornerRadius::same(1), col);
                painter.rect_stroke(b, CornerRadius::same(1), Stroke::new(0.95, p.slate), egui::StrokeKind::Inside);
            }
        }
        CadIcon::Measure => {
            let pad = (u * 0.16).max(2.5);
            let p0 = pos2(rect.left() + pad, rect.bottom() - pad);
            let p1 = pos2(rect.right() - pad, rect.top() + pad);
            painter.line_segment([p0, p1], Stroke::new(1.7, p.steel));
            painter.circle_filled(p0, (u * 0.10).max(1.8), p.amber);
            painter.circle_filled(p1, (u * 0.10).max(1.8), p.amber);
        }
        CadIcon::OriginAxis => {
            let origin = pos2(c.x - u * 0.08, c.y + u * 0.12);
            painter.line_segment([origin, pos2(origin.x + u * 0.34, origin.y)], Stroke::new(1.6, p.crimson));
            painter.line_segment([origin, pos2(origin.x - u * 0.22, origin.y + u * 0.18)], Stroke::new(1.6, p.green));
            painter.line_segment([origin, pos2(origin.x, origin.y - u * 0.36)], Stroke::new(1.6, p.steel));
            painter.circle_filled(origin, (u * 0.08).max(1.6), p.slate);
        }
        CadIcon::NozzleText => {
            // 1:1 复刻高惠 V2.1 视口工具条 `TEXT` T 形蓝色标注图标
            let r = rect.shrink(u * 0.12);
            painter.rect_filled(r, CornerRadius::same(2), p.ice);
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, p.steel), egui::StrokeKind::Inside);
            // 顶部横杠 + 竖杠构成清晰 T 字标注标牌
            let ty = r.top() + r.height() * 0.30;
            painter.line_segment([pos2(r.left() + r.width() * 0.20, ty), pos2(r.right() - r.width() * 0.20, ty)], Stroke::new(2.0, p.steel));
            painter.line_segment([pos2(c.x, ty), pos2(c.x, r.bottom() - r.height() * 0.18)], Stroke::new(2.0, p.steel));
        }
        CadIcon::CenterMass => {
            let r = u * 0.33;
            painter.circle_stroke(c, r, Stroke::new(1.4, p.slate));
            painter.circle_filled(c, r * 0.42, p.amber);
            painter.line_segment([pos2(c.x - r - 2.0, c.y), pos2(c.x + r + 2.0, c.y)], Stroke::new(1.0, p.slate));
            painter.line_segment([pos2(c.x, c.y - r - 2.0), pos2(c.x, c.y + r + 2.0)], Stroke::new(1.0, p.slate));
        }
        CadIcon::ClashCheck => {
            painter.circle_stroke(pos2(c.x - u * 0.14, c.y), u * 0.24, Stroke::new(1.5, p.steel));
            painter.circle_stroke(pos2(c.x + u * 0.14, c.y), u * 0.24, Stroke::new(1.5, p.crimson));
        }
        CadIcon::EyeAll | CadIcon::EyeHide => {
            let col = if icon == CadIcon::EyeHide { theme::TEXT_MUTED } else { p.steel };
            let rx = u * 0.38;
            let ry = u * 0.22;
            painter.add(Shape::line(arc_points(c, rx, ry, PI, TAU, 12), Stroke::new(1.4, col)));
            painter.add(Shape::line(arc_points(c, rx, ry, 0.0, PI, 12), Stroke::new(1.4, col)));
            painter.circle_filled(c, u * 0.12, col);
            if icon == CadIcon::EyeHide {
                painter.line_segment(
                    [pos2(rect.left() + u * 0.16, rect.bottom() - u * 0.16), pos2(rect.right() - u * 0.16, rect.top() + u * 0.16)],
                    Stroke::new(1.6, p.crimson),
                );
            }
        }
        CadIcon::AutoColor | CadIcon::FormatBrush => {
            let r = u * 0.17;
            painter.circle_filled(pos2(c.x - u * 0.16, c.y - u * 0.10), r, Color32::from_rgb(220, 82, 132));
            painter.circle_filled(pos2(c.x + u * 0.16, c.y - u * 0.08), r, p.green);
            painter.circle_filled(pos2(c.x, c.y + u * 0.16), r, p.steel);
        }

        // =====================================================================
        // 三、输出与业务：工程蓝图 + 克制语义色
        // =====================================================================
        CadIcon::ExportDxf => {
            // 纯矢量「2D 施工图」图框 + 工程尺寸标注线（高惠钢蓝/冰蓝系，零字体字形依赖）
            let r = rect.shrink(u * 0.16);
            painter.rect_filled(r, CornerRadius::same(2), p.paper);
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2, p.steel), egui::StrokeKind::Inside);
            // 投影轮廓：左圆 + 右矩形（象征筒体/封头 2D 投影）
            painter.circle_stroke(pos2(c.x - u * 0.08, c.y - u * 0.05), u * 0.13, Stroke::new(1.0, p.teal));
            painter.rect_stroke(
                Rect::from_center_size(pos2(c.x + u * 0.13, c.y - u * 0.05), Vec2::new(u * 0.22, u * 0.24)),
                CornerRadius::same(1),
                Stroke::new(1.0, p.teal_ink),
                egui::StrokeKind::Inside,
            );
            // 底部工程尺寸线 + 两端斜箭头
            let dy = r.bottom() - u * 0.07;
            let x0 = r.left() + u * 0.07;
            let x1 = r.right() - u * 0.07;
            painter.line_segment([pos2(x0, dy), pos2(x1, dy)], Stroke::new(1.0, p.steel));
            painter.add(Shape::convex_polygon(
                vec![pos2(x0, dy), pos2(x0 + u * 0.07, dy - u * 0.035), pos2(x0 + u * 0.07, dy + u * 0.035)],
                p.steel,
                Stroke::NONE,
            ));
            painter.add(Shape::convex_polygon(
                vec![pos2(x1, dy), pos2(x1 - u * 0.07, dy - u * 0.035), pos2(x1 - u * 0.07, dy + u * 0.035)],
                p.steel,
                Stroke::NONE,
            ));
        }
        CadIcon::BomExcel => {
            // 纯矢量「BOM 物料明细表」表格卡片（青蓝表头 + 行列网格线）
            let r = rect.shrink(u * 0.16);
            painter.rect_filled(r, CornerRadius::same(2), p.paper);
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2, p.teal_ink), egui::StrokeKind::Inside);
            let hdr = Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.26));
            painter.rect_filled(hdr, CornerRadius::same(1), p.teal);
            for i in 1..=3 {
                let y = hdr.bottom() + (r.height() - hdr.height()) * (i as f32 / 4.0);
                painter.line_segment([pos2(r.left() + 2.0, y), pos2(r.right() - 2.0, y)], Stroke::new(1.0, p.teal_lo));
            }
            for f in [0.36_f32, 0.68] {
                let x = r.left() + r.width() * f;
                painter.line_segment([pos2(x, hdr.bottom()), pos2(x, r.bottom() - 2.0)], Stroke::new(1.0, p.teal_lo));
            }
        }
        CadIcon::QuotePrice => {
            // 纯矢量「报价」琥珀圆 + 矢量 ¥（Y 形 + 双横杠），零字体字形依赖
            let rr = u * 0.39;
            painter.circle_filled(c, rr, p.amber);
            let s = Stroke::new((u * 0.055).clamp(1.1, 1.7), Color32::WHITE);
            painter.add(Shape::line(
                vec![
                    pos2(c.x - rr * 0.46, c.y - rr * 0.46),
                    pos2(c.x, c.y - rr * 0.02),
                    pos2(c.x + rr * 0.46, c.y - rr * 0.46),
                ],
                s,
            ));
            painter.line_segment([pos2(c.x, c.y - rr * 0.02), pos2(c.x, c.y + rr * 0.46)], s);
            painter.line_segment([pos2(c.x - rr * 0.34, c.y + rr * 0.10), pos2(c.x + rr * 0.34, c.y + rr * 0.10)], s);
            painter.line_segment([pos2(c.x - rr * 0.34, c.y + rr * 0.28), pos2(c.x + rr * 0.34, c.y + rr * 0.28)], s);
        }
        CadIcon::WorkshopMode => {
            // 纯矢量「车间报工」报工牌（GHPV View 完工翠绿 + 矢量对勾 + 顶部报工夹）
            let r = rect.shrink(u * 0.15);
            painter.rect_filled(r, CornerRadius::same(3), p.green);
            painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, p.teal_ink), egui::StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_center_size(pos2(c.x, r.top() + u * 0.02), Vec2::new(u * 0.24, u * 0.07)),
                CornerRadius::same(1),
                p.paper,
            );
            painter.add(Shape::line(
                vec![
                    pos2(c.x - u * 0.17, c.y + u * 0.05),
                    pos2(c.x - u * 0.03, c.y + u * 0.17),
                    pos2(c.x + u * 0.19, c.y - u * 0.14),
                ],
                Stroke::new((u * 0.075).clamp(1.4, 2.0), Color32::WHITE),
            ));
        }
        CadIcon::FeaMesh => {
            let r = rect.shrink(u * 0.15);
            painter.rect_filled(r, CornerRadius::same(2), p.ice);
            painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2, p.teal_ink), egui::StrokeKind::Inside);
            for f in [0.33_f32, 0.67] {
                let x = r.left() + r.width() * f;
                let y = r.top() + r.height() * f;
                painter.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, p.teal));
                painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, p.teal));
            }
        }
        CadIcon::ServerSync => {
            let top_box = Rect::from_center_size(pos2(c.x, c.y - u * 0.20), Vec2::new(u * 0.56, u * 0.24));
            let bot_box = Rect::from_center_size(pos2(c.x, c.y + u * 0.20), Vec2::new(u * 0.56, u * 0.24));
            painter.rect_filled(top_box, CornerRadius::same(2), p.steel);
            painter.rect_stroke(top_box, CornerRadius::same(2), Stroke::new(1.0, p.teal_ink), egui::StrokeKind::Inside);
            painter.rect_filled(bot_box, CornerRadius::same(2), p.teal);
            painter.rect_stroke(bot_box, CornerRadius::same(2), Stroke::new(1.0, p.teal_ink), egui::StrokeKind::Inside);
        }

        // =====================================================================
        // 四、快速访问栏 (QAT)：1:1 高惠石板灰细线工业风
        // =====================================================================
        CadIcon::NewDoc => {
            let r = rect.shrink(u * 0.16);
            let fold = u * 0.20;
            let page = vec![
                r.left_top(),
                pos2(r.right() - fold, r.top()),
                pos2(r.right(), r.top() + fold),
                r.right_bottom(),
                r.left_bottom(),
            ];
            painter.add(Shape::convex_polygon(page.clone(), p.paper, qat_stroke));
            painter.line_segment([pos2(r.right() - fold, r.top()), pos2(r.right() - fold, r.top() + fold)], qat_stroke);
            painter.line_segment([pos2(r.right() - fold, r.top() + fold), pos2(r.right(), r.top() + fold)], qat_stroke);
        }
        CadIcon::OpenDoc => {
            let tab = Rect::from_min_max(pos2(rect.left() + u * 0.14, rect.top() + u * 0.18), pos2(c.x + u * 0.02, rect.top() + u * 0.34));
            let body = Rect::from_min_max(pos2(rect.left() + u * 0.14, rect.top() + u * 0.30), pos2(rect.right() - u * 0.14, rect.bottom() - u * 0.16));
            painter.rect_filled(tab, CornerRadius::same(1), p.ice);
            painter.rect_stroke(tab, CornerRadius::same(1), qat_stroke, egui::StrokeKind::Inside);
            painter.rect_filled(body, CornerRadius::same(2), p.paper);
            painter.rect_stroke(body, CornerRadius::same(2), qat_stroke, egui::StrokeKind::Inside);
        }
        CadIcon::SaveDoc | CadIcon::SaveAs => {
            let r = rect.shrink(u * 0.16);
            painter.rect_filled(r, CornerRadius::same(2), p.paper);
            painter.rect_stroke(r, CornerRadius::same(2), qat_stroke, egui::StrokeKind::Inside);
            let shutter = Rect::from_min_max(pos2(r.left() + r.width() * 0.20, r.top()), pos2(r.right() - r.width() * 0.24, r.top() + r.height() * 0.38));
            painter.rect_filled(shutter, CornerRadius::same(1), p.ice);
            painter.rect_stroke(shutter, CornerRadius::same(1), Stroke::new(1.0, p.slate), egui::StrokeKind::Inside);
            let label = Rect::from_min_max(pos2(r.left() + r.width() * 0.18, r.bottom() - r.height() * 0.36), pos2(r.right() - r.width() * 0.18, r.bottom()));
            painter.rect_stroke(label, CornerRadius::same(1), Stroke::new(1.0, p.slate), egui::StrokeKind::Inside);
            if icon == CadIcon::SaveAs {
                painter.circle_filled(pos2(r.right() - 1.5, r.bottom() - 1.5), u * 0.14, p.amber);
            }
        }
        CadIcon::Undo | CadIcon::Redo => {
            // 1:1 复刻高惠 QAT 弧形回旋撤销/重做箭头
            let r = u * 0.28;
            let (a0, a1, tip_a) = if icon == CadIcon::Undo {
                (PI * 0.20, PI * 1.45, PI * 1.45)
            } else {
                (-PI * 0.45, PI * 0.80, -PI * 0.45)
            };
            painter.add(Shape::line(arc_points(c, r, r, a0, a1, 12), qat_stroke));
            let tip = pos2(c.x + r * tip_a.cos(), c.y + r * tip_a.sin());
            let dir = if icon == CadIcon::Undo { -1.0_f32 } else { 1.0_f32 };
            painter.line_segment([tip, pos2(tip.x - dir * u * 0.14, tip.y - u * 0.06)], qat_stroke);
            painter.line_segment([tip, pos2(tip.x - dir * u * 0.04, tip.y + u * 0.14)], qat_stroke);
        }
        CadIcon::Delete => {
            let lid = Rect::from_center_size(pos2(c.x, rect.top() + h * 0.24), Vec2::new(w * 0.60, 2.0));
            let bin = Rect::from_min_max(pos2(c.x - w * 0.24, rect.top() + h * 0.34), pos2(c.x + w * 0.24, rect.bottom() - h * 0.14));
            painter.rect_filled(lid, CornerRadius::same(1), p.slate);
            painter.rect_filled(bin, CornerRadius::same(1), p.paper);
            painter.rect_stroke(bin, CornerRadius::same(1), qat_stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x - w * 0.08, bin.top() + 2.0), pos2(c.x - w * 0.08, bin.bottom() - 2.0)], Stroke::new(1.0, p.slate));
            painter.line_segment([pos2(c.x + w * 0.08, bin.top() + 2.0), pos2(c.x + w * 0.08, bin.bottom() - 2.0)], Stroke::new(1.0, p.slate));
        }
        CadIcon::OrientationFlip => {
            let horiz = Rect::from_center_size(pos2(c.x - u * 0.14, c.y + u * 0.14), Vec2::new(u * 0.38, u * 0.22));
            let vert = Rect::from_center_size(pos2(c.x + u * 0.16, c.y - u * 0.12), Vec2::new(u * 0.22, u * 0.40));
            painter.rect_filled(horiz, CornerRadius::same(1), p.teal);
            painter.rect_stroke(horiz, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
            painter.rect_filled(vert, CornerRadius::same(1), p.steel);
            painter.rect_stroke(vert, CornerRadius::same(1), ink, egui::StrokeKind::Inside);
        }
        CadIcon::PanelLeft | CadIcon::PanelRight => {
            let r = rect.shrink(u * 0.15);
            painter.rect_filled(r, CornerRadius::same(2), p.paper);
            painter.rect_stroke(r, CornerRadius::same(2), qat_stroke, egui::StrokeKind::Inside);
            let side = if icon == CadIcon::PanelLeft {
                Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.36, r.bottom()))
            } else {
                Rect::from_min_max(pos2(r.right() - r.width() * 0.36, r.top()), r.max)
            };
            painter.rect_filled(side, CornerRadius::same(1), p.steel);
        }
        CadIcon::HomeView => {
            let roof = vec![pos2(c.x, rect.top() + h * 0.14), pos2(rect.right() - w * 0.12, c.y), pos2(rect.left() + w * 0.12, c.y)];
            let house = Rect::from_min_max(pos2(rect.left() + w * 0.22, c.y), pos2(rect.right() - w * 0.22, rect.bottom() - h * 0.14));
            painter.add(Shape::convex_polygon(roof, p.steel, Stroke::new(1.0, p.teal_ink)));
            painter.rect_filled(house, CornerRadius::same(1), p.paper);
            painter.rect_stroke(house, CornerRadius::same(1), Stroke::new(1.0, p.teal_ink), egui::StrokeKind::Inside);
        }
        CadIcon::Settings => {
            let r_outer = u * 0.38;
            let r_ring = r_outer * 0.72;
            let r_hole = r_outer * 0.32;
            for i in 0..8 {
                let a = (i as f32 / 8.0) * TAU;
                painter.line_segment(
                    [pos2(c.x + a.cos() * r_ring * 0.85, c.y + a.sin() * r_ring * 0.85), pos2(c.x + a.cos() * r_outer, c.y + a.sin() * r_outer)],
                    Stroke::new(2.0, p.steel),
                );
            }
            painter.circle_filled(c, r_ring, p.ice);
            painter.circle_stroke(c, r_ring, vp_stroke);
            painter.circle_filled(c, r_hole, p.paper);
            painter.circle_stroke(c, r_hole, Stroke::new(0.95, p.slate));
        }
        CadIcon::CommandSearch => {
            let lc = pos2(c.x - u * 0.08, c.y - u * 0.08);
            let lr = u * 0.26;
            painter.circle_filled(lc, lr, p.ice);
            painter.circle_stroke(lc, lr, qat_stroke);
            painter.line_segment(
                [pos2(lc.x + lr * 0.72, lc.y + lr * 0.72), pos2(c.x + u * 0.34, c.y + u * 0.34)],
                Stroke::new(2.0, p.slate),
            );
        }
        CadIcon::Checkpoint => {
            let flag = vec![
                pos2(c.x - u * 0.24, rect.top() + u * 0.14),
                pos2(c.x + u * 0.24, rect.top() + u * 0.14),
                pos2(c.x + u * 0.24, rect.bottom() - u * 0.14),
                pos2(c.x, c.y + u * 0.10),
                pos2(c.x - u * 0.24, rect.bottom() - u * 0.14),
            ];
            painter.add(Shape::convex_polygon(flag[0..3].to_vec(), p.ice, Stroke::NONE));
            painter.add(Shape::closed_line(flag, qat_stroke));
            painter.circle_filled(pos2(c.x, c.y - u * 0.08), u * 0.10, p.amber);
        }
        CadIcon::Refresh => {
            let r = u * 0.30;
            painter.add(Shape::line(arc_points(c, r, r, -0.35, 4.35, 14), qat_stroke));
            let tip = pos2(c.x + (-0.35_f32).cos() * r, c.y + (-0.35_f32).sin() * r);
            painter.line_segment([tip, pos2(tip.x - u * 0.16, tip.y - u * 0.06)], qat_stroke);
            painter.line_segment([tip, pos2(tip.x + u * 0.06, tip.y - u * 0.18)], qat_stroke);
        }
    }
}

/// 绘制高惠风格 7 标准视角小立方体图标，按对应朝向高亮相应面
fn paint_view_cube_icon(
    painter: &Painter,
    rect: Rect,
    icon: CadIcon,
    steel: Color32,
    teal: Color32,
    slate: Color32,
) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.38;
    let dx = s * 0.88;
    let dy = s * 0.46;
    let top_p = pos2(c.x, c.y - s);
    let bot_p = pos2(c.x, c.y + s);
    let lt_p = pos2(c.x - dx, c.y - dy);
    let rt_p = pos2(c.x + dx, c.y - dy);
    let lb_p = pos2(c.x - dx, c.y + dy);
    let rb_p = pos2(c.x + dx, c.y + dy);
    let back_o = pos2(c.x, c.y - dy * 0.25);

    let edge = Stroke::new(1.0, slate);
    let faint_edge = Stroke::new(0.8, Color32::from_rgb(148, 164, 182));
    let white = Color32::from_rgb(248, 251, 255);

    match icon {
        CadIcon::ViewBack => {
            painter.add(Shape::convex_polygon(vec![top_p, rt_p, rb_p, back_o], steel, edge));
            painter.add(Shape::closed_line(vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p], edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        CadIcon::ViewLeft => {
            painter.add(Shape::convex_polygon(vec![top_p, back_o, lb_p, lt_p], steel, edge));
            painter.add(Shape::closed_line(vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p], edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        CadIcon::ViewBottom => {
            painter.add(Shape::convex_polygon(vec![back_o, rb_p, bot_p, lb_p], steel, edge));
            painter.add(Shape::closed_line(vec![top_p, rt_p, rb_p, bot_p, lb_p, lt_p], edge));
            painter.line_segment([lt_p, c], faint_edge);
            painter.line_segment([rt_p, c], faint_edge);
            painter.line_segment([c, bot_p], faint_edge);
        }
        _ => {
            let top_poly = vec![top_p, rt_p, c, lt_p];
            let left_poly = vec![lt_p, c, bot_p, lb_p];
            let right_poly = vec![c, rt_p, rb_p, bot_p];
            let (top_col, left_col, right_col) = match icon {
                CadIcon::ViewFront => (white, steel, white),
                CadIcon::ViewRight => (white, white, steel),
                CadIcon::ViewTop => (steel, white, white),
                _ => (Color32::from_rgb(206, 228, 248), steel, teal),
            };
            painter.add(Shape::convex_polygon(top_poly, top_col, edge));
            painter.add(Shape::convex_polygon(left_poly, left_col, edge));
            painter.add(Shape::convex_polygon(right_poly, right_col, edge));
        }
    }
}
