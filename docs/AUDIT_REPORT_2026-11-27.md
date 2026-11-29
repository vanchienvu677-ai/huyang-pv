# PVStudio (`huyang-pv`) v2.3.0 全面代码与工程审核报告（定稿 v2.0）

- **审核日期**：2026-11-27（经压力容器国标合规、Rust/wgpu 渲染架构、应用安全与 UI/UX 三方交叉评审定稿）
- **目标仓库**：`huyang-pv`（`v2.3.0`，Rust 2024 Edition，`resolver = "3"`）
- **基线提交**：`b72a97c`（Merge PR #60 `feat/lod-smooth-fix`，历史静态审核快照；现网代码已推进至 `ca81e99`）
- **代码规模（快照时点）**：18 个工作区成员、278 个 `.rs` 源文件、**171,654 行** Rust 代码（PR #61 合入 `ca81e99` 后已演进至 287 文件 / 178,694 行）
- **验证边界声明**：2026-11-27 原始审核环境未挂载本地 `cargo` 工具链，故正文保留原始快照口径；**2026-11-28 已在本地 `main` @ `ca81e99` 补齐四联检与 `--release` 全工作区测试（544 passed / 0 failed / 4 ignored 性能基准单跑全绿）**。

> **PR #61（`ca81e99`，2026-11-28）落地进度对照（防重复施工）**：
> - ✅ **已落地**：**P1-S1**（`crates/pv-storage/src/safe_zip.rs` 统一防 Zip 炸弹配额并接入 `docx_text`/`xlsx_text`/`ghpv`）、**P1-S4**（`control_bridge.rs` 与 `mcp.rs` 256-bit 随机 Bearer Token + Host/Origin 校验）、**`pv-viewport-gpu/src/lib.rs` 模块拆解**（2,631 → 1,258 行，拆出 `buffers.rs`/`pipelines.rs`/`shaders/cad.wgsl`）、**AI「撤销本轮」版本一致性校验**（全面绑定 `(tab_uid, scene_revision)`）以及 **3E-128 全部 52 零件水密性闭合**（`perforated.rs`/`primitives.rs`）。
> - ⚠️ **阶段方案演进说明（GPU 剖切 §4.3）**：PR #61 先行以 `fs_stencil_reset()` + `fs_section_fill` 写入 `@builtin(frag_depth)` 修复了三平面嵌套剖切缺口并通过实机与离屏像素回归；下表 §4.3 推荐的「有限大 Plane Quad + 2D AABB 图着色 + Bitmask Stencil」保留为远期性能优化目标（降低三平面全屏复位开销），后续实施前请勿盲目回滚现行修复。
> - ⏳ **仍待整改（截至 PR #61；其后进展见下条）**：**P0-1 / P0-2 / P0-3**（衬塑管件表核准冻结、PWHT 多态枚举、外压圆筒 GB/T 150.3 A→B 拦截）、**P1-S2 / S3 / S5**（服务端 500 脱敏、ACP/插件沙箱隔离、HTML XSS/CSP）、高价合金焊缝密度分档、2D 详图单真源与桌面端剩余 UI 布局项。
>
> **PR #62 ~ #73（`def3252` → `0825220`，2026-11-28 ~ 11-29）落地进度对照（2026-11-30 按 `origin/main@0825220` 复核，仅记主干已合入项）**：
> - ✅ **已合入主干**：**P0-1**（PR #72：衬氟弯头/三通/四通矛盾表软冻结，接管配置弹窗与规范速查表强制「待核准」提示）、**P0-2**（PR #72：`PwhtRule` 多态枚举 + `gb150_pwht_rule` 单一真源，未收录牌号一律 `Unknown`，删除 `gb150_pwht_threshold_mm`）、**P0-3**（PR #72：`VacuumStabilityResult.normative_check`，图算法接入前恒为未校核并阻断「合规通过」签发）、**P1-S2**（PR #71：`respond_internal_error` 统一脱敏并带 `req-` 请求追踪 ID，替换 7 处泄露点）、**§4.2 GB/T 985 坡口表**（PR #68：`assets/standards/gb985_grooves.json` + `pv-standards::groove_tables`）、**§4.2 螺栓长度圆整**（PR #68：改用 HG/T 20613-2009 螺柱标准长度系列）。
> - ✅ **§五.7 TSG 21 划类**（PR #73）：废除 pV 阈值套用口径，改按附件 A 图 A-1/A-2 数字化分界折线查图（`pv-standards::tsg21_chart` 单一真源），修正系统性偏高划类。
> - ⚠ **部分落地**：**高价合金焊缝密度**——奥氏体不锈钢已按 GB/T 150.2 牌号库精确查表（`dbee7cc`），PR #70 统一通用密度常量；双相钢/镍基合金在 `material.rs` 仍回退通用值并留 `TODO`。**P0-2 的入参与数据**——介质毒性、应力腐蚀、复合板等判定入参未扩，GB/T 150.4-2024 表 4 全表数值因原件为扫描件未录入，留待人工签核。
> - ⏳ **主干仍待整改**：**P1-S3**（ACP/插件沙箱隔离：主干全仓无 `env_clear`）、**P1-S5**（CSP 头注入未见）、**§4.3** GPU 剖视重构（Pass 2C Plane Quad + Bitmask Stencil、拓扑闭合语义、交棱 `pushed_depth` 尖峰）、**§4.4** 2D 详图单真源 / 硬编码配色 / 图框尺寸、**§4.5** 桌面端 UI 布局项，以及 §4.2 余下 2 处 `TODO`（`heat_exchanger.rs` GB/T 151 拉杆表、`skirt_chair.rs` 螺栓座占位规则）。
> - 📌 **与本地分支 `feat/audit-v2-full` 的关系（合入前须人工处理）**：上述待整改项的第二轮整改实现留存于该分支（领先主干 23 个提交，未推送），进度与证据链见该分支的 `docs/evolution/AUDIT_V2_PROGRESS.md` 与 `docs/AUDIT_V2_FOLLOWUP_PLANS.md`，均为分支自述的「待人工复核」状态，未经主干四联检验证。该分支另含 P1-S2 的另一套实现（无请求追踪 ID），P0-1/2/3 已由 PR #72 适配移植；分支所依据的本报告为早期快照，正文与本文件一致，差异仅在本头部。分支合入时须对 P0 / P1-S2 去重解冲突，并以本头部为准。
> - 📌 **基线变化**：全仓 `TODO/FIXME` 由 §2.2 的 20 处降至 **14 处**（`groove.rs` −2，`pwht.rs`、`pv-lining/src/lib.rs`、`pricing.rs`、`compliance.rs` 各 −1）；§2 的代码量、文件行数与 `#[allow(...)]` 统计为 `b72a97c` 快照口径，其后经 PR #69 全仓 `rustfmt` 重排，未重新采集。

