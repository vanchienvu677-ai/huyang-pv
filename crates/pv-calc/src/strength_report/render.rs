//! 压力容器强度计算书多格式输出（Markdown / CSV / 可视化公式视图）

use super::{StrengthCalcReport, StrengthReportEngine};
use pv_model::policy::csv_escape;
use std::fmt::Write as _;

impl StrengthReportEngine {
    /// 导出完整标准化 Markdown 强度校核计算书
    #[must_use]
    pub fn to_markdown(rep: &StrengthCalcReport) -> String {
        let mut out = String::with_capacity(4096);
        let _ = writeln!(
            out,
            "# 压力容器强度校核与设计计算书 — {} ({})\n",
            rep.equipment_tag, rep.equipment_name
        );
        let _ = writeln!(out, "## 一、设计规范与基本工况参数\n");
        let is_atm = rep.design_pressure_mpa == 0.0;
        let _ = writeln!(out, "- **设计规范**：{}", rep.design_code);
        let _ = writeln!(
            out,
            "- **法定监察依据**：{}",
            if is_atm {
                "常压非监检容器（NB/T 47003.1-2022 《钢制焊接常压容器》）"
            } else {
                "TSG 21-2016 《固定式压力容器安全技术监察规程》"
            }
        );
        let _ = writeln!(
            out,
            "- **设计压力 / 设计温度**：{:.3} MPa / {:.1} ℃",
            rep.design_pressure_mpa, rep.design_temp_c
        );
        let _ = writeln!(
            out,
            "- **腐蚀裕量 C2 / 焊接接头系数 φ**：{:.1} mm / {:.2}",
            rep.corrosion_allowance_mm, rep.weld_joint_efficiency
        );
        let has_oversized_nozzle = rep.nozzle_checks.iter().any(|n| !n.passed);
        let unchecked_n = rep.unchecked_components.len();
        let unchecked_suffix = if unchecked_n > 0 {
            format!(
                "；另有 {unchecked_n} 个受压元件未纳入本计算书强度校核，须另行校核（见下方清单）"
            )
        } else {
            String::new()
        };
        let conclusion = if !rep.all_passed {
            format!("存在壁厚不足、外压失稳、风震超限或未能校核项，请核查下表{unchecked_suffix}")
        } else if rep.components.is_empty() && unchecked_n > 0 {
            format!("无已校核受压/承重主件{unchecked_suffix}")
        } else if is_atm && has_oversized_nozzle {
            format!(
                "已校核受压/承重主件合格（另存在 d/Di > 0.50 大开孔专项加强待复核项，详见管口开孔补强表）{unchecked_suffix}"
            )
        } else if unchecked_n > 0 {
            format!("已校核受压/承重主件合格{unchecked_suffix}")
        } else {
            "全部受压/承重主件校核合格".to_string()
        };
        let _ = writeln!(out, "- **整机校核结论**：{conclusion}\n");
        if unchecked_n > 0 {
            let _ = writeln!(
                out,
                "- **未纳入本计算书强度校核的受压元件**（须另行校核，如 SW6）："
            );
            for item in &rep.unchecked_components {
                let _ = writeln!(out, "  - {item}");
            }
            let _ = writeln!(out);
        }

        let _ = writeln!(out, "## 二、法定合规划类与试验要求\n");

        let _ = writeln!(
            out,
            "- 说明：划类读取技术特性表中的真实工作压力与介质相态；设计压力仅用于图 A-1/A-2 查点，不替代工作压力\n"
        );
        for warning in &rep.tsg21.warnings {
            let _ = writeln!(out, "- **划类提示**：{warning}");
        }
        let _ = writeln!(out, "- **容器类别**：{}", rep.tsg21.category_name);
        let _ = writeln!(
            out,
            "- **法定监检 / 制造许可**：{} | {}",
            if rep.tsg21.classification_tbd {
                "TBD（待划类确认后判定）"
            } else if rep.tsg21.requires_gov_inspection {
                "需要监检"
            } else {
                "免监检"
            },
            rep.tsg21.min_license_level
        );
        if rep.tsg21.classification_tbd {
            let _ = writeln!(
                out,
                "- **推荐 A/B 类焊缝无损检测比例**：TBD（划类输入不完整）"
            );
        } else {
            let _ = writeln!(
                out,
                "- **推荐 A/B 类焊缝无损检测比例**（NB/T 47013.2~5-2015 《承压设备无损检测》）：{:.0}%",
                rep.tsg21.recommended_ndt_ratio_pct
            );
        }
        for chamber in &rep.tsg21.chambers {
            let _ = writeln!(out, "- **划类依据**：{}", chamber.reason);
        }
        if is_atm {
            let _ = writeln!(
                out,
                "- **试验要求**（NB/T 47003.1-2022 《钢制焊接常压容器》）：盛水试漏（充水至最高液位保压检查无渗漏）\n"
            );
        } else {
            let _ = writeln!(
                out,
                "- **耐压试验压力**（GB/T 150.1-2024 《压力容器 第1部分：通用要求》）：{}\n",
                rep.pressure_test.describe()
            );
            let tr = &rep.test_ratio;
            let _ = writeln!(
                out,
                "- **试验压力比值 [σ]/[σ]^t**（GB 150.1 4.7.2.2 注 2，2011 版原文核对）：{:.3}，取自已计入的 {} 个元件（圆筒/封头/接管/设备法兰）材料比值的最小者",
                tr.ratio,
                tr.covered.len()
            );
            if !tr.uncovered.is_empty() {
                let _ = writeln!(
                    out,
                    "- ⚠ **未计入比值的元件**：{}。若其中某元件比值更小，则上述试验压力偏高，试压前须人工复核",
                    tr.uncovered.join("；")
                );
            }
            let _ = writeln!(
                out,
                "- **试验应力校核（GB 150.1 4.7.3）**：仅当采用高于式(4-3)/(4-4) 规定最低值的试验压力时，须校核 σT≤0.9ReLφ（液压）/ 0.8ReLφ（气压）。ReL 按材料类别取值不同：碳钢和低合金钢为试验温度下屈服强度（Rp0.2），奥氏体不锈钢为试验温度下 1.0% 非比例延伸强度（Rp1.0），其它金属为屈服强度（Rp0.2）；本机未收录上述数值表，如需提高试验压力须人工按标准表补核\n"
            );
        }

        if let Some(vac) = &rep.vacuum_check {
            let _ = writeln!(out, "## 三、主壳体全负压 (-0.1 MPa) 外压稳定性校核\n");
            let _ = writeln!(
                out,
                "- 临界外压：{:.3} MPa | 许用外压：{:.3} MPa | 最大无支撑长度：{:.0} mm",
                vac.critical_pressure_mpa,
                vac.allowable_external_pressure_mpa,
                vac.max_unsupported_length_mm
            );
            let _ = writeln!(out, "- 校核结论：{}", vac.recommendation);
            // 审核 P0-3：弹性简易式未按图算法校核，显式声明不得作为规范签发依据
            let _ = writeln!(
                out,
                "- ⚠ 本项为弹性失稳初算（GB/T 150.3-2024 A→B 图算法未接入），严禁作为规范校核签发依据\n"
            );
        }

        if let Some(tw) = &rep.tower_wind {
            // 审核 A4：近似公式阶段各项判定为 None（未校核）——展示「未校核」而非合格/超限
            let tw_status = |v: Option<bool>, fail_txt: &'static str| -> &'static str {
                match v {
                    Some(true) => "合格",
                    Some(false) => fail_txt,
                    None => "未校核",
                }
            };
            let _ = writeln!(
                out,
                "## 塔式容器风载荷、抗震及裙座/地脚螺栓校核（{}）\n",
                tw.standard
            );
            let _ = writeln!(
                out,
                "- 有效迎风直径 De：{:.2} m | 风振系数 βz：{:.2} | 底部风剪力 Fw：{:.1} kN | 风弯矩 Mw：{:.1} kN·m",
                tw.effective_wind_diameter_m,
                tw.wind_vibration_factor,
                tw.wind_base_shear_kn,
                tw.wind_base_moment_knm
            );
            let _ = writeln!(
                out,
                "- 地震剪力 Fek：{:.1} kN | 地震弯矩 Me：{:.1} kN·m | 控制组合弯矩 Mmax：{:.1} kN·m（{}）",
                tw.seismic_base_shear_kn,
                tw.seismic_base_moment_knm,
                tw.governing_moment_knm,
                tw.governing_case
            );
            let _ = writeln!(
                out,
                "- 裙座底截面压应力：{:.1} / {:.1} MPa（{}） | 裙座-封头焊缝截面（Mtop={:.1} kN·m）压应力：{:.1} / {:.1} MPa（{}）",
                tw.skirt_compressive_stress_mpa,
                tw.skirt_allowable_stress_mpa,
                tw_status(tw.skirt_passed, "超限"),
                tw.skirt_top_moment_knm,
                tw.skirt_top_stress_mpa,
                tw.skirt_top_allowable_mpa,
                tw_status(tw.skirt_top_passed, "超限")
            );
            let _ = writeln!(
                out,
                "- 地脚螺栓最大拉力：{:.1} kN，拉应力：{:.1} / {:.1} MPa（{}） | 混凝土基础局部承压：{:.2} / {:.1} MPa（{}） | 基础环厚：{:.0} mm（最小需 {:.1} mm，{}）",
                tw.anchor_bolt_tension_kn,
                tw.anchor_bolt_stress_mpa,
                tw.bolt_allowable_stress_mpa,
                tw_status(tw.bolts_passed, "超限"),
                tw.foundation_bearing_stress_mpa,
                tw.concrete_allowable_bearing_mpa,
                tw_status(tw.foundation_passed, "超限"),
                tw.base_ring_thickness_mm,
                tw.base_ring_min_thickness_mm,
                tw_status(tw.base_ring_passed, "偏薄")
            );
            let _ = writeln!(
                out,
                "- ⚠ 未校核披露：本节 βz / T1 / 等效重心为工程近似公式（尚未接入 NB/T 47041-2014 第 5/6 章原文），以上各项判定均为「未校核」，须人工按标准复核后方可用于设计交付。\n"
            );
            let _ = writeln!(out, "- 校核结论：{}\n", tw.note);
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    out,
                    "- 地脚螺栓座筋板压应力（NB/T 47041-2014 式 (93)~(95)）：σ_G = {:.1} / [σ]_c = {:.1} MPa（λ = {:.1}，λ_c = {:.1}），{}",
                    chk.rib_stress_mpa,
                    chk.rib_allowable_mpa,
                    chk.rib_slenderness,
                    chk.rib_critical_slenderness,
                    if chk.rib_passed { "合格" } else { "超限" }
                );
                let _ = writeln!(
                    out,
                    "- 地脚螺栓座盖板最大应力（式 (96)~(99)，{}盖板）：σ_z = {:.1} / {:.1} MPa，{}",
                    if chk.is_ring_cap { "环形" } else { "分块" },
                    chk.cap_stress_mpa,
                    chk.cap_allowable_mpa,
                    if chk.cap_passed { "合格" } else { "超限" }
                );
            }
        }

        if let Some(sz) = &rep.saddle_zick {
            let status_txt = |v: Option<bool>| match v {
                Some(true) => "合格",
                Some(false) => "超限",
                None => "未校核",
            };
            let _ = writeln!(
                out,
                "## 卧式容器双鞍座 Zick 局部应力校核（{}）\n",
                sz.standard
            );
            let _ = writeln!(
                out,
                "- 平均半径 Ra：{:.1} mm | 有效宽度 b2：{:.1} mm | 跨中弯矩 M1：{:.2} kN·m | 支座弯矩 M2：{:.2} kN·m",
                sz.mean_radius_ra_mm,
                sz.effective_width_b2_mm,
                sz.midspan_moment_nmm / 1.0e6,
                sz.saddle_moment_nmm / 1.0e6
            );
            let _ = writeln!(
                out,
                "- 校核结论：{}（{}）\n",
                status_txt(sz.passed),
                sz.note
            );
            if !sz.checks.is_empty() {
                out.push_str(
                    "| 分项 | 公式/表格出处 | 实算应力(MPa) | 许用限值(MPa) | 结论 | 说明 |\n",
                );
                out.push_str("|---|---|---:|---:|---|---|\n");
                for item in &sz.checks {
                    let _ = writeln!(
                        out,
                        "| {} | {} | {:.2} | {:.2} | {} | {} |",
                        item.name,
                        item.formula_ref,
                        item.actual_mpa,
                        item.limit_mpa,
                        status_txt(item.passed),
                        item.note
                    );
                }
                let _ = writeln!(out);
            }
        }

        let _ = writeln!(out, "## 四、受压主构件壁厚与 MAWP 逐件校核明细\n");
        if rep.design_pressure_mpa < 0.0 {
            // 如实声明：GB/T 150.3 外压圆筒设计为图算法（A→B 曲线查图），本机未实现；
            // 逐件校核对外压容器输出的内压口径壁厚仅为初算参考，不作为外压容器设计依据
            let _ = writeln!(
                out,
                "- ⚠ 外压/真空容器提示：规范级外压设计须按 GB/T 150.3 图算法（许用外压 [p] 曲线查图）执行，本机未实现该算法；本表逐件壁厚为内压口径初算与外压失稳预警，**不作为外压容器设计依据**\n"
            );
        }
        out.push_str("| 构件名称 | 类型 | 材料 | 材料标准 | 直径(mm) | [σ]^t(MPa) | 计算厚δ(mm) | 名义厚δn(mm) | 有效厚δe(mm) | 推荐δn(mm) | MAWP(MPa) | 结论 | 校核依据标准 |\n");
        out.push_str("|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|\n");
        for c in &rep.components {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {:.0} | {:.1} | {:.2} | {:.1} | {:.2} | {:.0} | {:.3} | {} | {} |",
                c.name,
                c.component_type,
                c.material,
                c.material_standard,
                c.calc_diameter_mm,
                c.allowable_stress_mpa,
                c.calculated_thickness_mm,
                c.nominal_thickness_mm,
                c.effective_thickness_mm,
                c.recommended_nominal_mm,
                c.mawp_mpa,
                if c.passed { "合格" } else { "不合格" },
                c.standard_basis,
            );
        }

        if !rep.nozzle_checks.is_empty() {
            let _ = writeln!(
                out,
                "\n## 五、管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）\n"
            );
            out.push_str("| 管口位号 | 母壳体 | DN(mm) | 接管壁厚(mm) | 补强圈 | 需补强A(mm²) | A1(mm²) | A2(mm²) | A3(mm²) | Ae(mm²) | 总有效(mm²) | 结论 | 校核依据标准 |\n");
            out.push_str("|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---|---|\n");
            for n in &rep.nozzle_checks {
                let _ = writeln!(
                    out,
                    "| {} | {} | {:.0} | {:.1} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {} | {} |",
                    n.nozzle_tag,
                    n.parent_name,
                    n.dn_mm,
                    n.nozzle_wall_mm,
                    if n.has_repad { "有" } else { "无" },
                    n.required_area_mm2,
                    n.shell_excess_a1_mm2,
                    n.nozzle_excess_a2_mm2,
                    n.weld_area_a3_mm2,
                    n.repad_area_ae_mm2,
                    n.available_area_mm2,
                    if n.passed { "合格" } else { "需补强" },
                    n.standard_basis,
                );
            }
        }

        if !rep.stiffening_rings.is_empty() {
            let _ = writeln!(
                out,
                "\n## 七、外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）\n"
            );
            out.push_str(
                "> 本节只输出截面实有惯性矩 I（与管口弹窗“截面力学实时输出”同一函数、完全同源）。\
                 GB/T 150.3-2024 对加强圈所需惯性矩 I_req 的规定尚无原文依据，故本节**不下合格判定**，接入原文后再补判据。\n\n",
            );
            out.push_str("| 装配节 | 加强圈 | 型钢类型 | 规格型号 | 安装位置 | h(mm) | t(mm) | 实有 I(mm⁴) | 形心C(mm) | 单圈重(kg) | 圈数 | 母体内径Di(mm) |\n");
            out.push_str("|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|\n");
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} | {:.0} | {:.0} | {:.0} | {:.1} | {:.1} | {} | {:.0} |",
                    r.assembly_name,
                    r.name,
                    r.profile_kind,
                    r.section_model,
                    r.position,
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
                );
            }
        }

        if !rep.validation_issues.is_empty() {
            let _ = writeln!(out, "\n## 六、工程与特种防腐内衬门禁自检\n");
            for issue in &rep.validation_issues {
                let _ = writeln!(
                    out,
                    "- [{:?}] **{} ({})**：{}",
                    issue.severity, issue.title, issue.component_tag, issue.message
                );
            }
        }
        out
    }

    /// 导出受压元件及开孔补强校核明细 CSV
    #[must_use]
    pub fn to_csv(rep: &StrengthCalcReport) -> String {
        let mut csv = String::from(
            "\u{feff}构件名称,类型,材料,材料标准,计算直径(mm),许用应力(MPa),焊缝系数,计算厚度(mm),设计厚度(mm),名义厚度(mm),有效厚度(mm),推荐名义厚度(mm),MAWP(MPa),结论,校核依据标准\n",
        );
        for c in &rep.components {
            let _ = writeln!(
                csv,
                "{},{},{},{},{:.0},{:.1},{:.2},{:.2},{:.2},{:.1},{:.2},{:.0},{:.3},{},{}",
                csv_escape(&c.name),
                csv_escape(&c.component_type),
                csv_escape(&c.material),
                csv_escape(&c.material_standard),
                c.calc_diameter_mm,
                c.allowable_stress_mpa,
                c.joint_efficiency,
                c.calculated_thickness_mm,
                c.design_thickness_mm,
                c.nominal_thickness_mm,
                c.effective_thickness_mm,
                c.recommended_nominal_mm,
                c.mawp_mpa,
                if c.passed { "合格" } else { "不合格" },
                csv_escape(&c.standard_basis),
            );
        }
        if !rep.nozzle_checks.is_empty() {
            csv.push_str("\n管口位号,母壳体,DN(mm),接管壁厚(mm),补强圈,需补强A(mm2),A1(mm2),A2(mm2),A3(mm2),Ae(mm2),总有效面积(mm2),结论,校核依据标准\n");
            for n in &rep.nozzle_checks {
                let _ = writeln!(
                    csv,
                    "{},{},{:.0},{:.1},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{}",
                    csv_escape(&n.nozzle_tag),
                    csv_escape(&n.parent_name),
                    n.dn_mm,
                    n.nozzle_wall_mm,
                    if n.has_repad { "有" } else { "无" },
                    n.required_area_mm2,
                    n.shell_excess_a1_mm2,
                    n.nozzle_excess_a2_mm2,
                    n.weld_area_a3_mm2,
                    n.repad_area_ae_mm2,
                    n.available_area_mm2,
                    if n.passed { "合格" } else { "需补强" },
                    csv_escape(&n.standard_basis),
                );
            }
        }
        if !rep.stiffening_rings.is_empty() {
            csv.push_str("\n装配节,加强圈名称,型钢类型,规格型号,安装位置,h(mm),t(mm),实有惯性矩I(mm4),形心C(mm),单圈重(kg),圈数,母体内径Di(mm),结论\n");
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    csv,
                    "{},{},{},{},{},{:.0},{:.0},{:.0},{:.1},{:.1},{},{:.0},仅实有值(I_req待标准原文)",
                    csv_escape(&r.assembly_name),
                    csv_escape(&r.name),
                    csv_escape(&r.profile_kind),
                    csv_escape(&r.section_model),
                    csv_escape(&r.position),
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
                );
            }
        }
        if let Some(tw) = &rep.tower_wind {
            csv.push_str("\n塔器风震校核依据,控制工况,风弯矩Mw(kN·m),地震弯矩Me(kN·m),控制弯矩Mmax(kN·m),裙座底压应力(MPa),裙座顶焊缝压应力(MPa),螺栓拉应力(MPa),基础承压(MPa),基础环实厚/最小厚(mm),结论\n");
            let _ = writeln!(
                csv,
                "{},{},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.2},{:.0}/{:.1},{}",
                csv_escape(&tw.standard),
                csv_escape(&tw.governing_case),
                tw.wind_base_moment_knm,
                tw.seismic_base_moment_knm,
                tw.governing_moment_knm,
                tw.skirt_compressive_stress_mpa,
                tw.skirt_top_stress_mpa,
                tw.anchor_bolt_stress_mpa,
                tw.foundation_bearing_stress_mpa,
                tw.base_ring_thickness_mm,
                tw.base_ring_min_thickness_mm,
                // 审核 A4：近似公式阶段判定为 None（未校核）
                match tw.passed {
                    Some(true) => "合格",
                    Some(false) => "不合格",
                    None => "未校核",
                },
            );
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    csv,
                    "\n螺栓座校核（NB/T 47041-2014 7.13.3/7.13.4）,F1(N),筋板σ_G(MPa),筋板[σ]_c(MPa),筋板λ,筋板λ_c,筋板结论,盖板型式,盖板σ_z(MPa),盖板许用(MPa),盖板结论"
                );
                let _ = writeln!(
                    csv,
                    "{},{:.0},{:.1},{:.1},{:.1},{:.1},{},{},{:.1},{:.1},{}",
                    csv_escape(&tw.standard),
                    chk.bolt_tension_n,
                    chk.rib_stress_mpa,
                    chk.rib_allowable_mpa,
                    chk.rib_slenderness,
                    chk.rib_critical_slenderness,
                    if chk.rib_passed { "合格" } else { "超限" },
                    if chk.is_ring_cap { "环形" } else { "分块" },
                    chk.cap_stress_mpa,
                    chk.cap_allowable_mpa,
                    if chk.cap_passed { "合格" } else { "超限" },
                );
            }
        }
        if !rep.unchecked_components.is_empty() {
            csv.push_str("\n未纳入强度校核受压元件,结论,说明\n");
            for item in &rep.unchecked_components {
                let _ = writeln!(
                    csv,
                    "{},未校核,本计算书未覆盖该受压元件强度公式须另行校核（如SW6）",
                    csv_escape(item),
                );
            }
        }
        csv
    }

    /// 将 `StrengthCalcReport` 转换为高惠风格可视化公式计算书 `FormulaReport`（供 `CalculateView` 展示与导出）
    #[must_use]
    pub fn to_formula_report(rep: &StrengthCalcReport) -> crate::silo::FormulaReport {
        use crate::silo::{FormulaReport, FormulaSection, FormulaStep};

        let mut sections = Vec::new();

        // 1. TSG 21-2016 法定划类与耐压试验
        let mut reg_steps = Vec::new();
        for ch in &rep.tsg21.chambers {
            reg_steps.push(FormulaStep {
                title: format!("{} p·V 乘积（{}）", ch.chamber_name, ch.chart_id),
                symbol_lhs: "p·V".to_string(),
                symbol_rhs: "p_design · V_internal".to_string(),
                substituted_rhs: format!(
                    "{:.3} MPa × {:.3} m³ → {}",
                    ch.design_pressure_mpa,
                    ch.volume_m3,
                    ch.category.display_name()
                ),
                result_value: ch.pv_mpa_m3,
                unit: "MPa·m³".to_string(),
                status_ok: Some(!ch.near_boundary_warning),
            });
        }
        if !rep.pressure_test.is_atmospheric {
            let tr = &rep.test_ratio;
            reg_steps.push(FormulaStep {
                title: "试验压力比值 [σ]/[σ]^t（GB 150.1 4.7.2.2 注 2 取各元件最小值）".to_string(),
                symbol_lhs: "[σ]/[σ]^t".to_string(),
                symbol_rhs: "min(各受压元件材料比值)".to_string(),
                substituted_rhs: if tr.uncovered.is_empty() {
                    format!("已计入 {} 个元件", tr.covered.len())
                } else {
                    format!(
                        "已计入 {} 个元件；未计入：{}",
                        tr.covered.len(),
                        tr.uncovered.join("；")
                    )
                },
                result_value: tr.ratio,
                unit: String::new(),
                status_ok: Some(tr.uncovered.is_empty()),
            });
            reg_steps.push(FormulaStep {
                title: "顶部液压试验压力（GB/T 150.1-2024）".to_string(),
                symbol_lhs: "p_T".to_string(),
                symbol_rhs: format!(
                    "{:.2} · p · ([σ] / [σ]^t)",
                    rep.pressure_test.basis.hydraulic_factor()
                ),
                substituted_rhs: format!(
                    "{:.2} × {:.3} MPa × {:.3}",
                    rep.pressure_test.basis.hydraulic_factor(),
                    rep.design_pressure_mpa,
                    rep.pressure_test.stress_ratio
                ),
                result_value: rep.pressure_test.hydraulic_mpa,
                unit: "MPa".to_string(),
                status_ok: None,
            });
            if rep.pressure_test.liquid_static_head_mpa > 0.001 {
                reg_steps.push(FormulaStep {
                    title: "底部实测液压试验压力（叠加液柱静压）".to_string(),
                    symbol_lhs: "p_T,bot".to_string(),
                    symbol_rhs: "p_T + ρ·g·H / 10⁶".to_string(),
                    substituted_rhs: format!(
                        "{:.2} MPa + {:.3} MPa",
                        rep.pressure_test.hydraulic_mpa, rep.pressure_test.liquid_static_head_mpa
                    ),
                    result_value: rep.pressure_test.hydraulic_bottom_mpa,
                    unit: "MPa".to_string(),
                    status_ok: None,
                });
            }
        }
        sections.push(FormulaSection {
            heading: "1 法定划类与耐压试验参数（TSG 21-2016 / GB/T 150.1-2024）".to_string(),
            steps: reg_steps,
        });

        // 2. 受压主构件壁厚与 MAWP 逐件校核
        let mut comp_steps = Vec::new();
        for c in &rep.components {
            comp_steps.push(FormulaStep {
                title: format!("{}（{}，{}）计算厚度", c.name, c.component_type, c.material),
                symbol_lhs: "δ".to_string(),
                symbol_rhs: c.formula_note.clone(),
                substituted_rhs: format!(
                    "D={:.0}mm, [σ]^t={:.1}MPa, φ={:.2} | 有效厚 δ_e={:.2}mm (名义 δ_n={:.1}mm)",
                    c.calc_diameter_mm,
                    c.allowable_stress_mpa,
                    c.joint_efficiency,
                    c.effective_thickness_mm,
                    c.nominal_thickness_mm
                ),
                result_value: c.calculated_thickness_mm,
                unit: "mm".to_string(),
                status_ok: Some(c.passed),
            });
            comp_steps.push(FormulaStep {
                title: format!("{} 最大允许工作压力", c.name),
                symbol_lhs: "MAWP".to_string(),
                symbol_rhs: "f(δ_e, [σ]^t, φ, D)".to_string(),
                substituted_rhs: format!(
                    "δ_e={:.2}mm, 推荐名义厚 δ_n≥{:.0}mm",
                    c.effective_thickness_mm, c.recommended_nominal_mm
                ),
                result_value: c.mawp_mpa,
                unit: "MPa".to_string(),
                status_ok: Some(c.passed && c.mawp_mpa + 1e-4 >= rep.design_pressure_mpa),
            });
        }
        if !comp_steps.is_empty() {
            sections.push(FormulaSection {
                heading: "2 受压主构件壁厚与 MAWP 校核（GB/T 150.3-2024）".to_string(),
                steps: comp_steps,
            });
        }

        // 3. 管口开孔补强等面积法
        if !rep.nozzle_checks.is_empty() {
            let noz_steps = rep
                .nozzle_checks
                .iter()
                .map(|n| FormulaStep {
                    title: format!(
                        "{}（母壳体 {}，DN{:.0}）有效补强面积",
                        n.nozzle_tag, n.parent_name, n.dn_mm
                    ),
                    symbol_lhs: "A_avail".to_string(),
                    symbol_rhs: "A_1 + A_2 + A_3 + A_e".to_string(),
                    substituted_rhs: format!(
                        "{:.1} + {:.1} + {:.1} + {:.1}  [需补强 A={:.1} mm²]",
                        n.shell_excess_a1_mm2,
                        n.nozzle_excess_a2_mm2,
                        n.weld_area_a3_mm2,
                        n.repad_area_ae_mm2,
                        n.required_area_mm2
                    ),
                    result_value: n.available_area_mm2,
                    unit: "mm²".to_string(),
                    status_ok: Some(n.passed),
                })
                .collect();
            sections.push(FormulaSection {
                heading: "3 管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）".to_string(),
                steps: noz_steps,
            });
        }

        // 4. 外压全负压稳定性
        if let Some(vac) = &rep.vacuum_check {
            sections.push(FormulaSection {
                heading: "4 主壳体全负压 (-0.1 MPa) 外压稳定性校核".to_string(),
                steps: vec![FormulaStep {
                    title: "许用外压校核".to_string(),
                    symbol_lhs: "[p]".to_string(),
                    symbol_rhs: "p_cr / 3.0".to_string(),
                    substituted_rhs: format!(
                        "{:.3} MPa / 3.0  [最大无支撑长 {:.0} mm]",
                        vac.critical_pressure_mpa, vac.max_unsupported_length_mm
                    ),
                    result_value: vac.allowable_external_pressure_mpa,
                    unit: "MPa".to_string(),
                    // 审核 P0-3：规范级结论随 normative_check 走（None=未按图算法校核）
                    status_ok: vac.normative_check,
                }],
            });
        }

        // 6. 外/内压加强圈截面惯性矩（只输出实有值，不下合格判定）
        if !rep.stiffening_rings.is_empty() {
            let ring_steps = rep
                .stiffening_rings
                .iter()
                .map(|r| FormulaStep {
                    title: format!(
                        "{}（{}{}，{}圈）实有惯性矩",
                        r.name,
                        if r.section_model.is_empty() {
                            r.profile_kind.clone()
                        } else {
                            r.section_model.clone()
                        },
                        if r.section_model.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", r.position)
                        },
                        r.count
                    ),
                    symbol_lhs: "I".to_string(),
                    symbol_rhs: "f(型钢截面, h, t)（pv-model 单一真源，与管口弹窗同源）"
                        .to_string(),
                    substituted_rhs: format!(
                        "h={:.0}mm, t={:.0}mm, C={:.1}mm, 单圈 {:.1}kg, Di={:.0}mm",
                        r.height_mm,
                        r.thickness_mm,
                        r.centroid_mm,
                        r.unit_weight_kg,
                        r.parent_di_mm
                    ),
                    result_value: r.inertia_mm4,
                    unit: "mm4".to_string(),
                    // GB/T 150.3-2024 所需惯性矩 I_req 判据尚无原文依据，禁止臆造合格结论
                    status_ok: None,
                })
                .collect();
            sections.push(FormulaSection {
                heading: "6 外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）"
                    .to_string(),
                steps: ring_steps,
            });
        }

        // 5. 塔器风载荷与抗震校核
        if let Some(tw) = &rep.tower_wind {
            let mut tower_steps = vec![
                FormulaStep {
                    title: format!("底部控制组合弯矩（{}）", tw.governing_case),
                    symbol_lhs: "M_max".to_string(),
                    symbol_rhs: "max(M_w, M_e)".to_string(),
                    substituted_rhs: format!(
                        "Mw={:.1} kN·m, Me={:.1} kN·m",
                        tw.wind_base_moment_knm, tw.seismic_base_moment_knm
                    ),
                    result_value: tw.governing_moment_knm,
                    unit: "kN·m".to_string(),
                    status_ok: None,
                },
                FormulaStep {
                    title: "裙座底截面轴向压应力".to_string(),
                    symbol_lhs: "σ_skirt".to_string(),
                    symbol_rhs: "M_max / W_skirt + W_op / A_skirt".to_string(),
                    substituted_rhs: format!(
                        "许用压应力 [σ]_c = {:.1} MPa",
                        tw.skirt_allowable_stress_mpa
                    ),
                    result_value: tw.skirt_compressive_stress_mpa,
                    unit: "MPa".to_string(),
                    // 审核 A4：近似公式阶段判定为 None（未校核）
                    status_ok: tw.skirt_passed,
                },
                FormulaStep {
                    title: "地脚螺栓最大拉应力".to_string(),
                    symbol_lhs: "σ_bolt".to_string(),
                    symbol_rhs: "F_b,max / A_root".to_string(),
                    substituted_rhs: format!(
                        "最大拉力 {:.1} kN，许用拉应力 {:.1} MPa",
                        tw.anchor_bolt_tension_kn, tw.bolt_allowable_stress_mpa
                    ),
                    result_value: tw.anchor_bolt_stress_mpa,
                    unit: "MPa".to_string(),
                    // 审核 A4：近似公式阶段判定为 None（未校核）
                    status_ok: tw.bolts_passed,
                },
                FormulaStep {
                    title: "基础环最小所需厚度".to_string(),
                    symbol_lhs: "δ_base,min".to_string(),
                    symbol_rhs: "f(σ_concrete, a_cantilever)".to_string(),
                    substituted_rhs: format!(
                        "实取 δ_base={:.0}mm，基础承压 {:.2}/{:.1} MPa",
                        tw.base_ring_thickness_mm,
                        tw.foundation_bearing_stress_mpa,
                        tw.concrete_allowable_bearing_mpa
                    ),
                    result_value: tw.base_ring_min_thickness_mm,
                    unit: "mm".to_string(),
                    // 审核 A4：近似公式阶段判定为 None（未校核）；两项均为 Some(true) 才算通过
                    status_ok: match (tw.base_ring_passed, tw.foundation_passed) {
                        (Some(true), Some(true)) => Some(true),
                        (Some(false), _) | (_, Some(false)) => Some(false),
                        _ => None,
                    },
                },
            ];
            // 地脚螺栓座筋板 / 盖板校核（NB/T 47041-2014 7.13.3 / 7.13.4）
            if let Some(chk) = &tw.chair_check {
                tower_steps.push(FormulaStep {
                    title: "地脚螺栓座筋板压应力（NB/T 47041-2014 式 (93)~(95)）".to_string(),
                    symbol_lhs: "σ_G".to_string(),
                    symbol_rhs: "F1 / (n1·δ_G·l2')".to_string(),
                    substituted_rhs: format!(
                        "λ = {:.1}，λ_c = {:.1}，[σ]_c = {:.1} MPa",
                        chk.rib_slenderness, chk.rib_critical_slenderness, chk.rib_allowable_mpa
                    ),
                    result_value: chk.rib_stress_mpa,
                    unit: "MPa".to_string(),
                    status_ok: Some(chk.rib_passed),
                });
                tower_steps.push(FormulaStep {
                    title: "地脚螺栓座盖板最大应力（式 (96)~(99)）".to_string(),
                    symbol_lhs: "σ_z".to_string(),
                    symbol_rhs: "k·F1·l3' / [(l2' − d3)·δ_c² (+ (l4' − d2)·δ_z²)]".to_string(),
                    substituted_rhs: format!(
                        "{}盖板，[σ]_cap = {:.1} MPa",
                        if chk.is_ring_cap {
                            "环形（k=3/4）"
                        } else {
                            "分块（k=1）"
                        },
                        chk.cap_allowable_mpa
                    ),
                    result_value: chk.cap_stress_mpa,
                    unit: "MPa".to_string(),
                    status_ok: Some(chk.cap_passed),
                });
            }
            sections.push(FormulaSection {
                heading: format!("5 塔式容器风载与抗震校核（{}）", tw.standard),
                steps: tower_steps,
            });
        }

        if !rep.unchecked_components.is_empty() {
            let unchecked_steps = rep
                .unchecked_components
                .iter()
                .map(|item| FormulaStep {
                    title: "未纳入强度校核的受压元件".to_string(),
                    symbol_lhs: "未校核".to_string(),
                    symbol_rhs: "须按 SW6 等另行校核".to_string(),
                    substituted_rhs: item.clone(),
                    result_value: 0.0,
                    unit: String::new(),
                    status_ok: None,
                })
                .collect();
            sections.push(FormulaSection {
                heading: "未纳入强度校核的受压元件（须另行校核）".to_string(),
                steps: unchecked_steps,
            });
        }

        FormulaReport {
            title: format!(
                "压力容器强度校核公式计算书 — {} ({})",
                rep.equipment_tag, rep.equipment_name
            ),
            standard_ref: format!("{} / TSG 21-2016", rep.design_code),
            summary_line: format!(
                "{} | 设计条件 {:.3} MPa / {:.1} ℃ | C2={:.1} mm | φ={:.2} | 结论: {}",
                rep.tsg21.category_name,
                rep.design_pressure_mpa,
                rep.design_temp_c,
                rep.corrosion_allowance_mm,
                rep.weld_joint_efficiency,
                if !rep.all_passed {
                    if rep.unchecked_components.is_empty() {
                        "存在不合格项".to_string()
                    } else {
                        format!(
                            "存在不合格项，另有 {} 个受压元件未校核",
                            rep.unchecked_components.len()
                        )
                    }
                } else if rep.unchecked_components.is_empty() {
                    "全部合格".to_string()
                } else if rep.components.is_empty() {
                    format!(
                        "无已校核受压主件，{} 个受压元件未校核",
                        rep.unchecked_components.len()
                    )
                } else {
                    format!(
                        "已校核项合格，{} 个受压元件未校核",
                        rep.unchecked_components.len()
                    )
                }
            ),
            sections,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compliance::MediumHazardGroup;
    use pv_model::presets::preset_v1101_vertical_ptfe_tank;

    #[test]
    fn tbd_classification_markdown_does_not_claim_non_supervised() {
        let mut doc = preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.8;
        doc.meta.set_working_pressure_mpa(None);
        doc.meta.set_medium_phase(None);

        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(rep.tsg21.classification_tbd);

        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("TBD（待划类确认后判定）"));
        assert!(md.contains("TBD（划类输入不完整）"));
        assert!(
            !md.contains("免监检"),
            "划类 TBD 时计算书不得出现「免监检」字样:\n{md}"
        );
    }

    #[test]
    fn valid_non_supervised_markdown_still_shows_non_supervised() {
        let mut doc = preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 0.08;
        doc.meta.set_working_pressure_mpa(Some(0.05));
        doc.meta
            .set_medium_phase(Some(pv_model::TechSpecMediumPhase::GasOrLiquefiedGas));

        let rep = StrengthReportEngine::evaluate(&doc, MediumHazardGroup::Group2General, false);
        assert!(!rep.tsg21.classification_tbd);
        assert!(!rep.tsg21.requires_gov_inspection);

        let md = StrengthReportEngine::to_markdown(&rep);
        assert!(md.contains("免监检"));
    }
}
