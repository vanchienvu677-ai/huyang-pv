//! 型式选择器参数化结构示意图绘制器（正视 / 俯视 / 剖视三视图）
//!
//! 设计来源说明（仅注释）：三视图切换范式参考「参考底模」的型式选择器组织方式，
//! 全部示意图由当前参数实时矢量绘制（正视复用既有弹窗绘制器，俯视/剖视按同一
//! painter 风格扩展），严禁引用外部图形文件或拷贝外部几何。

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, pos2};

/// 型式选择器视图（顶部小页签三选一）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TypePickerView {
    /// 正视图（立面）
    #[default]
    Front,
    /// 俯视图（平面）
    Top,
    /// 剖视图（轴向截面）
    Section,
}

impl TypePickerView {
    /// 全部视图（页签顺序）
    pub const ALL: [Self; 3] = [Self::Front, Self::Top, Self::Section];

    /// 中文页签名
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Front => "正视",
            Self::Top => "俯视",
            Self::Section => "剖视",
        }
    }

    /// 下一视图（页签点击环转）
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Front => Self::Top,
            Self::Top => Self::Section,
            Self::Section => Self::Front,
        }
    }

    /// 由索引构造（环转取模）
    #[must_use]
    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }
}

/// 型式示意绘制路由（由型式选项携带，绘制器按路由分派）
#[derive(Debug, Clone, PartialEq)]
pub enum TypeDiagramKind {
    /// 鞍座（NB/T 47065.1 A/BI/BII，series = 型式代号）
    Saddle {
        /// 型式代号（A / BI / BII）
        series: String,
    },
    /// 设备法兰（NB/T 47021~47023 A/B/WN，code = 型式代号）
    VesselFlange {
        /// 型式代号（A / B / WN）
        code: String,
    },
    /// 视镜（NB/T 47017 圆形/长圆形）
    SightGlass {
        /// 是否长圆形
        oblong: bool,
    },
    /// 人孔标准系列（HG/T 21515~21599-2014，series = 系列代号如 `21518`；空串为全部系列自动匹配口径）
    Manhole {
        /// 人孔系列代号（如 `21516` / `21518` / `21521`）
        series: String,
    },
}

/// 型式示意图参数载荷（弹窗按当前值实时填充）
#[derive(Debug, Clone, PartialEq)]
pub struct TypeDiagramParams {
    /// 公称直径 / 母壳内径 (mm)
    pub dn_mm: f64,
    /// 鞍座包角 (°)
    pub wrap_angle_deg: f64,
    /// 鞍座中心高 H (mm)
    pub center_height_mm: f64,
    /// 鞍座底板宽 b1 (mm)
    pub base_width_mm: f64,
    /// 视镜外伸高度 (mm)
    pub projection_mm: f64,
    /// 长圆视窗长 (mm)
    pub slot_length_mm: f64,
    /// 视镜方位角 (°)
    pub angle_deg: f64,
    /// 公称压力 (MPa)
    pub pn_mpa: f64,
    /// 法兰密封面代号（RF/MFM/TG…）
    pub facing: String,
    /// 法兰外径 D (mm)
    pub flange_od_mm: f64,
    /// 螺栓孔中心圆 K (mm)
    pub bolt_circle_mm: f64,
    /// 法兰盘厚 C (mm)
    pub thickness_mm: f64,
    /// 法兰总高 H (mm)
    pub total_height_mm: f64,
    /// 螺栓数 n
    pub bolt_count: u32,
    /// 螺栓规格标注（如 M24）
    pub bolt_label: String,
    /// 螺柱长 L (mm)
    pub stud_len_mm: f64,
    /// 人孔开启机构（`回转盖` / `垂直吊盖` / `水平吊盖` 等，来自 HG/T 原表记录）
    pub manhole_mechanism: String,
    /// 人孔开盖方向（`垂直左开` / `垂直右开` / `水平转臂`，既有弹窗口径）
    pub manhole_open_dir: String,
    /// 是否带开孔补强圈
    pub has_repad: bool,
}

impl Default for TypeDiagramParams {
    fn default() -> Self {
        Self {
            dn_mm: 1000.0,
            wrap_angle_deg: 120.0,
            center_height_mm: 700.0,
            base_width_mm: 170.0,
            projection_mm: 300.0,
            slot_length_mm: 250.0,
            angle_deg: 180.0,
            pn_mpa: 1.6,
            facing: "RF".to_string(),
            flange_od_mm: 1330.0,
            bolt_circle_mm: 1250.0,
            thickness_mm: 60.0,
            total_height_mm: 80.0,
            bolt_count: 32,
            bolt_label: "M24".to_string(),
            stud_len_mm: 120.0,
            manhole_mechanism: "回转盖".to_string(),
            manhole_open_dir: "垂直左开".to_string(),
            has_repad: true,
        }
    }
}

