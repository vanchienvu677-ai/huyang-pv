//! 筒节纵焊缝错开距离校核与自动排版推荐（GB/T 150.4）
//!
//! # 规范依据
//!
//! GB/T 150.4-2024 规定：相邻筒节的纵向焊接接头应错开布置，错开距离
//! **不小于 3 倍壳体名义壁厚，且不小于 100mm**（按弧长计）。
//!
//! # 为什么是"推荐"而非"校验"
//!
//! 对标调研（见审计文档第 12 章）发现两种工业界做法：
//!
//! * **VCAD**（`vesselcad-rs`）：在 `ShellCourse` 上存 `seam_angle_deg` 字段，
//!   校验时按弧长比对——**先指定后校验**；
//! * **高惠 PV**：`.ghpv` 格式中**不存**纵缝角（已核实真实文件 223 个 contrast 键，
//!   无 seam/angle 类字段），其文献 24 原话为「**动态焊缝排版，排版更准，更容易，
//!   模型建完，马上就可以自动推荐排版**」——**自动推荐**。
//!
//! 本模块采用高惠路线：不修改 `pv-model`（`MainComponentKind::Cylinder` 有 62 处
//! 穷尽解构，加字段破坏面过大且与并发编辑冲突），而是提供**纯函数**：
//! 给定筒节链，直接算出满足规范的纵缝方位角序列。
//!
//! # 算法
//!
//! 1. **均匀分布策略**：`θ_i = i × 360°/n`。相邻角距 `360°/n`，
//!    换算弧长 `L = (360°/n) × π/180 × R_mid`；
//! 2. 若均匀分布在任一相邻对上不满足 `≥ max(3δ, 100mm)`（筒节数极多时会发生），
//!    **退化为交替 180° 策略**：`θ_i = i × 180°`。此时相邻角距恒为 180°，
//!    弧长恒为 `π × R_mid`，对任何真实压力容器（R ≥ 32mm）必然满足；
//! 3. 两种策略均在返回值中标注，便于图样注明排版依据。

use serde::{Deserialize, Serialize};

/// 单个筒节的焊缝排版输入。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShellCourseSeamInput {
    /// 筒节名称（用于告警定位）
    pub name: String,
    /// 内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 名义壁厚 δn（mm）
    pub thickness_mm: f64,
    /// 筒节长度 L（mm）
    pub length_mm: f64,
    /// 当前纵缝方位角（度）；未知时传 `0.0` 并改用推荐值
    pub seam_angle_deg: f64,
}

impl ShellCourseSeamInput {
    /// 中径半径 `R_mid = (Di + δn) / 2`（mm），弧长计算基准。
    #[must_use]
    pub fn mid_radius_mm(&self) -> f64 {
        (self.inner_diameter_mm + self.thickness_mm) * 0.5
    }

    /// 该筒节要求的纵缝错开最小弧长 `max(3δ, 100mm)`。
    #[must_use]
    pub fn required_stagger_mm(&self) -> f64 {
        (3.0 * self.thickness_mm.abs()).max(100.0)
    }
}

/// 纵焊缝排版策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeamLayoutStrategy {
    /// 均匀分布 `θ_i = i × 360°/n`（筒节数 ≤ 36 时的首选，非相邻筒节也自然错开）
    EvenDistribution,
    /// 交替 180° `θ_i = i × 180°`（均匀分布不满足规范时的兜底）
    Alternating180,
}

impl SeamLayoutStrategy {
    #[must_use]
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::EvenDistribution => "均匀分布排版（相邻筒节纵缝按 360°/n 均布）",
            Self::Alternating180 => "交替180°排版（均匀分布不满足规范时的兜底）",
        }
    }
}

/// 纵焊缝排版推荐结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeamLayoutRecommendation {
    /// 逐筒节纵缝方位角（度，`[0, 360)`），与输入顺序一一对应
    pub angles_deg: Vec<f64>,
    /// 实际采用的策略
    pub strategy: SeamLayoutStrategy,
    /// 逐相邻对的最小弧长错开距离（mm），长度 = `n - 1`
    pub adjacent_stagger_mm: Vec<f64>,
    /// 是否全部满足 `≥ max(3δ, 100mm)`
    pub all_compliant: bool,
}

