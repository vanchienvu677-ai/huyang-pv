//! GB/T 150.4-2024 表 4《钢制压力容器焊后热处理要求》——PWHT 判定单一真源
//!
//! 报价引擎（pv-fab-quote `NdtPwhtEngine`）与企业库合规审计（pv-model `enterprise_db`）
//! 必须统一调用本模块，禁止各自硬编码阈值
//! （历史上曾出现同一牌号 30 / 32 / 34 mm 三处口径不一）。
//!
//! 口径说明：
//! - 表 4 的判据是**焊缝厚度 δ_PWHT**；调用方传入构件最大名义壁厚属于保守近似
//!   （对接接头焊缝厚度取较薄侧母材厚度，名义壁厚不小于焊缝厚度，只会更早触发）；
//! - 默认入口 `gb150_pwht_rule` / `gb150_pwht_required` 采用**不焊前预热**最保守口径；
//!   `gb150_pwht_rule_for(..., Preheated100C)` 提供焊前预热 ≥100℃ 碳钢/普低合金 38mm 放宽骨架，
//!   其中 `38mm` 具体适用前提尚带 `TODO(溯源)`，待对照 GB/T 150.4-2024 表 4 原刊印件签名核定；
//! - 本机 GB/T 150.4-2024 原件为扫描件（无可靠文本层），表 4 全表数值暂无法逐行
//!   签核录入：仅收录此前已人工核对的牌号档位；未收录牌号一律返回
//!   [`PwhtRule::Unknown`]，由调用方标注"待人工核定"，**严禁回退默认阈值**
//!   （审核 P0-2：铁素体/马氏体不锈钢、N 系镍基写法及未知牌号静默按碳钢 32mm
//!   处理属漏报/误报双风险）。

/// GB/T 150.4-2024 表 4 判定语义（多态规则，替代原「阈值 + 未知牌号静默回退」口径）
///
/// 注：含 `f64` 门槛，仅可 derive `PartialEq` 不可 derive `Eq`
#[derive(Debug, Clone, PartialEq)]
pub enum PwhtRule {
    /// 焊缝厚度超过该门槛（mm）必须 PWHT
    RequiredByThickness(f64),
    /// 无论厚度均必须 PWHT（珠光体耐热铬钼钢，表 4 对应"任一厚度"档）
    MandatoryAnyThickness,
    /// 常规消除应力 PWHT 免除/禁止（奥氏体不锈钢防敏化、双相钢防相脆化，
    /// 以及超级奥氏体 904L / 镍基 C-276 等按同一免除档处理）
    AvoidOrProhibited,
    /// 未收录 GB/T 150.4-2024 表 4（含铁素体/马氏体不锈钢 06Cr13/S11306/S41008、
    /// N 系镍基 N08904/N10276 写法及未知或拼错牌号）：调用方必须标注"待人工核定"，
    /// 不得按任何默认阈值处理
    Unknown,
}

/// 依据 GB/T 150.4-2024 表 4 判定材料牌号的 PWHT 预热状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PwhtPreheatCondition {
    /// 不预热或预热温度低于表 4 放宽门槛（最保守口径）
    #[default]
    NoPreheat,
    /// 按表 4 规定焊前预热 ≥100℃（适用碳钢/普低合金厚度放宽档）
    Preheated100C,
}

/// 词法边界：非 ASCII 字母数字均可视作牌号分隔（防止 `12Cr13`、`304080` 等子串误吞）
fn is_pwht_grade_boundary(c: Option<char>) -> bool {
    c.is_none_or(|ch| !ch.is_ascii_alphanumeric())
}

/// 判断字符串是否按独立词法 token 包含目标牌号片段（或前缀后紧跟非数字变种标记）
fn has_pwht_token_prefix(haystack: &str, token: &str) -> bool {
    haystack.match_indices(token).any(|(idx, _)| {
        let prev_ok = is_pwht_grade_boundary(haystack[..idx].chars().next_back());
        let next_ch = haystack[idx + token.len()..].chars().next();
        let next_ok =
            is_pwht_grade_boundary(next_ch) || next_ch.is_some_and(|c| !c.is_ascii_digit());
        prev_ok && next_ok
    })
}

/// 起始边界词法匹配（左侧为分隔边界；适用于带 MO 的铬钼牌号根，允许右侧接 `1R`/`VG` 等序号变种）
fn has_pwht_lead_boundary(haystack: &str, token: &str) -> bool {
    haystack
        .match_indices(token)
        .any(|(idx, _)| is_pwht_grade_boundary(haystack[..idx].chars().next_back()))
}

/// 精确整字匹配（两端均为非字母数字边界）
fn has_pwht_exact_token(haystack: &str, token: &str) -> bool {
    haystack.match_indices(token).any(|(idx, _)| {
        is_pwht_grade_boundary(haystack[..idx].chars().next_back())
            && is_pwht_grade_boundary(haystack[idx + token.len()..].chars().next())
    })
}

