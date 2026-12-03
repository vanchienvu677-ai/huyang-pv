# packaging/windows — Windows 安装包（票4 泳道 T4-D）

## 组成

- `PVStudio.iss`：Inno Setup 6 安装包脚本骨架。**版本号零硬编码**，由 ISCC
  命令行 `/DAppVersion=x.y.z` 传入（发版时实读根 `Cargo.toml`
  `[workspace.package]`）；`/DBinDir` 指向 release 产物目录。

## 本机构建（仅示例，不自动执行）

```bat
cargo build --locked --release -p pv-desktop
iscc packaging\windows\PVStudio.iss /DAppVersion=2.5.0 /DBinDir=..\..\target\release
```

产物：`packaging\windows\installers\PVStudio-v<版本>-setup.exe`。

## 签名占位

当前脚本仅构建未签名安装包。接入正式代码签名证书时：

1. 在 ISCC 配置中注册 `SignTool=signtool sign /fd SHA256 /tr <时间戳> /td SHA256 /a $p`；
2. 打开 `PVStudio.iss` 中 `[Setup]` 段的 `SignTool=` 与 `SignedUninstaller=yes` 注释。

CI 中由 `.github/workflows/release.yml` 的 windows job 以相同参数调用（签名
凭据经 secrets 注入，未配置时保持未签名产物）。
