//! 统一命令注册表（驱动命令面板与 MCP `list_commands`）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 命令注册表条目（驱动 SolidCraft 式按 `S` 命令搜索面板与未来 MCP `list_commands`）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RegisteredCommand {
    /// 规范命令 ID（如 `model.add_cylinder`）
    pub id: &'static str,
    /// 中文标题
    pub title: &'static str,
    /// 所属分组
    pub category: &'static str,
    /// 快捷键提示
    pub shortcut: &'static str,
    /// 简短说明
    pub description: &'static str,
    /// 是否出现在桌面命令面板。`false` = 仅供 API/MCP 消费的引擎级命令（面板未接线，进去就是死条目）
    #[serde(default = "palette_visible_default")]
    pub palette_visible: bool,
}

fn palette_visible_default() -> bool {
    true
}

/// 新建快捷键展示文案（macOS 渲染 `⌘N`，Windows/Linux 渲染 `Ctrl+N`）
pub const SHORTCUT_NEW: &str = if cfg!(target_os = "macos") {
    "⌘N"
} else {
    "Ctrl+N"
};
/// 打开快捷键展示文案（macOS 渲染 `⌘O`，Windows/Linux 渲染 `Ctrl+O`）
pub const SHORTCUT_OPEN: &str = if cfg!(target_os = "macos") {
    "⌘O"
} else {
    "Ctrl+O"
};
/// 保存快捷键展示文案（macOS 渲染 `⌘S`，Windows/Linux 渲染 `Ctrl+S`）
pub const SHORTCUT_SAVE: &str = if cfg!(target_os = "macos") {
    "⌘S"
} else {
    "Ctrl+S"
};
/// 另存为快捷键展示文案（macOS 渲染 `⌘⇧S`，Windows/Linux 渲染 `Ctrl+Shift+S`）
pub const SHORTCUT_SAVE_AS: &str = if cfg!(target_os = "macos") {
    "⌘⇧S"
} else {
    "Ctrl+Shift+S"
};
/// 撤销快捷键展示文案（macOS 渲染 `⌘Z`，Windows/Linux 渲染 `Ctrl+Z`）
pub const SHORTCUT_UNDO: &str = if cfg!(target_os = "macos") {
    "⌘Z"
} else {
    "Ctrl+Z"
};
/// 重做快捷键展示文案（macOS 渲染 `⌘⇧Z`，Windows/Linux 渲染 `Ctrl+Y`）
pub const SHORTCUT_REDO: &str = if cfg!(target_os = "macos") {
    "⌘⇧Z"
} else {
    "Ctrl+Y"
};

