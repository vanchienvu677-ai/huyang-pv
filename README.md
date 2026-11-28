# PVStudio v2.3.0 — 压力容器三维参数化与数字化交付平台

**出品与版权**：PVStudio 工业数字化团队（PVStudio Software Systems）  
**当前版本**：`v2.3.0`  
**许可方式**：专有商业许可（详见 [LICENSE-PROPRIETARY.txt](LICENSE-PROPRIETARY.txt)）

## 一、软件简介

PVStudio 是一款基于纯 Rust 与原生 `wgpu` 硬件图形管线构建的压力容器三维参数化设计、工艺排板、成本报价与数字化交付平台，面向化工与压力容器制造企业的售前技术澄清、快速方案建模、BOM/报价测算及车间制造协同。

## 二、核心功能模块

- **三维参数化建模与硬件渲染**：支持筒体、椭圆/球冠/碟形封头、锥壳、设备法兰、管板、裙座、鞍座、支腿、工艺接管/人孔、视镜、塔内件、螺旋抗风板、梯子平台与换热器管束（支持 20,000+ 根换热管 GPU Instancing 60fps 抽芯渲染、三向剖切、爆炸动画与车间完工看板）。
- **2D 工程施工图、独立部件图与制造排板**：支持自动图幅/比例匹配、主视图、9 列明细表、17 类参数化节点放大图、4 类独立部件图集（管板/支座裙座/法兰人孔/筒节封头）、管口方位图、环纵焊缝分带错缝排板与马鞍开孔展开实时矢量预览（14 标准工程图层独立显隐），支持导出 AutoCAD R12 (AC1009) DXF 与原生二进制 AutoCAD 2018 (AC1032) `.dwg`。
- **工程校核与特种防腐内衬**：内置 GB/T 150-2024 强度初算、TSG 21-2016 划类、开孔等面积补强、塔器风震初算及工业特种防腐内衬工艺门禁。
- **精细报价与全套数字化交付**：支持 14 列设备成本报价（缺失厂内单价严格标 TBD）、三视图标准化 BOM、规则驱动 CAPP 制造工艺过程卡，以及 10 合 1 工程交付包一键打包输出 DXF / 原生 DWG、独立部件图集、STEP AP214、ABAQUS `.inp`、PDMS `.mac`、离线 HTML 3D 看图包与 `.pvdoc`/`.ghpv` 双向工程文件。
- **双轨插件扩展**：支持 `plugins/` 目录下的 JSON 数据规则包（厂内单价模板）与跨语言子进程命令插件（Python/Rust/Go/Node），详见 [plugins/README.md](plugins/README.md)。

## 三、架构分层

项目采用严格的 L0–L5 纯 Rust 无 `unsafe` 分层架构：

- **L0–L3 核心与计算层**：`pv-geom`、`pv-standards`、`pv-model`、`pv-lining`、`pv-kernel`、`pv-calc`、`pv-viewport`、`pv-fab-quote`、`pv-export`、`pv-storage`
- **L4 统一命令引擎**：`pv-engine`（多文档、Undo/Redo、命令注册表）
- **L5 交互与服务端应用**：`apps/pv-desktop`（原生桌面端）、`apps/pv-cli`（命令行/MCP）、`apps/pv-server`（Linux 无头协同 API 服务）

## 四、快速构建与运行

需要支持 **Rust 2024 Edition** 的最新 `stable` 工具链（与 CI `dtolnay/rust-toolchain@stable` 对齐，详见 `Cargo.toml`）：

```bash
# 运行全仓单元测试
cargo test --workspace

# 启动原生桌面端（推荐 release 模式获得最佳 2D/3D 性能）
cargo run --release -p pv-desktop

# 启动无头协同 API 服务
cargo run --release -p pv-server
```

## 五、文档导航

- [文档总索引](docs/README.md) — 全仓架构、设计与规范入口
- [开发者快速上手指南](docs/DEVELOPER_GUIDE.md) — 工具链配置、Worktree 流程、四联检门禁与扩展路径
- [服务端 API 与 CLI / MCP 契约](docs/API_AND_MCP.md) — `pv-server` REST 接口、`pv-cli` 批处理与 35 项 MCP 工具清单（含桌面在线桥接）
- [总体架构蓝图](docs/ARCHITECTURE_BLUEPRINT.md) — L0–L5 依赖分层、双轨内核与演进路线
- [变更日志](CHANGELOG.md) — 版本演进与主要架构重构记录

## 六、常用快捷键（桌面端）

- **3D 视口**：左键旋转 ｜ 右键上下拖/滚轮缩放 ｜ 中键或 `Shift`+左键平移 ｜ 单击拾取 ｜ 双击编辑参数
- **快捷指令**：`S` 命令面板 ｜ `F` 适配全机 ｜ `X` 壳体半透明透视 ｜ `W` 切换车间看板 ｜ `Ctrl+Z/Y` 撤销/重做 ｜ `Ctrl+S/O` 项目存取

## 七、工程免责声明

本软件生成的强度计算书、报价测算与 2D 排板图供前期方案设计与成本估算参考；正式压力容器设计及制造须由具备相应特种设备设计资质的单位依据现行国家标准及法定审图程序复核签章。
