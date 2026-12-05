# PVStudio 服务端 API 与 CLI / MCP 接口契约

本文档以 `apps/pv-server/src/` 与 `apps/pv-cli/src/` 现网代码为准，说明无头协同 HTTP 服务、命令行批处理及 JSON-RPC 2.0 MCP Server 的调用方式与安全边界。

---

## 一、`pv-server` 无头协同 REST API

`apps/pv-server` 零 GUI/GPU 依赖，可在无显卡 Linux 容器直接编译运行。内部采用三层解耦：`main.rs`（传输宿主与并发控制）、`http.rs`（HTTP/1.1 编解码与常量时间鉴权）、`routes.rs`（基于 `pv_storage::ProjectRepository` 抽象的路由分发）。

### 1. 启动参数与安全限制

```bash
cargo run --release -p pv-server -- \
  --bind 127.0.0.1:8080 \
  --data-dir output/server_data \
  --max-conns 32 \
  --auth-token "<your-secret-token>"
```

| 参数 / 环境变量 | 默认值 | 说明 |
|---|---|---|
| `--bind <addr:port>` | `127.0.0.1:8080` | 监听地址；监听非回环地址且未配置令牌时**拒绝启动**（防公网无鉴权暴露，回环地址无令牌放行供本地调试） |
| `--data-dir <path>` | `output/server_data` | `WorkspaceStore` 原子 JSON 存储目录 |
| `--max-conns <n>` | `32`（范围 `1..=256`） | 有界并发连接上限，超载直接返回 `503 Service Unavailable` |
| `--auth-token <token>` / `PVSTUDIO_SERVER_TOKEN` | 未启用 | 启用后除 `GET /health` 与根路由 `GET /`（公开服务介绍页）外所有接口均强制校验 `Authorization: Bearer <token>`（常量时间比对，失败返回 `401`） |

**传输层保护参数**：单连接读超时 `10s`（距上次收到字节）、单条连接总时长上限 `60s`（先到者断，防 Slowloris 慢连接占满并发槽位）、写超时 `30s`；HTTP 请求头上限 `16 KiB`、请求体上限 `2 MiB`（超限返回 `413`）；`POST .../workshop-log` 经进程内写锁串行化防并发写冲突。

**错误响应脱敏**：导出（STEP / DXF / FEA / PDMS）、CAPP 工艺卡、预览图编码与项目列表读取等 500 响应统一经 `respond_internal_error` 出口，客户端只收到通用错误消息与 `req-` 请求追踪 ID，错误链与存储层绝对路径仅写入服务端日志（PR #71）；`422` 等客户端输入错误仍回显校验原因，不在脱敏范围。

### 2. 路由清单

`{id}` 优先从 `--data-dir` 加载已存项目；未命中时回退至内置预置键：`3e128`、`e205`、`aes`（或 `floating`）、`y101`（或 `spray_tower`）、`v1101`、`tank`、`sphere`、`silo`、`wound`。

| 方法 | 路径 | 说明 | 返回类型 |
|---|---|---|---|
| `GET` | `/` | 公开服务介绍页（免鉴权），列出全部 REST 端点与预置示例键 | `text/html` |
| `GET` | `/health` | 健康检查（免鉴权），返回服务版本与已存项目数 | `application/json` |
| `GET` | `/api/v1/commands` | 返回 `PvEngine::registered_commands()` 全部注册命令元数据 | `application/json` |
| `GET` | `/api/v1/projects` | 列出内置预置键与已存项目清单 | `application/json` |
| `POST` | `/api/v1/batch-build` | 接收 `{ "csv": "<设备一览表>", "specs": [...], "save_to_repo": true }`（单次上限 100 台），批量建模并可选入库，返回 `report`、`saved_project_ids` 和 `save_results`，状态码及明细见下文 | `application/json` |
| `GET` | `/api/v1/projects/{id}/summary` | 返回整机三态重量、重心、管束实例数、TSG 21 划类、干涉数与完工进度 | `application/json` |
| `POST` | `/api/v1/projects/{id}/quote` | 执行 14 列成本报价（可选请求体传入 `PricingProfile` JSON 覆盖默认单价） | `application/json` |
| `POST` | `/api/v1/projects/{id}/workshop-log` | 追加车间报工流水（字段：`node_id`, `node_name`, `stage`, `operator`, `heat_no`, `remark`） | `application/json` |
| `GET` | `/api/v1/projects/{id}/workshop-logs` | 查询指定项目的全部车间报工记录 | `application/json` |
| `GET` | `/api/v1/projects/{id}/capp` | 生成规则驱动 CAPP 制造工艺过程卡 | `application/json` |
| `GET` | `/api/v1/projects/{id}/export/step` | 导出 STEP AP214（支持 `?mode=piping` 精简配管模式，默认装配体复用模式） | `application/step` |
| `GET` | `/api/v1/projects/{id}/export/dxf` | 导出 AutoCAD R12 (`AC1009`) 2D 工程施工图 | `application/dxf` |
| `GET` | `/api/v1/projects/{id}/export/fea` | 导出 ABAQUS `.inp` 有限元输入文件 | `text/plain` |
| `GET` | `/api/v1/projects/{id}/export/pdms` | 导出 PDMS/E3D `.mac` 宏文件 | `text/plain` |
| `GET` | `/api/v1/projects/{id}/preview.png` | 调用纯 Rust CPU 软光栅化器渲染 320×240 无头 PNG 预览图 | `image/png` |