impl SeamLayoutRecommendation {
    /// 相邻筒节纵缝错开的最小弧长（mm）；无相邻对时返回 `None`。
    #[must_use]
    pub fn cross_course_min_stagger_mm(&self) -> Option<f64> {
        self.adjacent_stagger_mm
            .iter()
            .copied()
            .fold(None, |acc: Option<f64>, v| {
                Some(acc.map_or(v, |a| a.min(v)))
            })
    }
}

/// 计算两个方位角之间的最小角距（度，`[0, 180]`）。
#[must_use]
pub fn minimal_angle_gap_deg(a_deg: f64, b_deg: f64) -> f64 {
    let d = (a_deg - b_deg).abs() % 360.0;
    if d > 180.0 { 360.0 - d } else { d }
}

/// 由角距与中径半径换算弧长（mm）。
#[must_use]
pub fn arc_length_mm(angle_gap_deg: f64, mid_radius_mm: f64) -> f64 {
    angle_gap_deg.to_radians() * mid_radius_mm.abs()
}

/// GB/T 150.4：推荐满足纵缝错开规范的方位角序列。
///
/// # 参数
///
/// `courses` 按装配顺序排列（同一装配点下的主构件链）。
///
/// # 返回
///
/// 空输入返回空结果；单筒节返回 `[0.0]`（无相邻对，无需错开）。
#[must_use]
pub fn recommend_longitudinal_seam_layout(
    courses: &[ShellCourseSeamInput],
) -> SeamLayoutRecommendation {
    let n = courses.len();
    if n == 0 {
        return SeamLayoutRecommendation {
            angles_deg: Vec::new(),
            strategy: SeamLayoutStrategy::EvenDistribution,
            adjacent_stagger_mm: Vec::new(),
            all_compliant: true,
        };
    }
    if n == 1 {
        return SeamLayoutRecommendation {
            angles_deg: vec![0.0],
            strategy: SeamLayoutStrategy::EvenDistribution,
            adjacent_stagger_mm: Vec::new(),
            all_compliant: true,
        };
    }

    // 策略一：均匀分布
    let even: Vec<f64> = (0..n)
        .map(|i| (i as f64 * 360.0 / n as f64).rem_euclid(360.0))
        .collect();
    let even_gaps = adjacent_staggers(courses, &even);
    let even_ok = even_gaps
        .iter()
        .zip(courses.windows(2))
        .all(|(&gap, pair)| {
            gap >= pair[1]
                .required_stagger_mm()
                .max(pair[0].required_stagger_mm())
        });

    let (angles_deg, strategy) = if even_ok {
        (even, SeamLayoutStrategy::EvenDistribution)
    } else {
        // 策略二：交替 180°
        let alt: Vec<f64> = (0..n)
            .map(|i| (i as f64 * 180.0).rem_euclid(360.0))
            .collect();
        (alt, SeamLayoutStrategy::Alternating180)
    };

    let adjacent_stagger_mm = adjacent_staggers(courses, &angles_deg);
    let all_compliant = adjacent_stagger_mm
        .iter()
        .zip(courses.windows(2))
        .all(|(&gap, pair)| {
            let req = pair[0]
                .required_stagger_mm()
                .max(pair[1].required_stagger_mm());
            gap >= req
        });

    SeamLayoutRecommendation {
        angles_deg,
        strategy,
        adjacent_stagger_mm,
        all_compliant,
    }
}

/// 计算给定方位角序列下，逐相邻对的弧长错开距离。
fn adjacent_staggers(courses: &[ShellCourseSeamInput], angles: &[f64]) -> Vec<f64> {
    courses
        .windows(2)
        .enumerate()
        .map(|(i, pair)| {
            let gap = minimal_angle_gap_deg(angles[i], angles[i + 1]);
            let r_mid = (pair[0].mid_radius_mm() + pair[1].mid_radius_mm()) * 0.5;
            arc_length_mm(gap, r_mid)
        })
        .collect()
}