---

## 一、定级标准与总体评价

### 1.1 严重性定级矩阵（客观门槛）

| 级别 | 判定门槛 |
| :---: | :--- |
| **P0（阻塞/合规红线）** | 工程强度/合规计算可能输出**偏危险结论**、标准件几何硬伤直接引发制造/装配错误、数据损坏或高危安全漏洞（RCE/提权）。 |
| **P1（重要缺陷/架构债）** | 中高危安全边界缺失（OOM/信息泄露/XSS/本地提权）、核心 3D 剖视渲染失真、主流分辨率 UI 裁切或功能阻断、高价合金报价系统性偏差、核心模块双源割裂。 |
| **P2（体验与工程化优化）** | 非阻塞交互体验优化、代码异味与残留 lint 豁免清理、CI 与供应链长效治理。 |

### 1.2 总体评价

`huyang-pv` 已具备扎实的工业级纯 Rust 工程底盘：L0–L5 单向分层清晰、无头服务端边界严谨、17.17 万行代码实现 `unsafe_code = "forbid"` 与 `unwrap_used`/`expect_used`/`panic`/`todo` **零豁免**，且在服务端防 Slowloris、报价 TBD 规则、塔器/吊耳缺失标准原文时返回 `Option<bool> = None` 等工程诚信实践上表现突出。

当前核心风险收敛为 **3 项 P0 级特种设备工程合规红线** 与 **4 大类 P1 级重点隐患**：
1. **3 项 P0（工程数据与合规红线）**：衬塑/衬氟管件几何矛盾表仍在 UI 展示；`pwht.rs` 末尾默认回退 `32.0 mm` 引发漏报/误报双风险；`compliance.rs:579` 外压圆筒弹性失稳简易式在弹塑性区偏危险。
2. **P1 安全边界**：ZIP 归档解压缺少综合防炸弹/XXE/Zip Slip 护栏；服务端 500 响应泄露内部错误；ACP 子进程、`auto_approve_all`、本地 MCP 桥接端口及 HTML 导出缺少纵深安全基线。
3. **P1 GPU 剖视渲染与 2D 真源割裂**：4-Pass Stencil 嵌套实体串扰与非闭合薄片泄漏；元件弹窗示意图与 `pv-export` DWG/DXF 参数化详图双源割裂且存在 80 处硬编码浅色常量。
4. **P1 桌面端弹窗/属性栏/AI 面板布局与状态缺陷**：74 处弹窗与右侧属性栏/AI 面板在窄屏缩放下存在高度硬编码、双滚动条、配置不持久化及「撤销本轮」未校验文档版本等问题。

---

## 二、工作区代码度量与静态基线

### 2.1 各 Crate 代码量分布（全量 18 成员）

