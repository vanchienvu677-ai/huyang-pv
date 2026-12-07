//! 双轨 2D 预览逐帧离散缓存（per-frame discretization view cache）
//!
//! egui 即时模式每帧全量重绘图纸；本缓存不替代画布绘制（`canvas_2d` 仍为
//! 唯一绘制通道），而是把一次 [`CanvasTransform2D`] 视口下的图元离散结果
//! （屏幕线段 + 文字框）按 [`ViewCacheKey`] 键缓存复用，用于：
//! - 悬停命中测试：指针处就近实体（线段/文字框）反查图层与世界坐标；
//! - 状态栏遥测：命中/重建计数（同键逐帧零重离散）。
//!
//! 键覆盖全部影响离散结果的因子：图纸内容指纹（FNV-1a 摘要）、轨道/页签/页码、
//! 缩放档位（log2 量化，约 9% 内缩放不失效）、视口档位（64px 量化）、图层掩码、
//! 深色底与单色打印开关。任一因子变化即整体重建（单槽缓存，只保留最近一帧）。
//!
//! 体量熔断：单帧缓存线段上限 [`MAX_CACHED_SEGMENTS`]，超大图只保留前段离散
//! 结果并标记截断（命中测试在该帧退化为部分覆盖，不卡顿不崩溃）。

use egui::{Pos2, Rect};
use pv_engine::{DrawingSheet, Entity2D};
use pv_export::layout_ir::{DrawingTrack, text_obstacle_rect};
use pv_ui_kit::canvas_2d::{CanvasTransform2D, LayerMask};

/// 单帧离散线段缓存上限（熔断阈值，防超大图内存失控）
pub(crate) const MAX_CACHED_SEGMENTS: usize = 80_000;

/// 缩放档位量化步数（每倍频程 8 档，约 9% 内缩放复用同帧）
const ZOOM_BUCKET_STEPS_PER_OCTAVE: f64 = 8.0;

/// 视口档位量化粒度（px）
const VIEWPORT_BUCKET_PX: f32 = 64.0;

/// 悬停命中判定半径（px）
pub const HIT_TEST_TOLERANCE_PX: f32 = 6.0;

/// 圆弧离散拟合最大弦段数（命中测试精度足够，远细于绘制端）
const ARC_HIT_CHORDS_MAX: usize = 48;

/// 整圆离散拟合弦段数
const CIRCLE_HIT_CHORDS: usize = 48;

/// FNV-1a 64 位摘要混入一个 u64
fn fnv_mix(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(0x01_00_00_00_01_b3)
}

/// 浮点量化到 0.01mm 网格后取位模式（消除浮点抖动）
fn quant_bits(v: f64) -> u64 {
    (v * 100.0).round().to_bits()
}

/// 缩放档位：log2 域量化，倍频程内 8 档
#[must_use]
pub fn zoom_bucket(zoom: f32) -> i64 {
    (f64::from(zoom).max(1e-3).log2() * ZOOM_BUCKET_STEPS_PER_OCTAVE).round() as i64
}

/// 视口档位：宽高按 64px 量化
#[must_use]
pub fn viewport_bucket(viewport: Rect) -> (i32, i32) {
    (
        (viewport.width() / VIEWPORT_BUCKET_PX).round() as i32,
        (viewport.height() / VIEWPORT_BUCKET_PX).round() as i32,
    )
}