/// GB/T 150.4：校核给定方位角序列是否满足相邻筒节纵缝错开要求。
///
/// # 返回
///
/// 不合规的相邻对列表：`(前筒节名, 后筒节名, 实际弧长 mm, 要求弧长 mm)`。
/// 空列表表示全部合规。
#[must_use]
pub fn check_seam_stagger(
    courses: &[ShellCourseSeamInput],
    angles_deg: &[f64],
) -> Vec<(String, String, f64, f64)> {
    let mut violations = Vec::new();
    if courses.len() != angles_deg.len() {
        return violations;
    }
    for (i, pair) in courses.windows(2).enumerate() {
        let req = pair[0]
            .required_stagger_mm()
            .max(pair[1].required_stagger_mm());
        let gap = minimal_angle_gap_deg(angles_deg[i], angles_deg[i + 1]);
        let r_mid = (pair[0].mid_radius_mm() + pair[1].mid_radius_mm()) * 0.5;
        let arc = arc_length_mm(gap, r_mid);
        if arc < req {
            violations.push((pair[0].name.clone(), pair[1].name.clone(), arc, req));
        }
    }
    violations
}

/// 从 `PvDocument` 提取筒节链（同一装配点内的圆柱主构件，按装配顺序）。
#[must_use]
pub fn collect_shell_courses(doc: &pv_model::PvDocument) -> Vec<ShellCourseSeamInput> {
    let mut out = Vec::new();
    for ap in &doc.assemblies {
        out.extend(collect_shell_courses_in(ap));
    }
    out
}

