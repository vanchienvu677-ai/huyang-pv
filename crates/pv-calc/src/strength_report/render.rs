//! 压力容器强度计算书多格式输出（Markdown / CSV / A4 打印 HTML / 可视化公式视图）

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

        // 如实说明取值口径：模型未单独录入工作压力与介质相态（全部调用点以设计压力充当工作压力位、相态固定）
        let _ = writeln!(
            out,
            "- 说明：模型未单独录入工作压力与介质相态——划类按设计压力作工作压力、相态按气体/液化气体保守取值\n"
        );
        let _ = writeln!(out, "- **容器类别**：{}", rep.tsg21.category_name);
        let _ = writeln!(
            out,
            "- **法定监检 / 制造许可**：{} | {}",
            if rep.tsg21.requires_gov_inspection {
                "需要监检"
            } else {
                "免监检"
            },
            rep.tsg21.min_license_level
        );
        let _ = writeln!(
            out,
            "- **推荐 A/B 类焊缝无损检测比例**（NB/T 47013.2~5-2015 《承压设备无损检测》）：{:.0}%",
            rep.tsg21.recommended_ndt_ratio_pct
        );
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

    /// 导出可浏览器直接打印 / 另存为 PDF 的 A4 正式排版强度计算书 HTML
    #[must_use]
    pub fn to_printable_html(rep: &StrengthCalcReport, company_name: &str) -> String {
        let mut h = String::with_capacity(12_288);
        let company = if company_name.trim().is_empty() {
            "-"
        } else {
            company_name.trim()
        };
        let has_atm_oversized =
            rep.design_pressure_mpa <= 0.0 && rep.nozzle_checks.iter().any(|n| !n.passed);
        let unchecked_n = rep.unchecked_components.len();
        let status_cls = if !rep.all_passed {
            "fail"
        } else if unchecked_n > 0 || has_atm_oversized {
            "warn"
        } else {
            "ok"
        };
        let status_txt = if !rep.all_passed {
            if unchecked_n > 0 {
                format!("存在不合格项（另有 {unchecked_n} 个受压元件未校核）")
            } else {
                "存在不合格项（请复核）".to_string()
            }
        } else if rep.components.is_empty() && unchecked_n > 0 {
            format!("无已校核受压主件（{unchecked_n} 个受压元件未校核）")
        } else if has_atm_oversized && unchecked_n > 0 {
            format!("主件合格（含大开孔待复核，{unchecked_n} 个受压元件未校核）")
        } else if has_atm_oversized {
            "主件合格（含大开孔待专项复核）".to_string()
        } else if unchecked_n > 0 {
            format!("已校核项合格（{unchecked_n} 个受压元件未校核）")
        } else {
            "整机强度校核合格".to_string()
        };

        let _ = write!(
            h,
            r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'" />
<title>压力容器强度校核与设计计算书 — {tag} ({name})</title>
<style>
  @page {{ size: A4 portrait; margin: 15mm 13mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif;
    color: #1f2937;
    background: #eef2f7;
    margin: 0;
    padding: 20px;
    font-size: 12px;
    line-height: 1.55;
  }}
  .toolbar {{
    max-width: 210mm;
    margin: 0 auto 12px auto;
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: #ffffff;
    border: 1px solid #d2dbe6;
    border-radius: 6px;
    padding: 8px 14px;
  }}
  .toolbar button {{
    background: #1092a8;
    color: #fff;
    border: none;
    border-radius: 4px;
    padding: 6px 14px;
    font-size: 12px;
    cursor: pointer;
  }}
  .toolbar button:hover {{ background: #0c788b; }}
  .sheet {{
    max-width: 210mm;
    margin: 0 auto;
    background: #ffffff;
    border: 1px solid #cfd8e3;
    box-shadow: 0 4px 18px rgba(15, 23, 42, 0.08);
    padding: 18mm 15mm;
  }}
  .header {{
    border-bottom: 2px solid #1092a8;
    padding-bottom: 10px;
    margin-bottom: 14px;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
  }}
  .header h1 {{
    margin: 0 0 4px 0;
    font-size: 20px;
    color: #0d4a5e;
    letter-spacing: 0.5px;
  }}
  .header .sub {{ font-size: 12px; color: #4b5563; }}
  .badge {{
    display: inline-block;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
  }}
  .badge.ok {{ background: #e6f6ec; color: #137333; border: 1px solid #a8dab5; }}
  .badge.fail {{ background: #fdecea; color: #b3261e; border: 1px solid #f2b8b5; }}
  .badge.warn {{ background: #fef7e0; color: #8a5300; border: 1px solid #f5d48a; }}
  h2 {{
    font-size: 14px;
    color: #0d4a5e;
    border-left: 3.5px solid #1092a8;
    padding-left: 8px;
    margin: 16px 0 8px 0;
  }}
  table {{
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 10px;
    font-size: 11px;
  }}
  th, td {{
    border: 1px solid #cbd5e1;
    padding: 5px 6px;
    text-align: left;
    vertical-align: middle;
  }}
  th {{
    background: #f1f6fa;
    color: #1e3a52;
    font-weight: 600;
  }}
  td.num, th.num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  td.ctr, th.ctr {{ text-align: center; }}
  .kv-table td.k {{ width: 22%; background: #f8fafc; font-weight: 600; color: #334155; }}
  .kv-table td.v {{ width: 28%; }}
  .note-box {{
    background: #f8fafc;
    border: 1px solid #d5e0ea;
    border-radius: 4px;
    padding: 8px 10px;
    margin-bottom: 10px;
    font-size: 11.5px;
  }}
  .sign-table {{ margin-top: 18px; }}
  .sign-table th {{ text-align: center; width: 25%; }}
  .sign-table td {{ height: 34px; text-align: center; color: #64748b; }}
  .footer-note {{
    margin-top: 12px;
    font-size: 10.5px;
    color: #64748b;
    display: flex;
    justify-content: space-between;
  }}
  @media print {{
    body {{ background: #fff; padding: 0; }}
    .toolbar {{ display: none; }}
    .sheet {{ border: none; box-shadow: none; padding: 0; max-width: none; }}
    tr, .note-box {{ break-inside: avoid; }}
  }}
</style>
</head>
<body>
<div class="toolbar">
  <span>PVStudio — GB/T 150.1~150.4-2024 强度校核与设计计算书（A4 打印版）</span>
  <button onclick="window.print()">打印 / 另存为 PDF</button>
</div>
<div class="sheet">
  <div class="header">
    <div>
      <h1>压力容器强度校核与设计计算书</h1>
      <div class="sub">设计单位：{company} &nbsp;|&nbsp; 设备位号：<strong>{tag}</strong> &nbsp;|&nbsp; 设备名称：<strong>{name}</strong></div>
    </div>
    <div><span class="badge {status_cls}">{status_txt}</span></div>
  </div>

  <h2>{sec1_title}</h2>
  <table class="kv-table">
    <tr>
      <td class="k">设计规范</td><td class="v">{code}</td>
      <td class="k">法定监察依据</td><td class="v">{reg_basis}</td>
    </tr>
    <tr>
      <td class="k">设计压力 p</td><td class="v">{p:.3} MPa</td>
      <td class="k">设计温度 t</td><td class="v">{t:.1} ℃</td>
    </tr>
    <tr>
      <td class="k">腐蚀裕量 C2</td><td class="v">{c2:.1} mm</td>
      <td class="k">焊接接头系数 φ</td><td class="v">{phi:.2}</td>
    </tr>
    <tr>
      <td class="k">容器类别</td><td class="v"><strong>{cat}</strong></td>
      <td class="k">监检与制造许可</td><td class="v">{gov} / {lic}</td>
    </tr>
    <tr>
      <td class="k">推荐 A/B 类焊缝 NDT</td><td class="v">{ndt:.0}%（NB/T 47013.2~5-2015 《承压设备无损检测》）</td>
      <td class="k">{test_label}</td><td class="v">{ptest}</td>
    </tr>
  </table>
"#,
            tag = pv_text::escape_html(&rep.equipment_tag),
            name = pv_text::escape_html(&rep.equipment_name),
            company = pv_text::escape_html(company),
            status_cls = status_cls,
            status_txt = status_txt,
            sec1_title = if rep.design_pressure_mpa <= 0.0 {
                "一、设计规范、基本工况与常压容器划类"
            } else {
                "一、设计规范、基本工况与 TSG 21-2016 法定划类"
            },
            code = pv_text::escape_html(&rep.design_code),
            reg_basis = if rep.design_pressure_mpa <= 0.0 {
                "常压非监检容器（NB/T 47003.1-2022 《钢制焊接常压容器》）"
            } else {
                "TSG 21-2016 《固定式压力容器安全技术监察规程》"
            },
            p = rep.design_pressure_mpa,
            t = rep.design_temp_c,
            c2 = rep.corrosion_allowance_mm,
            phi = rep.weld_joint_efficiency,
            cat = pv_text::escape_html(&rep.tsg21.category_name),
            gov = if rep.tsg21.requires_gov_inspection {
                "需要法定监检"
            } else {
                "免监检"
            },
            lic = pv_text::escape_html(&rep.tsg21.min_license_level),
            ndt = rep.tsg21.recommended_ndt_ratio_pct,
            test_label = if rep.design_pressure_mpa <= 0.0 {
                "试验要求（NB/T 47003.1-2022）"
            } else {
                "耐压试验（GB/T 150.1-2024）"
            },
            ptest = if rep.design_pressure_mpa <= 0.0 {
                "盛水试漏（充水至最高液位保压检查无渗漏）".to_string()
            } else {
                pv_text::escape_html(&rep.pressure_test.describe())
            },
        );

        if !rep.unchecked_components.is_empty() {
            h.push_str(
                "  <div class=\"note-box\" style=\"background:#fef7e0;border-color:#f5d48a;color:#734200;\">\n\
                 <strong>⚠ 未纳入本计算书强度校核的受压元件（须另行按 SW6 等专项校核）：</strong>\n    <ul style=\"margin:4px 0 0 18px;padding:0;\">\n",
            );
            for item in &rep.unchecked_components {
                let _ = writeln!(h, "      <li>{}</li>", pv_text::escape_html(item));
            }
            h.push_str("    </ul>\n  </div>\n");
        }

        if let Some(vac) = &rep.vacuum_check {
            // 审核 P0-3：图算法未接入前不得签发「稳定合格」绿标，弹性初算通过一律标警示黄
            let (vcls, vtxt) = match (vac.normative_check, vac.is_stable) {
                (Some(true), true) => ("ok", "稳定合格"),
                (Some(true), false) => ("fail", "失稳"),
                (_, false) => ("fail", "失稳风险（弹性初算）"),
                (_, true) => ("warn", "弹性初算通过·未按 GB/T 150.3 图算法校核"),
            };
            let _ = write!(
                h,
                r#"  <h2>二、主壳体全负压 (-0.1 MPa) 外压稳定性校核</h2>
  <div class="note-box">
    <span class="badge {vcls}">{vtxt}</span>&nbsp;
    临界外压：<strong>{pc:.3} MPa</strong> &nbsp;|&nbsp;
    许用外压：<strong>{pa:.3} MPa</strong> &nbsp;|&nbsp;
    最大无支撑长度：<strong>{lmax:.0} mm</strong><br />
    校核结论：{rec}
  </div>
"#,
                pc = vac.critical_pressure_mpa,
                pa = vac.allowable_external_pressure_mpa,
                lmax = vac.max_unsupported_length_mm,
                rec = pv_text::escape_html(&vac.recommendation),
            );
        }

        if let Some(tw) = &rep.tower_wind {
            // 审核 A4：近似公式阶段判定为 None（未校核）——徽章用中性 warn 色
            let (tcls, ttxt) = match tw.passed {
                Some(true) => ("ok", "风震校核合格"),
                Some(false) => ("fail", "风震超限"),
                None => ("warn", "风震未校核（须人工复核）"),
            };
            let _ = write!(
                h,
                r#"  <h2>塔式容器风载荷、抗震及裙座/地脚螺栓校核（{std}）</h2>
  <div class="note-box">
    <span class="badge {tcls}">{ttxt}</span>&nbsp;
    控制工况：<strong>{gcase}</strong> &nbsp;|&nbsp;
    底部风弯矩 Mw：<strong>{mw:.1} kN·m</strong> &nbsp;|&nbsp;
    地震弯矩 Me：<strong>{me:.1} kN·m</strong> &nbsp;|&nbsp;
    控制弯矩 Mmax：<strong>{mmax:.1} kN·m</strong><br />
    裙座底压应力：<strong>{sc:.1} / {sa:.1} MPa</strong> &nbsp;|&nbsp;
    裙座-封头焊缝压应力：<strong>{st_top:.1} / {sa_top:.1} MPa</strong>（Mtop={mtop:.1} kN·m）<br />
    地脚螺栓拉应力：<strong>{sb:.1} / {sba:.1} MPa</strong> &nbsp;|&nbsp;
    混凝土基础承压：<strong>{fc:.2} / {fca:.1} MPa</strong> &nbsp;|&nbsp;
    基础环厚：<strong>{br_t:.0} mm</strong>（最小需 {br_min:.1} mm）<br />
    {note}
  </div>
"#,
                std = pv_text::escape_html(&tw.standard),
                gcase = pv_text::escape_html(&tw.governing_case),
                mw = tw.wind_base_moment_knm,
                me = tw.seismic_base_moment_knm,
                mmax = tw.governing_moment_knm,
                sc = tw.skirt_compressive_stress_mpa,
                sa = tw.skirt_allowable_stress_mpa,
                st_top = tw.skirt_top_stress_mpa,
                sa_top = tw.skirt_top_allowable_mpa,
                mtop = tw.skirt_top_moment_knm,
                sb = tw.anchor_bolt_stress_mpa,
                sba = tw.bolt_allowable_stress_mpa,
                fc = tw.foundation_bearing_stress_mpa,
                fca = tw.concrete_allowable_bearing_mpa,
                br_t = tw.base_ring_thickness_mm,
                br_min = tw.base_ring_min_thickness_mm,
                note = pv_text::escape_html(&tw.note),
            );
            if let Some(chk) = &tw.chair_check {
                let _ = writeln!(
                    h,
                    r#"  <div class="note-box">地脚螺栓座校核（NB/T 47041-2014 7.13.3 / 7.13.4）：筋板压应力 σ_G = <strong>{sg:.1} / [σ]_c {sga:.1} MPa</strong>（λ = {lam:.1}，λ_c = {lamc:.1}），{rl}；{cap}盖板最大应力 σ_z = <strong>{sz:.1} / {sza:.1} MPa</strong>，{cl}。</div>
"#,
                    sg = chk.rib_stress_mpa,
                    sga = chk.rib_allowable_mpa,
                    lam = chk.rib_slenderness,
                    lamc = chk.rib_critical_slenderness,
                    rl = if chk.rib_passed { "合格" } else { "超限" },
                    cap = if chk.is_ring_cap { "环形" } else { "分块" },
                    sz = chk.cap_stress_mpa,
                    sza = chk.cap_allowable_mpa,
                    cl = if chk.cap_passed { "合格" } else { "超限" },
                );
            }
        }

        h.push_str(
            r#"  <h2>三、受压主构件壁厚与 MAWP 逐件强度校核（GB/T 150.3-2024）</h2>
  <table>
    <thead>
      <tr>
        <th>构件名称</th><th>类型</th><th>材料牌号</th><th class="num">直径(mm)</th>
        <th class="num">[σ]^t(MPa)</th><th class="num">计算δ(mm)</th><th class="num">名义δn(mm)</th>
        <th class="num">有效δe(mm)</th><th class="num">推荐δn(mm)</th><th class="num">MAWP(MPa)</th>
        <th class="ctr">结论</th><th>公式与依据标准</th>
      </tr>
    </thead>
    <tbody>
"#,
        );
        for c in &rep.components {
            let (cls, lbl) = if c.passed {
                ("ok", "合格")
            } else {
                ("fail", "不合格")
            };
            let _ = write!(
                h,
                r#"      <tr>
        <td><strong>{n}</strong></td><td>{ty}</td><td>{mat}<br /><span style="color:#64748b;font-size:10px">{mstd}</span></td>
        <td class="num">{d:.0}</td><td class="num">{st:.1}</td><td class="num">{calc:.2}</td>
        <td class="num">{nom:.1}</td><td class="num">{eff:.2}</td><td class="num">{rec:.0}</td>
        <td class="num">{mawp:.3}</td><td class="ctr"><span class="badge {cls}">{lbl}</span></td>
        <td>{fnote}<br /><span style="color:#64748b;font-size:10px">{basis}</span></td>
      </tr>
"#,
                n = pv_text::escape_html(&c.name),
                ty = pv_text::escape_html(&c.component_type),
                mat = pv_text::escape_html(&c.material),
                mstd = pv_text::escape_html(&c.material_standard),
                d = c.calc_diameter_mm,
                st = c.allowable_stress_mpa,
                calc = c.calculated_thickness_mm,
                nom = c.nominal_thickness_mm,
                eff = c.effective_thickness_mm,
                rec = c.recommended_nominal_mm,
                mawp = c.mawp_mpa,
                cls = cls,
                lbl = lbl,
                fnote = pv_text::escape_html(&c.formula_note),
                basis = pv_text::escape_html(&c.standard_basis),
            );
        }
        h.push_str("    </tbody>\n  </table>\n");

        if !rep.nozzle_checks.is_empty() {
            h.push_str(
                r#"  <h2>四、管口开孔补强等面积法校核（GB/T 150.3-2024 第 6 章）</h2>
  <table>
    <thead>
      <tr>
        <th>管口位号</th><th>母壳体</th><th class="num">DN(mm)</th><th class="ctr">补强圈</th>
        <th class="num">需补强A(mm²)</th><th class="num">A1(mm²)</th><th class="num">A2(mm²)</th>
        <th class="num">A3(mm²)</th><th class="num">Ae(mm²)</th><th class="num">总有效(mm²)</th>
        <th class="ctr">结论</th><th>说明与依据标准</th>
      </tr>
    </thead>
    <tbody>
"#,
            );
            for n in &rep.nozzle_checks {
                let (cls, lbl) = if n.passed {
                    ("ok", "合格")
                } else {
                    ("fail", "需补强")
                };
                let _ = write!(
                    h,
                    r#"      <tr>
        <td><strong>{tag}</strong></td><td>{par}</td><td class="num">{dn:.0}</td>
        <td class="ctr">{rp}</td><td class="num">{req:.1}</td><td class="num">{a1:.1}</td>
        <td class="num">{a2:.1}</td><td class="num">{a3:.1}</td><td class="num">{ae:.1}</td>
        <td class="num"><strong>{av:.1}</strong></td><td class="ctr"><span class="badge {cls}">{lbl}</span></td>
        <td>{note}<br /><span style="color:#64748b;font-size:10px">{basis}</span></td>
      </tr>
"#,
                    tag = pv_text::escape_html(&n.nozzle_tag),
                    par = pv_text::escape_html(&n.parent_name),
                    dn = n.dn_mm,
                    rp = if n.has_repad { "有" } else { "无" },
                    req = n.required_area_mm2,
                    a1 = n.shell_excess_a1_mm2,
                    a2 = n.nozzle_excess_a2_mm2,
                    a3 = n.weld_area_a3_mm2,
                    ae = n.repad_area_ae_mm2,
                    av = n.available_area_mm2,
                    cls = cls,
                    lbl = lbl,
                    note = pv_text::escape_html(&n.note),
                    basis = pv_text::escape_html(&n.standard_basis),
                );
            }
            h.push_str("    </tbody>\n  </table>\n");
        }

        if !rep.validation_issues.is_empty() {
            h.push_str(
                "  <h2>五、工程与特种防腐内衬制造门禁自检</h2>\n  <div class=\"note-box\">\n",
            );
            for issue in &rep.validation_issues {
                let _ = writeln!(
                    h,
                    "    <div>• [<strong>{sev:?}</strong>] {tag} — {title}：{msg}</div>",
                    sev = issue.severity,
                    tag = pv_text::escape_html(&issue.component_tag),
                    title = pv_text::escape_html(&issue.title),
                    msg = pv_text::escape_html(&issue.message),
                );
            }
            h.push_str("  </div>\n");
        }

        if !rep.stiffening_rings.is_empty() {
            h.push_str(
                r#"  <h2>六、外/内压加强圈截面惯性矩实有值（I_req 判据待 GB/T 150.3-2024 原文接入）</h2>
  <div class="note-box">本节只输出截面实有惯性矩 I（与管口弹窗“截面力学实时输出”同一函数、完全同源）。GB/T 150.3-2024 对加强圈所需惯性矩 I_req 的规定尚无原文依据，故本节<b>不下合格判定</b>，接入原文后再补判据。</div>
  <table>
    <thead>
      <tr>
        <th>装配节</th><th>加强圈</th><th>型钢类型</th><th>规格型号</th><th>安装位置</th>
        <th class="num">h(mm)</th><th class="num">t(mm)</th><th class="num">实有 I(mm⁴)</th>
        <th class="num">形心C(mm)</th><th class="num">单圈重(kg)</th><th class="ctr">圈数</th>
        <th class="num">母体内径Di(mm)</th>
      </tr>
    </thead>
    <tbody>
"#,
            );
            for r in &rep.stiffening_rings {
                let _ = writeln!(
                    h,
                    "      <tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.0}</td><td class=\"num\">{:.1}</td><td class=\"num\">{:.1}</td><td class=\"ctr\">{}</td><td class=\"num\">{:.0}</td></tr>",
                    pv_text::escape_html(&r.assembly_name),
                    pv_text::escape_html(&r.name),
                    pv_text::escape_html(&r.profile_kind),
                    pv_text::escape_html(&r.section_model),
                    pv_text::escape_html(&r.position),
                    r.height_mm,
                    r.thickness_mm,
                    r.inertia_mm4,
                    r.centroid_mm,
                    r.unit_weight_kg,
                    r.count,
                    r.parent_di_mm,
                );
            }
            h.push_str("    </tbody>\n  </table>\n");
        }

        let footer_basis = if rep.design_pressure_mpa <= 0.0 {
            "依据 NB/T 47003.1-2022 《钢制焊接常压容器》 及 NB/T 47041-2014 《塔式容器》 生成"
        } else {
            "依据 GB/T 150.1~150.4-2024 《压力容器》 及 TSG 21-2016 《固定式压力容器安全技术监察规程》 生成"
        };
        let _ = write!(
            h,
            r#"  <table class="sign-table">
    <thead>
      <tr><th>编制 / 设计</th><th>校核</th><th>审核</th><th>审定</th></tr>
    </thead>
    <tbody>
      <tr><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td></tr>
    </tbody>
  </table>
  <div class="footer-note">
    <span>{footer_basis}</span>
    <span>PVStudio 数字化交付平台</span>
  </div>
  <div style="margin-top:6px;font-size:8pt;color:#64748b;line-height:1.45;">
    工程免责声明：本计算书基于参数化模型与工程算法自动生成，供前期方案设计与成本估算参考；正式压力容器设计与制造须由具备相应特种设备设计资质的单位依据现行国家标准及法定审图程序复核签章。
  </div>
</div>
</body>
</html>
"#,
        );
        h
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