/// 图纸内容指纹：FNV-1a 逐图元摘要（坐标量化 0.01mm，文字含内容字节）
#[must_use]
pub fn fingerprint_sheet(sheet: &DrawingSheet) -> u64 {
    let mut h = fnv_mix(0xcbf2_9ce4_8422_2325, quant_bits(sheet.paper_width_mm));
    h = fnv_mix(h, quant_bits(sheet.paper_height_mm));
    h = fnv_mix(h, quant_bits(sheet.scale));
    h = fnv_mix(h, sheet.entities.len() as u64);
    for e in &sheet.entities {
        match e {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                ..
            } => {
                h = fnv_mix(h, 1);
                h = fnv_mix(h, layer_hash(layer));
                h = fnv_mix(h, quant_bits(*x1));
                h = fnv_mix(h, quant_bits(*y1));
                h = fnv_mix(h, quant_bits(*x2));
                h = fnv_mix(h, quant_bits(*y2));
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                h = fnv_mix(h, 2);
                h = fnv_mix(h, layer_hash(layer));
                h = fnv_mix(h, quant_bits(*cx));
                h = fnv_mix(h, quant_bits(*cy));
                h = fnv_mix(h, quant_bits(*radius));
                h = fnv_mix(h, quant_bits(*start_angle_deg));
                h = fnv_mix(h, quant_bits(*end_angle_deg));
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
                ..
            } => {
                h = fnv_mix(h, 3);
                h = fnv_mix(h, layer_hash(layer));
                h = fnv_mix(h, quant_bits(*cx));
                h = fnv_mix(h, quant_bits(*cy));
                h = fnv_mix(h, quant_bits(*radius));
            }
            Entity2D::Polyline { layer, points, .. } => {
                h = fnv_mix(h, 4);
                h = fnv_mix(h, layer_hash(layer));
                h = fnv_mix(h, points.len() as u64);
                for (px, py) in points {
                    h = fnv_mix(h, quant_bits(*px));
                    h = fnv_mix(h, quant_bits(*py));
                }
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                rotation_deg,
                content,
                ..
            } => {
                h = fnv_mix(h, 5);
                h = fnv_mix(h, layer_hash(layer));
                h = fnv_mix(h, quant_bits(*x));
                h = fnv_mix(h, quant_bits(*y));
                h = fnv_mix(h, quant_bits(*height));
                h = fnv_mix(h, quant_bits(*rotation_deg));
                for b in content.bytes() {
                    h = fnv_mix(h, u64::from(b));
                }
            }
        }
    }
    h
}

/// 图层名摘要（逐字节 FNV，与坐标混入同一摘要流）
fn layer_hash(layer: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in layer.bytes() {
        h = fnv_mix(h, u64::from(b));
    }
    h
}

/// 视图缓存键构建上下文（收拢预览状态要素，避免超长参数列表）
#[derive(Debug, Clone, Copy)]
pub struct ViewCacheKeyContext {
    /// 当前轨道（A 工程图 / B 车间生产图）
    pub track: DrawingTrack,
    /// 图册页签索引与页码索引
    pub sheet_idx: usize,
    pub page_idx: usize,
    /// 当前缩放
    pub zoom: f32,
    /// 视口屏幕矩形
    pub viewport: Rect,
    /// 图层显隐掩码
    pub layer_mask: LayerMask,
    /// 深色底开关
    pub dark_bg: bool,
    /// 单色打印开关
    pub monochrome: bool,
}

/// 双轨 2D 预览逐帧离散缓存键（覆盖全部影响离散结果的因子）
#[derive(Debug, Clone, PartialEq)]
pub struct ViewCacheKey {
    /// 图纸内容指纹（FNV-1a）
    pub fingerprint: u64,
    /// 当前轨道（A 工程图 / B 车间生产图）
    pub track: DrawingTrack,
    /// 图册页签索引与页码索引
    pub sheet_idx: usize,
    pub page_idx: usize,
    /// 缩放档位（log2 量化）
    pub zoom_bucket: i64,
    /// 视口档位（64px 量化宽高）
    pub viewport_bucket: (i32, i32),
    /// 图层显隐掩码位
    pub layer_mask_bits: u16,
    /// 深色底开关
    pub dark_bg: bool,
    /// 单色打印开关
    pub monochrome: bool,
}

