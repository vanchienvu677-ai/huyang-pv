//! L4 引擎报价、焊缝、计算校核与导出/文档文件 I/O 命令处理器（解耦四第 1 条）
//!
//! 从 `lib.rs` 拆分出的高内聚处理器：`EngineCommand` 域（报价/焊缝/校核，纯内存）
//! 与 `ExportCommand` 域（导出与文档磁盘 I/O）共用本模块，全部处理器返回
//! `Result<CommandOutcome, EngineError>` 强类型错误。

use super::{DocumentTab, PvEngine, normalize_doc_path_key};
use crate::CommandOutcome;
use crate::engine_error::EngineError;
use crate::export_commands::{ExportCommand, validate_export_target};

use pv_calc::{
    MediumHazardGroup, SiloDesignInput, SiloEngine, SphericalTankEngine, SphericalTankInput,
    StorageTankDesignInput, StorageTankEngine, WoundTubeEngine, WoundTubeInput,
};
use pv_export::issue_gate::ExportComplianceContext;
use pv_export::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, ExportBomTable,
    ExportTechSummary, FabricationDxfOptions, FeaExportOptions, HlrDxfOptions, HtmlDeliveryOptions,
    MeshExportOptions, PdmsExportOptions, StepExportOptions, export_dwg_native_with_compliance,
    export_dxf_r12, export_fabrication_dxf_r12, export_fea_inp_to_file,
    export_foundation_dxf_to_file, export_foundation_load_csv, export_hlr_projection_dxf_to_file,
    export_html_delivery_to_file, export_mesh_to_file, export_pdms_macro_to_file,
    export_selected_part_drawings_with_compliance, export_step_ap214,
    export_visible_projection_dxf_r12,
};
use pv_fab_quote::{CappEngine, PricingProfile, QuoteReport, WeldClass, WeldConsumableEngine};
use pv_model::AttachmentKind;
use pv_storage::{
    is_ghpv_file, load_ghpv_with_geometry_and_report, load_pvdoc, save_ghpv_with_preview,
    save_pvdoc,
};

/// 临时文件 + rename 原子写，避免 DXF 成功而 CSV 残缺的半交付包
fn atomic_write_bytes(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = std::fs::remove_file(&tmp);
            Err(err)
        }
    }
}

/// 汇总当前文档全部换热管束的布管阻断告警（导出/报价入口消息后缀；空串 = 无阻断）。
///
/// 门禁口径：`pv_model::tube_bundle_gate_issues` 非空（孔桥为负 / 布管参数非法 /
/// 有效换热管数为 0）时，DXF 布管图与 BOM 管束行已在各自链路降级（跳过绘制 /
/// 行量记 0 并标注），此处把同一口径透出到 STEP / DXF / 报价入口的完成消息，
/// 消除「导出看似成功但管束被静默剔除」的盲区。
fn tube_bundle_gate_warning(doc: &pv_model::PvDocument) -> String {
    let mut issues: Vec<String> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                for issue in pv_model::tube_bundle_gate_issues(&att.kind) {
                    issues.push(format!("「{}」{issue}", att.name));
                }
            }
        }
    }
    if issues.is_empty() {
        String::new()
    } else {
        format!("（⚠ 布管校核阻断：{}）", issues.join("；"))
    }
}

impl PvEngine {
    /// 基于单个文档快照构造隔离引擎实例（供桌面端异步导出线程独立跑出图与校核而不阻塞主线程）
    #[must_use]
    pub fn from_single_tab(tab: DocumentTab) -> Self {
        Self {
            tabs: vec![tab],
            active_tab: 0,
            copied_visual: None,
            status_message: String::new(),
            untitled_counter: 1,
            batch_dispatch_depth: 0,
            ai_history_depth: 0,
        }
    }

    /// 在独立隔离工作线程对克隆快照执行导出命令，返回状态提示文案或错误信息
    pub fn run_export_on_tab_snapshot(
        tab: DocumentTab,
        cmd: ExportCommand,
    ) -> Result<String, String> {
        let mut temp = Self::from_single_tab(tab);
        temp.try_dispatch_export(cmd)
            .map(|out| out.message)
            .map_err(|err| err.to_string())
    }