**批量建模入库结果**：`report` 保持为建模报告，`saved_project_ids` 仅包含成功保存的项目 ID。`save_to_repo` 默认为 `false`，此时不调用仓库，`save_results` 为空数组。启用入库时，`save_results` 与 `report.items` 顺序一致，每项包含 `source_label`、`equipment_tag`、`project_id`（未确定时为 `null`）、`status`（`saved`、`failed` 或 `skipped`）及 `message`。保存失败的详情仅写入服务端日志，客户端收到通用提示与 `req-` 请求追踪 ID。

- `200`：仅建模，或所有项目均保存成功。
- `207`：至少一项保存成功，其他项保存失败或因建模失败跳过；已保存项目不回滚。
- `500`：无项目保存成功，且至少一项发生入库错误。
- `422`：启用了入库，但所有项目均因建模失败跳过。

---

## 二、`pv-cli` 命令行流水线

```bash
pv-cli inspect [--preset <key> | --file <doc.pvdoc> | <path>] [--warnings <n>]
pv-cli quote [--preset <key>] [--profile <pricing.json>]
pv-cli capp [--out <capp.md>] [--preset <key>]
pv-cli export-step --out <out.stp> [--mode piping|instanced|expanded] [--preset <key>]
pv-cli export-dxf --out <out.dxf> [--preset <key>]
pv-cli export-dwg --out <out.dwg> [--preset <key>]
pv-cli export-part-drawings --out-dir <dir> [--preset <key>]
pv-cli export-fea --out <out.inp> [--preset <key>]
pv-cli export-pdms --out <out.mac> [--preset <key>]
pv-cli screenshot --out <out.png> [--width 800] [--height 600] [--preset <key>]
pv-cli batch-build --input <list.xlsx|list.csv|dir> --out-dir <dir> [--export-dxf] [--export-step]
pv-cli ai-bench run [--dir ai-bench/cases] [--mode template|spec-dir] [--out <result.json>]
pv-cli ai-failures [--file output/ai_failures.jsonl] [--out <summary.json>]
pv-cli mcp [--preset <key> | --file <doc.pvdoc>]
```

> 传入 `.ghpv` 文件执行 `pv-cli inspect` 时，会自动附加 `ghpv_import_audit` 只读导入审计统计（默认抽样 20 条，可通过 `--warnings <n>` 调整）。

---

## 三、`pv-cli mcp` 与桌面端在线控制桥（JSON-RPC 2.0）

### 1. 协议、桌面直连桥接与安全边界

- **协议版本**：`2024-11-05`，无头模式服务名 `pvstudio-mcp`，桌面直连模式服务名 `pvstudio-desktop-mcp`，支持 `initialize`、`tools/list`、`tools/call`。
- **桌面端实时协同桥接（`127.0.0.1:27888`）**：`pv-desktop` 启动时默认在本地回环监听 `127.0.0.1:27888`（支持 `--control <port>` / `--no-control` 或环境变量 `PVSTUDIO_CONTROL_PORT` 配置），并签发 256-bit 随机 Bearer Token 写入 `~/.pvstudio/control/<port>.token`（Unix `0600` 权限）；强校验 `Host` 白名单（仅回环地址）并拒绝带非预期浏览器 `Origin` 请求。当桌面端在线时，`pv-cli mcp` 自动透传请求至桌面实时视口并同步高亮构件；桌面端离线时回落至无头引擎。
- **工作区路径白名单隔离**：所有落盘与读取路径（由 `crates/pv-engine/src/ai_tools/mod.rs` 中的 `command_path_fields()` 穷举覆盖 `EngineCommand` 及 `BatchTransaction` 子命令）必须落在 `PVSTUDIO_WORKSPACE`（未设置时为进程当前工作目录）以内。
- **防符号链接逃逸**：路径校验不仅拒绝 `..` 越界与根外绝对路径，还会对尚不存在目标文件的最深已存在祖先执行 `canonicalize`，彻底阻断“根内符号链接 → 根外目录”越权写入。

### 2. MCP 工具清单（共 35 项，以 `crates/pv-engine/src/ai_tools/mod.rs` 为准）

> 注：连接桌面端在线桥接时，额外暴露 1 项桌面专属工具 `agent_cursor`（配置视口 AI 协同活动徽标与构件自动高亮聚焦）。

#### （1）规范引导、查询与精确测量（8 项）

