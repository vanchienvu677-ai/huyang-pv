//! GB/T 150.4-2024 表 4《钢制压力容器焊后热处理要求》——焊后热处理（PWHT）厚度门槛单一真源
//!
//! 报价引擎（pv-fab-quote `NdtPwhtEngine`）、企业库合规审计（pv-model `enterprise_db`）与
//! 工程规范速查表（`handbook_tables` Q23）必须统一调用本模块，禁止各自硬编码阈值
//! （历史上曾出现同一牌号 30 / 32 / 34 mm 三处口径不一）。
//!
//! 口径说明：
//! - 表 4 的判据是**焊缝厚度 δ_PWHT**；调用方传入构件最大名义壁厚属于保守近似
//!   （对接接头焊缝厚度取较薄侧母材厚度，名义壁厚不小于焊缝厚度，只会更早触发）；
//! - 本函数为**不焊前预热**口径（门槛最低、最保守）；焊前预热 100℃ 以上的放宽值
//!   以表 4 原文为准，暂未建模；
//! - TODO(待核对表 4 原文)：铁素体 / 马氏体不锈钢（06Cr13 / S11306 / S41008 等）与
//!   镍基合金的 N 牌号写法（N08904 / N10276 等）尚未单列，当前落入默认 32mm 档。

/// 依据 GB/T 150.4-2024 表 4《钢制压力容器焊后热处理要求》
/// 返回各材料牌号在非应力腐蚀工况下的焊后消除应力热处理（PWHT）厚度门槛（单位 mm）。
///
/// - `Some(0.0)`：珠光体耐热铬钼钢（如 15CrMoR / 14Cr1MoR），依据标准无论厚度均必须进行焊后热处理；
/// - `Some(25.0)`：高屈服强度板（Q370R / Q420R）或低温容器钢（09MnNiDR / 08Ni3DR）；
/// - `Some(32.0)`：常规碳素钢（Q235B / 20#）与普通低合金高强钢（Q345R / 16MnDR）；
/// - `None`：纯奥氏体不锈钢（S30408 / S31603 等）或双相不锈钢（S22053 等），严格免除常规消除应力热处理，严禁误触发。
#[must_use]
pub fn gb150_pwht_threshold_mm(material: &str) -> Option<f64> {
    let m = material.trim().to_uppercase();
    // 复合板（如 Q345R+S30408）：先取基层材料进行判断
    if let Some((base, _)) = m.split_once('+') {
        return gb150_pwht_threshold_mm(base);
    }

    // 纯奥氏体不锈钢与双相钢：免除常规 PWHT（避免相脆化或敏化腐蚀）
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
        return None;
    }

    // 珠光体耐热铬钼钢（15CrMoR, 14Cr1MoR, 12Cr2Mo1R 等）：无论厚度必须 PWHT
    if m.contains("CRMO") || m.contains("15CR") || m.contains("14CR") || m.contains("12CR") {
        return Some(0.0);
    }

    // 高强低合金钢（Q370R, Q420R）与低温钢（09MnNiDR, 08Ni3DR）：厚度 > 25mm 必须 PWHT
    if m.contains("Q370")
        || m.contains("Q420")
        || m.contains("09MNNIDR")
        || m.contains("08NI3DR")
    {
        return Some(25.0);
    }

    // 普通碳钢（Q235B, 20#）与普低合金（Q345R, 16MnDR, 20G, 20R）：厚度 > 32mm 必须 PWHT
    Some(32.0)
}

/// 按表 4 判定给定材料在给定厚度（mm）下是否需要焊后消除应力热处理。
///
/// 所有调用方（报价 / 审计 / 速查）统一走此入口，避免各自比较阈值时出现口径漂移。
/// 非正厚度视为无受压件，返回 `false`。
#[must_use]
pub fn gb150_pwht_required(material: &str, thickness_mm: f64) -> bool {
    thickness_mm > 0.0
        && gb150_pwht_threshold_mm(material).is_some_and(|limit| thickness_mm > limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gb150_pwht_threshold_distinction() {
        // 奥氏体与双相钢严格免除 PWHT
        assert_eq!(gb150_pwht_threshold_mm("S30408"), None);
        assert_eq!(gb150_pwht_threshold_mm("06Cr19Ni10"), None);
        assert_eq!(gb150_pwht_threshold_mm("S31603"), None);
        assert_eq!(gb150_pwht_threshold_mm("S22053"), None);

        // 铬钼钢无论厚度均必须 PWHT
        assert_eq!(gb150_pwht_threshold_mm("15CrMoR"), Some(0.0));
        assert_eq!(gb150_pwht_threshold_mm("14Cr1MoR"), Some(0.0));

        // 高强/低温钢 25mm 阈值
        assert_eq!(gb150_pwht_threshold_mm("Q370R"), Some(25.0));
        assert_eq!(gb150_pwht_threshold_mm("09MnNiDR"), Some(25.0));

        // 常规低合金与碳钢 32mm 阈值
        assert_eq!(gb150_pwht_threshold_mm("Q345R"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("16MnDR"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("Q235B"), Some(32.0));

        // 复合板按基层
        assert_eq!(gb150_pwht_threshold_mm("Q345R+S30408"), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("15CrMoR+S31603"), Some(0.0));
    }

    #[test]
    fn threshold_is_case_insensitive_and_trims_whitespace() {
        assert_eq!(gb150_pwht_threshold_mm("  q345r "), Some(32.0));
        assert_eq!(gb150_pwht_threshold_mm("15crmor"), Some(0.0));
        assert_eq!(gb150_pwht_threshold_mm("s30408+s31603"), None);
    }

    #[test]
    fn gb150_pwht_required_is_the_single_decision_rule_for_all_callers() {
        // 历史事故回归：同一牌号曾出现 30 / 32 / 34 mm 三处口径，现统一为表 4 的 32mm
        assert!(gb150_pwht_required("Q345R", 32.1));
        assert!(!gb150_pwht_required("Q345R", 32.0));
        assert!(!gb150_pwht_required("Q345R", 31.9));
        assert!(gb150_pwht_required("Q370R", 25.1));
        assert!(!gb150_pwht_required("Q370R", 25.0));
        // 铬钼钢任意厚度
        assert!(gb150_pwht_required("15CrMoR", 6.0));
        // 奥氏体免除，复合板按基层
        assert!(!gb150_pwht_required("S30408", 60.0));
        assert!(!gb150_pwht_required("S30408+Q345R", 60.0));
        assert!(gb150_pwht_required("Q345R+S30408", 40.0));
        // 非正厚度不触发
        assert!(!gb150_pwht_required("Q345R", 0.0));
        assert!(!gb150_pwht_required("15CrMoR", -3.0));
    }
}
