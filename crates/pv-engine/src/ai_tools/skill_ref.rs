//! 内置压力容器 AI 建模工作流指南与规范契约（对齐 SolidCraft `skill_reference`）

use serde_json::{Value, json};

/// 按主题返回 HuyangPV 压力容器参数化建模与协同校验指南
#[must_use]
pub fn skill_reference_text(topic: &str) -> Value {
    let key = topic.trim().to_ascii_lowercase();
    let overview = "\
HuyangPV 压力容器参数化建模核心工作流（单位：长度 mm，压力 MPa，温度 ℃，重量 kg，坐标系 Z 轴向上）：\n\
1. 摸底（Start）：先调用 `inspect_design` 查看当前设备装配点、主构件链（main_chain）、接管/支座附属件、设计压力/温度、当前选中项（selection）及 DRC/碰撞告警。\n\
2. 探索命令（Discover）：不确定命令字段格式时，先用 `list_commands` 按关键词筛选，再调用 `describe_command` 获取精确的 `EngineCommand` JSON Schema 与范例。\n\
3. 原子构建与预期校验（Build + Expect）：将多步建模/改参/删改合并在一次 `batch` 调用中（默认 rollback=true），尽量附带 `expect`（预估净重 dry_weight_kg、节点数 node_count、最大允许碰撞 max_clashes、包络 bbox），一次建机、一次重建。\n\
4. 精确测量与自检（Measure + Verify）：修改尺寸或管口位置后，调用 `measure` 核对单件重量/包围盒或两构件间真实三维最小净距，调用 `check_clash` 与 `inspect_design` 核查 DRC 门禁。\n\
5. 试算不留痕（Check Parameters）：评估壁厚/压力/温度变化影响时优先用 `check_parameters`，系统会自动尝试并立即精准还原原模型（restored=true）。\n\
6. 视觉核查（Screenshot）：需要确认外观或空间布置时调用 `screenshot`（支持 view: iso/front/right/top/fit 与 xray 透视）。";

    let modeling = "\
主构件与附属件建模规范：\n\
- 立式容器（Orientation::Vertical）：Z 轴从下到上累加主构件，常规顺序为 [下封头(flipped=true) -> 筒体 -> 上封头(flipped=false)]，裙座嵌套下封头需紧跟下封头或合理放置。\n\
- 卧式容器（Orientation::Horizontal）：主轴沿 X 轴方向，常规顺序为 [左封头(flipped=true) -> 筒体 -> 右封头(flipped=false)]；鞍座（Saddle）axial_offset_mm 沿父筒体轴向。\n\
- 接管（Nozzle）方位角 angle_deg：0°~360° 环向角；projection_mm 是从母壳中心轴算起的总体外伸（不是从外壁起算，须 > 母壳外半径 + 120mm 以便留足焊缝与扳手拆装空间）。\n\
- 整机快速建机优先考虑 `build_from_spec`（按 DesignSpec JSON 一步生成并自动运行自检闭环）或 `execute` 派发 `GenerateFromWizard`。";

    let commands_guide = json!({
        "batch_example": {
            "commands": [
                {
                    "command": "execute",
                    "params": {
                        "command": {
                            "UpdateProjectMeta": {
                                "meta": { "equipment_tag": "V-101", "design_pressure_a_mpa": 1.6 }
                            }
                        }
                    }
                },
                { "command": "measure", "params": { "summary": true } }
            ],
            "rollback": true,
            "timings": true,
            "expect": { "max_clashes": 0 }
        },
        "check_parameters_example": {
            "changes": {
                "design_pressure_a_mpa": 2.5,
                "corrosion_allowance_a_mm": 3.0
            }
        },
        "measure_clearance_example": {
            "items": ["N1", "N2"],
            "summary": true
        }
    });

    let standards = "\
内置行业标准速查：\n\
- 主材与壳体强度：GB/T 150.1~4-2024（Q345R / Q245R / S30408 / S31603 自动按温度/厚度分档查许用应力）。\n\
- 椭圆封头：GB/T 25198-2023（2:1 标准椭圆封头）。\n\
- 管法兰系列：HG/T 20592-2009 (PN) / HG/T 20615-2009 (Class) / HG/T 20623-2009 / ASME B16.5 & B16.47。\n\
- 设备法兰与垫片：NB/T 47021~47024 & NB/T 47027-2012 螺柱配对。\n\
- 鞍座/耳座/支腿：NB/T 47065.1/.3/.4-2018；吊耳 HG/T 21574-2018。\n\
- 梯子平台：HG/T 21543 / NB/T 47003.1。";

    let pitfalls = "\
常见建模避坑提示：\n\
1. 严禁盲猜接管外伸 `projection_mm` 小于壳体半径（会缩进壳体内部导致负外伸告警）；一般至少 `Di/2 + wall + 150mm`。\n\
2. `UpdateMainComponent` / `UpdateAttachment` 必须保留原 `node_id` 且提供完整 `kind` 结构，改局部参数可先 `inspect_design` 读取原节点信息再修改。\n\
3. 单配垫片/螺栓由 `flange_spec.has_mating_fasteners` 控制；带 90° 弯头接管（`has_elbow=true`）互斥不配盲板、垫片和螺栓。\n\
4. 导出文件（STEP/DXF/截图）路径必须落在工作区允许目录内（如 `output/...`），禁止使用 `..` 逃逸。";

    match key.as_str() {
        "modeling" => json!({ "topic": "modeling", "guide": modeling }),
        "commands" => json!({ "topic": "commands", "examples": commands_guide }),
        "standards" => json!({ "topic": "standards", "guide": standards }),
        "pitfalls" => json!({ "topic": "pitfalls", "guide": pitfalls }),
        "all" => json!({
            "topic": "all",
            "overview": overview,
            "modeling": modeling,
            "commands": commands_guide,
            "standards": standards,
            "pitfalls": pitfalls
        }),
        _ => json!({
            "topic": "overview",
            "overview": overview,
            "available_topics": ["overview", "modeling", "commands", "standards", "pitfalls", "all"]
        }),
    }
}