/// 依据 GB/T 150.4-2024 表 4 判定材料牌号的 PWHT 规则（支持区分不预热 / 焊前预热 ≥100℃ 口径）。
///
/// - 复合板（如 `Q345R+S30408`）先取基层判断；
/// - 免除/禁止档：纯奥氏体不锈钢（S30408 / S31603 / 06Cr19Ni10 / 022Cr17Ni12Mo2 /
///   S32168 等）、双相钢（S22053 / S25073）、超级奥氏体 904L 与镍基 C-276；
/// - 铁素体/马氏体不锈钢（`12Cr13` / `1Cr13` / `06Cr13` / `S11306` / `S41008`）：精确词法拦截，
///   不误判为珠光体耐热铬钼钢，仍返回 `Unknown` 待表 4 原件核定；
/// - 强制档：珠光体耐热铬钼钢（15CrMoR / 14Cr1MoR / 12Cr2Mo1R 等）无论厚度必须 PWHT；
/// - 25mm 档：高屈服强度板（Q370R / Q420R）与低温容器钢（09MnNiDR / 08Ni3DR）；
/// - 32mm 档（预热 ≥100℃ 放宽至 38mm）：普通碳素钢（Q235B / Q245R / 20# / 20R / 20G / 20锻件）
///   与普通低合金高强钢（Q345R / 16MnDR / 16MnR / 16MnII / 16MnIII）；
/// - 其余未收录牌号（如 N08904、N10276、马氏体不锈钢等）一律返回 [`PwhtRule::Unknown`]。
#[must_use]
pub fn gb150_pwht_rule_for(material: &str, preheat: PwhtPreheatCondition) -> PwhtRule {
    let m = material.trim().to_uppercase();
    if m.is_empty() {
        return PwhtRule::Unknown;
    }
    // 复合板（如 Q345R+S30408）：先取基层材料进行判断
    if let Some((base, _)) = m.split_once('+') {
        return gb150_pwht_rule_for(base, preheat);
    }

    // 显式排除铁素体/马氏体不锈钢（如 12Cr13 / 2Cr13 / 3Cr13 / 20Cr13 / 1Cr13 / 06Cr13 / S11306 / S41008），
    // 防止误入 12Cr 铬钼钢；待原扫描件逐行签核后再录入对应 Cr13 档位阈值 (TODO(溯源))
    if has_pwht_exact_token(&m, "12CR13")
        || has_pwht_exact_token(&m, "1CR13")
        || has_pwht_exact_token(&m, "2CR13")
        || has_pwht_exact_token(&m, "3CR13")
        || has_pwht_exact_token(&m, "20CR13")
        || has_pwht_exact_token(&m, "06CR13")
        || has_pwht_exact_token(&m, "S11306")
        || has_pwht_exact_token(&m, "S41008")
        || has_pwht_exact_token(&m, "12CR13AL")
        || has_pwht_token_prefix(&m, "12CR13")
    {
        return PwhtRule::Unknown;
    }

    // 免除/禁止档（奥氏体不锈钢、双相钢、超级奥氏体与镍基耐蚀合金——防敏化/相脆化）
    if m.contains("304")
        || m.contains("316")
        || m.contains("321")
        || m.contains("310")
        || m.contains("S304")
        || m.contains("S316")
        || m.contains("06CR19NI10")
        || m.contains("022CR17NI12MO2")
        || m.contains("2205")
        || m.contains("S22053")
        || m.contains("S25073")
        || m.contains("904L")
        || m.contains("C276")
    {
        return PwhtRule::AvoidOrProhibited;
    }

    // 珠光体耐热铬钼钢（15CrMoR, 14Cr1MoR, 12Cr2Mo1R, 12Cr1MoVG 等）：精确前词法边界匹配，防误伤 Cr13 变种
    if has_pwht_lead_boundary(&m, "15CRMO")
        || has_pwht_lead_boundary(&m, "14CR1MO")
        || has_pwht_lead_boundary(&m, "12CR1MO")
        || has_pwht_lead_boundary(&m, "12CR2MO")
        || has_pwht_lead_boundary(&m, "12CR5MO")
        || has_pwht_lead_boundary(&m, "08CR2ALMO")
    {
        return PwhtRule::MandatoryAnyThickness;
    }

    // 高强低合金钢（Q370R, Q420R）与低温钢（09MnNiDR, 08Ni3DR）：焊缝厚度 > 25mm 必须 PWHT
    if m.contains("Q370") || m.contains("Q420") || m.contains("09MNNIDR") || m.contains("08NI3DR") {
        return PwhtRule::RequiredByThickness(25.0);
    }

    // 常规碳素容器钢与普低合金显式白名单（含 Q245R / 20锻件 / 16MnII / 16MnIII）：
    // GB/T 150.4-2024 表 4 不预热门槛 32mm，焊前预热 ≥100℃ 放宽至 38mm（TODO(溯源): 38mm 放宽门槛待对照原版纸质扫描件复核签名）
    let carbon_low_alloy_hit = has_pwht_token_prefix(&m, "Q235")
        || has_pwht_token_prefix(&m, "Q245")
        || has_pwht_token_prefix(&m, "Q345")
        || has_pwht_token_prefix(&m, "16MND")
        || has_pwht_token_prefix(&m, "16MNR")
        || has_pwht_exact_token(&m, "16MNII")
        || has_pwht_exact_token(&m, "16MNIII")
        || has_pwht_exact_token(&m, "16MN")
        || has_pwht_exact_token(&m, "20R")
        || has_pwht_exact_token(&m, "20G")
        || has_pwht_exact_token(&m, "20II")
        || has_pwht_exact_token(&m, "20III")
        || has_pwht_exact_token(&m, "20")
        || has_pwht_token_prefix(&m, "20#")
        || has_pwht_token_prefix(&m, "20锻");
    if carbon_low_alloy_hit {
        let thk_limit = match preheat {
            PwhtPreheatCondition::NoPreheat => 32.0,
            PwhtPreheatCondition::Preheated100C => 38.0,
        };
        return PwhtRule::RequiredByThickness(thk_limit);
    }

    // 未知 / 未收录牌号：待人工核定，禁止回退
    PwhtRule::Unknown
}

