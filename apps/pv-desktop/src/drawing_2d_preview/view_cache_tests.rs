//! `view_cache` 双轨 2D 预览逐帧离散缓存专项单测：
//! 同键命中复用不重离散、指纹/缩放档位/图层掩码变化失效重建、悬停命中正确性、
//! 体量熔断截断标记与统计遥测。

use super::view_cache::*;
use egui::{Pos2, Rect, Vec2};
use pv_engine::{DrawingSheet, TextAlign};
use pv_export::layout_ir::DrawingTrack;
use pv_ui_kit::canvas_2d::{CanvasTransform2D, LayerMask};

/// 带一条水平中心线与一个文字的固定测试图纸（800×600 图幅）
fn sample_sheet() -> DrawingSheet {
    let mut sheet = DrawingSheet::new(800.0, 600.0, 1.0);
    sheet.add_line("PV_CENTER", 100.0, 300.0, 700.0, 300.0);
    sheet.add_line("PV_DIM", 100.0, 280.0, 700.0, 280.0);
    sheet.add_text(
        "PV_TEXT",
        400.0,
        310.0,
        3.5,
        0.0,
        TextAlign::Center,
        "障碍文字",
    );
    sheet
}

/// 标准视口与变换（1200×800 px 画布，zoom=1，无平移）
fn sample_viewport() -> Rect {
    Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1200.0, 800.0))
}

/// 组装与画布同源的 fit 变换
fn sample_transform(sheet: &DrawingSheet) -> CanvasTransform2D {
    CanvasTransform2D::fit(&sheet.extents, sample_viewport(), 18.0, 1.0, Vec2::ZERO)
}

/// 基础测试上下文（Engineering 轨第 0 页、zoom=1、全显掩码、亮色底、非单色）
fn base_ctx(viewport: Rect) -> ViewCacheKeyContext {
    ViewCacheKeyContext {
        track: DrawingTrack::Engineering,
        sheet_idx: 0,
        page_idx: 0,
        zoom: 1.0,
        viewport,
        layer_mask: LayerMask::all(),
        dark_bg: false,
        monochrome: false,
    }
}

/// 同键二次请求必须命中复用（重建数保持 1，命中数递增）
#[test]
fn same_key_reuses_frame_without_rebuild() {
    let sheet = sample_sheet();
    let transform = sample_transform(&sheet);
    let key = ViewCacheKey::build(&sheet, base_ctx(sample_viewport()));
    let mut cache = PreviewViewCache::default();
    let f1 = cache.frame_for(
        key.clone(),
        &sheet,
        transform,
        sample_viewport(),
        LayerMask::all(),
    );
    let f2 = cache.frame_for(key, &sheet, transform, sample_viewport(), LayerMask::all());
    assert_eq!(cache.rebuild_count, 1, "同键不得重离散");
    assert_eq!(cache.hit_count, 1);
    assert!(std::sync::Arc::ptr_eq(&f1, &f2), "复用必须返回同一帧");
    assert!(!f1.truncated);
    assert!(f1.segments.len() >= 2, "两条直线须离散为线段");
    assert_eq!(f1.texts.len(), 1, "文字须离散为文字框");
    assert!(cache.stats_line().contains("命中 1"));
}

/// 图纸内容指纹变化（改一条线坐标）必须触发重建
#[test]
fn fingerprint_change_invalidates() {
    let mut sheet = sample_sheet();
    let transform = sample_transform(&sheet);
    let build_key = |s: &DrawingSheet| ViewCacheKey::build(s, base_ctx(sample_viewport()));
    let mut cache = PreviewViewCache::default();
    let k1 = build_key(&sheet);
    let fingerprint_before = k1.fingerprint;
    cache.frame_for(k1, &sheet, transform, sample_viewport(), LayerMask::all());
    sheet.add_line("PV_OUTLINE", 50.0, 50.0, 120.0, 50.0);
    let k2 = build_key(&sheet);
    assert_ne!(fingerprint_before, k2.fingerprint, "内容变化必须改变指纹");
    cache.frame_for(k2, &sheet, transform, sample_viewport(), LayerMask::all());
    assert_eq!(cache.rebuild_count, 2);
    assert_eq!(cache.hit_count, 0);
}

/// 缩放档位：约 ±4% 内缩放复用同帧，跨档重建
#[test]
fn zoom_bucket_quantization() {
    assert_eq!(zoom_bucket(1.0), zoom_bucket(1.03), "±4% 内缩放同档");
    assert_eq!(zoom_bucket(0.97), zoom_bucket(1.03), "±4% 内同档");
    assert_ne!(zoom_bucket(0.95), zoom_bucket(1.05), "跨半档边界分属两档");
    assert_ne!(zoom_bucket(1.0), zoom_bucket(1.3), "跨倍频档位须变化");
    assert_ne!(zoom_bucket(1.0), zoom_bucket(2.0));

    let sheet = sample_sheet();
    let key_same = ViewCacheKey::build(
        &sheet,
        ViewCacheKeyContext {
            zoom: 1.03,
            ..base_ctx(sample_viewport())
        },
    );
    let key_base = ViewCacheKey::build(&sheet, base_ctx(sample_viewport()));
    assert_eq!(key_base, key_same, "同档缩放键必须相等");
}

