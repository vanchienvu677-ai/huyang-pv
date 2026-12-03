; PVStudio Windows 安装包脚本（Inno Setup 6 骨架，票4 泳道 T4-D）
;
; 版本号由调用方（CI 或本机 ISCC 命令行）经 /D 传入，脚本内零硬编码版本：
;   iscc packaging\windows\PVStudio.iss ^
;     /DAppVersion=2.5.0 ^
;     /DBinDir=..\..\target\release
; 产物输出 packaging\windows\installers\PVStudio-v<版本>-setup.exe。
;
; 产物要求：BinDir 下须已有 pv-desktop.exe（cargo build --release -p pv-desktop）。
;
; 签名占位：接入正式代码签名证书时，先在 ISCC 配置（issc.ini）注册
;   SignTool=signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /a $p
; 再将下方 SignTool= 与 SignedUninstaller 打开；当前默认仅构建未签名安装包。

#ifndef AppVersion
  #error "请用 /DAppVersion=x.y.z 传入版本号（实读 Cargo.toml，勿在此硬编码）"
#endif
#ifndef BinDir
  #define BinDir "..\..\target\release"
#endif

#define AppName "PVStudio"
#define AppExe "pv-desktop.exe"

[Setup]
AppId={{7A1F5C2E-93B4-4E1D-8A55-0F2C3D4B5A6E}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} v{#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
UninstallDisplayIcon={app}\{#AppExe}
OutputDir=installers
OutputBaseFilename=PVStudio-v{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
; 签名占位（接入正式证书后启用）：
; SignTool=signtool
; SignedUninstaller=yes
PrivilegesRequired=admin
WizardStyle=modern

[Languages]
; 使用 Inno Setup 6 官方安装包内建 Default.isl，确保 CI / 本地环境无需额外语言包即可编译
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#BinDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
; 资源与示例工程目录（存在时随包安装；打包前由发版流程准备）
Source: "{#BinDir}\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion recursesubdirs skipifsourcedoesntexist

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务："; Flags: unchecked

[Run]
Filename: "{app}\{#AppExe}"; Description: "启动 {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; 卸载时保留用户数据目录（config/output/projects 由 AppPaths 落在 %APPDATA%），
; 不随卸载删除
Type: files; Name: "{app}\logs\*"