/// 依据 GB/T 150.4-2024 表 4 判定材料牌号的 PWHT 规则（默认不焊前预热保守口径）。
#[must_use]
pub fn gb150_pwht_rule(material: &str) -> PwhtRule {
    gb150_pwht_rule_for(material, PwhtPreheatCondition::NoPreheat)
}

/// 按表 4 判定给定牌号在给定厚度（mm）下是否需要焊后消除应力热处理。
///
/// 返回 `None` 表示牌号未收录（[`PwhtRule::Unknown`]）——调用方必须标注
/// "待人工核定"，**不得静默当作不需要**。非正厚度视为无受压件，返回 `Some(false)`。
#[must_use]
pub fn gb150_pwht_required(material: &str, thickness_mm: f64) -> Option<bool> {
    if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
        return Some(false);
    }
    match gb150_pwht_rule(material) {
        PwhtRule::RequiredByThickness(limit) => Some(thickness_mm > limit),
        PwhtRule::MandatoryAnyThickness => Some(true),
        PwhtRule::AvoidOrProhibited => Some(false),
        PwhtRule::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gb150_pwht_rule_distinction() {
        // 奥氏体与双相钢严格免除 PWHT
        assert_eq!(gb150_pwht_rule("S30408"), PwhtRule::AvoidOrProhibited);
        assert_eq!(gb150_pwht_rule("06Cr19Ni10"), PwhtRule::AvoidOrProhibited);
        assert_eq!(gb150_pwht_rule("S31603"), PwhtRule::AvoidOrProhibited);
        assert_eq!(gb150_pwht_rule("S22053"), PwhtRule::AvoidOrProhibited);

        // 铬钼钢无论厚度均必须 PWHT
        assert_eq!(gb150_pwht_rule("15CrMoR"), PwhtRule::MandatoryAnyThickness);
        assert_eq!(gb150_pwht_rule("14Cr1MoR"), PwhtRule::MandatoryAnyThickness);

        // 高强/低温钢 25mm 阈值
        assert_eq!(
            gb150_pwht_rule("Q370R"),
            PwhtRule::RequiredByThickness(25.0)
        );
        assert_eq!(
            gb150_pwht_rule("09MnNiDR"),
            PwhtRule::RequiredByThickness(25.0)
        );

        // 常规低合金与碳钢 32mm 阈值（显式白名单）
        assert_eq!(
            gb150_pwht_rule("Q345R"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(
            gb150_pwht_rule("16MnDR"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(
            gb150_pwht_rule("Q235B"),
            PwhtRule::RequiredByThickness(32.0)
        );

        // 复合板按基层
        assert_eq!(
            gb150_pwht_rule("Q345R+S30408"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(
            gb150_pwht_rule("15CrMoR+S31603"),
            PwhtRule::MandatoryAnyThickness
        );
    }

    /// 审核 P0-2 回归：未收录牌号（修复前静默回退 32mm）必须返回 Unknown 待人工核定
    #[test]
    fn unlisted_grades_no_longer_fall_back_to_default_threshold() {
        // 铁素体不锈钢（06Cr13 系）与马氏体不锈钢（S41008 系）未单列
        assert_eq!(gb150_pwht_rule("06Cr13"), PwhtRule::Unknown);
        assert_eq!(gb150_pwht_rule("S11306"), PwhtRule::Unknown);
        assert_eq!(gb150_pwht_rule("S41008"), PwhtRule::Unknown);
        // N 系写法的超级奥氏体与镍基耐蚀合金（不含 904L/C276 别名时）
        assert_eq!(gb150_pwht_rule("N08904"), PwhtRule::Unknown);
        assert_eq!(gb150_pwht_rule("N10276"), PwhtRule::Unknown);
        // 白名单外常见牌号与拼错牌号
        assert_eq!(gb150_pwht_rule("12Cr13"), PwhtRule::Unknown);
        assert_eq!(gb150_pwht_rule("拼错牌号XX"), PwhtRule::Unknown);
        // 判定入口对 Unknown 返回 None（待人工核定），不得当作"不需要"
        assert_eq!(gb150_pwht_required("06Cr13", 10.0), None);
        assert_eq!(gb150_pwht_required("N10276", 100.0), None);
        assert_eq!(gb150_pwht_required("XX乱牌", 100.0), None);
        // 但已有白名单牌号行为不变
        assert_eq!(gb150_pwht_required("Q345R", 32.1), Some(true));
        assert_eq!(gb150_pwht_required("S30408", 60.0), Some(false));
    }

    #[test]
    fn test_pwht_q245r_and_no_martensitic_false_match() {
        // 1) 补齐 Q245R、20锻件、16MnII/16MnIII 与 100℃ 预热放宽档
        assert_eq!(
            gb150_pwht_rule("Q245R"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(gb150_pwht_rule("20"), PwhtRule::RequiredByThickness(32.0));
        assert_eq!(gb150_pwht_rule("20II"), PwhtRule::RequiredByThickness(32.0));
        assert_eq!(
            gb150_pwht_rule("16MnII"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(
            gb150_pwht_rule("16MnIII"),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(
            gb150_pwht_rule_for("Q245R", PwhtPreheatCondition::Preheated100C),
            PwhtRule::RequiredByThickness(38.0)
        );
        assert_eq!(
            gb150_pwht_rule_for("Q345R", PwhtPreheatCondition::Preheated100C),
            PwhtRule::RequiredByThickness(38.0)
        );

        // 2) 马氏体/铁素体 Cr13 不锈钢及非规范子串不得误判成珠光体铬钼钢或碳钢 20#
        for martensitic in [
            "12Cr13", "2Cr13", "3Cr13", "20Cr13", "1Cr13", "06Cr13", "S41008", "S11306",
            "12Cr13Mo", "A20#",
        ] {
            assert_eq!(
                gb150_pwht_rule(martensitic),
                PwhtRule::Unknown,
                "{martensitic} 不得误匹配为 MandatoryAnyThickness 或 carbon 20#"
            );
        }
        // 真正的 12Cr 铬钼耐热钢继续走 MandatoryAnyThickness
        assert_eq!(
            gb150_pwht_rule("12Cr2Mo1R"),
            PwhtRule::MandatoryAnyThickness
        );
    }

    #[test]
    fn rule_is_case_insensitive_and_trims_whitespace() {
        assert_eq!(
            gb150_pwht_rule("  q345r "),
            PwhtRule::RequiredByThickness(32.0)
        );
        assert_eq!(gb150_pwht_rule("15crmor"), PwhtRule::MandatoryAnyThickness);
        assert_eq!(
            gb150_pwht_rule("s30408+s31603"),
            PwhtRule::AvoidOrProhibited
        );
    }

    #[test]
    fn gb150_pwht_required_is_the_single_decision_rule_for_all_callers() {
        // 历史事故回归：同一牌号曾出现 30 / 32 / 34 mm 三处口径，现统一为表 4 的 32mm
        assert_eq!(gb150_pwht_required("Q345R", 32.1), Some(true));
        assert_eq!(gb150_pwht_required("Q345R", 32.0), Some(false));
        assert_eq!(gb150_pwht_required("Q345R", 31.9), Some(false));
        assert_eq!(gb150_pwht_required("Q370R", 25.1), Some(true));
        assert_eq!(gb150_pwht_required("Q370R", 25.0), Some(false));
        // 铬钼钢任意厚度
        assert_eq!(gb150_pwht_required("15CrMoR", 6.0), Some(true));
        // 奥氏体免除，复合板按基层
        assert_eq!(gb150_pwht_required("S30408", 60.0), Some(false));
        assert_eq!(gb150_pwht_required("S30408+Q345R", 60.0), Some(false));
        assert_eq!(gb150_pwht_required("Q345R+S30408", 40.0), Some(true));
        // 非正厚度不触发
        assert_eq!(gb150_pwht_required("Q345R", 0.0), Some(false));
        assert_eq!(gb150_pwht_required("15CrMoR", -3.0), Some(false));
    }
}