/// 型式示意图总入口：按「型式路由 × 视图」分派到既有绘制器或本模块扩展绘制
pub fn draw_type_picker_diagram(
    painter: &Painter,
    rect: Rect,
    kind: &TypeDiagramKind,
    view: TypePickerView,
    params: &TypeDiagramParams,
) {
    match (kind, view) {
        (TypeDiagramKind::Saddle { .. }, TypePickerView::Front) => {
            super::draw_saddle_diagram(
                painter,
                rect,
                params.dn_mm,
                params.center_height_mm,
                params.wrap_angle_deg,
                params.base_width_mm,
            );
        }
        (TypeDiagramKind::VesselFlange { code }, TypePickerView::Front) => {
            super::draw_vessel_flange_detail_diagram(
                painter,
                rect,
                code,
                &params.facing,
                params.dn_mm,
                params.flange_od_mm,
                params.bolt_circle_mm,
                params.thickness_mm,
                params.total_height_mm,
                params.bolt_count,
                &params.bolt_label,
                params.stud_len_mm,
            );
        }
        (TypeDiagramKind::SightGlass { oblong }, TypePickerView::Front) => {
            super::draw_sight_glass_diagram(
                painter,
                rect,
                *oblong,
                params.dn_mm,
                params.slot_length_mm,
                params.projection_mm,
                params.angle_deg,
                params.pn_mpa,
            );
        }
        (TypeDiagramKind::Saddle { series }, TypePickerView::Top) => {
            draw_saddle_top(painter, rect, series, params);
        }
        (TypeDiagramKind::Saddle { .. }, TypePickerView::Section) => {
            draw_saddle_section(painter, rect, params);
        }
        (TypeDiagramKind::VesselFlange { .. }, TypePickerView::Top) => {
            draw_flange_top(painter, rect, params);
        }
        (TypeDiagramKind::VesselFlange { code }, TypePickerView::Section) => {
            draw_flange_section(painter, rect, code, params);
        }
        (TypeDiagramKind::SightGlass { oblong }, TypePickerView::Top) => {
            draw_sight_glass_top(painter, rect, *oblong, params);
        }
        (TypeDiagramKind::SightGlass { .. }, TypePickerView::Section) => {
            draw_sight_glass_section(painter, rect, params);
        }
        (TypeDiagramKind::Manhole { series }, TypePickerView::Front) => {
            // 正视复用既有弹窗人孔双视图绘制器（同一 painter 风格与标注口径）
            let std_str = if series.trim().is_empty() {
                "HG/T 21517-2014".to_string()
            } else {
                format!("HG/T {}-2014", series.trim())
            };
            super::draw_manhole_handhole_detail(
                painter,
                rect,
                &super::ManholeDiagramInput {
                    is_handhole: false,
                    standard: &std_str,
                    open_mechanism: &params.manhole_mechanism,
                    facing: &params.facing,
                    dn_mm: params.dn_mm,
                    pn_mpa: params.pn_mpa,
                    h1_mm: params.projection_mm,
                    h3_arm_mm: 0.0,
                    h4_face_mm: 0.0,
                    flange_od_mm: params.flange_od_mm,
                    bolt_count: params.bolt_count,
                    open_dir: &params.manhole_open_dir,
                    has_repad: params.has_repad,
                    open_angle_deg: params.angle_deg,
                },
            );
        }
        (TypeDiagramKind::Manhole { .. }, TypePickerView::Top) => {
            draw_manhole_top(painter, rect, params);
        }
        (TypeDiagramKind::Manhole { .. }, TypePickerView::Section) => {
            draw_manhole_section(painter, rect, params);
        }
    }
}

// ---------------------------------------------------------------------------
// 俯视 / 剖视扩展绘制（参数实时绘制，亮色蓝图风格与既有绘制器一致）
// ---------------------------------------------------------------------------

/// 画布初始化（白底蓝图 + 边框），返回调色板
fn canvas(painter: &Painter, rect: Rect) -> super::primitives::DiagramPalette {
    let pal = super::primitives::DiagramPalette::current();
    painter.rect_filled(rect, 0.0, pal.bg);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, pal.border),
        egui::StrokeKind::Inside,
    );
    pal
}