/// 将语义快捷键修饰符渲染为指定平台显示文案（`is_macos`: `⌘` / 重做 `⌘⇧Z`，非 macOS: `Ctrl` / `Ctrl+Y`）
#[must_use]
pub fn format_shortcut_for_platform(semantic: &str, is_macos: bool) -> String {
    let normalized = semantic.trim();
    if normalized.is_empty() {
        return String::new();
    }
    if is_macos {
        match normalized {
            "Ctrl+Y" | "Mod+Y" | "Ctrl+Shift+Z" | "Mod+Shift+Z" => return "⌘⇧Z".to_string(),
            "Ctrl+Shift+S" | "Mod+Shift+S" => return "⌘⇧S".to_string(),
            _ => {}
        }
        let mut out = String::new();
        for part in normalized.split('+') {
            match part.trim() {
                "Ctrl" | "Mod" | "Cmd" => out.push('⌘'),
                "Shift" => out.push('⇧'),
                "Alt" | "Option" => out.push('⌥'),
                key => out.push_str(key),
            }
        }
        out
    } else {
        match normalized {
            "⌘⇧Z" | "Mod+Shift+Z" | "Ctrl+Shift+Z" | "Mod+Y" => return "Ctrl+Y".to_string(),
            "⌘⇧S" | "Mod+Shift+S" => return "Ctrl+Shift+S".to_string(),
            _ => {}
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in normalized.split('+') {
            match part.trim() {
                "Mod" | "Cmd" | "⌘" => parts.push("Ctrl"),
                "⇧" => parts.push("Shift"),
                "⌥" => parts.push("Alt"),
                other => parts.push(other),
            }
        }
        parts.join("+")
    }
}

/// 按当前编译目标平台渲染语义快捷键文案
#[must_use]
pub fn platform_shortcut(semantic: &str) -> String {
    format_shortcut_for_platform(semantic, cfg!(target_os = "macos"))
}

/// 列出全部已注册命令（供命令面板搜索与未来 MCP `list_commands`）
#[must_use]
pub(crate) fn registered_commands() -> &'static [RegisteredCommand] {
    &[
        RegisteredCommand {
            id: "file.new",
            title: "新建空白压力容器文档",
            category: "文件",
            shortcut: SHORTCUT_NEW,
            description: "新建未命名 .pvdoc 多文档标签页",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.add_cylinder",
            title: "添加主构件：筒体",
            category: "主构件",
            shortcut: "",
            description: "打开三段式筒体参数弹窗并顺接至当前装配点",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.add_elliptical_head",
            title: "添加主构件：椭圆封头 (GB/T 25198)",
            category: "主构件",
            shortcut: "",
            description: "打开三段式椭圆封头弹窗，实时计算减薄量与最小成形厚度",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.add_cone",
            title: "添加主构件：锥壳变径段",
            category: "主构件",
            shortcut: "",
            description: "打开锥壳参数弹窗",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.add_flange",
            title: "添加主构件：设备法兰",
            category: "主构件",
            shortcut: "",
            description: "打开设备法兰参数弹窗（自动配螺栓圈）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "attach.add_nozzle",
            title: "添加附属件：工艺接管 / 人孔",
            category: "附属件",
            shortcut: "",
            description: "挂载至选中主构件，自动生成补强圈与 3D 位号标注",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "attach.add_saddle",
            title: "添加附属件：卧式容器鞍座",
            category: "附属件",
            shortcut: "",
            description: "按 NB/T 47065.1 挂载双腹板筋板鞍座",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "hx.stress_20k_tubes",
            title: "换热器：万管渲染开发自检（隔离副本）",
            category: "换热器",
            shortcut: "",
            description: "仅在开发模式开放：于独立临时副本上验证万管级实例化渲染，不改动当前工程",
            // 正式生产界面（命令面板）一律隐藏，仅 --dev 开发模式入口可达
            palette_visible: false,
        },
        RegisteredCommand {
            id: "lining.configure",
            title: "特种防腐内衬配方设置",
            category: "内衬/报价",
            shortcut: "",
            description: "配置 PTFE/PFA/FEP/PO/衬胶/玻璃鳞片工艺并联动重算报价",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "view.fit",
            title: "视口：缩放适配全机",
            category: "视图",
            shortcut: "F",
            description: "自动调整相机居中显示全部构件",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "view.fit_selected",
            title: "视口：缩放到选中构件",
            category: "视图",
            shortcut: "",
            description: "合并选中构件全部网格与实例化管束包围盒并居中适配视口",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "view.xray",
            title: "视口：壳体半透明透视开关",
            category: "视图",
            shortcut: "X",
            description: "一键将主壳体切换为半透明观察内部管束/内件",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "view.config_bg",
            title: "设置：显示与交互设置（背景/标注/鼠标导航）",
            category: "设置",
            shortcut: "",
            description: "调整视口背景、3D 管口字高、显示精度、工程图底色与鼠标导航预设",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "view.config_input",
            title: "设置：鼠标导航与触控板偏好",
            category: "设置",
            shortcut: "",
            description: "直达显示与交互设置「导航与触控板」页，切换 CAD/SolidWorks/AutoCAD 键位",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "ai.settings",
            title: "设置：AI 建模与 Agent 设置",
            category: "设置",
            shortcut: "",
            description: "打开 AI 引擎与模型、安全权限、MCP 实时桥接与界面偏好细化配置弹窗",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "mode.toggle_workshop",
            title: "模式：切换 建模设计 ↔ 智能车间制造看板",
            category: "制造看板",
            shortcut: "W",
            description: "切换至制造报工模式，完工构件变翠绿并统计完工率",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.checkpoint",
            title: "快照：保存当前模型命名方案快照",
            category: "版本",
            shortcut: "",
            description: "保存当前模型命名快照，随时一键回退对比方案",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.undo",
            title: "编辑：撤销上一步操作",
            category: "编辑",
            shortcut: SHORTCUT_UNDO,
            description: "回退一步命令事务",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.redo",
            title: "编辑：重做操作",
            category: "编辑",
            shortcut: SHORTCUT_REDO,
            description: "重做已撤销的命令事务",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.edit_selected",
            title: "编辑：编辑选中构件参数",
            category: "编辑",
            shortcut: "",
            description: "打开选中主构件或附属件的参数弹窗修改几何与材质",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "inspect.clash",
            title: "检验：3D 干涉与 50mm 净距红线自检",
            category: "检验",
            shortcut: "",
            description: "检查管口与鞍座硬碰撞及安全净距告警",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "quote.compute",
            title: "报价：核算 14 列设备报价与焊材定额",
            category: "内衬/报价",
            shortcut: "",
            description: "提取 BOM、焊缝与 NDT/PWHT 指标，核算 14 列报价并刷新状态栏",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "quote.update_profile",
            title: "报价：更新厂内单价与焊材定额配置表",
            category: "内衬/报价",
            shortcut: "",
            description: "支持 JSON 导入并更新厂内单价与焊接熔敷定额配置",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "quote.inspect_welds",
            title: "焊接：检视 A/B/C/D/E 类焊缝总长与焊材定额",
            category: "内衬/报价",
            shortcut: "",
            description: "按 GB/T 150.4 分类汇总整机焊缝总长、焊材消耗与燃弧工时",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.step",
            title: "导出：STEP AP214 三维装配模型（中文属性树）",
            category: "输出",
            shortcut: "",
            description: "导出 ISO 10303-21 AP214 模型（支持万管原型复用与配管提资精简模式）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.dxf",
            title: "导出：AutoCAD R12 (AC1009) 2D DXF 施工图",
            category: "输出",
            shortcut: "",
            description: "生成含主视图、管口方位图、展开排板与四大工程表的 R12 DXF 图纸",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.dwg",
            title: "导出：原生二进制 AutoCAD 2018 (.dwg) 2D 施工图",
            category: "输出",
            shortcut: "",
            description: "纯 Rust 原生写出 AC1032 .dwg 施工图（零外部转换器，含重读自检与 I/II/III 节点放大圈）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.part_drawings",
            title: "导出：独立部件图集（管板/支座/裙座/法兰人孔/筒节封头 DXF+DWG）",
            category: "输出",
            shortcut: "",
            description: "一键批量导出带独立 A2/A3 图框、标题栏与公差粗糙度的零件/部件图（同步输出 .dxf 与原生 .dwg）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.fabrication_dxf",
            title: "导出：独立车间制造排板与开孔下料图 (DXF R12)",
            category: "输出",
            shortcut: "",
            description: "生成筒体/裙座按板宽分幅排板、纵环缝错缝、马鞍开孔曲线与封头/环板下料图",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.mesh",
            title: "导出：高精度三维网格交付模型 (STL / 3MF / GLB)",
            category: "输出",
            shortcut: "",
            description: "支持 Standard(2e-4) / Fine(5e-5) / Finest(1e-5) 三档弦高精度的 STL / 3MF / GLB 导出",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.hlr_dxf",
            title: "导出：SolidCore 真三维精确消隐等轴测图 (DXF R12)",
            category: "输出",
            shortcut: "",
            description: "基于 B-Rep 多线程 HLR 求解可见实线与遮挡虚线并按国标图框导出 DXF",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "file.save",
            title: "保存当前压力容器文档 (.pvdoc)",
            category: "文件",
            shortcut: SHORTCUT_SAVE,
            description: "将当前激活文档原子写入磁盘 .pvdoc 文件",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "file.save_as",
            title: "另存为压力容器文档 (.pvdoc)",
            category: "文件",
            shortcut: SHORTCUT_SAVE_AS,
            description: "呼出系统原生保存框另存当前激活文档为 .pvdoc",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "file.open",
            title: "打开本地压力容器文档 (.pvdoc)",
            category: "文件",
            shortcut: SHORTCUT_OPEN,
            description: "从磁盘加载 .pvdoc 文档并在新标签页打开",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "sphere.calc",
            title: "球罐：GB/T 12337 壁厚与瓜瓣尺寸校核",
            category: "球罐",
            shortcut: "",
            description: "计算球壳壁厚、容积、各带瓜瓣弧长与单瓣重",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "silo.calc",
            title: "料仓：Janssen 侧压力与仓壁厚度校核",
            category: "料仓",
            shortcut: "",
            description: "计算深仓水平侧压力、总容积与推荐仓壁厚度",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "fea.export_inp",
            title: "导出：有限元 FEA 中面壳单元 (ABAQUS .inp)",
            category: "输出",
            shortcut: "",
            description: "沿壳体中面自动抽取 S4R 四节点薄壳网格与截面定义",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "pdms.export_mac",
            title: "导出：AVEVA PDMS / E3D 配管宏脚本 (.mac)",
            category: "输出",
            shortcut: "",
            description: "导出设备主实体与全部工艺接管 NOZZ 坐标至 PDMS/E3D",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.html_delivery",
            title: "导出：PVStudio 离线 HTML 数字化交付看图包 (.html)",
            category: "输出",
            shortcut: "",
            description: "生成零依赖单文件浏览器 3D 交互看图包（含元件树、管口黄牌、BOM与车间进度）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.delivery_bundle",
            title: "导出：一键打包全套工程与商务交付包 (8 合 1 + index.html)",
            category: "输出",
            shortcut: "",
            description: "单次导出 DXF、STEP、强度计算书、14 列报价、BOM 明细表、CAPP 工艺卡、离线 3D 看图包与 .pvdoc",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "capp.generate",
            title: "工艺：生成规则驱动 CAPP 制造工艺过程卡",
            category: "工艺/输出",
            shortcut: "",
            description: "融合焊缝/NDT/PWHT/特种防腐内衬生成全流程 H/W/R 质控工艺卡",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "hx.wound_calc",
            title: "换热器：绕管式换热器多层螺旋缠绕计算",
            category: "换热器",
            shortcut: "",
            description: "计算多层交替螺旋绕管层数、总管数、传热面积与管束净重",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.wizard",
            title: "设备建模向导：立/卧容器、塔器、换热器一键生成",
            category: "开始/向导",
            shortcut: "",
            description: "输入直径/筒长/温压一键生成完整带支座设备模型",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "attach.batch_nozzles",
            title: "附属件：批量管口导入与 CSV 一键导入",
            category: "附属件",
            shortcut: "",
            description: "批量编辑或粘贴管口表一次性挂载全部工艺管口",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "assembly.duplicate",
            title: "组合件：复制当前装配点（重叠式换热器/组合机组）",
            category: "组合件",
            shortcut: "",
            description: "复制整条装配点链并沿空间偏移，快速搭建组合设备",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "project.edit_meta",
            title: "项目：编辑技术特性表与 GB/T 150 材料库",
            category: "项目/规范",
            shortcut: "",
            description: "在线修改温压/腐蚀裕量/介质并从 GB/T 150 材料库一键换材",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "project.material_preset",
            title: "主材预设：配置壳体/接管/锻件/垫片/支座默认材质",
            category: "项目/规范",
            shortcut: "",
            description: "预先设定设备主材体系，后续新建元件弹窗自动向下继承",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "project.enterprise_profile",
            title: "企业设置：企业数据与图纸/BOM 表头配置",
            category: "设置",
            shortcut: "",
            description: "配置公司名称、资质号、项目/装置/合同号、四级签审与默认设计规范",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "calc.code_handbook",
            title: "规范速查：GB/T 150.2 许用应力/弹模、SCH 壁厚、法兰 MAWP 与保温油漆",
            category: "项目/规范",
            shortcut: "",
            description: "一键查询按厚度分组的 GB/T 150.2 材料特性、管子壁厚、管法兰 MAWP 与保温油漆工程量",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "quote.open_dialog",
            title: "报价：打开 14 列设备报价单与单价配置",
            category: "内衬/报价",
            shortcut: "",
            description: "可视化查看 14 列成本明细、在线配置厂内单价并导出 CSV",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "bom.open_dialog",
            title: "清单：打开标准化 BOM 物料与重量溯源表",
            category: "输出",
            shortcut: "",
            description: "核对每件材料、官标/实体重溯源与螺栓统计并导出 CSV",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "capp.open_dialog",
            title: "工艺：打开 CAPP 制造工艺过程卡与焊缝汇总",
            category: "工艺/输出",
            shortcut: "",
            description: "查看全流程 H/W/R 质控工艺路线、A~E 焊缝长度并导出 MD/CSV",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "calc.strength_report",
            title: "校核：打开 GB/T 150-2024 强度校核与设计计算书",
            category: "项目/规范",
            shortcut: "",
            description: "逐件校核壁厚、开孔补强与 MAWP、TSG 21 划类并导出计算书 MD/CSV",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.config_dialog",
            title: "导出：2D DXF 工程图与 STEP AP214 导出配置弹窗",
            category: "输出",
            shortcut: "",
            description: "在线配置图幅/比例/展开排板/配管提资精简模式并导出文件",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.dxf_preview",
            title: "视图/输出：2D 工程施工图实时矢量预览窗格",
            category: "输出",
            shortcut: "",
            description: "所见即所得预览主视图、管口方位图、展开排板与四大工程表，支持滚轮缩放与平移",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "hx.floating_head",
            title: "换热器：新建 AES 浮头式换热器模板 (GB/T 151-2026)",
            category: "换热器",
            shortcut: "",
            description: "打开 E-208 AES 浮头式换热器（含平盖/固定管板/可抽芯浮头管束/外头盖）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "hx.tube_layout",
            title: "换热器：打开 2D 交互式布管画布 (GB/T 151)",
            category: "换热器",
            shortcut: "",
            description: "打开可交互删孔与布置拉杆的 2D 管束布管画布并生成 3D 换热管束",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "model.add_skirt",
            title: "添加主构件：塔器裙座 (NB/T 47041 5 页签)",
            category: "主构件",
            shortcut: "",
            description: "打开 5 页签裙座参数弹窗（含螺栓座查表、检查孔、引出管与排气孔）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "attach.nozzle_schedule",
            title: "管口表：管口表双向联动编辑弹窗",
            category: "附属件",
            shortcut: "",
            description: "从当前 3D 模型提取全部管口在线批量修改并按位号回写模型",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "ai.modeling_panel",
            title: "AI 工艺建模：打开自然语言建模与条件表导入面板",
            category: "效率/AI",
            shortcut: "",
            description: "右侧停靠或独立悬浮 AI 建模助手，支持批量移动/旋转/增删构件与门禁核查",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.batch_material",
            title: "批量操作：按构件类别一键批量修改材料",
            category: "编辑/批量",
            shortcut: "",
            description: "按主壳体、接管、法兰或支座分类一键批量换材并联动重算重量",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "edit.batch_liquid_insulation",
            title: "批量操作：3D 液位充液联动与保温涂装估算",
            category: "编辑/批量",
            shortcut: "",
            description: "实时拖动 3D 液位并核算充液体积/质量、保温体积/重与油漆用量",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "calc.custom_formula",
            title: "自定义计算：工程变量表达式求值与 Word/PDF 计算书",
            category: "计算",
            shortcut: "",
            description: "自定义工程公式变量并一键生成可导出 Word/PDF 的公式计算书",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "file.open_preset",
            title: "打开预置设备模板",
            category: "文件",
            shortcut: "",
            description: "按 3e128/e205/aes/y101/v1101/tank/sphere/silo/wound 键加载内置设备文档",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "assembly.add",
            title: "新增装配点",
            category: "装配",
            shortcut: "",
            description: "在指定原点与姿态追加装配点（多机组合/重叠换热器）",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "assembly.update",
            title: "修改装配点",
            category: "装配",
            shortcut: "",
            description: "更新装配点名称/原点/姿态",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "assembly.delete",
            title: "删除装配点",
            category: "装配",
            shortcut: "",
            description: "移除装配点及其全部主构件链与附件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "assembly.toggle_orientation",
            title: "切换装配点立/卧姿态",
            category: "装配",
            shortcut: "",
            description: "翻转装配点生长方向",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.append_main",
            title: "顺接添加主构件",
            category: "主构件",
            shortcut: "",
            description: "在装配点主链末尾顺接筒体/封头/锥壳/法兰等主构件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.insert_main",
            title: "插入主构件",
            category: "主构件",
            shortcut: "",
            description: "在主链指定位置插入主构件并推移后段",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.move_main",
            title: "上移/下移主构件",
            category: "主构件",
            shortcut: "",
            description: "调整主构件在链中的次序",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.update_main",
            title: "修改主构件参数",
            category: "主构件",
            shortcut: "",
            description: "打开三段式弹窗修改主构件几何与材质",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.flip_head",
            title: "翻转椭圆封头",
            category: "主构件",
            shortcut: "",
            description: "封头凹凸朝向翻转",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.insert_reusable",
            title: "插入可复用元件",
            category: "主构件",
            shortcut: "",
            description: "从自定义元件库插入成组构件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.apply_material_node",
            title: "指定构件应用材料",
            category: "主构件",
            shortcut: "",
            description: "对选中节点应用牌号并更新密度",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.apply_material_all",
            title: "全壳体应用材料",
            category: "主构件",
            shortcut: "",
            description: "对全部承压壳体统一应用牌号",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.set_clad_cond",
            title: "设置复合板与设计条件",
            category: "主构件",
            shortcut: "",
            description: "设定节点复层/设计条件分组",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.set_main_extra_meta",
            title: "设置主构件工艺扩展参数",
            category: "主构件",
            shortcut: "",
            description: "保存封头型式成形方式、筒体类型、锥壳型式及法兰细部",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.set_main_placement",
            title: "设置主构件三维偏心定位覆写",
            category: "主构件",
            shortcut: "",
            description: "覆写径向偏心、轴向间隙与锥壳终端偏心过渡定位",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "edit.delete_node",
            title: "删除节点",
            category: "编辑",
            shortcut: "",
            description: "删除主构件或附件节点（可撤销）",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "edit.duplicate_node",
            title: "复制节点",
            category: "编辑",
            shortcut: "",
            description: "复制选中节点并顺接",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "edit.restore_checkpoint",
            title: "恢复方案快照",
            category: "编辑",
            shortcut: "",
            description: "回滚到已保存方案快照",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "attach.attach_to_main",
            title: "挂接附属件",
            category: "附属件",
            shortcut: "",
            description: "在指定父主构件上挂接鞍座/耳座/管束等附件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "attach.update",
            title: "修改附属件参数",
            category: "附属件",
            shortcut: "",
            description: "打开三段式弹窗修改附件几何与材质",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "attach.batch_platforms",
            title: "批量塔器平台",
            category: "附属件",
            shortcut: "",
            description: "按标高批量生成平台与梯子",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "attach.platform_detail",
            title: "平台明细规格",
            category: "附属件",
            shortcut: "",
            description: "设定平台格栅/扶梯细部",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "attach.extra_spec",
            title: "附属件国标细部参数",
            category: "附属件",
            shortcut: "",
            description: "设定标准型号代号、保温退让、垫板分材及挡料/信号孔标记",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.set_visual",
            title: "设置构件外观",
            category: "视图",
            shortcut: "",
            description: "颜色/透明度/显隐",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.show_all",
            title: "显示全部构件",
            category: "视图",
            shortcut: "",
            description: "解除隔离与隐藏",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.isolate_part",
            title: "隔离显示选中构件",
            category: "视图",
            shortcut: "",
            description: "仅显示选中构件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.toggle_subpart",
            title: "切换子零件显隐",
            category: "视图",
            shortcut: "",
            description: "独立控制构件内部子零件显示或隐藏",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.isolate_subpart",
            title: "隔离显示子零件",
            category: "视图",
            shortcut: "",
            description: "仅显示选中的单个子零件",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "model.set_standard",
            title: "设置构件执行标准",
            category: "建模",
            shortcut: "",
            description: "更新主构件或附属件的执行标准号",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "view.auto_colors",
            title: "自动配色",
            category: "视图",
            shortcut: "",
            description: "按构件类型自动分配配色",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "reference.load_mesh",
            title: "加载参考底模",
            category: "视图",
            shortcut: "",
            description: "载入 STL/OBJ 参考底模比对",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "reference.update_pose",
            title: "调整参考底模位姿",
            category: "视图",
            shortcut: "",
            description: "调整参考底模 XYZ 偏移与单位缩放（1×=mm / 1000×=m→mm）",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "reference.toggle_visible",
            title: "切换参考底模可见性",
            category: "视图",
            shortcut: "",
            description: "显隐参考底模",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "reference.clear",
            title: "清空参考底模",
            category: "视图",
            shortcut: "",
            description: "移除全部参考底模",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "review.add_note",
            title: "添加审阅批注",
            category: "批注",
            shortcut: "",
            description: "在节点上挂技术审阅意见",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "review.toggle_resolved",
            title: "批注标记解决",
            category: "批注",
            shortcut: "",
            description: "切换批注解决状态",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "storage.calc",
            title: "储罐 GB 50341 核算",
            category: "计算",
            shortcut: "",
            description: "立式常压拱顶储罐排版与核算",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "calc.sw6_crosscheck",
            title: "SW6 计算书核对",
            category: "计算",
            shortcut: "",
            description: "对照 SW6-2011 输出交叉核对壁厚",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "export.nozzle_data_csv",
            title: "导出配管管口提资表 CSV",
            category: "输出",
            shortcut: "",
            description: "导出配管专业管口提资表（供 SP3D / PDMS / 管道专业对接）",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.visible_projection_dxf",
            title: "可见投影轮廓 DXF 预览导出",
            category: "输出",
            shortcut: "",
            description: "3D 当前可见构件正交消隐轮廓实时预览与 DXF 导出",
            palette_visible: true,
        },
        RegisteredCommand {
            id: "export.compatible_package",
            title: "导出兼容工程包",
            category: "输出",
            shortcut: "",
            description: "导出供第三方压力容器建模软件打开的兼容工程包",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "export.sw6",
            title: "导出 SW6 提资",
            category: "输出",
            shortcut: "",
            description: "生成 SW6 输入数据",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "mfg.set_stage",
            title: "设置制造阶段",
            category: "报工",
            shortcut: "",
            description: "节点制造阶段推进",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "mfg.update_status",
            title: "更新报工记录",
            category: "报工",
            shortcut: "",
            description: "更新班组/炉批号/备注",
            palette_visible: false,
        },
        RegisteredCommand {
            id: "edit.batch_transaction",
            title: "批量原子事务",
            category: "编辑",
            shortcut: "",
            description: "将多条修改命令合并为单次撤销快照执行",
            palette_visible: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_shortcut_renders_macos_cmd_and_windows_ctrl() {
        assert_eq!(format_shortcut_for_platform("Mod+N", true), "⌘N");
        assert_eq!(format_shortcut_for_platform("Ctrl+Z", true), "⌘Z");
        assert_eq!(format_shortcut_for_platform("Ctrl+Y", true), "⌘⇧Z");
        assert_eq!(format_shortcut_for_platform("Mod+Shift+S", true), "⌘⇧S");

        assert_eq!(format_shortcut_for_platform("Mod+N", false), "Ctrl+N");
        assert_eq!(format_shortcut_for_platform("Ctrl+Z", false), "Ctrl+Z");
        assert_eq!(format_shortcut_for_platform("Mod+Shift+Z", false), "Ctrl+Y");
        assert_eq!(format_shortcut_for_platform("⌘⇧S", false), "Ctrl+Shift+S");

        let redo = registered_commands()
            .iter()
            .find(|c| c.id == "edit.redo")
            .map(|c| c.shortcut);
        if cfg!(target_os = "macos") {
            assert_eq!(redo, Some("⌘⇧Z"));
        } else {
            assert_eq!(redo, Some("Ctrl+Y"));
        }
    }
}
