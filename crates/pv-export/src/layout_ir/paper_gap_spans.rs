//! 纸面避让打断的参数区间与圆角度集合代数：Liang–Barsky 挖除补集、
//! `cosθ/sinθ` 区间精确解析、跨零归一与圆角度求交。供 [`super::paper_gaps`]
//! 直线/圆弧裁剪复用，全程无采样近似。

use super::paper::Rect2D;

/// 角度/参数比较容差
pub(super) const ANGLE_EPS_DEG: f64 = 1e-7;

/// 合并重叠/相接的参数区间并返回 `[0,1]` 内的保留（补）区间
#[must_use]
pub(super) fn complement_intervals(blocked: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = blocked
        .iter()
        .map(|&(a, b)| (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0)))
        .filter(|&(a, b)| b - a > 1e-9)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(spans.len());
    for (a, b) in spans {
        match merged.last_mut() {
            Some(last) if a <= last.1 + 1e-9 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let mut kept = Vec::with_capacity(merged.len() + 1);
    let mut cursor = 0.0_f64;
    for (a, b) in merged {
        if a > cursor + 1e-9 {
            kept.push((cursor, a));
        }
        cursor = cursor.max(b);
    }
    if cursor < 1.0 - 1e-9 {
        kept.push((cursor, 1.0));
    }
    kept
}

/// 圆角度集合代数：把 (start∈[0,360), len≤360) 规范区间拆为 [0,360) 内不分段片段
#[must_use]
pub(super) fn split_wrapped(start: f64, len: f64) -> Vec<(f64, f64)> {
    let s = start.rem_euclid(360.0);
    if len >= 360.0 - ANGLE_EPS_DEG {
        return vec![(0.0, 360.0)];
    }
    if s + len <= 360.0 + ANGLE_EPS_DEG {
        vec![(s, len)]
    } else {
        vec![(s, 360.0 - s), (0.0, s + len - 360.0)]
    }
}

/// 两组圆角度片段求交（输入均为 [0,360) 内非环绕片段）
#[must_use]
pub(super) fn spans_intersect(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(a0, al) in a {
        for &(b0, bl) in b {
            let s = a0.max(b0);
            let e = (a0 + al).min(b0 + bl);
            if e - s > ANGLE_EPS_DEG {
                out.push((s, e - s));
            }
        }
    }
    out
}

/// 圆角度片段整体平移（度），结果重新规范进 [0,360)
#[must_use]
pub(super) fn shift_spans(spans: &[(f64, f64)], delta_deg: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(s, l) in spans {
        out.extend(split_wrapped(s - delta_deg, l));
    }
    out
}

/// `cosθ ∈ [lo, hi]` 的圆角度集合（约束越界时给出空集/全集）
#[must_use]
pub(super) fn cos_between(lo: f64, hi: f64) -> Vec<(f64, f64)> {
    let lo = lo.clamp(-1.0, 1.0);
    let hi = hi.clamp(-1.0, 1.0);
    if lo > hi - ANGLE_EPS_DEG {
        return Vec::new();
    }
    if lo <= -1.0 + ANGLE_EPS_DEG && hi >= 1.0 - ANGLE_EPS_DEG {
        return vec![(0.0, 360.0)];
    }
    // cosθ ≥ lo：θ ∈ [−acos(lo), acos(lo)]（环绕）
    let ge = split_wrapped(-lo.acos().to_degrees(), 2.0 * lo.acos().to_degrees());
    // cosθ ≤ hi：θ ∈ [acos(hi), 360 − acos(hi)]（非环绕）
    let le = split_wrapped(hi.acos().to_degrees(), 360.0 - 2.0 * hi.acos().to_degrees());
    spans_intersect(&ge, &le)
}

/// `sinθ ∈ [lo, hi]` 的圆角度集合（约束越界时给出空集/全集）
#[must_use]
pub(super) fn sin_between(lo: f64, hi: f64) -> Vec<(f64, f64)> {
    let lo = lo.clamp(-1.0, 1.0);
    let hi = hi.clamp(-1.0, 1.0);
    if lo > hi - ANGLE_EPS_DEG {
        return Vec::new();
    }
    if lo <= -1.0 + ANGLE_EPS_DEG && hi >= 1.0 - ANGLE_EPS_DEG {
        return vec![(0.0, 360.0)];
    }
    // sinθ ≥ lo：θ ∈ [asin(lo), 180 − asin(lo)]（非环绕）
    let ge = split_wrapped(lo.asin().to_degrees(), 180.0 - 2.0 * lo.asin().to_degrees());
    // sinθ ≤ hi：θ ∈ [180 − asin(hi), 360 + asin(hi)]（环绕）
    let le = split_wrapped(
        180.0 - hi.asin().to_degrees(),
        180.0 + 2.0 * hi.asin().to_degrees(),
    );
    spans_intersect(&ge, &le)
}

/// 合并圆角度片段并返回 `[0, sweep)` 内的保留（补）片段
#[must_use]
pub(super) fn complement_spans(blocked: &[(f64, f64)], sweep: f64) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = blocked
        .iter()
        .flat_map(|&(s, l)| split_wrapped(s, l))
        .map(|(s, l)| (s, (s + l).min(sweep.max(s)) - s))
        .filter(|&(s, l)| l > ANGLE_EPS_DEG && s < sweep - ANGLE_EPS_DEG)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (s, l) in spans {
        match merged.last_mut() {
            Some(last) if s <= last.0 + last.1 + ANGLE_EPS_DEG => {
                last.1 = (last.0 + last.1).max(s + l) - last.0;
            }
            _ => merged.push((s, l)),
        }
    }
    let mut kept = Vec::new();
    let mut cursor = 0.0_f64;
    for (s, l) in merged {
        if s > cursor + ANGLE_EPS_DEG {
            kept.push((cursor, s - cursor));
        }
        cursor = cursor.max(s + l);
    }
    if cursor < sweep - ANGLE_EPS_DEG {
        kept.push((cursor, sweep - cursor));
    }
    kept.retain(|&(_, l)| l > ANGLE_EPS_DEG);
    kept
}