/// 鞍座俯视图：壳体轴线带 + 底板矩形 + 腹板中线（BII 双腹板）+ 螺栓孔 + b1 尺寸
fn draw_saddle_top(painter: &Painter, rect: Rect, series: &str, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x;
    let cy = rect.center().y;

    // 壳体俯视：双横线（轴向轮廓）+ 红色点划中心轴
    let shell_half = (rect.height() * 0.18).clamp(14.0, 30.0);
    let teal = Stroke::new(2.0, pal.primary_line);
    painter.line_segment(
        [
            pos2(rect.left() + 12.0, cy - shell_half),
            pos2(rect.right() - 12.0, cy - shell_half),
        ],
        teal,
    );
    painter.line_segment(
        [
            pos2(rect.left() + 12.0, cy + shell_half),
            pos2(rect.right() - 12.0, cy + shell_half),
        ],
        teal,
    );
    super::primitives::draw_axis_centerline(
        painter,
        pos2(rect.left() + 6.0, cy),
        pos2(rect.right() - 6.0, cy),
        pal.centerline,
    );

    // 底板（轴向宽 b1，按 DN 比例换算屏宽）
    let dn_ratio = (p.base_width_mm / p.dn_mm.max(1.0)) as f32;
    let base_half_w =
        (dn_ratio * rect.width() * 0.8).clamp(rect.width() * 0.18, rect.width() * 0.4);
    let base_h = (rect.height() * 0.42)
        .clamp(30.0, 64.0)
        .min(rect.bottom() - cy - shell_half - 14.0);
    let base_top = cy + shell_half + 6.0;
    let steel = Stroke::new(1.6, pal.secondary_line);
    painter.rect_stroke(
        Rect::from_min_size(
            pos2(cx - base_half_w, base_top),
            egui::vec2(base_half_w * 2.0, base_h),
        ),
        0.0,
        steel,
        egui::StrokeKind::Inside,
    );
    // 腹板中线（BII 加双腹板示意）
    let web_st = Stroke::new(1.8, pal.highlight_line);
    let web_bottom = base_top + base_h;
    painter.line_segment([pos2(cx, cy - shell_half), pos2(cx, web_bottom)], web_st);
    if series.trim().eq_ignore_ascii_case("BII") {
        let off = base_half_w * 0.45;
        painter.line_segment(
            [pos2(cx - off, cy + shell_half), pos2(cx - off, web_bottom)],
            web_st,
        );
        painter.line_segment(
            [pos2(cx + off, cy + shell_half), pos2(cx + off, web_bottom)],
            web_st,
        );
    }
    // 地脚螺栓孔示意（腹板两侧各一）
    let hole_dx = base_half_w * 0.32;
    let hole_y = base_top + base_h * 0.5;
    for dx in [-hole_dx, hole_dx] {
        painter.circle_filled(pos2(cx + dx, hole_y), 3.2, pal.text_muted);
    }
    // b1 尺寸线
    let dim_y = (web_bottom + 6.0).min(rect.bottom() - 12.0);
    super::primitives::draw_dim_h_labeled(
        painter,
        cx - base_half_w,
        cx + base_half_w,
        web_bottom,
        web_bottom,
        dim_y,
        &format!("b1={:.0}", p.base_width_mm),
        false,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        "俯视图（平面）",
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 鞍座剖视图：壳体圆截面 + 垫板弧剖切 + 腹板剖切 + 筋板细线 + 底板线 + H 尺寸
fn draw_saddle_section(painter: &Painter, rect: Rect, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x;
    let r = (rect.height() * 0.26).clamp(26.0, 46.0);
    let cy = rect.top() + 30.0 + r;
    let base_y = rect.bottom() - 30.0;

    // 壳体双圆
    painter.circle_stroke(pos2(cx, cy), r, Stroke::new(2.0, pal.primary_line));
    painter.circle_stroke(pos2(cx, cy), r - 4.0, Stroke::new(1.2, pal.secondary_line));
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx - r - 8.0, cy),
        pos2(cx + r + 8.0, cy),
        pal.centerline,
    );
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, cy - r - 8.0),
        pos2(cx, base_y + 8.0),
        pal.centerline,
    );

    // 包角垫板弧（剖切填充）
    let half_ang = (p.wrap_angle_deg.clamp(90.0, 165.0) * 0.5).to_radians() as f32;
    let n = 24;
    let mut arc = Vec::with_capacity(2 * n + 2);
    for radius in [r + 4.0, r + 9.0] {
        for i in 0..=n {
            let a =
                std::f32::consts::FRAC_PI_2 - half_ang + (2.0 * half_ang) * (i as f32) / n as f32;
            arc.push(pos2(cx + radius * a.cos(), cy + radius * a.sin()));
        }
    }
    super::primitives::draw_section_hatch_polygon(painter, &arc, 6.0, false, &pal);

    // 腹板竖板（剖切）+ 筋板细线
    let x_l = cx - r * half_ang.sin();
    let x_r = cx + r * half_ang.sin();
    let web_poly = vec![
        pos2(x_l, cy + r * half_ang.cos()),
        pos2(x_r, cy + r * half_ang.cos()),
        pos2(x_r * 0.94 + cx * 0.06, base_y - 4.0),
        pos2(x_l * 0.94 + cx * 0.06, base_y - 4.0),
    ];
    super::primitives::draw_section_hatch_polygon(painter, &web_poly, 6.0, false, &pal);
    for fx in [-0.45_f32, 0.0, 0.45] {
        let rx = cx + (x_r - cx) * fx;
        painter.line_segment(
            [pos2(rx, cy + r), pos2(rx, base_y - 4.0)],
            Stroke::new(1.0, pal.secondary_line),
        );
    }
    // 底板横线
    painter.line_segment(
        [
            pos2(cx - (x_r - cx) * 1.02, base_y),
            pos2(cx + (x_r - cx) * 1.02, base_y),
        ],
        Stroke::new(2.0, pal.secondary_line),
    );
    // 中心高 H 尺寸
    super::primitives::draw_dim_v_labeled(
        painter,
        cy,
        base_y,
        cx + r + 8.0,
        cx + r + 14.0,
        rect.right() - 34.0,
        &format!("H={:.0}", p.center_height_mm),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        "剖视图（轴向截面）",
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 法兰俯视图：外圆 + 内圆 + 螺栓中心圆点划 + n 孔分布 + 十字中心线 + D 尺寸
fn draw_flange_top(painter: &Painter, rect: Rect, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let r_out = (rect.height() * 0.40).clamp(36.0, 66.0);
    let scale = r_out / p.flange_od_mm.max(1.0) as f32;
    let r_in = ((p.dn_mm as f32) * 0.5 * scale).max(6.0);
    let r_bcd = ((p.bolt_circle_mm as f32) * 0.5 * scale).clamp(r_in + 6.0, r_out - 6.0);

    painter.circle_stroke(pos2(cx, cy), r_out, Stroke::new(2.0, pal.primary_line));
    painter.circle_stroke(pos2(cx, cy), r_in, Stroke::new(1.4, pal.secondary_line));
    // 螺栓中心圆（点划）
    let n = 24;
    for i in 0..n {
        if i % 2 == 1 {
            let a0 = std::f32::consts::TAU * (i - 1) as f32 / n as f32;
            let a1 = std::f32::consts::TAU * i as f32 / n as f32;
            painter.line_segment(
                [
                    pos2(cx + r_bcd * a0.cos(), cy + r_bcd * a0.sin()),
                    pos2(cx + r_bcd * a1.cos(), cy + r_bcd * a1.sin()),
                ],
                Stroke::new(0.8, pal.dim_line),
            );
        }
    }
    // n 个螺栓孔
    let holes = p.bolt_count.max(4);
    for i in 0..holes {
        let a = std::f32::consts::TAU * (i as f32) / holes as f32;
        painter.circle_stroke(
            pos2(cx + r_bcd * a.cos(), cy + r_bcd * a.sin()),
            3.4,
            Stroke::new(1.2, pal.text_main),
        );
    }
    // 十字中心线
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx - r_out - 8.0, cy),
        pos2(cx + r_out + 8.0, cy),
        pal.centerline,
    );
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, cy - r_out - 8.0),
        pos2(cx, cy + r_out + 8.0),
        pal.centerline,
    );
    // D 尺寸
    super::primitives::draw_dim_h_labeled(
        painter,
        cx - r_out,
        cx + r_out,
        cy + r_out,
        cy + r_out,
        rect.bottom() - 18.0,
        &format!("D={:.0}", p.flange_od_mm),
        false,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        format!("俯视图（平面）{}×{}", p.bolt_count, p.bolt_label),
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 法兰剖视图：法兰环剖面 + 颈部（A 平焊短段 / B 乙型托板 / WN 长颈锥段）
fn draw_flange_section(painter: &Painter, rect: Rect, code: &str, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x - 10.0;
    let base_y = rect.bottom() - 34.0;
    let top_y = rect.top() + 34.0;
    let total_h = (base_y - top_y).max(46.0);
    let ring_h = (total_h * 0.34).clamp(16.0, 30.0);
    let r_out = (((p.flange_od_mm - p.dn_mm) as f32 * 0.5) / p.flange_od_mm.max(1.0) as f32
        * rect.width()
        * 0.7)
        .clamp(30.0, 110.0);
    let r_in = (r_out * ((p.dn_mm / p.flange_od_mm.max(1.0)) as f32).clamp(0.35, 0.9)).max(10.0);
    let ring_top = base_y - ring_h;

    // 法兰环剖面（剖切填充）
    let ring = vec![
        pos2(cx - r_out, ring_top),
        pos2(cx + r_out, ring_top),
        pos2(cx + r_out, base_y),
        pos2(cx - r_out, base_y),
    ];
    super::primitives::draw_section_hatch_polygon(painter, &ring, 6.0, false, &pal);
    // 内孔竖线（DN 圆柱面）
    painter.line_segment(
        [pos2(cx - r_in, ring_top - 2.0), pos2(cx - r_in, base_y)],
        Stroke::new(1.4, pal.secondary_line),
    );
    painter.line_segment(
        [pos2(cx + r_in, ring_top - 2.0), pos2(cx + r_in, base_y)],
        Stroke::new(1.4, pal.secondary_line),
    );
    // 密封面突面（RF）
    if p.facing.starts_with("RF") {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(cx - r_in - 2.0, ring_top - 4.5),
                pos2(cx + r_in + 2.0, ring_top),
            ),
            0.0,
            pal.section_fill,
        );
    }
    // 颈部（按型式）
    let neck_h = (total_h - ring_h).max(8.0);
    let neck_shape: Vec<Pos2> = match code.trim().to_ascii_uppercase().as_str() {
        "WN" => {
            let neck_top_w = r_in + (r_out - r_in) * 0.30;
            vec![
                pos2(cx - r_in, ring_top - neck_h),
                pos2(cx + r_in, ring_top - neck_h),
                pos2(cx + neck_top_w, ring_top),
                pos2(cx - neck_top_w, ring_top),
            ]
        }
        "B" => {
            let collar_w = r_in + (r_out - r_in) * 0.55;
            vec![
                pos2(cx - r_in, ring_top - neck_h * 0.55),
                pos2(cx + r_in, ring_top - neck_h * 0.55),
                pos2(cx + collar_w, ring_top),
                pos2(cx - collar_w, ring_top),
            ]
        }
        _ => {
            let weld_w = r_in + (r_out - r_in) * 0.35;
            vec![
                pos2(cx - r_in * 0.9, ring_top - neck_h * 0.35),
                pos2(cx + r_in * 0.9, ring_top - neck_h * 0.35),
                pos2(cx + weld_w, ring_top),
                pos2(cx - weld_w, ring_top),
            ]
        }
    };
    super::primitives::draw_section_hatch_polygon(painter, &neck_shape, 6.0, false, &pal);
    // 中心轴
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, top_y - 12.0),
        pos2(cx, base_y + 8.0),
        pal.centerline,
    );
    // 总高 H 尺寸
    super::primitives::draw_dim_v_labeled(
        painter,
        ring_top - neck_h,
        base_y,
        cx + r_out + 6.0,
        cx + r_out + 12.0,
        rect.right() - 30.0,
        &format!("H={:.0}", p.total_height_mm),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        format!("剖视图（轴向截面）C={:.0}", p.thickness_mm),
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 视镜俯视图：法兰圆 + 视窗（圆 / 长圆）+ 螺栓分布
fn draw_sight_glass_top(painter: &Painter, rect: Rect, oblong: bool, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let r_out = (rect.height() * 0.36).clamp(30.0, 58.0);
    let r_win = r_out * 0.52;
    let glass_fill = Color32::from_rgba_premultiplied(92, 206, 232, 70);

    painter.circle_stroke(pos2(cx, cy), r_out, Stroke::new(2.0, pal.primary_line));
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx - r_out - 8.0, cy),
        pos2(cx + r_out + 8.0, cy),
        pal.centerline,
    );
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, cy - r_out - 8.0),
        pos2(cx, cy + r_out + 8.0),
        pal.centerline,
    );
    if oblong {
        // 长圆视窗：两半圆 + 平行线（视窗长按 DN 比例换算屏宽）
        let half_len =
            ((p.slot_length_mm as f32) * 0.5 * (r_out / ((p.dn_mm.max(1.0) as f32) * 3.0)))
                .clamp(r_win * 0.6, r_out * 0.66);
        let w = r_win * 0.62;
        painter.rect_filled(
            Rect::from_min_max(pos2(cx - half_len, cy - w), pos2(cx + half_len, cy + w)),
            w,
            glass_fill,
        );
        painter.line_segment(
            [pos2(cx - half_len, cy - w), pos2(cx + half_len, cy - w)],
            Stroke::new(1.4, pal.secondary_line),
        );
        painter.line_segment(
            [pos2(cx - half_len, cy + w), pos2(cx + half_len, cy + w)],
            Stroke::new(1.4, pal.secondary_line),
        );
        painter.circle_stroke(
            pos2(cx - half_len, cy),
            w,
            Stroke::new(1.4, pal.secondary_line),
        );
        painter.circle_stroke(
            pos2(cx + half_len, cy),
            w,
            Stroke::new(1.4, pal.secondary_line),
        );
        painter.text(
            pos2(rect.left() + 8.0, rect.top() + 10.0),
            Align2::LEFT_TOP,
            format!("俯视图（长圆形，视窗长 {:.0}）", p.slot_length_mm),
            FontId::proportional(11.0),
            pal.text_accent,
        );
    } else {
        painter.circle_filled(pos2(cx, cy), r_win, glass_fill);
        painter.circle_stroke(pos2(cx, cy), r_win, Stroke::new(1.4, pal.secondary_line));
        painter.text(
            pos2(rect.left() + 8.0, rect.top() + 10.0),
            Align2::LEFT_TOP,
            "俯视图（圆形视窗）",
            FontId::proportional(11.0),
            pal.text_accent,
        );
    }
    // 4 / 8 螺栓分布
    let r_bolt = r_out * 0.86;
    let n = if oblong { 8 } else { 4 };
    for i in 0..n {
        let a = std::f32::consts::TAU * (i as f32) / n as f32;
        painter.circle_stroke(
            pos2(cx + r_bolt * a.cos(), cy + r_bolt * a.sin()),
            2.8,
            Stroke::new(1.0, pal.text_main),
        );
    }
}