    /// 将后台异步加载好的 `DocumentTab` 挂接回主引擎（重复打开自动去重并激活对应标签页）
    pub fn attach_loaded_tab(&mut self, path: &str, tab: DocumentTab, msg: String) -> String {
        let req_key = normalize_doc_path_key(path);
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            t.source_path
                .as_deref()
                .is_some_and(|sp| normalize_doc_path_key(sp) == req_key)
        }) {
            self.active_tab = existing_idx;
            let title = self.tabs[existing_idx].doc.title.clone();
            let dup_msg = format!("文档「{title}」已打开，已切换至对应标签页");
            self.status_message = dup_msg.clone();
            return dup_msg;
        }
        self.tabs.push(tab);
        self.active_tab = self.tabs.len().saturating_sub(1);
        self.status_message = msg.clone();
        msg
    }

    /// 当后台 14 列报价任务回传时校验 `(tab_uid, doc_revision)` 是否仍与当前文档匹配，匹配则落账
    pub fn apply_async_quote_if_matching(
        &mut self,
        tab_uid: u64,
        doc_revision: u64,
        report: QuoteReport,
    ) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.tab_uid == tab_uid) else {
            return false;
        };
        if tab.scene.revision != doc_revision {
            return false;
        }
        let msg = format_quote_summary(&report);
        tab.quote_cache = Some(std::sync::Arc::new(report));
        if self.current().is_some_and(|cur| cur.tab_uid == tab_uid) {
            self.status_message = msg;
        }
        true
    }

    pub(crate) fn handle_compute_quote(
        &mut self,
        profile_override: Option<PricingProfile>,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current_mut() else {
            return Err(EngineError::NoActiveDocument);
        };
        match tab.recompute_quote(profile_override.as_ref()) {
            Ok(report) => {
                let gate_warning = tube_bundle_gate_warning(&tab.doc);
                let msg = format!("{}{gate_warning}", format_quote_summary(&report));
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("报价核算失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::ValidationFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_inspect_weld_summary(&mut self) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        match WeldConsumableEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile) {
            Ok(summary) => {
                let mut len_a = 0.0;
                let mut len_b = 0.0;
                let mut len_c = 0.0;
                let mut len_d = 0.0;
                let mut len_e = 0.0;
                let mut len_tube = 0.0;
                for s in &summary.seams {
                    let m = s.length_mm / 1000.0;
                    match s.weld_class {
                        WeldClass::ClassA => len_a += m,
                        WeldClass::ClassB => len_b += m,
                        WeldClass::ClassC => len_c += m,
                        WeldClass::ClassD => len_d += m,
                        WeldClass::ClassE => len_e += m,
                        WeldClass::TubeToTubesheet => len_tube += m,
                    }
                }
                let total_consumable_kg = summary.carbon_consumable_kg
                    + summary.stainless_consumable_kg
                    + summary.transition_consumable_kg;
                let msg = format!(
                    "焊缝汇总：共 {} 条，总长 {:.2} m（A:{len_a:.1}m B:{len_b:.1}m C:{len_c:.1}m D:{len_d:.1}m E:{len_e:.1}m 管头:{len_tube:.1}m）| 焊材 {total_consumable_kg:.1} kg",
                    summary.seams.len(),
                    summary.total_weld_length_m,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("焊缝汇总失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::ValidationFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_run_storage_tank_calc(
        &mut self,
        diameter_mm: f64,
        total_height_mm: f64,
    ) -> Result<CommandOutcome, EngineError> {
        let res = StorageTankEngine::calculate(&StorageTankDesignInput {
            diameter_mm,
            total_height_mm,
            ..Default::default()
        });
        let thks: Vec<String> = res
            .courses
            .iter()
            .map(|c| format!("{:.0}", c.nominal_thickness_mm))
            .collect();
        let msg = format!(
            "GB 50341 核算：容积 {:.0}m³ | {}圈壁厚 [{}]mm | 罐底 {:.0}kg | 总重 {:.0}kg",
            res.nominal_volume_m3,
            res.courses.len(),
            thks.join("/"),
            res.bottom.total_weight_kg,
            res.total_steel_weight_kg,
        );
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }

    pub(crate) fn handle_run_sphere_tank_calc(
        &mut self,
        inner_diameter_mm: f64,
        design_pressure_mpa: f64,
        band_count: u32,
    ) -> Result<CommandOutcome, EngineError> {
        let res = SphericalTankEngine::calculate(&SphericalTankInput {
            inner_diameter_mm,
            design_pressure_mpa,
            band_count,
            ..Default::default()
        });
        let msg = format!(
            "GB/T 12337 球罐核算：容积 {:.0}m³ | 计厚 {:.1}mm → 推荐壁厚 {:.0}mm | {}带共{}瓣 | 球壳重 {:.0}kg",
            res.volume_m3,
            res.calculated_thickness_mm,
            res.nominal_thickness_mm,
            res.bands.len(),
            res.total_petals,
            res.shell_weight_kg,
        );
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }

    pub(crate) fn handle_run_silo_calc(
        &mut self,
        diameter_mm: f64,
        cylinder_height_mm: f64,
        hopper_height_mm: f64,
    ) -> Result<CommandOutcome, EngineError> {
        let res = SiloEngine::calculate(&SiloDesignInput {
            diameter_mm,
            cylinder_height_mm,
            hopper_height_mm,
            ..Default::default()
        });
        let msg = format!(
            "Janssen 料仓核算：容积 {:.1}m³ | 满料 {:.1}t | 最大侧压 {:.1}kPa | 推荐壁厚 {:.0}mm | 锥斗半角 {:.1}°",
            res.total_volume_m3,
            res.max_stored_mass_kg / 1000.0,
            res.max_horizontal_pressure_kpa,
            res.recommended_shell_thickness_mm,
            res.hopper_half_angle_deg,
        );
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }

    pub(crate) fn handle_run_wound_tube_calc(
        &mut self,
        shell_inner_diameter_mm: f64,
        bundle_height_mm: f64,
    ) -> Result<CommandOutcome, EngineError> {
        let res = WoundTubeEngine::calculate(&WoundTubeInput {
            shell_inner_diameter_mm,
            bundle_height_mm,
            ..Default::default()
        });
        let msg = format!(
            "绕管换热器核算：{}层交替缠绕 | 共{}根管 | 总管长 {:.0}m | 传热面积 {:.1}m² | 管束重 {:.0}kg",
            res.layer_count,
            res.total_tube_count,
            res.total_tube_length_m,
            res.total_heat_transfer_area_m2,
            res.tube_bundle_weight_kg,
        );
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }

    pub(crate) fn handle_cross_check_sw6(
        &mut self,
        sw6_json_path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let json = match std::fs::read_to_string(sw6_json_path.trim()) {
            Ok(json) => json,
            Err(e) => {
                let msg = format!("读取 {sw6_json_path} 失败：{e}");
                self.status_message = msg.clone();
                return Err(EngineError::IoFailed { message: msg });
            }
        };
        let report = tab.build_strength_report();
        match pv_calc::sw6_bridge::cross_check_from_json(&report, &json) {
            Ok(sheet) => {
                let verdict = if sheet.all_aligned {
                    "全部对齐，可通过特检院图审"
                } else {
                    "存在不一致项，禁止签发图纸"
                };
                let bad = sheet.rows.iter().filter(|r| !r.aligned).count();
                let msg = format!(
                    "SW6 核对单：{}（{} 行 / 不一致 {} 项 / CAD缺构件 {} / SW6缺构件 {}）",
                    verdict,
                    sheet.rows.len(),
                    bad,
                    sheet.missing_in_sw6.len(),
                    sheet.missing_in_cad.len()
                );
                self.status_message = msg.clone();
                if let Some(tab) = self.current_mut() {
                    tab.last_sw6_sheet = Some(sheet);
                }
                Ok(self.ok_outcome(msg))
            }
            Err(e) => {
                let msg = format!("SW6 计算书核对失败：{e}");
                self.status_message = msg.clone();
                Err(EngineError::ValidationFailed { message: msg })
            }
        }
    }
}

impl PvEngine {
    /// 导出与文档文件 I/O 命令统一入口（`ExportCommand` 命令域）
    ///
    /// 执行命令并按需写入 `status_message`，忽略强类型错误（桌面端即发即忘
    /// 场景）；需要可靠判定结果时改用 [`PvEngine::try_dispatch_export`]。
    pub fn dispatch_export(&mut self, cmd: ExportCommand) {
        let _ = self.try_dispatch_export(cmd);
    }

    /// 导出与文档文件 I/O 命令强类型入口：`Result<CommandOutcome, EngineError>`
    pub fn try_dispatch_export(
        &mut self,
        cmd: ExportCommand,
    ) -> Result<CommandOutcome, EngineError> {
        validate_export_target(&cmd)?;
        match cmd {
            ExportCommand::SaveDocument { path } => self.handle_save_document(path),
            ExportCommand::LoadDocument { path } => self.handle_load_document(path),
            ExportCommand::ExportStep { path, options } => self.handle_export_step(path, options),
            ExportCommand::ExportDxf { path, options } => self.handle_export_dxf(path, options),
            ExportCommand::ExportDwg { path, options } => self.handle_export_dwg(path, options),
            ExportCommand::ExportPartDrawings {
                output_dir,
                encoding,
                also_export_dwg,
                dwg_version,
                selected_part_nos,
            } => self.handle_export_part_drawings(
                output_dir,
                encoding,
                also_export_dwg,
                dwg_version,
                selected_part_nos,
            ),
            ExportCommand::ExportFabricationDxf { path, options } => {
                self.handle_export_fabrication_dxf(path, options)
            }
            ExportCommand::ExportVisibleProjectionDxf { path, encoding } => {
                self.handle_export_visible_projection_dxf(path, encoding)
            }
            ExportCommand::ExportMesh { path, options } => self.handle_export_mesh(path, options),
            ExportCommand::ExportHlrIsometricDxf { path, options } => {
                self.handle_export_hlr_isometric_dxf(path, options)
            }
            ExportCommand::ExportFoundationPackage {
                dxf_path,
                csv_path,
                encoding,
            } => self.handle_export_foundation_package(dxf_path, csv_path, encoding),
            ExportCommand::ExportGhpv { path } => self.handle_export_ghpv(path),
            ExportCommand::ExportFeaInp { path, options } => {
                self.handle_export_fea_inp(path, options)
            }
            ExportCommand::ExportSw6Transfer { path } => self.handle_export_sw6_transfer(path),
            ExportCommand::ExportPdmsMacro { path, options } => {
                self.handle_export_pdms_macro(path, options)
            }
            ExportCommand::ExportNozzleDataCsv { path } => self.handle_export_nozzle_data_csv(path),
            ExportCommand::ExportHtmlDelivery { path, options } => {
                self.handle_export_html_delivery(path, options)
            }
            ExportCommand::ExportDeliveryBundle {
                output_dir,
                dxf_opts,
                step_opts,
                high_hazard_medium,
                check_full_vacuum,
            } => self.handle_export_delivery_bundle(
                output_dir,
                dxf_opts,
                step_opts,
                high_hazard_medium,
                check_full_vacuum,
            ),
            ExportCommand::GenerateCappCard { output_md_path } => {
                self.handle_generate_capp_card(output_md_path)
            }
        }
    }

    pub(crate) fn handle_export_step(
        &mut self,
        path: String,
        options: StepExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let tech = build_export_tech_summary(tab);
        let gate_warning = tube_bundle_gate_warning(&tab.doc);
        match export_step_ap214(&path, &tab.doc, &tab.scene, Some(&tech), &options) {
            Ok(report) => {
                let msg = format!(
                    "STEP AP214 已导出至 {}（{} 实体，{} 字节，复用管束 {} 根/{} 原型）{gate_warning}",
                    path,
                    report.stats.entity_count,
                    report.stats.byte_len,
                    report.stats.instanced_tube_count,
                    report.stats.tube_prototype_count,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("STEP 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_dxf(
        &mut self,
        path: String,
        options: DxfExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let tech = build_export_tech_summary(tab);
        // 导出与预览必须共用同一 BOM 来源，否则「是否点过计算报价」会改变图纸明细表
        let bom = ExportBomTable::from_document_and_scene(&tab.doc, &tab.scene);
        let compliance = ExportComplianceContext::draft(options.sei_gate.clone());
        let gate_warning = tube_bundle_gate_warning(&tab.doc);
        match export_dxf_r12(
            &path,
            &tab.doc,
            &tab.scene,
            Some(&bom),
            Some(&tech),
            &options,
        ) {
            Ok(report) => {
                if let Err(err) = compliance.enforce_dxf_file(std::path::Path::new(&path)) {
                    let msg = format!("DXF 签发合规拦截：{err}");
                    self.status_message = msg.clone();
                    return Err(EngineError::IoFailed { message: msg });
                }
                let msg = format!(
                    "AC1009 DXF 工程图已导出至 {}（{} 图元，{} 字节）{gate_warning}",
                    path, report.stats.entity_count, report.stats.byte_len,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("DXF 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_dwg(
        &mut self,
        path: String,
        options: DwgExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let tech = build_export_tech_summary(tab);
        let bom = ExportBomTable::from_document_and_scene(&tab.doc, &tab.scene);
        let compliance = ExportComplianceContext::draft(options.dxf_options.sei_gate.clone());
        match export_dwg_native_with_compliance(
            &path,
            &tab.doc,
            &tab.scene,
            Some(&bom),
            Some(&tech),
            &options,
            &compliance,
        ) {
            Ok(report) => {
                let warn_suffix = if report.warnings.is_empty() {
                    String::new()
                } else {
                    format!("（含 {} 条提示）", report.warnings.len())
                };
                let msg = format!(
                    "{} 已导出至 {}（{} 图元，{} 字节）{warn_suffix}",
                    report.format, path, report.stats.entity_count, report.stats.byte_len,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("DWG 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_part_drawings(
        &mut self,
        output_dir: String,
        encoding: DxfTextEncoding,
        also_export_dwg: bool,
        dwg_version: DwgVersion,
        selected_part_nos: Option<Vec<String>>,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let compliance = ExportComplianceContext::draft(None);
        match export_selected_part_drawings_with_compliance(
            &output_dir,
            &tab.doc,
            &tab.scene,
            encoding,
            also_export_dwg,
            dwg_version,
            selected_part_nos.as_deref(),
            &compliance,
        ) {
            Ok(report) => {
                let fmt_lbl = if also_export_dwg {
                    "DXF + 原生 DWG"
                } else {
                    "DXF"
                };
                let msg = format!(
                    "独立部件图集已导出至 {}（共 {} 张独立零件/部件图，格式：{}）",
                    report.output_dir, report.part_count, fmt_lbl,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("独立部件图集导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_fabrication_dxf(
        &mut self,
        path: String,
        options: FabricationDxfOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let compliance = ExportComplianceContext::draft(None);
        match export_fabrication_dxf_r12(&path, &tab.doc, &tab.scene, &options) {
            Ok(report) => {
                if let Err(err) = compliance.enforce_dxf_file(std::path::Path::new(&path)) {
                    let msg = format!("制造图 DXF 签发合规拦截：{err}");
                    self.status_message = msg.clone();
                    return Err(EngineError::IoFailed { message: msg });
                }
                let msg = format!(
                    "AC1009 制造排板与开孔下料图 DXF 已导出至 {}（{} 图元，{} 字节）",
                    path, report.stats.entity_count, report.stats.byte_len,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("制造图 DXF 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_visible_projection_dxf(
        &mut self,
        path: String,
        encoding: DxfTextEncoding,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let compliance = ExportComplianceContext::draft(None);
        match export_visible_projection_dxf_r12(&path, &tab.doc, &tab.scene, encoding) {
            Ok(report) => {
                if let Err(err) = compliance.enforce_dxf_file(std::path::Path::new(&path)) {
                    let msg = format!("可见模型投影 DXF 签发合规拦截：{err}");
                    self.status_message = msg.clone();
                    return Err(EngineError::IoFailed { message: msg });
                }
                let msg = format!(
                    "当前可见模型投影轮廓 DXF 已导出至 {}（{} 图元，{} 字节）",
                    path, report.stats.entity_count, report.stats.byte_len,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("可见模型投影 DXF 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_mesh(
        &mut self,
        path: String,
        options: MeshExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        match export_mesh_to_file(&path, &tab.doc, &tab.scene, &options) {
            Ok(report) => {
                let msg = format!(
                    "三维网格已导出至 {}（{} 个对象，{} 三角面，{} 字节）",
                    path, report.object_count, report.triangle_count, report.byte_len
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("三维网格导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_hlr_isometric_dxf(
        &mut self,
        path: String,
        options: HlrDxfOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let compliance = ExportComplianceContext::draft(None);
        match export_hlr_projection_dxf_to_file(&path, &tab.doc, &options) {
            Ok(report) => {
                if let Err(err) = compliance.enforce_dxf_file(std::path::Path::new(&path)) {
                    let msg = format!("HLR 消隐投影 DXF 签发合规拦截：{err}");
                    self.status_message = msg.clone();
                    return Err(EngineError::IoFailed { message: msg });
                }
                let msg = format!(
                    "SolidCore 真三维消隐轴测 DXF 已导出至 {}（{} 图元，{} 字节）",
                    path, report.stats.entity_count, report.stats.byte_len
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("HLR 消隐投影 DXF 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_foundation_package(
        &mut self,
        dxf_path: String,
        csv_path: String,
        encoding: DxfTextEncoding,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let compliance = ExportComplianceContext::draft(None);
        let dxf_res = export_foundation_dxf_to_file(&dxf_path, &tab.doc, &tab.scene, encoding)
            .and_then(|rep| {
                compliance
                    .enforce_dxf_file(std::path::Path::new(&dxf_path))
                    .map(|_| rep)
            });
        let csv_content = export_foundation_load_csv(&tab.doc, &tab.scene);
        let csv_p = std::path::Path::new(&csv_path);
        let csv_res = (|| -> Result<(), String> {
            if let Some(parent) = csv_p.parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|e| format!("创建 CSV 目录失败: {e}"))?;
            }
            atomic_write_bytes(csv_p, csv_content.as_bytes())
                .map_err(|e| format!("写入载荷表 CSV 失败: {e}"))
        })();
        match (dxf_res, csv_res) {
            (Ok(report), Ok(())) => {
                let msg = format!(
                    "土建基础提资已导出：条件图 {}（{} 图元）+ 载荷表 {}",
                    dxf_path, report.stats.entity_count, csv_path,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            (Err(err), _) => {
                let msg = format!("土建基础条件图 DXF 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
            (_, Err(err)) => {
                let msg = format!("土建基础载荷表 CSV 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_save_document(
        &mut self,
        path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current_mut() else {
            return Err(EngineError::NoActiveDocument);
        };
        let result = if is_ghpv_file(&path) {
            let preview_png =
                Self::render_ghpv_preview_png(&tab.scene, tab.doc.work_mode, tab.selected_node);
            save_ghpv_with_preview(&path, &tab.doc, preview_png.as_deref())
        } else {
            save_pvdoc(&path, &tab.doc)
        };
        match result {
            Ok(bytes) => {
                tab.doc.dirty = false;
                tab.source_path = Some(path.clone());
                let msg = format!("文档已保存至 {path}（{bytes} 字节）");
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("保存文档失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_ghpv(
        &mut self,
        path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let preview_png =
            Self::render_ghpv_preview_png(&tab.scene, tab.doc.work_mode, tab.selected_node);
        match save_ghpv_with_preview(&path, &tab.doc, preview_png.as_deref()) {
            Ok(bytes) => {
                let msg = format!(
                    "兼容工程模型 (.ghpv) 已导出至 {path}（{bytes} 字节，含原生模型树与三维缩略图）"
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("导出 .ghpv 兼容模型失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    fn render_ghpv_preview_png(
        scene: &pv_kernel::EvaluatedScene,
        work_mode: pv_model::WorkMode,
        selected_node: Option<pv_model::NodeId>,
    ) -> Option<Vec<u8>> {
        let mut vp_state = pv_viewport::ViewportState::default();
        vp_state
            .camera
            .set_standard_view(pv_viewport::StandardView::Isometric);
        vp_state.camera.fit_aabb(&scene.total_aabb);
        pv_viewport::render_headless_png_bytes(
            scene,
            &vp_state,
            work_mode,
            selected_node,
            1024,
            597,
        )
        .ok()
    }

    pub(crate) fn handle_load_document(
        &mut self,
        path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let req_key = normalize_doc_path_key(&path);
        if let Some(existing_idx) = self.tabs.iter().position(|t| {
            t.source_path
                .as_deref()
                .is_some_and(|sp| normalize_doc_path_key(sp) == req_key)
        }) {
            self.active_tab = existing_idx;
            let title = self.tabs[existing_idx].doc.title.clone();
            let msg = format!("文档「{title}」已打开，已切换至对应标签页");
            self.status_message = msg.clone();
            return Ok(self.ok_outcome(msg));
        }
        match load_document_tab_from_path(&path) {
            Ok((tab, msg)) => {
                self.tabs.push(tab);
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                self.status_message = err.to_string();
                Err(err)
            }
        }
    }

    pub(crate) fn handle_export_sw6_transfer(
        &mut self,
        path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let report = tab.build_strength_report();
        let transfer = pv_calc::sw6_bridge::export_sw6_transfer(&tab.doc, &report);
        match transfer.to_json() {
            Ok(json) => match std::fs::write(&path, json.as_bytes()) {
                Ok(()) => {
                    let msg = format!(
                        "已导出 SW6-2011 中转文件至 {path}（{} 个受压构件 / {} 个开孔）",
                        transfer.components.len(),
                        transfer.nozzles.len()
                    );
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                }
                Err(e) => {
                    let msg = format!("写入 {path} 失败：{e}");
                    self.status_message = msg.clone();
                    Err(EngineError::IoFailed { message: msg })
                }
            },
            Err(e) => {
                let msg = format!("SW6 中转文件序列化失败：{e}");
                self.status_message = msg.clone();
                Err(EngineError::ValidationFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_fea_inp(
        &mut self,
        path: String,
        options: FeaExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        match export_fea_inp_to_file(&path, &tab.doc, &options) {
            Ok(report) => {
                let msg = format!(
                    "FEA 中面壳单元已导出至 {}（{} 个 S4R 单元，{} 字节）",
                    path, report.stats.entity_count, report.stats.byte_len
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("FEA 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_pdms_macro(
        &mut self,
        path: String,
        options: PdmsExportOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        match export_pdms_macro_to_file(&path, &tab.doc, &options) {
            Ok(report) => {
                let msg = format!(
                    "PDMS/E3D 宏脚本已导出至 {}（{} 个实体/管口，{} 字节）",
                    path, report.stats.entity_count, report.stats.byte_len
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("PDMS/E3D 导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_nozzle_data_csv(
        &mut self,
        path: String,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        use std::fmt::Write as _;
        let mut csv = String::from(
            "\u{feff}位号,所在主构件,DN(mm),PN(MPa),壁厚(mm),外伸H(mm),内伸L2(mm),偏心E(mm),轴向偏移(mm),方位角(deg),法兰标准,法兰型式,密封面,接管材料,法兰材料,补强圈,盲板BL,90度弯头\n",
        );
        let mut count = 0_usize;
        for ap in &tab.doc.assemblies {
            for mc in &ap.main_chain {
                for att in &mc.attachments {
                    if let AttachmentKind::Nozzle {
                        dn_mm,
                        projection_mm,
                        wall_thickness_mm,
                        axial_offset_mm,
                        angle_deg,
                        has_repad,
                        pn_mpa,
                        flange_spec,
                        ..
                    } = &att.kind
                    {
                        let flg_mat = if flange_spec.flange_material.is_empty() {
                            att.material.as_str()
                        } else {
                            flange_spec.flange_material.as_str()
                        };
                        let csv_esc = |s: &str| -> String {
                            let starts_formula = match s.as_bytes().first() {
                                Some(b'=' | b'+' | b'@' | b'\t' | b'\r') => true,
                                Some(b'-') => s.len() > 1 && s.trim().parse::<f64>().is_err(),
                                _ => false,
                            };
                            let safe: std::borrow::Cow<'_, str> = if starts_formula {
                                std::borrow::Cow::Owned(format!("'{s}"))
                            } else {
                                std::borrow::Cow::Borrowed(s)
                            };
                            if safe.contains([',', '"', '\n', '\r']) {
                                format!("\"{}\"", safe.replace('"', "\"\""))
                            } else {
                                safe.into_owned()
                            }
                        };
                        let _ = writeln!(
                            csv,
                            "{},{},{:.0},{:.2},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{},{},{},{},{},{},{}",
                            csv_esc(&att.name),
                            csv_esc(&mc.name),
                            dn_mm,
                            pn_mpa,
                            wall_thickness_mm,
                            projection_mm,
                            flange_spec.internal_projection_mm,
                            flange_spec.eccentricity_mm,
                            axial_offset_mm,
                            angle_deg,
                            csv_esc(&flange_spec.standard),
                            csv_esc(&flange_spec.flange_type),
                            csv_esc(&flange_spec.facing),
                            csv_esc(&att.material),
                            csv_esc(flg_mat),
                            if *has_repad { "是" } else { "否" },
                            if flange_spec.has_blind_flange {
                                "是"
                            } else {
                                "否"
                            },
                            if flange_spec.has_elbow { "是" } else { "否" },
                        );
                        count += 1;
                    }
                }
            }
        }
        let p = std::path::Path::new(&path);
        if let Some(par) = p.parent()
            && !par.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(par);
        }
        match std::fs::write(p, csv.as_bytes()) {
            Ok(()) => {
                let msg = format!(
                    "配管专业管口提资表 CSV 已导出至 {path}（共 {count} 个管口，兼容 SP3D/PDMS 提资）"
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("导出管口提资表失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_html_delivery(
        &mut self,
        path: String,
        options: HtmlDeliveryOptions,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let tech = build_export_tech_summary(tab);
        let bom = ExportBomTable::from_document_and_scene(&tab.doc, &tab.scene);
        match export_html_delivery_to_file(
            &path,
            &tab.doc,
            &tab.scene,
            Some(&bom),
            Some(&tech),
            &options,
        ) {
            Ok(report) => {
                let msg = format!(
                    "离线 3D 数字化交付包已导出至 {}（{} 条 3D 轮廓线，{} 字节，浏览器直接打开）",
                    path, report.stats.entity_count, report.stats.byte_len
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("HTML 交付包导出失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_export_delivery_bundle(
        &mut self,
        output_dir: String,
        dxf_opts: DxfExportOptions,
        step_opts: StepExportOptions,
        high_hazard_medium: bool,
        check_full_vacuum: bool,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        let hazard = if high_hazard_medium {
            MediumHazardGroup::Group1ToxicOrExplosive
        } else {
            MediumHazardGroup::Group2General
        };
        match tab.export_delivery_bundle(
            &output_dir,
            &dxf_opts,
            &step_opts,
            hazard,
            check_full_vacuum,
        ) {
            Ok(sum) => {
                let msg = format!(
                    "一键全套工程交付包已归档至 {}（共 {} 个文件，{:.1} KB），详见 交付清单.md 与离线 3D 看图包",
                    sum.output_dir,
                    sum.exported_files.len(),
                    sum.total_bytes as f64 / 1024.0,
                );
                self.status_message = msg.clone();
                Ok(self.ok_outcome(msg))
            }
            Err(err) => {
                let msg = format!("一键导出工程交付包失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::IoFailed { message: msg })
            }
        }
    }

    pub(crate) fn handle_generate_capp_card(
        &mut self,
        output_md_path: Option<String>,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current() else {
            return Err(EngineError::NoActiveDocument);
        };
        match CappEngine::generate(&tab.doc, &tab.scene, &tab.pricing_profile) {
            Ok(card) => {
                let md = CappEngine::to_markdown(&card);
                if let Some(path) = output_md_path {
                    if let Some(parent) = std::path::Path::new(&path).parent()
                        && !parent.as_os_str().is_empty()
                    {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    match std::fs::write(&path, md.as_bytes()) {
                        Ok(()) => {
                            let msg = format!(
                                "CAPP 工艺过程卡已生成 {} 道工序并保存至 {path}（PWHT: {}）",
                                card.steps.len(),
                                if card.requires_pwht {
                                    "需要"
                                } else {
                                    "免除"
                                }
                            );
                            self.status_message = msg.clone();
                            Ok(self.ok_outcome(msg))
                        }
                        Err(err) => {
                            let msg = format!("写出 CAPP 文件失败：{err}");
                            self.status_message = msg.clone();
                            Err(EngineError::IoFailed { message: msg })
                        }
                    }
                } else {
                    let msg = format!(
                        "CAPP 工艺过程卡生成完成：共 {} 道工序 | 焊缝 {:.2}m | PWHT: {}",
                        card.steps.len(),
                        card.total_weld_length_m,
                        if card.requires_pwht {
                            "需要"
                        } else {
                            "免除"
                        }
                    );
                    self.status_message = msg.clone();
                    Ok(self.ok_outcome(msg))
                }
            }
            Err(err) => {
                let msg = format!("CAPP 工艺卡生成失败：{err}");
                self.status_message = msg.clone();
                Err(EngineError::ValidationFailed { message: msg })
            }
        }
    }
}

/// 为 STEP/DXF/HTML 导出构造统一的技术特性与法定划类摘要
fn build_export_tech_summary(tab: &DocumentTab) -> ExportTechSummary {
    tab.build_export_tech_summary().1
}

fn format_quote_summary(report: &QuoteReport) -> String {
    let total_cny = report.columns.col14_display_cents();
    let tbd_cnt = report.missing_tbd_fields.len();
    let seam_cnt = report.welds.seams.len();
    let weld_m = report.welds.total_weld_length_m;
    if tbd_cnt > 0 {
        format!(
            "报价核算完成：含税总价 ¥{total_cny:.2}（{tbd_cnt} 项厂内单价/定额待录入 TBD）| 焊缝 {seam_cnt} 条 / {weld_m:.2} m"
        )
    } else {
        format!(
            "报价核算完成：含税总价 ¥{total_cny:.2}（成本 ¥{:.2}）| 焊缝 {seam_cnt} 条 / {weld_m:.2} m",
            report.columns.col12_total_cost
        )
    }
}

/// 纯同步工作函数：读取并求值 `.pvdoc` / `.ghpv` / `.sc` 为完整 `DocumentTab`（可安全在后台线程执行）
pub fn load_document_tab_from_path(path: &str) -> Result<(DocumentTab, String), EngineError> {
    if pv_kernel::is_solidcraft_sc_file(std::path::Path::new(path)) {
        #[cfg(feature = "solidcore-brep")]
        {
            match pv_kernel::brep::solidcraft::load_solidcraft_sc(
                std::path::Path::new(path),
                pv_kernel::mesh_precision(),
            ) {
                Ok(imported) => {
                    let title = imported.title.clone();
                    let part_cnt = imported.parts.len();
                    let warn_cnt = imported.warnings.len();
                    let first_warn = imported.warnings.first().cloned();
                    let tab = DocumentTab::from_solidcraft_import(imported, path.to_string());
                    let total_wt = tab.scene.summary.dry_weight_kg;
                    let tri_cnt = tab.scene.summary.triangle_count;
                    let msg = if warn_cnt == 0 {
                        format!(
                            "PVStudio 已导入外部 CAD 模型「{title}」：{part_cnt} 个 B-Rep 零件，总重 {total_wt:.1} kg，{tri_cnt} 三角面（来自 {path}）"
                        )
                    } else {
                        let hint = first_warn.as_deref().unwrap_or("存在回退提示");
                        format!(
                            "PVStudio 已导入外部 CAD 模型「{title}」：{part_cnt} 个零件（⚠ 含 {warn_cnt} 项提示，首项：{hint}）"
                        )
                    };
                    Ok((tab, msg))
                }
                Err(err) => Err(EngineError::IoFailed {
                    message: format!("加载文档失败：{err}"),
                }),
            }
        }
        #[cfg(not(feature = "solidcore-brep"))]
        {
            let _ = path;
            Err(EngineError::ValidationFailed {
                message: "加载文档失败：当前构建未启用 solidcore-brep 特性，无法解码 .sc 文件"
                    .to_string(),
            })
        }
    } else if is_ghpv_file(path) {
        match load_ghpv_with_geometry_and_report(path) {
            Ok((doc, geometry, report)) => {
                let title = doc.title.clone();
                let mut tab = DocumentTab::from_document(doc);
                tab.source_path = Some(path.to_string());
                let geometry_result = geometry.map(|geometry| tab.attach_ghpv_geometry(geometry));
                let geometry_message = match geometry_result {
                    Some(Ok(count)) => format!("，已读取 {count} 个导入几何节点"),
                    Some(Err(error)) => format!("，三维几何读取失败：{error}"),
                    None => String::new(),
                };
                let msg = if report.warnings.is_empty() {
                    format!("已加载兼容模型「{title}」{geometry_message}（来自 {path}）")
                } else {
                    let first = report
                        .warnings
                        .first()
                        .map_or("存在降级项", |w| w.detail.as_str());
                    format!(
                        "已加载兼容模型「{title}」{geometry_message}（⚠ 含 {} 项导入告警，首项：{first}）",
                        report.warnings.len()
                    )
                };
                Ok((tab, msg))
            }
            Err(err) => Err(EngineError::IoFailed {
                message: format!("加载文档失败：{err}"),
            }),
        }
    } else {
        match load_pvdoc(path) {
            Ok(doc) => {
                let title = doc.title.clone();
                let mut tab = DocumentTab::from_document(doc);
                tab.source_path = Some(path.to_string());
                let msg = format!("已加载文档「{title}」（来自 {path}）");
                Ok((tab, msg))
            }
            Err(err) => Err(EngineError::IoFailed {
                message: format!("加载文档失败：{err}"),
            }),
        }
    }
}
