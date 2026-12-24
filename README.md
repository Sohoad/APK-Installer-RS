# APK 安装器 · Rust 复刻版

> [Paving-Base/APK-Installer](https://github.com/Paving-Base/APK-Installer) 的 Rust 重写版本（v0.3.0）。
> Windows 桌面应用 · Tauri v2 + React + 纯 Rust APK 解析与安装后端。

把 `.apk` / `.apks` / `.xapk` / `.apkm` 通过 ADB 安装到 Android 设备。界面沿用原版的 Fluent / WinUI 风格，核心全部重写为 Rust，并按需求取舍：

- **不含 Windows Subsystem for Android（WSA）相关功能**：不启动 WSA、不引导安装 WSA、不强制只连接 WSA。
- **APK 可直接用本应用打开**：注册为 `.apk / .apks / .xapk / .apkm` 的打开方式（"打开方式"列表可选「APK 安装器」）；NSIS 安装包自动注册，便携版在设置里一键关联；应用已运行时再次打开 APK 会复用现有窗口直接加载。
- **双击 APK 打开默认是简约小窗**：通过文件关联 / 命令行 / 再次双击 APK 打开时，窗口以 480×600 的简约安装小窗显示（应用图标、名称、版本、模块徽标、设备版本比对、安装按钮与实时进度），右上角有「展开完整窗口」按钮一键切到完整应用界面；完整窗口安装页也有「小窗」按钮切回。切换窗口模式时安装任务、进度与日志状态保持不变。正常启动应用（不带 APK 参数）仍是完整窗口。
- **安装界面简约**：只保留图标、应用名、包名、版本（versionName + versionCode）、大小与 minSdk；权限、特性、ABI、分包、Xposed 作用域等全部收进「详情」。
- **安装前与当前设备比对**：读取设备上该包的安装状态与版本，区分「未安装 / 可更新 / 版本相同 / 设备版本更高（将降级）」；显示已装版本名、versionCode 与差值；降级安装自动追加 `adb -d`。
- **识别 Xposed / LSPosed 模块**：解析 `xposedmodule`、`xposeddescription`、`xposedminversion`、`xposedscope`（含 `@array` 资源作用域）与 `assets/xposed_init`；兼容旧版仅 `xposed_init` 的模块；界面显示模块徽标与摘要，详情里列出作用域包名与初始化入口类。
- **安装显示实时进度**：采用 `pm install-create` → `pm install-write -S <size> … -` → `pm install-commit` 流式会话，把 APK 字节直接经 stdin 写给设备并逐块计量：进度条显示真实百分比与已传输/总大小（如 `40% · 5.8 MB / 12.2 MB`），提交阶段显示「完成中」，成功到 100%。设备不支持会话安装时自动回退到 `adb install` / `install-multiple`，并解析其 `[ xx%]` 行（没有百分比时显示不确定进度条）。支持中途取消（结束子进程并 `pm install-abandon`）。
- **自动探测已连接的设备**：每 1.8 秒刷新 ADB 设备列表；显示型号、厂商、Android 版本、API 与在线/离线/未授权状态；USB、无线（mDNS）、模拟器统一展示。
- **记住手动连接过的无线调试设备**：IP、端口、备注名、自动重连开关持久化；每条记录实时显示 在线 / 连接中 / 离线 / 连接失败（含原因）/ 已暂停 / 未授权；IP 可内联编辑，输入 IP 时有自动推测候选。
- **纯 Rust 解析 APK**：内置 AXML + `resources.arsc` 解析器（含 `@array` 复杂资源表项），不依赖 `aapt`。

---

## 📸 截图

由测试脚本通过 WebView2 DevTools 协议从应用窗口抓取（截图见 [docs/screenshots](docs/screenshots)）：

**双击 APK 打开的简约小窗（默认）——安装前与安装中**

![简约小窗](docs/screenshots/compact-window.png)

![小窗内的安装进度](docs/screenshots/compact-progress.png)

> 小窗截图使用假 adb（`Fake_Phone`）验证；480×600 逻辑像素，在 2× 缩放下截图为 960×1200。

**安装页（简约信息 + 设备版本比对 + Xposed 模块徽标）**

![Xposed 模块安装页](docs/screenshots/install-xposed.png)

**真实设备上加载 F-Droid**

![安装页](docs/screenshots/install-page.png)

**流式安装进度（用假 adb 验证的安装中状态）**

![安装进度](docs/screenshots/install-progress.png)

**设备页与文件关联设置**

![设备页](docs/screenshots/devices-page.png)

![文件关联设置](docs/screenshots/settings-assoc.png)

> 说明：`install-xposed.png` 与 `install-progress.png` 使用开发用假 adb（`Fake_Phone`），避免在真实手机上写入测试包；真实设备验证见下文。

---

## ✨ 功能

### 小窗（简约安装窗口）与完整窗口
- **何时进入小窗**：首次启动带 APK 文件参数（资源管理器双击 / 右键「打开方式」/ 文件关联 / 命令行 `apk-installer-rs.exe <apk>`），或应用已在运行时收到第二个实例转发的 APK 路径。后端立即把主窗口调整为 `480×600`（最小 `440×520`）并居中；前端 `get_launch_mode()` 判断首次启动参数，直接渲染小窗界面，避免完整界面闪一下；第二实例则先发 `compact-requested`，解析完成后再发 `apk-external-open` 切换到新包。
- **小窗内容**（只保留安装必需信息）：
  - 顶栏：应用图标 + 「APK 安装器 · 简约安装」+ 右侧 **「展开完整窗口」** 按钮；
  - 应用摘要：图标、应用名、Xposed/旧版模块或分包徽标、包名、`v版本名（versionCode） · 大小 · minSdk`；若为 Xposed 模块显示一行模块描述与作用域数量；
  - 三行对照：当前设备（型号 · 无线/USB · Android · API · 在线状态）、本安装包版本、设备已装版本与比较结果徽标；下方结论条显示安装/升级/同版本/降级/不兼容/无法读取等原因；
  - 主按钮：安装 / 更新 / 重新安装 / 降级安装 / 等待设备 / 设备版本不兼容；安装中变为「取消安装」，成功后出现「启动应用」；
  - 安装中显示实时进度条、百分比与已传输/总大小，取消/失败/成功状态与完整窗口一致；成功显示「已安装到 …」提示；
  - 底部提示「双击 APK 打开时使用简约小窗」+「查看权限、模块详情与日志」链接（同样触发展开）。
- **展开 / 收起**：小窗点「展开完整窗口」（顶栏或底部链接）→ 调后端 `set_window_mode(false)`：窗口恢复为 `1120×740`（最小 `920×620`）、居中并置前，显示完整界面（侧边栏、详情、权限、日志、设备管理、设置等）；完整窗口安装页右上角「小窗」按钮 → `set_window_mode(true)` 切回小窗。两种模式共用同一个 `InstallPage` 组件实例，仅布局分支不同，所以**切换不会丢失正在进行的安装、进度、日志或已解析的安装包**。
- 小窗内容恰好占满 480×600（实测初始/安装中/成功三种状态 `scrollHeight == clientHeight == 600`）；若用户把窗口缩小到最小尺寸，小窗内容区可纵向滚动。
- 正常启动（开始菜单 / 桌面快捷方式 / 无 APK 参数）默认仍是完整窗口。

### 安装
- 入口：选择文件、拖拽到窗口、命令行 / 文件关联 `apk-installer-rs.exe <file>`、URL 下载后解析。
- 支持 `.apk` 单包与 `.apks` / `.xapk` / `.apkm` 分包容器（根目录 `*.apk` 解压到临时目录，按包名分组、挑出 base、挂载同 versionCode 的 split）。
- **简约信息卡**：应用图标、名称、包名（一键复制）、`v版本名（versionCode N） · 大小 · minSdk`；若是 Xposed/LSPosed 模块显示紫色徽标、简述、作用域应用数量；若是分包显示分包数量。提供「更换」与「详情」。
- **详情弹窗**：全部字段（包名、版本、minSdk/targetSdk/compileSdk、启动组件、ABI、大小、路径）、Xposed 模块检测详情（类型、声明方式、描述、最低框架版本、`assets/xposed_init` 入口类、作用域包名）、分包列表、全部权限（中文名 + 原始权限名）、特性、解析提示。
- **安装前版本比对**（针对当前选中设备）：
  | 设备上的情况 | 比较结果 | 默认动作 |
  |---|---|---|
  | `dumpsys package` 报找不到包 | 未安装 | 「安装」全新安装 |
  | 已装 versionCode **低于** 安装包 | 可更新（显示差值） | 「更新」`-r -t` 覆盖升级并保留数据 |
  | 已装 versionCode **等于** 安装包 | 版本相同 | 「重新安装」覆盖安装并保留数据 |
  | 已装 versionCode **高于** 安装包 | 设备版本更高，将降级 | 「降级安装」追加 `-d`（允许降级，保留数据；个别系统/签名限制可能失败） |
  | 读取失败/设备离线 | 未知 / 等待设备 | 提示具体原因；读取失败时仍可尝试安装，以设备返回为准 |
  - 同时显示设备型号、Android 版本、API、安装包版本与设备已装版本（版本名 + versionCode）。
  - 读取结果与选中设备/安装包/刷新 tick 绑定，不会每次设备轮询都重复 dumpsys。
  - 设备 API 低于 `minSdk` 时禁用安装并提示；成功后刷新比对结果。
- **流式会话安装（默认路径）**：
  1. `pm install-create -r -t [-d] -S <总字节>` → 解析 `Success: created install session [id]`。
  2. 对 base 与每个 split：`pm install-write -S <字节数> <session> <base.apk|split_i.apk> -`，APK 文件分块（64 KiB）写入 adb 子进程 stdin；每写完一块累计字节并发出 `install-state { status:"installing", percent, stage:"upload", message:"正在传输安装数据… x / total" }`，进度 0–85%。
  3. `pm install-commit <session>`：先发 `percent=90, stage:"commit"`（界面显示「完成中」）；成功后 `percent=100, status:"success"`。
  4. 取消：写入循环与等待循环都监听 `CancellationToken`；取消后结束 adb 子进程并尽力 `pm install-abandon <session>`，状态「已取消安装」。
  5. 每一步的 stdout/stderr 仍逐行进入日志区（`install-log`）。
- **回退路径**：`pm install-create` 不受支持或握手失败时自动改为 `adb install -r [-d] -t <apk>` 或 `adb install-multiple …`，读取其输出流并解析 `[ xx%]` 行；没有百分比行时为不确定进度条，成功时 100%。
- **装后动作**：成功后按设置延迟 1 秒 `am start -n pkg/activity` 启动应用；若开启「启动后关闭安装器」再等 5 秒自动退出（可在设置关闭）。
- **在线安装**：输入 `http(s)` 链接 → 流式下载（进度 / 速度 / 百分比）→ 解析 → 同一安装流程。

### 文件关联与"用这个应用打开"
- **设置 → 文件关联（APK 打开方式）** 卡片：
  - 显示状态：尚未关联 / 已注册为可选打开方式 / 已关联且系统默认用本应用打开。
  - 列出已注册扩展名 `.apk` `.apks` `.xapk` `.apkm` 与当前注册命令；显示 Windows 对 `.apk` 的实际默认处理程序。
  - 「关联到本应用」/「重新注册文件关联」/「解除关联」。
- 写入内容（全部在 `HKEY_CURRENT_USER`，无需管理员权限）：
  - `Software\Classes\APKInstallerRS`：ProgID、默认图标、`shell\open\command = "<exe>" "%1"`；
  - `Software\Classes\APKInstallerRS\Capabilities` + `Software\RegisteredApplications`：默认应用能力登记；
  - `Software\Classes\Applications\apk-installer-rs.exe`：FriendlyAppName、图标、打开命令、`SupportedTypes` —— 资源管理器右键「打开方式」列表可见「APK 安装器」；
  - 四个扩展名的 `OpenWithProgids`（以及扩展名键默认值 `APKInstallerRS`）；
  - 调用 `SHChangeNotify(SHCNE_ASSOCCHANGED)` 通知外壳刷新；状态用 `AssocQueryStringW(ASSOCSTR_EXECUTABLE)` 读取 Windows 的真实有效默认程序。
- **NSIS 安装包自动注册**：`src-tauri/nsis/hooks.nsh` 的 `NSIS_HOOK_POSTINSTALL` 在安装结束时写入同样的关联（指向 `$INSTDIR\apk-installer-rs.exe`）；`NSIS_HOOK_POSTUNINSTALL` 只清理本应用写入的键/值（仅当扩展名默认值仍是我们的 ProgID 才清除）。
- **已有默认程序的处理**：Windows 10/11 的 `UserChoice` 受哈希保护，其他应用（例如本机的 Androws 模拟器就把 `.apk/.apks/.xapk` 默认设为 `Androws.apk`）可能已占用默认值或被其持续重置。本应用不篡改受保护区域；UI 会明确显示「已注册为可选打开方式」及当前实际默认程序，并提示在右键 → 打开方式 → 选择「APK 安装器」→ 始终使用（或系统设置 → 默认应用）。
- **单实例**：`tauri-plugin-single-instance`。应用已在运行时再通过文件关联/命令行打开 APK，新进程立即退出并把路径转交给现有窗口：恢复/置前窗口 → 后台解析 → 前端跳到安装页显示新安装包（若正在安装则提示不能更换）。
- 解除关联会移除我们的 ProgID、Applications、Capabilities、RegisteredApplications 值与 OpenWithProgids 值。

### 设备与无线调试
- **ADB 管理**：探测顺序：设置保存路径 → `%ADB%` → `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe` → 应用数据目录（本应用下载的 platform-tools）→ `PATH` → 旧版 SDK 路径。找不到时可一键从 Google 官方地址下载 platform-tools 并解压，或手动选择 `adb.exe`；可重启 ADB 服务。
- **已连接设备**：`adb devices -l` 实时列表；在线设备读取型号、厂商、Android 版本、API；「当前设备」可切换并持久化；同一手机的 mDNS serial 与 `ip:port` 双 transport 在界面归并为一条。
- **已保存的无线设备**：状态实时同步；在线显示型号/Android 版本/上次连接时间；失败显示原因；支持内联编辑 IP、端口、备注名、自动重连（同样的 IP 推测与端口自动补全）；连接 / 断开 / 恢复自动重连 / 删除；删除或断开时清理该手机的全部 transport（`ip:port` 与 mDNS serial）。
- **自动重连**：全局开关 + 每条记录开关；离线记录后台指数退避 6s → 12s → 24s → 45s；手动断开置暂停，点击「恢复自动重连」或重新打开自动重连开关恢复。
- **mDNS 发现与配对**：`adb mdns services` 列表可一键「连接并保存」/「用于配对」；`adb pair` 配对成功后刷新 mDNS 尝试自动连接，否则引导填写连接端口；mDNS 无线设备可「记住设备」。
- **IP 推测**：历史记录 → mDNS 发现 → 已连接设备 → 本机 ARP 邻居 → 本机网段推测（网关 `.1` / 本机 IP）；选中候选自动填端口；输入与历史/mDNS 匹配的 IP 也自动补全端口；支持 ↑/↓/Enter/Esc、粘贴 `ip:port` 自动拆分；手动端口不被覆盖。

### 设置
- 主题：跟随系统 / 浅色 / 深色。
- 安装行为：完成后自动启动应用、自动启动后关闭安装器。
- 设备：自动重连总开关、重启 ADB、跳转设备页。
- 文件关联：状态、关联、解除关联（见上）。
- ADB 工具：路径、自动探测、选择 `adb.exe`、下载 platform-tools（进度）、重启 ADB。
- 关于：版本、配置/日志路径、打开目录、原项目 GitHub、退出。

### 与原版的差异 / 尚未包含
| 原版能力 | 本版状态 |
|---|---|
| WSA 管理、仅 WSA 模式、WSA 启动教程 | ❌ 按需求移除 |
| 文件关联 / 用本应用打开 APK | ✅ 已实现（.apk/.apks/.xapk/.apkm 打开方式、安装包自动注册、设置内一键注册/解除、单实例转发） |
| `apkinstaller:` 协议、Windows 共享目标、协议回传结果 | ⚠️ 未实现（文件打开入口已就绪） |
| 拖拽 / URL 下载 / 命令行打开 | ✅ 已有 |
| 应用与进程管理工具页、在线检查更新、远端公告、多语言 | ⚠️ 后续版本；当前仅简体中文界面 |
| 签名校验 / 签名信息 | ❌ 不做 |
| 手动挑选分包 UI | ⚠️ 自动解析合并，无手动挑选 |

---

## 🚀 快速开始

### 使用发行包（v0.3.0）
1. 在 [Releases](https://github.com/Sohoad/APK-Installer-RS/releases/latest) 下载：
   - **便携版** `APK-Installer-RS-v0.3.0-win-x64.zip` — 解压运行 `APK-Installer-RS.exe`；首次使用在「设置 → 文件关联」点「关联到本应用」。
   - **NSIS 安装包** `APK.Installer.RS_0.3.0_x64-setup.exe` — 安装时自动注册文件关联；卸载时自动清理。
   - 校验值见 `SHA256SUMS.txt`（GitHub 会把上传文件名中的空格换成点）。
2. 需要 **WebView2 Runtime**（Windows 11 自带；Windows 10 一般已随 Edge 安装）。
3. 需要 **Android platform-tools（adb）**：应用自动探测；找不到时在「设置 → ADB 工具」下载或手动选择 `adb.exe`。
4. 手机开启 USB 调试或无线调试即可使用。若 Windows 已有其他 APK 默认程序：右键 APK → 打开方式 → 选择「APK 安装器」→ 始终使用。

> 数据位置：
> - 配置：`%APPDATA%\ApkInstallerRs\config.json`
> - 日志：`%LOCALAPPDATA%\ApkInstallerRs\logs\app.log`
> - 下载的 platform-tools：`%LOCALAPPDATA%\ApkInstallerRs\platform-tools\`
> - 文件关联：`HKCU\Software\Classes\APKInstallerRS` 等（仅当前用户）

### 从源码构建
环境：Windows 10 1809+ x64、Rust（MSVC 工具链 stable ≥ 1.77）、Node.js ≥ 20、Visual Studio Build Tools（C++ 生成工具）、Android SDK platform-tools（运行期）。

```powershell
npm install
npm run build

# 若默认工具链不是 MSVC，先设置（否则可能找不到链接器或报 E0514）：
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
$env:RUSTC = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe"

cargo build --release --features custom-protocol
# 产物：target\release\apk-installer-rs.exe

# 安装包（含文件关联 hooks，需 NSIS，由 Tauri CLI 自动准备）：
npx tauri build --bundles nsis
# 产物：target\release\bundle\nsis\APK Installer RS_0.3.0_x64-setup.exe
```

开发模式：`npm run dev`（终端 A，Vite :1420）+ `npm run tauri dev`（终端 B）。若 1420 端口被系统保留（`EACCES`），同步修改 `vite.config.ts` 的 `server.port` 与 `src-tauri/tauri.conf.json` 的 `build.devUrl`。

---

## 🧱 架构

```
apk-installer-rs/
├─ crates/apk-core/               # 纯 Rust APK 解析（不依赖 Tauri）
│  ├─ src/axml.rs                 # 二进制 AndroidManifest 解析
│  ├─ src/arsc.rs                 # resources.arsc：字符串/引用/路径 + 复杂 bag（@array）
│  ├─ src/apk.rs                  # ApkInfo、Xposed 模块检测、图标、分包容器合并
│  └─ examples/probe.rs           # 命令行调试（含 xposed 行输出）
├─ src-tauri/
│  ├─ tauri.conf.json             # 窗口、bundle、NSIS installerHooks
│  ├─ nsis/hooks.nsh              # 安装/卸载时注册、清理用户级文件关联
│  ├─ capabilities/default.json
│  └─ src/
│     ├─ main.rs                  # 入口、单实例转发、文件/命令行打开、小窗↔完整窗口尺寸切换、命令注册
│     ├─ config.rs                # AppConfig / SavedDevice（%APPDATA%）
│     ├─ adb.rs                   # adb 封装：devices/mdns/connect/pair/install/installed_package(Result)
│     ├─ suggest.rs               # IP 候选与推测 + 单测、ARP/网卡采集
│     ├─ state.rs                 # AppState、快照、记录↔设备匹配（含 mDNS 映射）
│     ├─ monitor.rs               # 设备轮询、详情缓存、mDNS/ARP、自动重连退避、快照推送
│     ├─ commands.rs              # Tauri 命令；安装编排：会话流式 + 回退 + 进度事件
│     ├─ win_assoc.rs             # 用户级文件关联注册/解除/状态（winreg + AssocQueryStringW）
│     └─ logger.rs
├─ src/                           # React + TypeScript
│  ├─ App.tsx                     # 外壳、事件订阅、主题、拖拽、Toast、apk-inspected 跳安装页
│  ├─ pages/InstallPage.tsx       # 完整窗口安装页 + 简约小窗视图（共用安装状态）、版本比对、Xposed、进度
│  ├─ pages/DevicesPage.tsx       # 设备、无线记录、mDNS
│  ├─ pages/SettingsPage.tsx      # 外观、行为、设备、文件关联、ADB、关于
│  ├─ components/…                # Icon、Switch、Modal、SuggestInput、EndpointFields、AddDeviceModal、RecordCard
│  └─ styles.css                  # Fluent 风格设计系统（浅/深色）
├─ scripts/dev/fake_adb.rs        # 开发用假 adb（会话/回退/已装版本/参数追踪/慢速写入）
├─ scripts/cdp.mjs / shot.mjs     # 开发用 WebView CDP 检查与截图脚本
└─ docs/screenshots/
```

### 安装数据流（v0.2）
```
前端点击安装
  └─ install_apk(serial)
       1. 校验在线设备 / 当前 APK / 可选降级（查询设备已装 versionCode > APK → allow_downgrade）
       2. 发 install-state {installing, percent:0, stage:"create"}
       3. install_via_session:
            adb shell pm install-create -r -t [-d] -S total
            ├─ 失败/不支持 → SessionAttempt::Unsupported → install_via_stream（adb install [-d]）
            └─ 成功 → 取 session id
                对 base+各 split：
                  adb -s S shell pm install-write -S size session name -   （stdin 管道写 APK）
                  写块 → percent = written/total * 85, stage="upload"（节流到整数变化）
                  取消/写错 → kill 子进程 + pm install-abandon
                  exit 0 + 输出 Success → 下一个文件
                adb shell pm install-commit session （percent=90, stage="commit"）
                输出 Success → 成功；否则 Failure → 错误消息
       4. 发 install-state {success, percent:100, stage:"done"}；失败/取消则清空百分比
       5. 成功且 auto_open_app：1s 后 am start；ok 且 close_after_launch：5s 后退出
```
事件：`install-log {line}` 逐行；`install-state {status, message, serial, percent, stage}`；`install-progress` 仅用于下载。前端进度条在有 `percent` 时显示确定宽度（成功 100%、失败红色满条、取消停止），无 `percent` 时显示不确定动画。

### Xposed / LSPosed 模块检测规则
- 读取 `<application>` 下所有 `<meta-data>`（`android:value` 或 `android:resource`，支持引用到资源表解析）：
  - `xposedmodule` 为 `true`/`1`/`yes`（或解析后的布尔/字符串资源）→ 声明式模块（Xposed / LSPosed / LSPatch 兼容）；
  - `xposeddescription` → 描述；`xposedminversion` → 最低框架版本；
  - `xposedscope`（`android:resource="@array/…"`）→ 解析复杂 bag 资源项得到作用域包名列表；也兼容以 `android:value` 直接写逗号/空格分隔字符串。
- `assets/xposed_init` 存在 → 标记 `hasInitAsset` 并读取其中的初始化类名（去注释/空行）；即使没有 `xposedmodule` 也识别为「旧版 Xposed 模块」（`kind = legacy`）。
- 有任一信号即返回 `xposed` 对象；普通应用返回 `null`。

### Tauri 命令（v0.2 新增以 ★ 标注）
`get_snapshot`、`get_config`、`get_current_apk`、`refresh_devices`、`update_preferences`、`set_last_device`、`set_adb_path`、`download_platform_tools`、`app_meta`、`suggest_ip`、`pick_apk_file`、`pick_adb_file`、`inspect_apk`、`download_apk`、`get_installed_package`（读取失败返回错误）、`install_apk`（流式进度/取消/降级）、`cancel_install`、`launch_app`、`pair_device`、`update_record`、`set_record_auto`、`delete_record`、`record_connect`、`record_disconnect`、`connect_manual`、`remember_device`、`open_logs_folder`、`open_config_folder`、`open_url`、`reveal_apk_folder`、`quit_app`、★`get_file_association`、★`register_file_association`、★`unregister_file_association`、★`get_launch_mode`、★`set_window_mode`。

窗口相关事件：`compact-requested`（第二实例 / 打开请求，前端立即切小窗）、`apk-external-open { ApkInfo }`（CLI/文件关联/第二实例解析完成，前端载入新包并切小窗）；应用内选择/拖拽/URL 下载只发 `apk-inspected`，不会强制把小窗打开（正常完整窗口内选择文件保持完整窗口）。

---

## 🧪 测试与验证（v0.3.0）

- **小窗 / 完整窗口（v0.3，debug 构建，WebView2 CDP 实测）**：
  - 带 F-Droid.apk 参数首次启动：`innerWidth×innerHeight = 480×600`，`.compact-shell` 存在，侧边栏 `display:none`，顶栏「展开完整窗口」，应用名 F-Droid，三行对照（Fake_Phone · 未安装），主按钮「安装」。
  - 点「展开完整窗口」→ `1120×740`，小窗消失、侧边栏 `display:flex`、完整安装页显示 F-Droid；点完整页「小窗」→ 回到 `480×600`、`.compact-shell` 重新显示，应用仍为 F-Droid（无重新解析）。
  - 不带参数正常启动 → `1120×740` 完整窗口、非 compact。
  - 完整窗口运行中，从命令行启动第二实例并传入 F-Droid.apk → 第二进程退出，现有窗口自动变为 `480×600` 小窗并显示 F-Droid；再以第二实例传入 NormalDemo.apk → 仍为 `480×600` 小窗，内容切到「普通演示应用 v2.1.0 (7)」。
  - 小窗内安装 F-Droid（假 adb 慢速写入 12ms/块）：实测 `scrollHeight = clientHeight = 600`（无溢出）；进度 `40% · 正在传输安装数据… 5.8 MB / 12.2 MB` → `68% · 9.8 MB / 12.2 MB` → `100% · 成功`；按钮「取消安装」→ 成功后「安装」「启动应用」；成功状态同样无滚动溢出。截图 `compact-window.png`、`compact-progress.png`。
  - 安装中切换窗口：小窗 12% → 点「展开完整窗口」→ 完整窗口 23%（正在传输 3.3 MB / 12.2 MB，标题「正在安装 F-Droid」，取消安装可用）→ 点「小窗」→ 小窗 34%（4.9 MB / 12.2 MB，取消安装）→ 点取消 → 小窗显示「已取消 / 已取消安装」、按钮恢复「安装」，日志 `abandon install session 1001: ok=true Success`。证明窗口切换不丢安装状态。
- **单元测试**：`cargo test -p apk-installer-rs suggest::tests` → 8/8 通过。
- **APK 解析回归**：F-Droid 2.0.3（12,774,751 bytes）解析：F-Droid / org.fdroid.fdroid / 2.0.3 (2000053) / minSdk 24 / targetSdk 37 / 4 个 ABI / 31 项权限 / 图标 8.3 KB data URL / `xposed: none` —— 与 `aapt dump badging` 一致。
- **Xposed 检测（aapt 构造的三份测试 APK）**：
  - `XposedDemo.apk`（`xposedmodule=true`、description、`xposedminversion=93`、`@array/xposed_scope` 三项、`assets/xposed_init` 两个类）→ `kind=xposed`，scope 完整解析为 `com.android.systemui, com.android.settings, com.example.targetapp`，init entries 两项；界面徽标「Xposed 模块」，详情显示作用域与入口类。
  - `LegacyXposed.apk`（仅 `assets/xposed_init`）→ `kind=legacy`，入口类 `com.example.legacyhook.Init`；界面徽标「旧版 Xposed 模块」。
  - `NormalDemo.apk` 与 F-Droid → `xposed: none`，详情显示「未检测到 Xposed / LSPosed 模块声明」。
- **安装前版本比对（假 adb 返回不同已装版本，配合真实 APK F-Droid 2.0.3 / 2000053）**：
  - 已装 2.0.1 (2000050) → 行「安装包高 3 个 versionCode / 可更新」，提示「发现新版本，可更新」，按钮「更新」。
  - 已装 2.0.3 (2000053) → 「版本相同」，提示「版本相同，可重新安装」，按钮「重新安装」。
  - 已装 2.1.0 (2000100) → 「安装包低 47 个 versionCode / 设备版本更高」，提示「设备上的版本更高，将降级安装」，按钮「降级安装」。
  - 真实设备 M098FE（Android 17 / API 37）上对 F-Droid 显示「设备上未安装此应用 → 安装」；对 `com.example.xposeddemo` 同样显示未安装（仅查询，未安装任何测试包）。
- **流式安装进度（假 adb 模拟慢速接收，F-Droid 12.2 MB）**：采样到进度条 `3% → 20% → 37% → 54% → 70% → 85% → 100% · 成功`，传输消息 `正在传输安装数据… 5.8 MB / 12.2 MB`（截图 40% 时 5.8 MB / 12.2 MB）；日志 `Success: created install session [1001]` → `Success: streamed 12774751 bytes` → `Success`；完成后 1 秒自动 `am start org.fdroid.MainActivity`（ok=true），5 秒后自动退出（日志 `auto closing installer after launch`，进程已退出）。
- **降级参数**：假 adb 叠加已装 2.1.0 (2000100) 时安装 F-Droid，argv 追踪确认 `pm install-create -r -t -d -S 12774751`、`pm install-write -S 12774751 1001 base.apk -`、`pm install-commit 1001`，安装成功。
- **取消安装**：慢速写入中在 6% 时点取消 → UI「已取消安装」，日志 `abandon install session 1001: ok=true Success`，按钮恢复可点。
- **回退路径**：假 adb 令 `pm install-create` 返回 `Error: Unknown option: -S` → 日志显示 fallback → `Performing Streamed Install / [ 42%] / [100%] / Success` → 安装完成、可启动应用。
- **真实设备上的会话命令**：仅在真机执行 `adb shell pm install-create -r -t -S 1` → `Success: created install session [1098818436]`，随即 `pm install-abandon 1098818436` → `Success`；未在真实手机上写入或安装任何 APK（完整写入/提交由假 adb 验证，逻辑相同）。
- **文件关联**：
  - 在应用设置页点击「关联到本应用」→ 状态显示「已注册为可选打开方式」，四个扩展名亮起；注册表 `HKCU\Software\Classes\APKInstallerRS\shell\open\command` 指向本应用 exe；`Applications\apk-installer-rs.exe\SupportedTypes` 四项齐全。
  - 本机 Androws 模拟器持续占用 `.apk/.apks/.xapk` 的 HKCU 默认值为 `Androws.apk`（`.apkm` 为我们），`AssocQueryStringW` 对 `.apk` 返回空 → UI 如实显示「当前默认 未指定」，并给出右键「打开方式」指引，不篡改 UserChoice。
  - NSIS 安装包静默安装到隔离目录 `D:\DSH\Temp\_nsis_test_install` → 安装钩子写入的注册表命令指向 `…\_nsis_test_install\apk-installer-rs.exe "%1"`，`FriendlyAppName=APK Installer RS`；卸载后 ProgID / Applications / RegisteredApplications / OpenWithProgids 值全部清除，目录删除。
- **单实例打开 APK**：v0.2 release 运行中启动第二个进程并传入 XposedDemo.apk → 第二进程退出，仅保留原窗口，界面从设置页自动切回安装页并显示 Xposed 演示模块。
- **真实无线设备**：v0.2 release 启动后自动探测到 M098FE（无线 · Android 17 · API 37），记录「主力手机」在线；测试后段手机端无线调试离线（`adb mdns services` 已无广播，`adb connect` 超时），应用按退避自动重试并在记录中显示「连接超时…」的失败原因——真实反映了设备离线状态，应用本身未崩溃。

### 开发用假 adb
`scripts/dev/fake_adb.rs`（编译到 `scripts/dev/adb.exe`，仅开发测试，不随发行包发布）：
- 模拟 `version / devices / mdns / getprop / dumpsys package / pm install-create|write|commit|abandon / am start / adb install`。
- 环境变量：`FAKE_ADB_INSTALLED_VC`、`FAKE_ADB_INSTALLED_VN`（模拟已装版本）、`FAKE_ADB_NO_SESSION=1`（回退路径）、`FAKE_ADB_WRITE_DELAY_MS`（慢速上传，观察进度/取消）、`FAKE_ADB_ARGV_LOG`（记录 argv，验证 `-d`）。
```powershell
rustc scripts\dev\fake_adb.rs -o scripts\dev\adb.exe
# 临时将 %APPDATA%\ApkInstallerRs\config.json 的 adbPath 指向该 adb.exe，测试后恢复
```

---

## ⚠️ 已知限制与后续路线
- 仅构建/验证 Windows x64；需 WebView2 Runtime。
- 依赖外部 `adb.exe`；多版本 adb 共存时可能互相重启 server。
- **安装进度**：百分比为 APK 字节经 stdin 写入设备的实测进度（0–85%），`pm install-commit` 阶段固定显示 90% 直到完成（系统内部优化/校验没有可用的进度 API）；回退 `adb install` 时只有在 adb 输出 `[ xx%]` 时才有百分比，否则为不确定进度条。
- 流式会话在真实手机上仅验证了 `install-create` 与 `install-abandon` 命令格式；完整 `install-write/commit` 的真机安装未在发布前执行（避免改动用户设备），由假 adb 做端到端验证；旧版 Android / 特殊 ROM 若不支持会话会自动回退 `adb install`。
- 取消安装为结束 adb 子进程并尽力 `pm install-abandon`；若取消发生在 commit 阶段，系统可能已开始提交，最终以设备安装结果为准。
- **Xposed 检测**基于标准 `xposedmodule` / `xposedscope` / `assets/xposed_init` 元数据；不支持解析被刻意混淆/运行时动态注册的模块；不检测 Magisk/Zygisk/KernelSU 模块（它们是 zip 包而非 APK）。
- **文件关联**：只写 `HKCU`；Windows 10/11 `UserChoice` 受系统保护，其他应用（如 Androws）可能占用或持续重置默认值——此时本应用注册为「打开方式」可选应用，首次默认需用户在右键「打开方式」或系统默认应用中确认一次。`.apk` 以外的扩展名（.apks/.xapk/.apkm）用户直接双击通常由压缩软件打开，右键「打开方式」可强制用本应用。
- 降级安装需要设备允许（`adb -d`）；部分系统应用/签名不一致/版本回滚保护仍会失败并显示原因。
- `close_after_launch` 默认开：安装并成功启动后 5 秒退出；可在设置关闭。
- 后续：`apkinstaller:` 协议 / Windows 共享目标 / 结果回传、应用与进程管理页、多语言、检查更新、签名信息展示、内置 ADB 协议。

## 📄 许可与致谢
- **GPL-3.0-or-later**（与原项目 GPL-3.0 兼容），见 `LICENSE`。
- 设计与功能蓝本：**Paving Base / APK-Installer** 及贡献者；Rust 实现、AXML/ARSC 解析器、Tauri 前后端为本仓库新写。
- 感谢 Android platform-tools（adb）、Tauri、React、Rust 社区；Xposed 模块元数据约定来自 Xposed / LSPosed 开源生态。