| 工具名 | 必填参数 | 功能说明 |
|---|---|---|
| `skill_reference` | — | 获取压力容器参数化建模工作流、命令模板、行业标准与避坑指南（支持 `topic`：`overview`/`modeling`/`commands`/`standards`/`pitfalls`/`all`） |
| `list_commands` | — | 列出或按 `filter`/`category` 过滤引擎注册的 `EngineCommand` 元数据 |
| `describe_command` | `command` | 查询单条命令或 `EngineCommand` 变体的详细文档与 JSON 参数 Schema |
| `inspect_design` | — | 全面查看当前设备工况、装配点、主/附属件参数、当前选区、撤销深度、DRC 门禁与碰撞告警 |
| `inspect_tree` | — | 查询当前文档装配树、三态重量、重心、实例数与 TSG 21 划类 |
| `measure` | — | 精确测量整机/单件（重量、体积、表面积、质心、包围盒）或任意两构件间三维最小表面净距与中心距 |
| `check_clash` | — | 输出三维硬碰撞与 50mm 安全净距告警 |
| `compute_quote` | — | 执行 14 列成本报价与焊材定额核算（可选 `profile` 覆盖对象） |

#### （2）文档会话、事务批量、试算与撤销（11 项）

| 工具名 | 必填参数 | 功能说明 |
|---|---|---|
| `documents` | — | 列出当前打开的所有多文档标签页与激活索引 |
| `new_design` | — | 新建空白设备或打开内置预置模板（`3e128`/`e205`/`aes`/`y101`/`v1101`/`tank`/`sphere`/`silo`/`wound`） |
| `open` | `path` | 打开工作区内的 `.pvdoc` / `.ghpv` / `.sc` 工程文件 |
| `save` | `path` | 保存当前激活文档到工作区路径 |
| `batch` | `commands` | 原子批量执行多条建模/校验命令，支持失败自动回滚（`rollback`）、每步耗时（`timings`）与重量/节点/碰撞/包络断言（`expect`） |
| `check_parameters` | — | 无痕参数试算：临时应用压力/温度/腐蚀裕量/命令变更，对比影响并强制精准还原原模型 |
| `undo` | — | 撤销当前文档上一步操作 |
| `redo` | — | 重做当前文档已撤销的操作 |
| `save_checkpoint` | — | 为当前文档保存命名方案快照（可选 `label`） |
| `restore_checkpoint` | `index` | 回退至指定索引的命名方案快照 |
| `execute` | `command` | 分派强类型 `EngineCommand` JSON 执行建模、改型、切换模板或报工 |

#### （3）可视化截图与多格式工程导出（8 项）

| 工具名 | 必填参数 | 功能说明 |
|---|---|---|
| `screenshot` | `path` | 无头纯 Rust 软光栅化渲染 PNG 预览图（支持 `width`/`height`、`view`、`show_fasteners_gaskets`、`xray`） |
| `export_step` | `path` | 导出 ISO 10303-21 STEP AP214（支持 `piping_simplified` / `assembly_instanced` / `full_expanded`） |
| `export_dxf` | `path` | 导出 AutoCAD R12 (`AC1009`) 2D 施工图 DXF（可选 `include_unfold`） |
| `export_dwg` | `path` | 导出原生二进制 AutoCAD 2018 (`AC1032`) `.dwg` 2D 工程施工图（零外部转换器） |
| `export_part_drawings` | `output_dir` | 批量导出独立部件制造图集（管板/支座/法兰人孔/筒节封头，支持 DXF + 原生 DWG） |
| `export_fabrication_dxf` | `path` | 导出独立车间制造排板与开孔下料 DXF（可选 `plate_width_mm`、`min_long_seam_stagger_mm`） |
| `export_mesh` | `path` | 导出高精度三维网格（`format`: `stl`/`stla`/`3mf`/`glb`，支持 `quality`、`chord_mm`、`include_fasteners`） |
| `export_hlr_dxf` | `path` | 导出基于 SolidCore 真三维 B-Rep 消隐算法的等轴测/正交视图 DXF |

#### （4）`DesignSpec` 规格自检、底模与修正沉淀（8 项）

| 工具名 | 必填参数 | 功能说明 |
|---|---|---|
| `build_from_spec` | `spec_json` | 按 `DesignSpec` 构建设备并返回差异/DRC/不变量自检首报 |
| `extract_spec` | — | 从当前激活文档反提 `DesignSpec`（模型 → 规格） |
| `selfcheck` | `spec_json` | 对当前文档按给定 `DesignSpec` 执行自检（不重建） |
| `export_designspec_schema` | — | 导出 `DesignSpec` 的 JSON Schema |
| `plan_from_template` | — | 确定性模板规划器：由自然语言 `nl` 或 `csv` 生成 `DesignSpec` |
| `list_templates` | — | 列出本地参考底模库（空库自动由内置预置播种） |
| `save_template` | — | 将当前激活文档保存为参数化参考底模（可选 `name`） |
| `record_correction` | `field_path`, `suggested`, `confirmed` | 记录用户对规划建议值的修正至本地 `corrections.jsonl` |
