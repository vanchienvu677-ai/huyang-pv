//! L4 导出与文档文件 I/O 命令域（解耦四第 1 条：与纯文档变更原语切分）
//!
//! 本枚举承接原 `EngineCommand` 中的全部导出变体与文档磁盘 I/O 变体；
//! `EngineCommand` 从此只保留纯内存文档变更原语（不含任何文件读写路径）。
//! 由 `PvEngine::dispatch_export` / `try_dispatch_export` 与
//! `AppCommand::Export` 统一路由；`BatchTransaction` 的子命令列表类型仍是
//! `EngineCommand`，因此在类型系统层面天然禁止把外部 I/O 混入 CoW 事务。

use crate::commands::EngineCommand;
use crate::engine_error::EngineError;
use pv_export::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, FabricationDxfOptions,
    FeaExportOptions, HlrDxfOptions, HtmlDeliveryOptions, MeshExportOptions, PdmsExportOptions,
    StepExportOptions,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 导出与文档文件 I/O 命令（由 L5 `AppCommand::Export` 与 CLI/MCP 通道统一路由）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum ExportCommand {
    /// 将当前文档原子保存为 `.pvdoc` 或高惠 `.ghpv` 文件
    SaveDocument {
        /// 目标保存路径
        path: String,
    },
    /// 从磁盘加载 `.pvdoc` 或高惠 `.ghpv` 文档并作为新标签页打开
    LoadDocument {
        /// 源 `.pvdoc` / `.ghpv` 文件路径
        path: String,
    },
    /// 导出 ISO 10303-21 STEP AP214 三维装配模型（支持中文属性树与万管复用/精简模式）
    ExportStep {
        /// 目标输出文件路径（如 `output/3E-128.stp`）
        path: String,
        /// STEP 导出配置
        options: StepExportOptions,
    },
    /// 导出 AutoCAD R12 (AC1009) 2D DXF 工程施工图
    ExportDxf {
        /// 目标输出文件路径（如 `output/3E-128.dxf`）
        path: String,
        /// DXF 导出配置
        options: DxfExportOptions,
    },
    /// 导出原生二进制 AutoCAD `.dwg` 2D 工程施工图（默认 AutoCAD 2018 AC1032）
    ExportDwg {
        /// 目标输出文件路径（如 `output/3E-128.dwg`）
        path: String,
        /// 原生 DWG 导出配置
        options: DwgExportOptions,
    },
    /// 批量导出 4 类高频独立部件图（管板/支座/法兰人孔/筒节封头下料图，支持 DXF + 原生 DWG）
    ExportPartDrawings {
        /// 目标输出目录（如 `output/3E-128_部件图集`）
        output_dir: String,
        /// DXF 字符编码策略
        encoding: DxfTextEncoding,
        /// 是否同步输出原生二进制 `.dwg`
        also_export_dwg: bool,
        /// 目标 DWG 版本
        dwg_version: DwgVersion,
        /// 可选：仅导出用户勾选的零件图号列表（`None` 时导出全部）
        #[serde(default)]
        selected_part_nos: Option<Vec<String>>,
    },
    /// 导出独立车间制造排板与开孔下料图 DXF（壳体/裙座按板宽分幅、纵环缝错缝、马鞍开孔与环板下料）
    ExportFabricationDxf {
        /// 目标输出文件路径（如 `output/Y-101_制造图.dxf`）
        path: String,
        /// 制造图导出配置
        options: FabricationDxfOptions,
    },
    /// 导出「当前可见构件」的正交投影轮廓 AC1009 DXF（对齐高惠手册 §3.9）
    ExportVisibleProjectionDxf {
        /// 目标输出文件路径（如 `output/3E-128_可见轮廓.dxf`）
        path: String,
        /// 字符编码策略
        encoding: DxfTextEncoding,
    },
    /// 导出高精度三维网格（STL / 3MF / GLB，支持 Standard / Fine / Finest 弦高档位）
    ExportMesh {
        /// 目标输出文件路径（扩展名自动识别或按 options 指定）
        path: String,
        /// 网格导出配置
        options: MeshExportOptions,
    },
    /// 基于 SolidCore `hlr` 导出真三维 B-Rep 精确消隐等轴测图 / 任意正交视图 AC1009 DXF
    ExportHlrIsometricDxf {
        /// 目标输出文件路径（如 `output/V-1101_HLR消隐轴测.dxf`）
        path: String,
        /// HLR 消隐投影配置
        options: HlrDxfOptions,
    },
    /// 导出土建基础提资包（地脚螺栓孔定位条件图 AC1009 DXF + 基础载荷参数表 CSV）
    ExportFoundationPackage {
        /// 地脚螺栓孔定位条件图 DXF 输出路径
        dxf_path: String,
        /// 土建基础载荷参数表 CSV 输出路径
        csv_path: String,
        /// DXF 字符编码策略
        encoding: DxfTextEncoding,
    },
    /// 将当前文档导出为高惠 V2.1 兼容 `.ghpv` 工程归档包
    ExportGhpv {
        /// 目标 `.ghpv` 文件路径（如 `output/V-1101.ghpv`）
        path: String,
    },
    /// 导出有限元（FEA）中面壳单元前处理文件（ABAQUS `.inp` S4R）
    ExportFeaInp {
        /// 目标输出文件路径（如 `output/V-1101_midsurface.inp`）
        path: String,
        /// 抽中面网格划分配置
        options: FeaExportOptions,
    },
    /// SEC-27：导出 SW6-2011 结构化数据中转文件（JSON）
    ExportSw6Transfer {
        /// 目标输出文件路径（如 `output/V-1101_sw6_transfer.json`）
        path: String,
    },
    /// 导出 AVEVA PDMS / E3D 设备与管口配管提资宏脚本（`.mac`）
    ExportPdmsMacro {
        /// 目标输出文件路径（如 `output/3E-128.mac`）
        path: String,
        /// PDMS 导出配置
        options: PdmsExportOptions,
    },
    /// 导出配管专业管口提资表 CSV（供 SP3D / PDMS / 管道专业对接，对齐高惠手册 §3.9）
    ExportNozzleDataCsv {
        /// 目标输出文件路径（如 `output/3E-128_管口提资表.csv`）
        path: String,
    },
    /// 导出 GHPV View 风格零依赖离线 HTML 数字化交付看图包（`.html`）
    ExportHtmlDelivery {
        /// 目标输出文件路径（如 `output/3E-128_View.html`）
        path: String,
        /// HTML 交付包配置
        options: HtmlDeliveryOptions,
    },
    /// 一键打包导出全套工程与商务交付包（DXF + STEP + 强度计算书 + 14列报价 + 高惠BOM + CAPP工艺卡 + View看图包 + .pvdoc + 总目录 index.html）
    ExportDeliveryBundle {
        /// 目标交付目录（如 `output/3E-128_工程交付包`）
        output_dir: String,
        /// 2D DXF 导出选项
        dxf_opts: DxfExportOptions,
        /// STEP AP214 导出选项
        step_opts: StepExportOptions,
        /// 是否按第一组极度/高度危害或易爆介质划类（`false` 为第二组一般介质）
        high_hazard_medium: bool,
        /// 是否附加全负压 (-0.1 MPa) 外压稳定性校核
        check_full_vacuum: bool,
    },
    /// 生成规则驱动 CAPP 压力容器制造工艺过程卡（可选写出 Markdown 文件）
    GenerateCappCard {
        /// 可选输出 Markdown 路径
        output_md_path: Option<String>,
    },
}