/// 视镜剖视图：法兰环 + 短颈 + 玻璃板 + 壳体壁 + 外伸高度尺寸
fn draw_sight_glass_section(painter: &Painter, rect: Rect, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x - 6.0;
    let base_y = rect.bottom() - 34.0;
    let flg_y = rect.top() + 40.0;
    let neck_w = 14.0_f32;
    let flg_w = 26.0_f32;
    let glass_fill = Color32::from_rgba_premultiplied(92, 206, 232, 90);

    // 法兰环（剖切）
    let ring = vec![
        pos2(cx - flg_w, flg_y),
        pos2(cx + flg_w, flg_y),
        pos2(cx + flg_w, flg_y + 12.0),
        pos2(cx - flg_w, flg_y + 12.0),
    ];
    super::primitives::draw_section_hatch_polygon(painter, &ring, 6.0, false, &pal);
    // 短颈（两端竖壁）
    painter.line_segment(
        [pos2(cx - neck_w, flg_y + 12.0), pos2(cx - neck_w, base_y)],
        Stroke::new(1.6, pal.secondary_line),
    );
    painter.line_segment(
        [pos2(cx + neck_w, flg_y + 12.0), pos2(cx + neck_w, base_y)],
        Stroke::new(1.6, pal.secondary_line),
    );
    // 玻璃板（水平填充板）
    painter.rect_filled(
        Rect::from_min_max(
            pos2(cx - flg_w + 4.0, flg_y + 2.0),
            pos2(cx + flg_w - 4.0, flg_y + 7.0),
        ),
        0.0,
        glass_fill,
    );
    // 壳体壁（底部横线）
    painter.line_segment(
        [pos2(cx - 34.0, base_y), pos2(cx + 34.0, base_y)],
        Stroke::new(2.0, pal.primary_line),
    );
    // 中心轴
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, flg_y - 12.0),
        pos2(cx, base_y + 8.0),
        pal.centerline,
    );
    // 外伸高度尺寸
    super::primitives::draw_dim_v_labeled(
        painter,
        flg_y,
        base_y,
        cx + flg_w + 4.0,
        cx + flg_w + 10.0,
        rect.right() - 32.0,
        &format!("H={:.0}", p.projection_mm),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        format!("剖视图（PN{:.1}）", p.pn_mpa),
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 人孔俯视图：法兰外圆 + 筒节内圆 + 螺栓中心圆点划 + n 孔分布 + 十字中心线 + D 尺寸
fn draw_manhole_top(painter: &Painter, rect: Rect, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x;
    let cy = rect.center().y;
    let r_out = (rect.height() * 0.40).clamp(36.0, 64.0);
    let scale = r_out / p.flange_od_mm.max(1.0) as f32;
    let r_in = ((p.dn_mm as f32) * 0.5 * scale).max(8.0);
    painter.circle_stroke(pos2(cx, cy), r_out, Stroke::new(2.0, pal.primary_line));
    painter.circle_stroke(pos2(cx, cy), r_in, Stroke::new(1.4, pal.secondary_line));
    if p.has_repad {
        // 补强圈外径示意（点划虚环）
        let r_pad = (r_out * 1.16).min(rect.width() * 0.46);
        let n = 24;
        for i in 0..n {
            if i % 2 == 0 {
                let a0 = std::f32::consts::TAU * i as f32 / n as f32;
                let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32;
                painter.line_segment(
                    [
                        pos2(cx + r_pad * a0.cos(), cy + r_pad * a0.sin()),
                        pos2(cx + r_pad * a1.cos(), cy + r_pad * a1.sin()),
                    ],
                    Stroke::new(0.9, pal.dim_line),
                );
            }
        }
    }
    // 螺栓中心圆（点划）与 n 孔分布
    let r_bcd = (r_out * 0.86).clamp(r_in + 8.0, r_out - 5.0);
    let n = 24;
    for i in 0..n {
        if i % 2 == 1 {
            let a0 = std::f32::consts::TAU * (i - 1) as f32 / n as f32;
            let a1 = std::f32::consts::TAU * i as f32 / n as f32;
            painter.line_segment(
                [
                    pos2(cx + r_bcd * a0.cos(), cy + r_bcd * a0.sin()),
                    pos2(cx + r_bcd * a1.cos(), cy + r_bcd * a1.sin()),
                ],
                Stroke::new(0.8, pal.dim_line),
            );
        }
    }
    let holes = p.bolt_count.max(12);
    for i in 0..holes {
        let a = std::f32::consts::TAU * (i as f32) / holes as f32;
        painter.circle_stroke(
            pos2(cx + r_bcd * a.cos(), cy + r_bcd * a.sin()),
            3.0,
            Stroke::new(1.1, pal.text_main),
        );
    }
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx - r_out - 10.0, cy),
        pos2(cx + r_out + 10.0, cy),
        pal.centerline,
    );
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, cy - r_out - 10.0),
        pos2(cx, cy + r_out + 10.0),
        pal.centerline,
    );
    super::primitives::draw_dim_h_labeled(
        painter,
        cx - r_out,
        cx + r_out,
        cy + r_out,
        cy + r_out,
        rect.bottom() - 16.0,
        &format!("D={:.0}", p.flange_od_mm),
        false,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        format!("俯视图（平面）{}×{}", p.bolt_count, p.bolt_label),
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

/// 人孔剖视图：法兰环剖面 + 筒节短颈 + 盖板 + 壳体壁 + 补强圈 + H1 尺寸
fn draw_manhole_section(painter: &Painter, rect: Rect, p: &TypeDiagramParams) {
    let pal = canvas(painter, rect);
    let cx = rect.center().x - 8.0;
    let base_y = rect.bottom() - 36.0;
    let flg_y = rect.top() + 42.0;
    let neck_hw = 18.0_f32;
    let flg_hw = neck_hw + 13.0;

    // 法兰环（剖切填充）
    let ring = vec![
        pos2(cx - flg_hw, flg_y),
        pos2(cx + flg_hw, flg_y),
        pos2(cx + flg_hw, flg_y + 11.0),
        pos2(cx - flg_hw, flg_y + 11.0),
    ];
    super::primitives::draw_section_hatch_polygon(painter, &ring, 6.0, false, &pal);
    // 密封面突面（FF 全平面不画突起）
    if !p.facing.eq_ignore_ascii_case("FF") {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(cx - flg_hw + 3.0, flg_y - 4.0),
                pos2(cx + flg_hw - 3.0, flg_y),
            ),
            0.0,
            pal.section_fill,
        );
    }
    // 盖板（盲盖示意）
    painter.rect_filled(
        Rect::from_min_max(
            pos2(cx - flg_hw + 2.0, flg_y - 12.0),
            pos2(cx + flg_hw - 2.0, flg_y - 4.5),
        ),
        0.0,
        pal.section_fill,
    );
    painter.line_segment(
        [
            pos2(cx - flg_hw + 2.0, flg_y - 12.0),
            pos2(cx + flg_hw - 2.0, flg_y - 12.0),
        ],
        Stroke::new(1.5, pal.secondary_line),
    );
    // 筒节短颈两端竖壁
    painter.line_segment(
        [pos2(cx - neck_hw, flg_y + 11.0), pos2(cx - neck_hw, base_y)],
        Stroke::new(1.7, pal.primary_line),
    );
    painter.line_segment(
        [pos2(cx + neck_hw, flg_y + 11.0), pos2(cx + neck_hw, base_y)],
        Stroke::new(1.7, pal.primary_line),
    );
    // 壳体壁（底部横线）与补强圈加厚段
    painter.line_segment(
        [pos2(cx - 46.0, base_y), pos2(cx + 46.0, base_y)],
        Stroke::new(2.2, pal.primary_line),
    );
    if p.has_repad {
        painter.line_segment(
            [
                pos2(cx - neck_hw - 10.0, base_y - 7.0),
                pos2(cx + neck_hw + 10.0, base_y - 7.0),
            ],
            Stroke::new(1.6, pal.highlight_line),
        );
    }
    // 中心轴与 H1 尺寸
    super::primitives::draw_axis_centerline(
        painter,
        pos2(cx, flg_y - 16.0),
        pos2(cx, base_y + 8.0),
        pal.centerline,
    );
    super::primitives::draw_dim_v_labeled(
        painter,
        flg_y,
        base_y,
        cx + flg_hw + 4.0,
        cx + flg_hw + 10.0,
        rect.right() - 32.0,
        &format!("H1={:.0}", p.projection_mm),
        true,
        &pal,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        format!("剖视图（PN{:.1}·{}）", p.pn_mpa, p.manhole_open_dir),
        FontId::proportional(11.0),
        pal.text_accent,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Painter, Rect, Vec2};

    /// 三视图页签：名称与索引环转（正视 → 俯视 → 剖视 → 正视）
    #[test]
    fn type_picker_view_cycles_front_top_section() {
        assert_eq!(TypePickerView::Front.label(), "正视");
        assert_eq!(TypePickerView::Top.label(), "俯视");
        assert_eq!(TypePickerView::Section.label(), "剖视");
        assert_eq!(TypePickerView::Front.next(), TypePickerView::Top);
        assert_eq!(TypePickerView::Top.next(), TypePickerView::Section);
        assert_eq!(TypePickerView::Section.next(), TypePickerView::Front);
        assert_eq!(TypePickerView::from_index(2), TypePickerView::Section);
        assert_eq!(TypePickerView::ALL.len(), 3);
    }

    /// 鞍座 / 设备法兰 / 视镜三种型式 × 三视图全部参数化绘制不 panic
    #[test]
    fn all_kinds_all_views_render_without_panic() -> Result<(), String> {
        let ctx = Context::default();
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 300.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |_ui| {
                let painter = Painter::new(
                    ctx.clone(),
                    egui::LayerId::new(egui::Order::Background, egui::Id::unique("t")),
                    Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(420.0, 300.0)),
                );
                let rect = Rect::from_min_size(pos2(4.0, 4.0), Vec2::new(412.0, 292.0));
                let kinds = [
                    TypeDiagramKind::Saddle {
                        series: "BI".to_string(),
                    },
                    TypeDiagramKind::Saddle {
                        series: "BII".to_string(),
                    },
                    TypeDiagramKind::VesselFlange {
                        code: "WN".to_string(),
                    },
                    TypeDiagramKind::SightGlass { oblong: true },
                    TypeDiagramKind::Manhole {
                        series: "21518".to_string(),
                    },
                    TypeDiagramKind::Manhole {
                        series: String::new(),
                    },
                ];
                for kind in &kinds {
                    for view in TypePickerView::ALL {
                        draw_type_picker_diagram(
                            &painter,
                            rect,
                            kind,
                            view,
                            &TypeDiagramParams {
                                dn_mm: 1000.0,
                                wrap_angle_deg: 120.0,
                                center_height_mm: 700.0,
                                base_width_mm: 170.0,
                                projection_mm: 300.0,
                                slot_length_mm: 250.0,
                                angle_deg: 180.0,
                                pn_mpa: 1.6,
                                facing: "RF".to_string(),
                                flange_od_mm: 1330.0,
                                bolt_circle_mm: 1250.0,
                                thickness_mm: 60.0,
                                total_height_mm: 80.0,
                                bolt_count: 32,
                                bolt_label: "M24".to_string(),
                                stud_len_mm: 120.0,
                                manhole_mechanism: "回转盖".to_string(),
                                manhole_open_dir: "垂直左开".to_string(),
                                has_repad: true,
                            },
                        );
                    }
                }
            });
            out.textures_delta.clear();
        }
        Ok(())
    }

    /// 退化参数（零值）绘制不 panic（防御 DN/包角未选时的初始帧）
    #[test]
    fn degenerate_params_render_without_panic() {
        let ctx = Context::default();
        let raw = egui::RawInput::default();
        let mut out = ctx.run_ui(raw, |_ui| {
            let painter = Painter::new(
                ctx.clone(),
                egui::LayerId::new(egui::Order::Background, egui::Id::unique("t")),
                Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(200.0, 150.0)),
            );
            let rect = Rect::from_min_size(pos2(2.0, 2.0), Vec2::new(196.0, 146.0));
            for kind in [
                TypeDiagramKind::Saddle {
                    series: "A".to_string(),
                },
                TypeDiagramKind::VesselFlange {
                    code: "A".to_string(),
                },
                TypeDiagramKind::SightGlass { oblong: false },
                TypeDiagramKind::Manhole {
                    series: "21516".to_string(),
                },
            ] {
                for view in TypePickerView::ALL {
                    draw_type_picker_diagram(
                        &painter,
                        rect,
                        &kind,
                        view,
                        &TypeDiagramParams::default(),
                    );
                }
            }
        });
        out.textures_delta.clear();
    }
}