/// 圆弧落在（已外扩）盒内的角度区间集合：`cosθ/sinθ` 双约束精确求交
#[must_use]
pub(super) fn arc_inside_box_span(cx: f64, cy: f64, radius: f64, r: &Rect2D) -> Vec<(f64, f64)> {
    let (l, rt, b, t) = r.edges();
    let x_lo = (l - cx) / radius;
    let x_hi = (rt - cx) / radius;
    let y_lo = (b - cy) / radius;
    let y_hi = (t - cy) / radius;
    let xs = cos_between(x_lo, x_hi);
    if xs.is_empty() {
        return Vec::new();
    }
    let ys = sin_between(y_lo, y_hi);
    if ys.is_empty() {
        return Vec::new();
    }
    spans_intersect(&xs, &ys)
}

/// 圆弧落入线障碍（含留白走廊且限于线段范围）的角度区间集合：
/// 两个平移角 `sin(θ+ψ)`（走廊半宽）与 `cos(θ−ω)`（线段投影范围）约束求交
#[must_use]
pub(super) fn arc_inside_line_span(
    cx: f64,
    cy: f64,
    radius: f64,
    ln: &[f64; 4],
    margin_mm: f64,
) -> Vec<(f64, f64)> {
    let ex = ln[2] - ln[0];
    let ey = ln[3] - ln[1];
    let e_len = ex.hypot(ey);
    if e_len < 1e-9 {
        return Vec::new();
    }
    // 走廊约束：|R·sin(θ+ψ) + K| ≤ margin·|E|，R = r·|E|，K = E×(C−Q)
    let k = ex * (cy - ln[1]) - ey * (cx - ln[0]);
    let big_r = radius * e_len;
    let c_lo = (-margin_mm * e_len - k) / big_r;
    let c_hi = (margin_mm * e_len - k) / big_r;
    if c_lo > 1.0 || c_hi < -1.0 {
        return Vec::new();
    }
    let psi = (-ey).atan2(ex); // A=R·? : A sinθ + B cosθ = R sin(θ+ψ)，A=E.x·r，B=−E.y·r
    let corridor = sin_between(c_lo, c_hi);
    if corridor.is_empty() {
        return Vec::new();
    }
    // 线段投影约束：dot(P−Q, E) ∈ [0, |E|²] ⇔ cos(θ−ω) ∈ [g0, g1]/(r·|E|)
    let dot_cq = ex * (cx - ln[0]) + ey * (cy - ln[1]);
    let g_lo = -dot_cq / big_r;
    let g_hi = (e_len * e_len - dot_cq) / big_r;
    if g_lo > 1.0 || g_hi < -1.0 {
        return Vec::new();
    }
    let omega = ey.atan2(ex); // α cosθ + β sinθ = R cos(θ−ω)，α=E.x·r，β=E.y·r
    let proj = cos_between(g_lo, g_hi);
    if proj.is_empty() {
        return Vec::new();
    }
    // 两路约束各自平移回 θ 域后求交：走廊 +ψ，投影 −ω
    spans_intersect(
        &shift_spans(&corridor, psi.to_degrees()),
        &shift_spans(&proj, -omega.to_degrees()),
    )
}