/// 穷举提取 `ExportCommand` 中全部磁盘读写路径（无通配臂，新增含路径命令变体时编译期强制登记）
#[must_use]
pub fn export_command_path_fields(cmd: &ExportCommand) -> Vec<&str> {
    match cmd {
        ExportCommand::SaveDocument { path }
        | ExportCommand::LoadDocument { path }
        | ExportCommand::ExportGhpv { path }
        | ExportCommand::ExportSw6Transfer { path }
        | ExportCommand::ExportNozzleDataCsv { path }
        | ExportCommand::ExportStep { path, .. }
        | ExportCommand::ExportDxf { path, .. }
        | ExportCommand::ExportDwg { path, .. }
        | ExportCommand::ExportFabricationDxf { path, .. }
        | ExportCommand::ExportVisibleProjectionDxf { path, .. }
        | ExportCommand::ExportMesh { path, .. }
        | ExportCommand::ExportHlrIsometricDxf { path, .. }
        | ExportCommand::ExportFeaInp { path, .. }
        | ExportCommand::ExportPdmsMacro { path, .. }
        | ExportCommand::ExportHtmlDelivery { path, .. } => vec![path.as_str()],
        ExportCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => vec![dxf_path.as_str(), csv_path.as_str()],
        ExportCommand::ExportDeliveryBundle { output_dir, .. }
        | ExportCommand::ExportPartDrawings { output_dir, .. } => vec![output_dir.as_str()],
        ExportCommand::GenerateCappCard { output_md_path } => output_md_path
            .as_deref()
            .map(|p| vec![p])
            .unwrap_or_default(),
    }
}