impl ViewCacheKey {
    /// 从当前预览状态要素组装缓存键
    #[must_use]
    pub fn build(sheet: &DrawingSheet, ctx: ViewCacheKeyContext) -> Self {
        Self {
            fingerprint: fingerprint_sheet(sheet),
            track: ctx.track,
            sheet_idx: ctx.sheet_idx,
            page_idx: ctx.page_idx,
            zoom_bucket: zoom_bucket(ctx.zoom),
            viewport_bucket: viewport_bucket(ctx.viewport),
            layer_mask_bits: ctx.layer_mask.0,
            dark_bg: ctx.dark_bg,
            monochrome: ctx.monochrome,
        }
    }
}

/// 缓存线段（屏幕坐标用于命中距离，世界坐标用于反查汇报）
#[derive(Debug, Clone, Copy)]
pub struct CachedSegment {
    /// 图层名索引（驻留于 [`CachedViewFrame::layer_names`]）
    pub layer_idx: u32,
    pub a: Pos2,
    pub b: Pos2,
    pub world_a: [f64; 2],
    pub world_b: [f64; 2],
}

/// 缓存文字框（屏幕包围盒用于包含命中，内容用于悬停提示）
#[derive(Debug, Clone)]
pub struct CachedTextBox {
    pub layer_idx: u32,
    pub screen_rect: Rect,
    pub content: String,
}

/// 悬停命中结果
#[derive(Debug, Clone)]
pub struct CacheHit {
    /// 命中种类汇报名（线段 / 圆弧 / 文字）
    pub kind: &'static str,
    /// 图层名
    pub layer: String,
    /// 命中处世界坐标（mm）
    pub world: [f64; 2],
    /// 命中文字内容（仅文字框命中时非空）
    pub content: Option<String>,
}

/// 单帧离散结果：屏幕线段 + 文字框（含图层名驻留表与截断标记）
#[derive(Debug, Clone)]
pub struct CachedViewFrame {
    pub viewport: Rect,
    pub transform: CanvasTransform2D,
    pub layer_names: Vec<String>,
    pub segments: Vec<CachedSegment>,
    pub texts: Vec<CachedTextBox>,
    /// 线段超出 [`MAX_CACHED_SEGMENTS`] 被截断（命中测试部分覆盖）
    pub truncated: bool,
}