| 排名 | 工作区成员 | 架构层级 | Rust LOC | 占比 |
| ---: | :--- | :---: | ---: | ---: |
| 1 | `apps/pv-desktop` | L5 (GUI) | 50,321 | 29.3% |
| 2 | `crates/pv-export` | L3 | 18,607 | 10.8% |
| 3 | `crates/pv-kernel` | L2 | 16,236 | 9.5% |
| 4 | `crates/pv-calc` | L2 | 13,785 | 8.0% |
| 5 | `crates/pv-engine` | L4 | 13,210 | 7.7% |
| 6 | `crates/pv-storage` | L3 | 12,045 | 7.0% |
| 7 | `crates/pv-model` | L1 | 11,451 | 6.7% |
| 8 | `crates/pv-standards` | L0 | 9,590 | 5.6% |
| 9 | `crates/pv-fab-quote` | L3 | 7,598 | 4.4% |
| 10 | `crates/pv-ui-kit` | L5 (Shared UI，仅允许依赖 `pv-geom`) | 5,674 | 3.3% |
| 11 | `crates/pv-viewport-gpu` | L5 (GPU) | 2,631 | 1.5% |
| 12 | `crates/pv-viewport` | L3 | 2,188 | 1.3% |
| 13 | `crates/pv-lining` | L1 | 1,989 | 1.2% |
| 14 | `crates/pv-viewport-egui` | L5 (GUI) | 1,771 | 1.0% |
| 15 | `apps/pv-cli` | L5 (Headless) | 1,467 | 0.9% |
| 16 | `apps/pv-server` | L5 (Headless) | 1,164 | 0.7% |
| 17 | `crates/pv-geom` | L0 | 1,067 | 0.6% |
| 18 | `xtask` | Tooling | 860 | 0.5% |
| — | **合计** | — | **171,654** | **100.0%** |

### 2.2 超大单文件热点（Top 10）与静态扫描基线

| 文件路径 | 代码行数 | 拆分优先级与风险说明 |
| :--- | ---: | :--- |
| `crates/pv-viewport-gpu/src/lib.rs` | 2,631 | **拆解优先级 1**：须在剖视重构前拆出 `scene_cache.rs`、`section_pass.rs`、`msaa.rs` 与独立 `shaders/*.wgsl`（加 `naga` 静态校验） |
| `crates/pv-export/src/dxf/details.rs` | 1,908 | **拆解优先级 2**：独揽 17 处 `too_many_arguments`，服务于 2D 详图复用，先抽象 `DetailDrawContext` |
| `apps/pv-desktop/src/inspector_panel/properties.rs` | 3,143 | **拆解优先级 3**：高频冲突热点，按主构件/附件/工艺拆分子模块 |
| `apps/pv-desktop/src/main.rs` | 2,225 | **拆解优先级 3**：抽离应用状态与命令路由 |
| `apps/pv-desktop/src/ai_modeling_panel.rs` | 2,472 | **拆解优先级 4**：解耦配置 UI、消息流与离线指令解析 |
| `apps/pv-desktop/src/project_dialogs/file_io.rs` | 2,020 | **拆解优先级 4**：将纯读写逻辑下沉回 L3 `pv-storage` |
| `crates/pv-storage/src/ghpv/tests.rs` | 1,801 | 测试文件，可按场景拆分 |
| `crates/pv-viewport-egui/src/lib.rs` | 1,771 | egui 视口交互与叠加层 |
| `crates/pv-viewport/src/lib.rs` | 1,575 | 无头 3D/2D 场景与相机控制 |
| `crates/pv-engine/src/ai_tools/handlers.rs` | 1,570 | AI 工具分发与参数校验 |

- **全仓 `#[allow(...)]`（共 131 处）**：0 处豁免 `unsafe`/`unwrap`/`expect`/`panic`/`todo`；`clippy::too_many_arguments` 占 **97 处（74.0%）**；其余为 `unused_mut/variables`（9）、`deprecated`（8）、`unused_imports`（7）、`collapsible_if`（4）、`large_enum_variant`（2）等。
- **全仓 `TODO/FIXME/HACK/XXX`（共 20 处）**：`pv-calc/src/tower_wind.rs`（5）、`pv-standards/src/huyang_enterprise.rs`（4）、`pv-fab-quote/src/groove.rs`（2），其余 9 处分布在 `pwht.rs`、`huyang_flange_weights.rs`、`skirt_chair.rs`、`pv-lining/src/lib.rs`、`heat_exchanger.rs`、`pricing.rs`、`material.rs`、`bom/builder.rs`、`compliance.rs`。

---

## 三、P0 级缺陷（特种设备工程数据与合规红线）