/// 从**单个装配点**提取筒节链（相邻筒节错开只在同一装配链内有意义）。
#[must_use]
pub fn collect_shell_courses_in(ap: &pv_model::AssemblyPoint) -> Vec<ShellCourseSeamInput> {
    use pv_model::MainComponentKind;
    let mut out = Vec::new();
    for mc in &ap.main_chain {
        if let MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            ..
        } = mc.kind
        {
            out.push(ShellCourseSeamInput {
                name: mc.name.clone(),
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                seam_angle_deg: 0.0,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course(name: &str, di: f64, t: f64) -> ShellCourseSeamInput {
        ShellCourseSeamInput {
            name: name.to_string(),
            inner_diameter_mm: di,
            thickness_mm: t,
            length_mm: 2000.0,
            seam_angle_deg: 0.0,
        }
    }

    /// 空输入与单筒节必须安全返回。
    #[test]
    fn degenerate_inputs_are_safe() {
        let empty = recommend_longitudinal_seam_layout(&[]);
        assert!(empty.angles_deg.is_empty());
        assert!(empty.all_compliant);

        let single = recommend_longitudinal_seam_layout(&[course("筒体1", 1200.0, 12.0)]);
        assert_eq!(single.angles_deg, vec![0.0]);
        assert!(single.adjacent_stagger_mm.is_empty());
        assert!(single.all_compliant);
    }

    /// 常规工况（2~8 筒节）必须全部合规，且采用均匀分布策略。
    #[test]
    fn typical_courses_are_compliant_with_even_distribution() {
        for n in 2..=8usize {
            let courses: Vec<_> = (0..n)
                .map(|i| course(&format!("筒体{}", i + 1), 1200.0, 12.0))
                .collect();
            let rec = recommend_longitudinal_seam_layout(&courses);
            assert_eq!(rec.angles_deg.len(), n);
            assert!(
                rec.all_compliant,
                "n={n} 应合规：{:?}",
                rec.adjacent_stagger_mm
            );
            assert_eq!(
                rec.strategy,
                SeamLayoutStrategy::EvenDistribution,
                "n={n} 应走均匀分布"
            );
            assert_eq!(rec.adjacent_stagger_mm.len(), n - 1);
            // 每个相邻对都必须满足 max(3δ, 100) = 100mm
            for &gap in &rec.adjacent_stagger_mm {
                assert!(gap >= 100.0, "n={n} 弧长 {gap} 应 ≥100mm");
            }
        }
    }

    /// 极多筒节时均匀分布会失效，必须自动退化为交替 180° 且仍合规。
    #[test]
    fn extreme_course_count_falls_back_to_alternating() {
        // 60 筒节：均匀分布角距 6°，R_mid=606 → 弧长 63mm < 100mm，必然失效
        let courses: Vec<_> = (0..60)
            .map(|i| course(&format!("筒体{}", i + 1), 1200.0, 12.0))
            .collect();
        let rec = recommend_longitudinal_seam_layout(&courses);
        assert_eq!(
            rec.strategy,
            SeamLayoutStrategy::Alternating180,
            "60 筒节应退化"
        );
        assert!(rec.all_compliant, "退化后仍须合规");
        for &gap in &rec.adjacent_stagger_mm {
            assert!(gap >= 100.0, "退化后弧长 {gap} 应 ≥100mm");
        }
    }

    /// 厚壁工况：3δ 主导时（δ=50 → 要求 150mm）仍须合规。
    #[test]
    fn thick_wall_requirement_is_respected() {
        let courses = vec![course("筒体1", 800.0, 50.0), course("筒体2", 800.0, 50.0)];
        let req = courses[0].required_stagger_mm();
        assert_eq!(req, 150.0, "δ=50 时应取 3δ=150mm");
        let rec = recommend_longitudinal_seam_layout(&courses);
        assert!(rec.all_compliant);
        assert!(rec.adjacent_stagger_mm[0] >= 150.0);
    }

    /// 校核函数必须能抓住"所有筒节纵缝同向"这一典型错误。
    #[test]
    fn checker_flags_coincident_seams() {
        let courses = vec![course("筒体1", 1200.0, 12.0), course("筒体2", 1200.0, 12.0)];
        let bad = check_seam_stagger(&courses, &[0.0, 0.0]);
        assert_eq!(bad.len(), 1, "同向纵缝必须被抓出");
        let (a, b, arc, req) = &bad[0];
        assert_eq!(a, "筒体1");
        assert_eq!(b, "筒体2");
        assert!(arc.abs() < 1e-9, "同向弧长应为 0");
        assert_eq!(*req, 100.0);
    }

    /// 校核函数对合规排版必须返回空。
    #[test]
    fn checker_accepts_recommended_layout() {
        let courses: Vec<_> = (0..4)
            .map(|i| course(&format!("筒体{}", i + 1), 1000.0, 10.0))
            .collect();
        let rec = recommend_longitudinal_seam_layout(&courses);
        let violations = check_seam_stagger(&courses, &rec.angles_deg);
        assert!(
            violations.is_empty(),
            "推荐排版应通过自校验：{violations:?}"
        );
    }

    /// 角距与弧长换算的正确性。
    #[test]
    fn angle_and_arc_math_is_correct() {
        assert_eq!(minimal_angle_gap_deg(0.0, 0.0), 0.0);
        assert_eq!(minimal_angle_gap_deg(10.0, 350.0), 20.0);
        assert_eq!(minimal_angle_gap_deg(0.0, 180.0), 180.0);
        assert_eq!(minimal_angle_gap_deg(0.0, 270.0), 90.0);
        // 180° 在 R=1000 上的弧长 = π×1000
        assert!((arc_length_mm(180.0, 1000.0) - std::f64::consts::PI * 1000.0).abs() < 1e-6);
    }

    /// 长度不匹配时校核函数必须安全返回空（不 panic）。
    #[test]
    fn checker_handles_length_mismatch() {
        let courses = vec![course("筒体1", 1200.0, 12.0), course("筒体2", 1200.0, 12.0)];
        assert!(check_seam_stagger(&courses, &[0.0]).is_empty());
        assert!(check_seam_stagger(&courses, &[]).is_empty());
    }

    /// 从 PvDocument 提取筒节链：V1101 预置应含筒体。
    #[test]
    fn collect_shell_courses_from_real_preset() {
        let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let courses = collect_shell_courses(&doc);
        assert!(!courses.is_empty(), "V1101 应含筒节");
        let rec = recommend_longitudinal_seam_layout(&courses);
        assert_eq!(rec.angles_deg.len(), courses.len());
        assert!(rec.all_compliant, "实盘预置应能给出合规排版");
        // 策略标签应可读
        assert!(!rec.strategy.label_zh().is_empty());
    }

    /// 回归：不等厚相邻筒节（50mm 与 12mm）纵缝错开要求须取较大值 max(150, 100)=150mm
    #[test]
    fn unequal_thickness_courses_enforce_max_stagger_requirement() {
        let courses = vec![course("厚筒1", 1200.0, 50.0), course("薄筒2", 1200.0, 12.0)];
        // 12° 在 R_mid≈615.5 上的弧长 ≈ 128.9mm：大于 100mm 但小于厚筒要求的 150mm，必须判不合规
        let violations = check_seam_stagger(&courses, &[0.0, 12.0]);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].3, 150.0);
    }
}