impl CachedViewFrame {
    /// 按给定视口变换离散整张图纸（跳过掩码隐藏图层，超量熔断截断）
    #[must_use]
    pub fn build(
        sheet: &DrawingSheet,
        transform: CanvasTransform2D,
        viewport: Rect,
        mask: LayerMask,
    ) -> Self {
        let mut layer_names: Vec<String> = Vec::new();
        let mut segments: Vec<CachedSegment> = Vec::new();
        let mut texts: Vec<CachedTextBox> = Vec::new();
        let mut truncated = false;
        let layer_idx = |names: &mut Vec<String>, layer: &str| -> u32 {
            if let Some(idx) = names.iter().position(|n| n == layer) {
                idx as u32
            } else {
                names.push(layer.to_string());
                (names.len() - 1) as u32
            }
        };
        for e in &sheet.entities {
            let layer = e.layer();
            if !mask.is_visible_name(layer) {
                continue;
            }
            match e {
                Entity2D::Line { x1, y1, x2, y2, .. } => {
                    if segments.len() >= MAX_CACHED_SEGMENTS {
                        truncated = true;
                        break;
                    }
                    let idx = layer_idx(&mut layer_names, layer);
                    segments.push(CachedSegment {
                        layer_idx: idx,
                        a: transform.world_to_screen([*x1, *y1]),
                        b: transform.world_to_screen([*x2, *y2]),
                        world_a: [*x1, *y1],
                        world_b: [*x2, *y2],
                    });
                }
                Entity2D::Arc {
                    cx,
                    cy,
                    radius,
                    start_angle_deg,
                    end_angle_deg,
                    ..
                } => {
                    let sweep = (end_angle_deg - start_angle_deg).rem_euclid(360.0);
                    let sweep = if sweep <= 1e-7 { 360.0 } else { sweep };
                    let chord_count = ((sweep / 8.0).ceil() as usize)
                        .clamp(1, ARC_HIT_CHORDS_MAX)
                        .min(MAX_CACHED_SEGMENTS.saturating_sub(segments.len()));
                    if chord_count == 0 {
                        truncated = true;
                        break;
                    }
                    let idx = layer_idx(&mut layer_names, layer);
                    let mut prev = arc_point(*cx, *cy, *radius, *start_angle_deg);
                    for step in 1..=chord_count {
                        let ang = start_angle_deg + sweep * step as f64 / chord_count as f64;
                        let next = arc_point(*cx, *cy, *radius, ang);
                        if segments.len() >= MAX_CACHED_SEGMENTS {
                            truncated = true;
                            break;
                        }
                        segments.push(CachedSegment {
                            layer_idx: idx,
                            a: transform.world_to_screen(prev),
                            b: transform.world_to_screen(next),
                            world_a: prev,
                            world_b: next,
                        });
                        prev = next;
                    }
                    if truncated {
                        break;
                    }
                }
                Entity2D::Circle { cx, cy, radius, .. } => {
                    if segments.len() + CIRCLE_HIT_CHORDS > MAX_CACHED_SEGMENTS {
                        truncated = true;
                        break;
                    }
                    let idx = layer_idx(&mut layer_names, layer);
                    let mut prev = arc_point(*cx, *cy, *radius, 0.0);
                    for step in 1..=CIRCLE_HIT_CHORDS {
                        let ang = 360.0 * step as f64 / CIRCLE_HIT_CHORDS as f64;
                        let next = arc_point(*cx, *cy, *radius, ang);
                        segments.push(CachedSegment {
                            layer_idx: idx,
                            a: transform.world_to_screen(prev),
                            b: transform.world_to_screen(next),
                            world_a: prev,
                            world_b: next,
                        });
                        prev = next;
                    }
                }
                Entity2D::Polyline { points, .. } => {
                    let need = points.len().saturating_sub(1);
                    if segments.len() + need > MAX_CACHED_SEGMENTS {
                        truncated = true;
                        break;
                    }
                    let idx = layer_idx(&mut layer_names, layer);
                    for win in points.windows(2) {
                        let (ax, ay) = win[0];
                        let (bx, by) = win[1];
                        segments.push(CachedSegment {
                            layer_idx: idx,
                            a: transform.world_to_screen([ax, ay]),
                            b: transform.world_to_screen([bx, by]),
                            world_a: [ax, ay],
                            world_b: [bx, by],
                        });
                    }
                }
                Entity2D::Text {
                    x,
                    y,
                    height,
                    rotation_deg,
                    align,
                    content,
                    ..
                } => {
                    if content.trim().is_empty() {
                        continue;
                    }
                    let world_rect =
                        text_obstacle_rect(*x, *y, *height, *rotation_deg, *align, content);
                    let p_bl = transform.world_to_screen([world_rect.x, world_rect.y]);
                    let p_tr = transform.world_to_screen([
                        world_rect.x + world_rect.w,
                        world_rect.y + world_rect.h,
                    ]);
                    let idx = layer_idx(&mut layer_names, layer);
                    texts.push(CachedTextBox {
                        layer_idx: idx,
                        screen_rect: Rect::from_two_pos(p_bl, p_tr),
                        content: content.clone(),
                    });
                }
            }
        }
        Self {
            viewport,
            transform,
            layer_names,
            segments,
            texts,
            truncated,
        }
    }