### P0-1：存在已知几何矛盾的衬塑/衬氟管件标准表仍在生产 UI 中直接展示
- **位置**：`crates/pv-standards/src/huyang_enterprise.rs:630-660` → 调用点：`apps/pv-desktop/src/dialogs/attachments_nozzle.rs:657-668`、`apps/pv-desktop/src/handbook_dialog/huyang_tables.rs:606`
- **事实与证据**：`HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS` 注释已写明 `center_height_c1_mm` 与 `tee_cross_span_mm`（160/70 ~ 600/400）与视镜表完全一致，存在“总长 `C2+C3` 小于中心高 `C1`”的几何矛盾，但公开查表函数仍直接返回该数据且接管配置弹窗无任何告警提示。
- **修复建议**：
  1. 在核准前冻结查表输出（返回 `None` / 未核准状态），并在 UI 展示处强提示“待核准，禁止用于下料与出图”；
  2. 对照 [HG/T 20538-2016《衬塑钢管和管件选用系列》](https://www.guifanku.com/722265.html) 原文核准时，须同步锁定**衬里类型（PTFE）、公称压力系列（PN/Class）与配套法兰体系（HG/T 20592 vs HG/T 20615）**；
  3. 为全仓标准件表补齐几何不变量单元测试（如 `C2 + C3 >= C1`、法兰外径防干涉）。

### P0-2：焊后热处理（PWHT）判定函数末尾静默回退 `32.0 mm` 且存在标准归口与多维条件缺失
- **位置**：`crates/pv-standards/src/pwht.rs:12-65`（核心默认分支第 64 行 `Some(32.0)`）
- **事实与证据**：
  1. **漏报与误报双风险**：铁素体/马氏体不锈钢（`06Cr13`/`S11306`/`S41008`）与超级奥氏体不锈钢（`N08904`/904L）、镍基耐蚀合金（`N10276`/C-276）未单列，全部静默落入末尾 `Some(32.0)`；未知或拼错牌号同样静默按碳钢 32mm 处理。
  2. **标准适用边界与工艺维度不足**：`N08904` 属铁基超级奥氏体不锈钢，常规通常**禁止**消除应力 PWHT（防敏化）；`N10276` 属镍基耐蚀合金，受 [JB/T 4756-2006](http://doc.csres.com/detail/114616.html) 管辖（[GB/T 150.1-2024](http://www.bofety.com/uploadfiles/2025/03/20250320144201443.pdf) 明确指向），超出 [GB/T 150.4-2024](http://www.bofety.com/uploadfiles/2024/11/20241101155359929.pdf) 表 4 范围；且 GB/T 150.4-2024 的 PWHT 触发还取决于**应力腐蚀倾向、极度/高度危害介质、焊前预热放宽条件及 8.4.5 复合板条款**，而非仅看壁厚。
- **修复建议**：
  1. 返回类型升级为语义化多态枚举：`PwhtRule::RequiredByThickness(f64) | MandatoryAnyThickness | AvoidOrProhibited | OutOfGb150Scope(&'static str) | Unknown`；
  2. 将介质毒性、应力腐蚀、预热状态与复合板基层/复层属性纳入判定入参，旧版工程文件反序列化使用 `#[serde(default)]` 平滑兼容；
  3. 报价、合规审计与计算书遇 `OutOfGb150Scope`/`Unknown` 时强制标示“待人工核定 PWHT”。

### P0-3：外压圆筒采用纯弹性失稳简易式，在弹塑性失稳区可能输出偏危险结论（原 P1-3 升级）
- **位置**：`crates/pv-calc/src/compliance.rs:579`
- **事实与证据**：该处采用 `p_cr = 2.6E(t/D)^2.5 / (L/D - 0.45*sqrt(t/D))`（安全系数 3）的弹性失稳工程近似，而非 [GB/T 150.3-2024](https://www.jshdkf.com/post/302.html) 规定的 A→B 系数图算法。纯弹性失稳公式仅适用于大径厚比薄壁圆筒；进入中小径厚比（弹塑性失稳区）后由材料屈服主导，弹性公式给出的许用外压会**系统性偏高（偏不安全）**，存在设备抽瘪的合规风险。
- **修复建议**：在正式接入 GB/T 150.3-2024 A→B 算法与 B 系数数据表前，强制返回 `Option<bool> = None`（未校核），明确标注“仅弹性失稳预警，严禁作为规范校核依据”，并**阻断计算书/导出层签发“合规通过”结论**。

---

## 四、P1 级重点隐患（安全、工程报价、GPU 剖视与 UI/UX）

### 4.1 应用安全与数据边界（P1-安全）

| 编号 | 位置 | 问题描述 | 根治建议与验收门槛 |
| :--- | :--- | :--- | :--- |
| **P1-S1** | `crates/pv-storage/src/xlsx_text.rs:67-108`、`docx_text.rs:29-38`、`ghpv/mod.rs:597-646` | **ZIP 炸弹 / 稀疏 XML 膨胀 / Zip Slip 防护不足**：三处均直接 `read_to_string`/`read_to_end`，缺少解压字节、压缩比、条目数与工作表数上限；且恶意稀疏 `xlsx`（如超大 `dimension` 或重复 `sharedStrings`）可在解析期触发 OOM。 | 封装统一 `read_zip_entry_bounded`，同时约束**单条目上限、总累计解压上限、压缩比上限（如 >100:1 拦截）、总条目/工作表数上限**，校验路径防 Zip Slip，确认 XML 解析器禁用 DTD/XXE。 |
| **P1-S2** | `apps/pv-server/src/routes.rs:429, 445, 460, 475, 489` | **服务端 500 响应泄露底层报错**：导出接口 500 时直接返回 `e.to_string()`（与第 302 行已脱敏写法不一致）。 | 统一返回稳定错误码 + `trace_id`，完整错误链仅写服务端日志；同步审计其余路由与反序列化 Rejection Handler。 |
| **P1-S3** | `apps/pv-desktop/src/acp_client.rs` & `ai_modeling_panel.rs` | **ACP 子进程与 `auto_approve_all` 间接提示词注入风险**：外部子进程默认继承父进程环境变量可能泄露凭据；打开外部 `.xlsx`/`.docx`/`.ghpv` 时，隐藏文本可在 `auto_approve_all` 下诱导 AI 静默执行高危本地操作。 | 子进程严格 `Command::new(bin).args(...)` 禁止 Shell 解释并配最小环境变量集；`auto_approve_all` 仅限画布内可逆建模操作，严禁自动放行文件写/删、子进程与外发，且禁止跨会话持久化，开启时显示高危横幅。 |
| **P1-S4** | `apps/pv-desktop/src/control_bridge.rs` & `apps/pv-cli/src/mcp.rs` | **本地 MCP 桥接端口 `127.0.0.1:<port>` 安全加固缺口**：若未强制鉴权及来源校验，面临同机低权限进程提权或浏览器 DNS Rebinding / CSRF 操控风险。 | 每次启动生成随机高熵 Bearer Token 强鉴权，并严格校验 `Host`（仅 `127.0.0.1`/`localhost`）与 `Origin`（拒绝非预期浏览器来源），或改用受限权限的 Unix Domain Socket / Named Pipe。 |
| **P1-S5** | `crates/pv-export/src/html_viewer.rs`、`pv-calc/src/strength_report/render.rs`、`pv-fab-quote/src/quote14.rs` | **导出 HTML 3D / 计算书 / 报价单 XSS 风险**：项目名、介质名、位号、BOM 备注若直接拼入 HTML DOM 或 `<script>` 内嵌 JSON，打开文件可触发存储型 XSS。 | 统一使用自动转义输出，内嵌 `<script>` JSON 转义 `</script>`、`<`、`>`、`\u2028`/`\u2029`，并在 HTML 头部注入严格 CSP。 |

> **附：`ai_agent.rs:617-664` 密钥传递说明（P2-安全优化）**：当前已通过 `curl -K` 临时文件避免密钥出现在 `ps` 命令行并设置了 `0o600` 权限与清理逻辑；但 `0o600` 在 Windows 失效且 `SIGKILL` 不会触发 `Drop`（且 `--data-binary @-` 已占用 stdin 不可用 `curl -K -`）。中期根治建议切换为纯 Rust HTTP 客户端（如 `ureq`/`reqwest`）彻底消除 `curl` 子进程与临时密钥落盘；AI 非敏感配置持久化严禁混存 API Key（应走环境变量或系统凭据库）。

---

### 4.2 工程报价、标准表与导出闭环（P1-工程）

- **高价合金焊缝金属密度偏差**（`crates/pv-fab-quote/src/material.rs:158`）：当前统一暂按 `7,850 kg/m³` 计。需按材料族精准拆档：镍基耐蚀合金（如 C-276 约 **8,890 kg/m³**，[合金密度参考](https://premierematerials.com/technical-center.html)）当前低估约 11.7%；钛合金（约 4,510 kg/m³）会严重高估约 74%；而双相钢（2205/2507 约 7,800 kg/m³）与奥氏体不锈钢（~7,930 kg/m³）偏差较小，应单列。
- **缺失国标表与导出防吞错门禁**：
  - `groove.rs` / `pricing.rs`（[GB/T 985.1-2008](https://www.antpedia.com/standard/5639989.html) / [GB/T 985.2-2008](https://www.mechtool.cn/partstructure/partstructure_standardgbt985.2-2008recommendedgrooveforsubmergedarcwelding.html)，需预留复合板与项目 WPS 自定义坡口覆盖接口）、`heat_exchanger.rs:9`（GB/T 151-2014 拉杆表，录入前须以标准原文核对表号）、`skirt_chair.rs:14`（非圈座螺栓座占位规则）；
  - **强制导出验收门禁**：防止后端返回 `Option<bool> = None` 或 `TBD` 而在 PDF/DOCX/Excel 导出层被静默渲染为“合格/¥0.00/空白”，所有 `None` 与 `TBD` 必须高亮显性打印并阻断签发正式版。
- *(降级为 P2)*：`bom/builder.rs:357` 垫板边长 `2.4*d` 估算标注为估算值即可；`pv-lining/src/lib.rs:353` 螺栓长度 5mm 圆整对齐 `HG/T 20613` / `GB/T 901` 系列表即可。

---

### 4.3 GPU 剖视逻辑专项审核（对标 SolidCraft，重定级为 P1-渲染）

`crates/pv-viewport-gpu/src/lib.rs` 与 `crates/pv-viewport/src/hatch.rs` 已建立 6 平面方程、4-Pass Stencil、`ClipClass` 三态剪枝、6 平面错角解析抗锯齿 Hatch、`frame_key` 零 DrawCall 缓存与剖切后拾取的良好框架，需修复以下 **4 处技术缺陷**（注意：GPU 剖视属可视化交互缺陷，不改变计算书与 BOM 合规性，故从原 P0 校准为 P1）：

| 级别 | 位置 | 缺陷与根因 | 正确渲染方案（避免踩坑） |
| :--- | :--- | :--- | :--- |
| **P1** | `crates/pv-viewport-gpu/src/lib.rs:1244-1310, 2015-2040` | **多跨面嵌套实体 Stencil 共享与背面深度竞争**：所有 `Straddling` 构件与实例化管束共用一次 Stencil 计数，内外嵌套件（筒体包内衬/管板/管束）的背面远近与共面切面归属冲突，且 `Pass 2C` 用 `Always` 覆写深度。**（切忌将 `@builtin(frag_depth)` 提前到 `Fill` 阶段，否则会截断非凸中空壳体后续正面 Stencil 抵消计数、丧失 Early-Z 与 4x MSAA per-sample 精度！）** | 1. `Pass 2C (Cap)` 改用与剖切面共面的**真实有限大 Plane Quad 光栅化**（零 `frag_depth`、保留 4x MSAA 与 Early-Z）；<br>2. 用 **2D AABB 图着色分批（通常仅 2–4 批）+ 8-bit Bitmask Stencil（`Cap` 阶段 `pass_op: Zero` 自清零）** 隔离嵌套件，避免逐件 Clear 拖垮 Apple Silicon TBDR 帧率。 |
| **P1** | `crates/pv-viewport-gpu/src/lib.rs:53, 1038, 1264` | **`ScenePart` 缺少拓扑闭合语义**：第 1038 行 `meta.y` 仅写入 `!is_transparent` 且 WGSL 从未读取，不透明但非闭合单面薄片进入 `Pass 2A` 会引发 Stencil 泄漏。 | 在 `pv-kernel` 中区分建模语义（`Solid` vs `Sheet/Surface`）与带公差水密性检查；CPU 侧仅在 Stencil Fill/Cap 阶段跳过非闭合薄片（保留其常规裁剪渲染），并清理冗余 `meta.y`。 |
| **P1** | `crates/pv-viewport-gpu/src/lib.rs:2204-2240, 2306-2310` | **多平面交棱 `pushed_depth` 导数尖峰**：`dpdx`/`dpdy` 在双剖切面交线处因 `s.lo` 跳变推爆深度；且硬编码 NDC 魔数（如 `0.002`）会在 10m 整机缩放到 1mm 焊缝时失真。 | 采用上述 **Plane Quad 光栅化** 后直接使用 wgpu 原生硬件 `DepthBiasState`（三角形平面级斜率，天然免疫 2×2 quad 跨棱尖峰），中长期可叠加 Reverse-Z（`Depth32Float` + `Greater`）。 |
| **P2** | `crates/pv-viewport/src/lib.rs:1014-1023` | `SavedSectionPreset` 漏存 `show_section_cap` 且超过 6 平面静默截断。 | 补齐 `#[serde(default = "default_true")] pub show_section_cap: bool` 保向后兼容；超 6 平面在类型层返回显式错误并在 UI 禁点提示。 |

---

### 4.4 元件弹窗 DWG 参数化图形嵌入（P1-架构与视觉）

- **[P1] 双源割裂与 L0–L5 分层落点约束**：全仓 30+ 个元件弹窗均使用 `pv_ui_kit::diagrams::draw_*` 手工 `egui::Painter` 示意图，与 `pv-export`（L3）的 `part_drawings.rs`/`details.rs` 及 `dwg.rs::inspect_external_dwg`（桌面端 0 调用）完全脱钩。
  - **严格遵守分层红线**：`pv-ui-kit`（L5）仅允许依赖 `pv-geom`（L0），**严禁依赖 L3 `pv-export`**！
  - **合规落地方案**：长期推荐将纯数据 `Entity2D` IR 下沉至 L0（`pv_geom::drafting` 或新建 `pv-drafting-ir`），`pv-ui-kit` 提供纯渲染 `Entity2DCanvas`；短期最小改动则放于 `apps/pv-desktop/src/widgets/entity2d_canvas.rs`。
  - **性能红线**：滑块拖动时仅消费内存 `Vec<Entity2D>` 并基于参数哈希缓存 + **80–120ms 防抖**，绝不可在渲染帧反复写出/回读 DWG。
- **[P1] 80 处硬编码浅色常量破坏暗底模式**：`diagrams/attachments.rs`（33）、`special_parts.rs`（28）、`main_parts.rs`（13）、`mod.rs:59-80`（6）仍写死 `DIM_DARK`/`STEEL_BLUE`/`WALL_FILL`/`CENTER_RED`。建议全部迁移至语义化 `DiagramPalette`（或按 `AGENTS.md` 第 12 条仅保留亮色工程蓝图并下线暗底开关）。
- **[P1] 图框尺寸死锁不可交互**：所有弹窗示意图写死 `allocate_exact_size(230..252, 168..215)`，应改为按右栏可用宽度自适应 + AABB 自动 `fit_to_rect`（留 8–10% 边距）并支持滚轮缩放与拖拽平移。

---

### 4.5 全仓弹窗布局（74 处）与右侧属性栏/AI 界面（P1-UI/UX）

全仓已统一收敛至 `dialog_helpers/mod.rs` 的 4 个外壳，无散落野弹窗；右侧属性栏与 AI 面板功能闭环完整。针对审核发现的布局与状态缺陷，修复时须特别规避 **egui 立即模式布局陷阱**：

| 区域 | 级别 | 位置与问题 | egui 安全修复方案 |
| :--- | :---: | :--- | :--- |
| **弹窗外壳** | **P1** | `dialog_helpers/mod.rs:672-685`：`cad_modal_dialog` 滚动高绑定 `screen_rect.height() - 108`；直接改为 `ui.available_height() - 40` 在自适应 `Window` 下会引发**逐帧缩水 40px 塌缩或首帧抖动**。 | 外层 `Window` 仍基于 `screen_rect` 限最大高（如 `0.85 * screen_h`），内部改用 `egui_extras::StripBuilder`（`Exact(header)` / `Remainder(ScrollArea)` / `Exact(footer)`）或 `TopBottomPanel::bottom` 钉死 Footer。 |
| **弹窗分栏与嵌套滚动** | **P1** | `main_parts_ext.rs:551,688,822` 等左右栏写死 `375~380px` + `230~252px` 窄屏裁切；`calc_tools.rs:170,438,877` 与 `tools/mod.rs:236,416,1131` 嵌套双层固定高 `ScrollArea`。 | 抽象弹性分栏函数（按比例 + 最小宽度钳位）；表格/多页签大窗迁移至 `cad_modal_window_canvas` + 内部表格自适应滚动。 |
| **右侧属性栏** | **P1** | `inspector_panel/mod.rs:141-225` 纵向堆叠 6 层，13 寸屏展开抽屉后正文被压至 <150px；`properties.rs:14,72` 左列写死 `102px` 不可拖。 | 展开工具抽屉时自动折叠释义条、AI 页签自动收起底部抽屉；可拖拽 Splitter 按**宽度比例（ratio）**持久化，并对 `ScrollArea` 预留滚动条槽位防“换行-滚动条”闪烁死循环。 |
| **AI 配置界面** | **P1** | `ai_modeling_panel.rs:89-145` 非敏感配置不持久化；`:270-575` 内联展开「设置」挤爆下方输入区；`:353,360,494,501,514` 输入框写死 `155px`。 | 非敏感配置落盘 `config/ai_prefs.json`（严禁混存 API Key）；「设置」改为独立弹出/互斥视图；输入框改为 `(ui.available_width() - 48.0).max(120.0)`。 |
| **AI 建模界面** | **P1** | `ai_modeling_panel.rs:608` 消息区硬编码 `(available_height - 144).clamp(120, 440)`（大屏留白、叠加状态条顶出发送按钮）；`:640-650, 773-777`「撤销本轮」未校验 `scene_revision` 栈顶一致性（存在误撤最新修改风险）。 | 面板内用 `TopBottomPanel::bottom` / `Layout::bottom_up` **先占位底部输入与状态条**，再将剩余空间完整交给消息区（零滞后跳变）；「撤销本轮」绑定 `scene_revision`，版本推进即自动失效旧卡片撤销。 |
| **细节优化** | **P2** | `cad_command_palette_window` 未走 `gh_window_clamp_size`；`tech_quote_bom.rs:134` 无固定 Footer；`ai_modeling_panel.rs:240-248` 弹出独立窗未自动切回属性页签；`:580-600` 快捷芯片折行且覆盖草稿；属性栏底部 5 页签偏挤。 | 统一钳位与 Footer；弹出独立窗自动切回 `InspectorTab::Properties`；快捷芯片改为单行 `ScrollArea::horizontal()` 且非空草稿时追加。 |

---

## 五、压力容器工程专项复核盲区清单（建议纳入后续专项审图）

对照 `TSG 21-2016` 与 `GB/T 150.1~150.4-2024`，建议团队在下一阶段逐项核查以下 7 项高风险主干逻辑：
1. **GB/T 150-2024 跨部分版本一致性**：核查 `150.2` 许用应力表、`150.3` 外压 B 曲线数据表与 `150.4` 制造要求是否全仓统一为 2024 版，杜绝 2011/2024 混用。
2. **厚度附加量与负偏差口径**：核查钢板负偏差 $C_1$、无缝钢管百分比负偏差（如 $-12.5\%$）、腐蚀裕量 $C_2$ 及封头成形减薄量在内/外压有效厚度 $\delta_e$ 中的扣除口径。
3. **复合板基层/复层双口径隔离**：强度仅计基层有效厚度，而净重、三层焊材（基层/过渡层/复层）报价、保温外径、对口错边量（GB/T 150.4-2024 6.5.1）及 PWHT（8.4.5）须严格区分基层与复层。
4. **焊接接头系数 $\phi$ 与 100% NDT 强互锁**：自动校验第 III 类容器、极度/高度危害介质、$R_m \ge 540\text{ MPa}$ 低合金钢、气压试验等强制 100% RT/UT 工况与 $\phi$ 取值的一致性。
5. **耐压试验静液柱与薄膜应力校核**：区分立式/卧式试验液柱静压，核查液压（$1.25 p[\sigma]/[\sigma]^t$）/气压（$1.10$）下各受压元件薄膜应力是否满足 $\le 0.9\phi R_{eL}$（高温设计容器极易超标）。
6. **开孔补强边界拦截与补强圈禁限用**：核查开孔率/径厚比上限、邻近开孔重叠折减，以及高强钢/厚壁/剧毒介质下强制拦截补强圈改用整体锻件。
7. **TSG 21 划类、材料温厚限值与计算书全链路溯源**：防许用应力厚度阶跃与 MDMT 越界外推，固化“工况—条款号—中间值—结论”导出链路。

---

## 六、审核确认的工程亮点

- **零 `unsafe` / 零 `panic` 铁律落地彻底**：17.17 万行代码全仓零豁免；桌面主 UI 严格保持亮色工业 CAD 风格。
- **自动化架构门禁完善**：`xtask/src/main.rs` 覆盖全部 17 个业务 crate 的 L0–L5 单向依赖与无头纯净校验（封堵 `dev-dependencies`/`target.*`/`package` 改名绕过），并联动校验命令面板接线。
- **服务端与存储防护扎实**：`apps/pv-server/src/http.rs` 具备防 Slowloris 双超时（10s/60s）、2 MiB 请求体上限、恒定时间 Bearer Token 校验与非回环无令牌拒启；`repository.rs:355` 具备严格 `validate_safe_id` 防路径穿越。
- **工程诚信机制清晰**：`tower_wind.rs` / `lifting_lug.rs` 缺标准原文返回 `None`；`quote14.rs` 缺失单价显式标 `TBD`。
- **渲染与原生 DWG 能力成熟**：`pv-viewport-gpu` 按 `scene.revision` 缓存缓冲并支持 4x MSAA 与实例 LOD；`dwg.rs` 纯 Rust 原生写出 AC1032 Unicode DWG 并内置回读自检。

---

## 七、校准后分阶段整改路线图与验收标准（DoD）

| 阶段 | 建议工期 | 核心任务 | 量化验收标准（DoD） |
| :--- | :---: | :--- | :--- |
| **Phase 1：P0 合规止血 + 地基拆分** | **3~5 人日** | 1. 修复 **P0-1**（衬塑管件表冻结/核准）、**P0-2**（PWHT 多态枚举 + 旧文件 `#[serde(default)]` 兼容）、**P0-3**（外压简易式强制 `None` + 导出层防静默吞掉 `None`/`TBD`）；<br>2. 先行拆分 `pv-viewport-gpu/src/lib.rs`（独立 `.wgsl` + `naga` 校验）与 `dxf/details.rs`（`DetailDrawContext`）。 | 1. 单元回归测试覆盖 Cr13 / N08904 / N10276 / 未知牌号及外压阻断；<br>2. 旧版 `.pvdoc`/`.ghpv` 加载零回归；<br>3. `cargo xtask layers` 与四联检全绿。 |
| **Phase 2A：安全加固 + 撤销一致性** | **2~3 人日** | 1. 修复 **P1-S1~S5**（ZIP 综合上限/XXE/Zip Slip、服务端 500 `trace_id` 脱敏、ACP 最小环境与 `auto_approve_all` 护栏、MCP Token + Host/Origin 校验、HTML XSS + CSP）；<br>2. 修复 AI「撤销本轮」`scene_revision` 校验；补齐 `material.rs` 镍基/钛合金密度分档。 | 1. 自动化安全测试：100 MiB ZIP 炸弹/稀疏 `xlsx` 拒收、含 `<script>` 项目名导出无脚本执行、无 Token 访问 MCP 返回 401；<br>2. 模型版本推进后旧 AI 卡片撤销按钮自动置灰。 |
| **Phase 2B：剖视重构 + 桌面 UI/AI 升级** | **5~7 人日** | 1. `Pass 2C` 改用真实 Plane Quad + 硬件 `DepthBiasState` + 2D AABB 图着色 + Bitmask Stencil；`ScenePart` 补拓扑闭合语义；<br>2. 弹窗改 `StripBuilder`/弹性分栏、AI 面板用 `TopBottomPanel::bottom` 占位 + 非敏感配置持久化 + 输入框弹性宽、属性栏比例 Splitter、清理 80 处图元硬编码配色。 | 1. 在 `1280×720@100%`、`1920×1080@125%/150%` 下缩窗拖拽 5 秒零闪烁/零裁切、独立窗无 `egui::Id` 冲突；<br>2. 筒体+内衬+管束多平面剖切无串色与深度穿帮。 |
| **Phase 3：2D 嵌入 RFC + CI/供应链** | **2~4 周** | 1. 单独 RFC 推进 `Entity2D` 嵌入式预览（遵循 L0 下沉或 `pv-desktop` 落点 + 哈希防抖缓存 + `inspect_external_dwg` 接线）；<br>2. Linux CI 接入 Mesa `lavapipe` 离屏剖视黄金图回归；`macos-latest` PR 仅跑编译/CPU 单测/`naga` WGSL→MSL 校验；<br>3. Git `rev` 依赖建私有镜像（仅 Release CI 按需 `cargo vendor` 归档，不入主分支）；逐步拆分 `properties.rs` / `main.rs`；评估切换 `ureq`/`reqwest` 替换 `curl`。 | 1. 核心元件弹窗支持「参数示意 / 真实 DWG 详图」60fps 无卡顿切换；<br>2. Linux `lavapipe` 与 macOS MSL CI 门禁稳定绿灯；<br>3. 主仓库体积不因 vendor 膨胀。 |

### 本地四联检验证命令
```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo check --workspace --all-targets \
  && cargo xtask layers \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo test --workspace
```