/// 将用户确认后的目标路径写回 `ExportCommand`（桌面端导出确认弹窗的单一回写入口）
///
/// `target_path` 为主目标（单文件路径或输出目录），`extra_path` 为
/// `ExportFoundationPackage` 的第二路径（CSV）。
pub fn apply_export_command_target(
    cmd: &mut ExportCommand,
    target_path: String,
    extra_path: Option<String>,
) {
    match cmd {
        ExportCommand::SaveDocument { path }
        | ExportCommand::LoadDocument { path }
        | ExportCommand::ExportStep { path, .. }
        | ExportCommand::ExportDxf { path, .. }
        | ExportCommand::ExportDwg { path, .. }
        | ExportCommand::ExportFabricationDxf { path, .. }
        | ExportCommand::ExportVisibleProjectionDxf { path, .. }
        | ExportCommand::ExportMesh { path, .. }
        | ExportCommand::ExportHlrIsometricDxf { path, .. }
        | ExportCommand::ExportGhpv { path }
        | ExportCommand::ExportFeaInp { path, .. }
        | ExportCommand::ExportPdmsMacro { path, .. }
        | ExportCommand::ExportNozzleDataCsv { path }
        | ExportCommand::ExportHtmlDelivery { path, .. }
        | ExportCommand::ExportSw6Transfer { path } => {
            *path = target_path;
        }
        ExportCommand::ExportPartDrawings { output_dir, .. }
        | ExportCommand::ExportDeliveryBundle { output_dir, .. } => {
            *output_dir = target_path;
        }
        ExportCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => {
            *dxf_path = target_path;
            if let Some(ep) = extra_path {
                *csv_path = ep;
            }
        }
        ExportCommand::GenerateCappCard { output_md_path } => {
            *output_md_path = Some(target_path);
        }
    }
}

/// 归一化输出路径占位（内部辅助：供 `try_dispatch_export` 校验非空目标）
pub(crate) fn validate_export_target(cmd: &ExportCommand) -> Result<(), EngineError> {
    let bad = |what: &str| {
        Err(EngineError::ValidationFailed {
            message: format!("{what}目标路径为空"),
        })
    };
    match cmd {
        ExportCommand::SaveDocument { path }
        | ExportCommand::LoadDocument { path }
        | ExportCommand::ExportGhpv { path }
        | ExportCommand::ExportSw6Transfer { path }
        | ExportCommand::ExportNozzleDataCsv { path }
        | ExportCommand::ExportStep { path, .. }
        | ExportCommand::ExportDxf { path, .. }
        | ExportCommand::ExportDwg { path, .. }
        | ExportCommand::ExportFabricationDxf { path, .. }
        | ExportCommand::ExportVisibleProjectionDxf { path, .. }
        | ExportCommand::ExportMesh { path, .. }
        | ExportCommand::ExportHlrIsometricDxf { path, .. }
        | ExportCommand::ExportFeaInp { path, .. }
        | ExportCommand::ExportPdmsMacro { path, .. }
        | ExportCommand::ExportHtmlDelivery { path, .. } => {
            if path.trim().is_empty() {
                return bad("导出");
            }
            Ok(())
        }
        ExportCommand::ExportFoundationPackage {
            dxf_path, csv_path, ..
        } => {
            if dxf_path.trim().is_empty() || csv_path.trim().is_empty() {
                return bad("导出");
            }
            Ok(())
        }
        ExportCommand::ExportDeliveryBundle { output_dir, .. }
        | ExportCommand::ExportPartDrawings { output_dir, .. } => {
            if output_dir.trim().is_empty() {
                return bad("导出");
            }
            Ok(())
        }
        ExportCommand::GenerateCappCard { .. } => Ok(()),
    }
}