    /// 悬停命中测试：文字框优先（包含判定），其次最近线段（距离 ≤ 容差）。
    /// 文字按绘制次序后者优先（叠字时命中最上层）。
    #[must_use]
    pub fn hit_test(&self, pos: Pos2, tolerance_px: f32) -> Option<CacheHit> {
        if !self.viewport.contains(pos) {
            return None;
        }
        for box_hit in self.texts.iter().rev() {
            if box_hit.screen_rect.contains(pos) {
                return Some(CacheHit {
                    kind: "文字",
                    layer: self
                        .layer_names
                        .get(box_hit.layer_idx as usize)
                        .cloned()
                        .unwrap_or_default(),
                    world: self.transform.screen_to_world(pos),
                    content: Some(box_hit.content.clone()),
                });
            }
        }
        let t2 = f64::from(tolerance_px * tolerance_px);
        let mut best: Option<(f64, &CachedSegment)> = None;
        for seg in &self.segments {
            let d2 = point_segment_distance_sq(pos, seg.a, seg.b);
            if d2 <= t2 && best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, seg));
            }
        }
        best.map(|(_, seg)| CacheHit {
            kind: "线段",
            layer: self
                .layer_names
                .get(seg.layer_idx as usize)
                .cloned()
                .unwrap_or_default(),
            world: self.transform.screen_to_world(pos),
            content: None,
        })
    }
}

/// 圆弧/整圆上的点（世界坐标，角度度制，逆时针）
#[must_use]
fn arc_point(cx: f64, cy: f64, radius: f64, angle_deg: f64) -> [f64; 2] {
    let rad = angle_deg.to_radians();
    [cx + radius * rad.cos(), cy + radius * rad.sin()]
}

/// 点到线段距离平方（屏幕像素域）
#[must_use]
fn point_segment_distance_sq(p: Pos2, a: Pos2, b: Pos2) -> f64 {
    let (px, py) = (f64::from(p.x), f64::from(p.y));
    let (ax, ay) = (f64::from(a.x), f64::from(a.y));
    let (bx, by) = (f64::from(b.x), f64::from(b.y));
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-12 {
        return (px - ax).hypot(py - ay) * (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
    let (cx, cy) = (ax + dx * t, ay + dy * t);
    (px - cx) * (px - cx) + (py - cy) * (py - cy)
}

/// 双轨 2D 预览单槽逐帧离散缓存（命中/重建计数遥测）
#[derive(Debug, Clone, Default)]
pub struct PreviewViewCache {
    entry: Option<(ViewCacheKey, std::sync::Arc<CachedViewFrame>)>,
    /// 同键命中次数（逐帧复用不重离散）
    pub hit_count: u64,
    /// 实际重建次数（键变化才发生）
    pub rebuild_count: u64,
    /// 最近一次重建时图纸图元数
    pub last_rebuild_entities: usize,
}

impl PreviewViewCache {
    /// 取当前键的离散帧：命中则直接复用，未命中才按图元重离散并入库
    pub fn frame_for(
        &mut self,
        key: ViewCacheKey,
        sheet: &DrawingSheet,
        transform: CanvasTransform2D,
        viewport: Rect,
        mask: LayerMask,
    ) -> std::sync::Arc<CachedViewFrame> {
        if let Some((cached_key, frame)) = &self.entry
            && *cached_key == key
        {
            self.hit_count += 1;
            return std::sync::Arc::clone(frame);
        }
        let frame = std::sync::Arc::new(CachedViewFrame::build(sheet, transform, viewport, mask));
        self.last_rebuild_entities = sheet.entities.len();
        self.rebuild_count += 1;
        self.entry = Some((key, std::sync::Arc::clone(&frame)));
        frame
    }

    /// 状态栏遥测摘要
    #[must_use]
    pub fn stats_line(&self) -> String {
        format!(
            "离散缓存：命中 {} · 重建 {} · {} 图元",
            self.hit_count, self.rebuild_count, self.last_rebuild_entities
        )
    }

    /// 图册或文档切换时清空（防跨图册陈旧帧残留）
    pub fn reset(&mut self) {
        self.entry = None;
    }
}