/// 图层掩码变化使缓存键失效；构建时隐藏图层的图元不进入离散结果
#[test]
fn layer_mask_change_invalidates_and_filters() {
    let sheet = sample_sheet();
    let transform = sample_transform(&sheet);
    let mut cache = PreviewViewCache::default();
    let k_all = ViewCacheKey::build(&sheet, base_ctx(sample_viewport()));
    let bits_all = k_all.layer_mask_bits;
    let frame_all = cache.frame_for(
        k_all,
        &sheet,
        transform,
        sample_viewport(),
        LayerMask::all(),
    );
    assert!(
        frame_all
            .segments
            .iter()
            .any(|s| frame_all.layer_names[s.layer_idx as usize] == "PV_CENTER"),
        "全显掩码下中心线必须入缓存"
    );

    let mut hide_center = LayerMask::all();
    if let Some(b) = pv_geom::drafting::BuiltinLayer::from_name("PV_CENTER") {
        hide_center.set_visible(b, false);
    }
    let k_hidden = ViewCacheKey::build(
        &sheet,
        ViewCacheKeyContext {
            layer_mask: hide_center,
            ..base_ctx(sample_viewport())
        },
    );
    assert_ne!(bits_all, k_hidden.layer_mask_bits);
    let frame_hidden = cache.frame_for(k_hidden, &sheet, transform, sample_viewport(), hide_center);
    assert_eq!(cache.rebuild_count, 2, "掩码变化必须重建");
    assert!(
        !frame_hidden
            .segments
            .iter()
            .any(|s| frame_hidden.layer_names[s.layer_idx as usize] == "PV_CENTER"),
        "隐藏图层不得进入离散结果"
    );
}

/// 悬停命中：线段就近命中反查图层与世界坐标；文字框包含命中带回内容
#[test]
fn hit_test_finds_segments_and_texts() {
    let sheet = sample_sheet();
    let transform = sample_transform(&sheet);
    let frame = CachedViewFrame::build(&sheet, transform, sample_viewport(), LayerMask::all());
    // 世界点 (400, 300) 落在中心线上：屏幕坐标经同源变换求得
    let on_center = transform.world_to_screen([400.0, 300.0]);
    let hit = frame.hit_test(on_center, HIT_TEST_TOLERANCE_PX);
    assert_eq!(
        hit.as_ref().map(|h| (h.kind, h.layer.as_str())),
        Some(("线段", "PV_CENTER")),
        "中心线上必须就近命中线段"
    );
    assert!(hit.as_ref().is_none_or(|h| h.content.is_none()));

    // 文字锚点中心：文字框内必命中文字且优先于线段
    let on_text = transform.world_to_screen([400.0, 311.5]);
    let text_hit = frame.hit_test(on_text, HIT_TEST_TOLERANCE_PX);
    assert_eq!(
        text_hit.as_ref().map(|h| h.kind),
        Some("文字"),
        "文字框内必须命中文字"
    );
    assert_eq!(
        text_hit.as_ref().and_then(|h| h.content.as_deref()),
        Some("障碍文字"),
        "文字命中须带回内容"
    );

    // 远离全部图元的图纸内空白处不命中
    let blank = transform.world_to_screen([150.0, 550.0]);
    assert!(
        frame.hit_test(blank, HIT_TEST_TOLERANCE_PX).is_none(),
        "空白处不得命中"
    );
    // 视口外指针直接拒绝
    assert!(frame.hit_test(Pos2::new(5000.0, 5000.0), 6.0).is_none());
}

/// 视口档位量化：64px 内变化复用同键
#[test]
fn viewport_bucket_quantization() {
    let v1 = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
    let v2 = Rect::from_min_size(Pos2::ZERO, Vec2::new(1216.0, 800.0));
    let v3 = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
    assert_eq!(viewport_bucket(v1), viewport_bucket(v2), "16px 变化同档");
    assert_ne!(viewport_bucket(v1), viewport_bucket(v3), "80px 变化跨档");
}

/// 图册页签/页码/轨道入键：任一变化即失效
#[test]
fn track_and_page_indices_in_key() {
    let sheet = sample_sheet();
    let k1 = ViewCacheKey::build(&sheet, base_ctx(sample_viewport()));
    let k2 = ViewCacheKey {
        page_idx: 1,
        ..k1.clone()
    };
    let k3 = ViewCacheKey {
        track: DrawingTrack::ShopFabrication,
        ..k1.clone()
    };
    let k4 = ViewCacheKey {
        dark_bg: true,
        ..k1
    };
    assert_ne!(k1, k2);
    assert_ne!(k1, k3);
    assert_ne!(k1, k4);
}

/// 超大图熔断：超过 MAX_CACHED_SEGMENTS 的离散截断并置位标记（不卡顿不崩溃）
#[test]
fn truncation_fuse_on_massive_sheet() {
    let mut sheet = DrawingSheet::new(2000.0, 2000.0, 1.0);
    for i in 0..90_000_u32 {
        let y = f64::from(i % 300) * 2.0;
        let x = f64::from(i / 300) * 2.0;
        sheet.add_line("PV_OUTLINE", x, y, x + 1.5, y + 1.0);
    }
    let transform = sample_transform(&sheet);
    let frame = CachedViewFrame::build(&sheet, transform, sample_viewport(), LayerMask::all());
    assert!(frame.truncated, "超大图必须截断");
    assert!(
        frame.segments.len() <= MAX_CACHED_SEGMENTS,
        "线段数不得超熔断上限"
    );
}