pub fn command_path_fields(cmd: &EngineCommand) -> Vec<&str> {
    fn attachment_kind_paths(kind: &pv_model::AttachmentKind) -> Vec<&str> {
        match kind {
            pv_model::AttachmentKind::CustomPart {
                shape: pv_model::CustomPartShape::ExternalMesh { mesh_path, .. },
                ..
            } => vec![mesh_path.as_str()],
            _ => Vec::new(),
        }
    }

    match cmd {
        EngineCommand::LoadReferenceMesh { path, .. } => vec![path.as_str()],
        EngineCommand::CrossCheckSw6 { sw6_json_path } => vec![sw6_json_path.as_str()],
        EngineCommand::AttachToMain { kind, .. } | EngineCommand::UpdateAttachment { kind, .. } => {
            attachment_kind_paths(kind)
        }
        EngineCommand::InsertReusableComponent { item, .. } => match &item.payload {
            pv_model::ReusableComponentPayload::Main { .. } => Vec::new(),
            pv_model::ReusableComponentPayload::Attachment { kind, .. } => {
                attachment_kind_paths(kind)
            }
            pv_model::ReusableComponentPayload::Composite { attachments, .. } => attachments
                .iter()
                .flat_map(|member| attachment_kind_paths(&member.kind))
                .collect(),
        },
        EngineCommand::BatchTransaction { commands, .. } => {
            commands.iter().flat_map(command_path_fields).collect()
        }
        EngineCommand::NewEmptyDocument
        | EngineCommand::OpenPreset { .. }
        | EngineCommand::AddAssemblyPoint { .. }
        | EngineCommand::ToggleOrientation { .. }
        | EngineCommand::AppendMainComponent { .. }
        | EngineCommand::UpdateMainComponent { .. }
        | EngineCommand::DeleteNode { .. }
        | EngineCommand::FlipEllipticalHead { .. }
        | EngineCommand::SetPartVisual { .. }
        | EngineCommand::SetMfgStage { .. }
        | EngineCommand::UpdateMfgStatus { .. }
        | EngineCommand::SetWorkMode { .. }
        | EngineCommand::UpdateLining { .. }
        | EngineCommand::ToggleStressTubeBundle
        | EngineCommand::AddReviewNote { .. }
        | EngineCommand::ToggleNoteResolved { .. }
        | EngineCommand::SaveCheckpoint { .. }
        | EngineCommand::RestoreCheckpoint { .. }
        | EngineCommand::ShowAllParts
        | EngineCommand::IsolatePart { .. }
        | EngineCommand::ToggleSubPartVisible { .. }
        | EngineCommand::IsolateSubPart { .. }
        | EngineCommand::SetComponentStandard { .. }
        | EngineCommand::AutoAssignColors
        | EngineCommand::ComputeQuote { .. }
        | EngineCommand::UpdatePricingProfile { .. }
        | EngineCommand::InspectWeldSummary
        | EngineCommand::BatchAddTowerPlatforms { .. }
        | EngineCommand::RunStorageTankCalc { .. }
        | EngineCommand::RunSphereTankCalc { .. }
        | EngineCommand::RunSiloCalc { .. }
        | EngineCommand::RunWoundTubeCalc { .. }
        | EngineCommand::InsertMainComponent { .. }
        | EngineCommand::MoveMainComponent { .. }
        | EngineCommand::DuplicateNode { .. }
        | EngineCommand::UpdateAssemblyPoint { .. }
        | EngineCommand::DuplicateAssemblyPoint { .. }
        | EngineCommand::DeleteAssemblyPoint { .. }
        | EngineCommand::BatchAttachNozzles { .. }
        | EngineCommand::ApplyNozzleSchedule { .. }
        | EngineCommand::GenerateFromWizard { .. }
        | EngineCommand::UpdateProjectMeta { .. }
        | EngineCommand::UpdateMaterialPreset { .. }
        | EngineCommand::SetNodeCladAndDesignCond { .. }
        | EngineCommand::SetMainPartExtraMeta { .. }
        | EngineCommand::SetPlatformDetailSpec { .. }
        | EngineCommand::SetAttachmentExtraSpec { .. }
        | EngineCommand::SetMainPlacementOverride { .. }
        | EngineCommand::UpdateEnterpriseProfile { .. }
        | EngineCommand::ApplyMaterialToNode { .. }
        | EngineCommand::ApplyMaterialToAllShells { .. }
        | EngineCommand::ToggleReferenceMeshesVisible
        | EngineCommand::UpdateReferenceMeshPose { .. }
        | EngineCommand::ClearReferenceMeshes
        | EngineCommand::Undo
        | EngineCommand::Redo => Vec::new(),
    }
}
