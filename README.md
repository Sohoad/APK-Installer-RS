# APK 安装器 · Rust 复刻版

> [Paving-Base/APK-Installer](https://github.com/Paving-Base/APK-Installer) 的 Rust 重写版本（v0.1.0 第一版）。
> Windows 桌面应用 · Tauri v2 + React + 纯 Rust APK 解析。

把 `.apk` / `.apks` / `.xapk` / `.apkm` 通过 ADB 安装到 Android 设备。界面复刻原版的 Fluent / WinUI 风格，但核心全部重写为 Rust，并按需求做了取舍：

- **不含 Windows Subsystem for Android（WSA）相关功能**：不启动 WSA、不引导安装 WSA、不强制只连接 WSA。
- **自动探测已连接的设备**：ADB 设备列表每 1.8 秒刷新，USB / 无线（mDNS）/ 模拟器统一展示，显示型号、厂商、Android 版本、API、在线 / 离线 / 未授权状态。
- **记住你手动连接过的无线调试设备**：IP、端口、备注名、自动重连开关全部持久化；每条记录实时显示 在线 / 连接中 / 离线 / 连接失败（含原因）/ 已暂停 / 未授权。
- **IP / 端口可编辑**：已保存记录可内联修改 IP、端口、备注名、自动重连；修改端点后会立即尝试连接。
- **输入 IP 时自动推测**：候选来源 = 历史记录 → mDNS 发现 → 已连接设备 → 本机局域网邻居（ARP）→ 本机网段推测（网关 `.1` / 本机地址）；选中带端口的候选会自动填好端口，直接输入与历史/mDNS 匹配的 IP 也会自动补全端口。
- **纯 Rust 解析 APK**：内置 AXML + `resources.arsc` 解析器，直接读取二进制 `AndroidManifest.xml` 与资源表，不依赖 `aapt`；支持应用名（`@string` 引用）、图标（含自适应图标回退扫描）、版本、SDK、权限、特性、ABI、启动 Activity、分包合并。

> 截图见 [docs/screenshots](docs/screenshots)（安装页 / 设备页 / IP 推测下拉）。

---

## ✨ 功能

### 安装
- 入口：选择文件、拖拽到窗口、命令行参数 `apk-installer-rs.exe <file>`、URL 下载后解析。
- 支持 `.apk` 单包与 `.apks` / `.xapk` / `.apkm` 分包容器（根目录 `*.apk` 解压到临时目录，按包名分组、挑出 base、挂载同 versionCode 的 split 后 `adb install-multiple -r -t`）。
- 应用预览：图标、名称、包名、版本名 / versionCode、minSdk / targetSdk / compileSdk、支持 ABI、启动 Activity、包大小、权限（常用权限中文化，可查看全部原始权限名）、特性需求、分包列表、解析提示。
- 安装前检查：查询设备已装版本 → 未安装「安装」/ 旧版「更新」/ 相同或更高「重新安装（保留数据）」；设备 API 低于 `minSdk` 时禁用并提示；设备离线自动回退为「等待设备」。
- 安装过程：`adb -s <serial> install -r -t`（或 `install-multiple`）实时输出日志（`Performing Streamed Install`、百分比、`Success` / `Failure [...]`），成功/失败/取消状态明确；支持「取消安装」（结束 adb 子进程）。
- 装后动作：成功后按设置延迟 1 秒 `am start -n pkg/activity` 启动应用；若开启「启动后关闭安装器」，再等 5 秒自动退出（均可在设置里关掉）。
- 在线安装：输入 `http(s)` 链接 → 流式下载（进度 / 速度 / 百分比）→ 解析 → 同一安装流程。

### 设备与无线调试
- **ADB 管理**：探测顺序：设置保存的路径 → `%ADB%` → `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe` → 应用数据目录（本应用下载的 platform-tools）→ `PATH` → 旧版 SDK 路径。找不到时可一键从 Google 官方地址下载 platform-tools 并解压到应用本地目录，或手动选择 `adb.exe`；可重启 ADB 服务。
- **已连接设备**：展示 `adb devices -l` 的全部设备（在线优先）；每台在线设备额外读取一次 `getprop`（型号、厂商、Android 版本、SDK、hardware）；「当前设备」= 安装页默认目标，可在设备页一键切换并持久化。
- **记住设备**：自动发现的无线设备（mDNS 广播的 `adb-…._adb-tls-connect._tcp`）可点「记住设备」保存为记录；通过「添加设备」手动连接时无论成功失败都会保存记录，失败时保留错误原因方便修改端口重试。
- **已保存的无线设备**：状态实时同步 ADB；在线显示型号/Android 版本与上次连接时间；失败显示完整原因；支持：
  - **内联编辑** IP、端口、备注名、自动重连（与添加表单相同的 IP 推测与端口自动填充）；
  - 单个「连接 / 断开」；手动断开后会置为暂停并抑制自动重连，点击「恢复自动重连」或重新打开自动重连开关即可恢复；
  - 单独关闭某条记录的「自动重连」（仅手动连接）；
  - 删除记录（确认弹窗；若该设备当前在线会尝试断开它的全部 ADB transport）。
- **自动重连**：全局开关（默认开）+ 每条记录开关（默认开）。离线记录由后台按指数退避重试：6s → 12s → 24s → 45s；成功后重置。同一台手机同时以 `ip:port` 和 mDNS serial 两种 transport 出现时，会识别为同一条记录（通过 mDNS host:port 映射），不会误报离线或重复保存。
- **mDNS 发现**：`adb mdns services` 列出的可连接 / 配对服务展示在设备页：可连接服务可一键「连接并保存」；配对服务可一键带入「配对码配对」表单。
- **配对码配对**：填手机上「使用配对码配对设备」弹窗中的 IP、配对端口、6 位配对码；`adb pair` 成功后自动刷新 mDNS，如能发现同一主机的连接服务则直接连接并保存，否则引导去「直接连接」填手机主页面显示的连接端口（配对端口 ≠ 连接端口）。
- **IP 推测（输入时实时下拉，支持 ↑/↓/Enter/Esc）**：
  | 来源 | 说明 | 权重排序 |
  |---|---|---|
  | 历史记录 | 已保存无线记录的 IP:端口（按上次连接倒序） | 1 |
  | mDNS 发现 | `adb mdns services` 的连接 / 配对服务 | 2 |
  | 已连接设备 | 当前在线设备序列号或 mDNS 映射出的 IP:端口 | 3 |
  | 本机网络 | Windows `arp -a` 中同局域网邻居 IP（过滤组播 / 广播 / 链路本地） | 4 |
  | 推测 | 输入匹配本机 IPv4 网段前缀且无真实候选时，给网关 `x.x.x.1` 与本机地址 | 5 |
  | 当前输入 | 已输入完整合法 IPv4 时保留自身并附带已知端口 | 6 |
  说明：粘贴 `ip:port` 到 IP 输入框会自动拆分到端口框；修改 IP 时若端口是上次自动填入的则会清除并重新匹配，手动输入过的端口不会被覆盖。

### 设置
- 主题：跟随系统 / 浅色 / 深色（即时生效）。
- 安装行为：完成后自动启动应用、自动启动后关闭安装器。
- 设备：自动重连总开关、重启 ADB、跳转设备页。
- ADB 工具：当前路径展示、自动探测、选择 `adb.exe`、下载 platform-tools（带进度）、重启 ADB。
- 关于：版本、配置 / 日志路径、打开日志目录 / 配置目录 / 原项目 GitHub、退出应用。

### 未包含 / 与原版的差异（第一版范围）
| 原版能力 | 本版状态 |
|---|---|
| WSA 管理、仅 WSA 模式、WSA 启动教程 | ❌ 按需求移除 |
| WebView URL 安装、拖拽、命令行打开 | ✅ 已有（命令行是新增入口，为后续文件关联预留） |
| 在线 APK URL 下载 | ✅ 已有（不支持取消下载） |
| 应用信息详情 / 复制 / 打开所在文件夹 | ✅ 已有（未实现系统分享面板） |
| 设置、主题、公告、检查更新、应用与进程管理工具页 | ⚠️ 设置/主题已有；应用与进程管理、在线检查更新、远端公告为后续版本 |
| 文件关联 / `apkinstaller:` 协议 / Windows 共享目标 / 协议回传结果 | ⚠️ 未注册；安装包提供 NSIS 安装器但暂不写这些注册表项 |
| 系统语言多语言（原版 30+ 语言） | ⚠️ 第一版仅简体中文界面（APK 权限有中文名映射） |
| 签名校验 / 签名信息 | ❌ 原版与现版均不做 |
| 内部存储 APK 选择、分包选择 UI | ⚠️ 暂只做自动解析合并；不提供手动挑选 split 的 UI |

---

## 📸 截图

由测试脚本通过 WebView2 DevTools 协议从本应用窗口直接抓取：

![安装页](docs/screenshots/install-page.png)

![设备页](docs/screenshots/devices-page.png)

![输入 IP 时的自动推测](docs/screenshots/add-device-suggestions.png)

![设置页](docs/screenshots/settings-page.png)

---

## 🚀 快速开始

### 使用发行包
1. 在 [Releases](https://github.com/Sohoad/APK-Installer-RS/releases/tag/v0.1.0) 下载 `APK-Installer-RS-v0.1.0-win-x64.zip`（便携版，解压即用）或 `APK.Installer.RS_0.1.0_x64-setup.exe`（NSIS 安装包；GitHub 会把文件名中的空格换成点）。校验值见同页 `SHA256SUMS.txt`。
2. 需要 **WebView2 Runtime**（Windows 11 自带；Windows 10 一般已随 Edge 安装）。
3. 需要 **Android platform-tools（adb）**：应用会自动探测常见路径；找不到时可在「设置 → ADB 工具 → 下载 platform-tools」或手动选择 `adb.exe`。
4. 手机开启「开发者选项 → USB 调试」或「无线调试」，连接后即可安装。

> 便携版首次运行会创建：
> - 配置：`%APPDATA%\ApkInstallerRs\config.json`
> - 日志：`%LOCALAPPDATA%\ApkInstallerRs\logs\app.log`
> - 下载的 platform-tools：`%LOCALAPPDATA%\ApkInstallerRs\platform-tools\`

### 从源码构建

环境要求：Windows 10 1809+ x64、Rust（MSVC 工具链，stable ≥ 1.77）、Node.js ≥ 20、npm；Visual Studio Build Tools（C++ 生成工具）用于链接；Android SDK platform-tools（运行期）。

```powershell
# 1) 前端
npm install
npm run build

# 2) Rust 后端（嵌入前端资源）
#    若默认工具链不是 MSVC，请先切换：rustup default stable-x86_64-pc-windows-msvc
cargo build --release --features custom-protocol

# 产物：target\release\apk-installer-rs.exe
```

也可以使用 Tauri CLI 一并生成安装包（需要 NSIS，Tauri 会自动准备）：

```powershell
npm run tauri build
# 产物在 target\release\bundle\nsis\ 下
```

开发模式（热更新）：

```powershell
npm run dev            # 终端 A：Vite 开发服务器（端口 1420，可在 vite.config.ts 改）
npm run tauri dev      # 终端 B：Tauri 开发窗口
```

> 若 1420 端口被系统保留（`EACCES`），把 `vite.config.ts` 的 `server.port` 与 `src-tauri/tauri.conf.json` 的 `build.devUrl` 改成同一空闲端口即可。
>
> 若 `cargo` 报找不到链接器 `x86_64-w64-mingw32-clang` 或 `E0514`，说明当前 `cargo`/`rustc` 不是 MSVC 工具链（例如 PATH 里另装了一套 LLVM/gnullvm 版 Rust）。可切回 rustup 的 MSVC 工具链：`rustup default stable-x86_64-pc-windows-msvc`，或临时设置
> `$env:RUSTUP_TOOLCHAIN='stable-x86_64-pc-windows-msvc'` 与 `$env:RUSTC="$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe"` 后再运行 cargo。

---

## 🧱 架构

```
apk-installer-rs/
├─ Cargo.toml                     # workspace
├─ crates/
│  └─ apk-core/                   # 纯 Rust APK 解析（不依赖 Tauri）
│     ├─ src/axml.rs              # 二进制 XML（AndroidManifest）解析
│     ├─ src/arsc.rs              # resources.arsc 资源表解析与引用解析
│     ├─ src/apk.rs               # ApkInfo 汇总、图标提取、分包容器合并
│     └─ examples/probe.rs        # 命令行调试：cargo run -p apk-core --example probe -- app.apk
├─ src-tauri/
│  ├─ tauri.conf.json             # 窗口 1120×740、bundle 配置
│  ├─ capabilities/default.json   # 主窗口权限（仅 core:default）
│  └─ src/
│     ├─ main.rs                  # Tauri 入口、命令注册、命令行参数打开 APK
│     ├─ config.rs                # AppConfig / SavedDevice 持久化（%APPDATA%）
│     ├─ adb.rs                   # adb.exe 探测、版本、devices/mdns/connect/pair/install 参数、包版本查询
│     ├─ suggest.rs               # IP 候选池 → 排序/推测（纯函数 + 单测）、ARP/网卡采集
│     ├─ state.rs                 # AppState、快照模型、记录↔设备匹配（含 mDNS 映射）
│     ├─ monitor.rs               # 后台循环：设备轮询、详情缓存、mDNS/ARP 刷新、自动重连退避、快照推送
│     ├─ commands.rs              # 全部 #[tauri::command]（连接/编辑/删除/解析/下载/安装/取消等）
│     └─ logger.rs                # 轻量文件日志（%LOCALAPPDATA%）
├─ src/                           # React + TypeScript 前端
│  ├─ App.tsx                     # 外壳：侧边栏、快照订阅、主题、拖拽、路由、Toast
│  ├─ api.ts / types.ts
│  ├─ pages/InstallPage.tsx       # 安装页
│  ├─ pages/DevicesPage.tsx       # 设备页（ADB 状态、已连接设备、保存记录、mDNS）
│  ├─ pages/SettingsPage.tsx      # 设置
│  ├─ components/                 # Icon、Switch、Modal、SuggestInput、EndpointFields、AddDeviceModal、RecordCard
│  ├─ lib/useEndpoint.ts          # IP/端口联动、自动填端口
│  ├─ lib/permissions.ts          # 权限中文名映射
│  └─ styles.css                  # Fluent 风格设计系统（浅/深色 token）
├─ scripts/dev/fake_adb.rs        # 开发用假 adb（无真机验证安装流水线）
└─ docs/                          # 截图、补充说明
```

### 数据流
1. `monitor` 后台循环（1.8s）：`adb devices -l` → 更新在线设备；为新设备/过期设备读取 `getprop`；每 8s 读 `adb mdns services`；每 25s 刷新网卡/ARP；套用记录状态；对可重连的离线记录做 `adb connect`（退避）；序列化 `Snapshot` 变化时 `emit("state-changed")`。
2. 前端 `App` 订阅 `state-changed` + 6s 兜底轮询 `get_snapshot`；所有页面只读 `Snapshot`/`AppConfig` 展示，写操作通过 `api.ts` 的 `invoke` 调用后端命令，由后端更新状态并推送新快照。
3. 安装：前端 `install_apk(serial)` → 后端校验 `current_apk` 与设备在线 → 启动 `adb install [-r -t] / install-multiple` → 读取 stdout/stderr 拆分进度行 → 逐行 `emit("install-log")` → 结束时 `emit("install-state")`，返回 `InstallResult`（成功、失败、取消、是否已启动、日志尾部）。
4. APK 解析：`inspect_apk(path)` 在线程池里 `apk_core::inspect`：单 APK 直接读 zip 内的 `AndroidManifest.xml`、`resources.arsc`；分包容器解压根级 APK 到 `%TEMP%\apk-installer-rs\bundle-*`，逐个解析后按包名/base/versionCode 合并；图标以 data URL 返回给前端直接显示。

### 记录状态机（SavedDevice）
```
                 adb connect 成功且设备 online
   [offline/unknown] ───────────────────────────▶ [online]
        │  ▲                                          │ 设备消失/离线
        │  └──────────── 自动重连成功 ◀───────────────┘
        │
        ├─ adb connect 失败 ──▶ [failed]（保留 lastError；后台按退避自动重试）
        ├─ 手动「断开」 ─────▶ paused=true（自动重连暂停；设备若仍在线则仍显示在线）
        └─ 手动「连接 / 恢复自动重连」▶ 清除 paused，立即尝试
```
匹配规则：`record.serial == device.serial`，或 `device.serial == host:port`，或 `record.mdnsName` 是 serial 前缀，或 mDNS 服务把该 serial 映射到的 `host:port` 等于记录地址。因此同一手机的双 transport（mDNS serial + `ip:port`）归并到同一条记录。

### Tauri 命令一览
`get_snapshot`、`get_config`、`get_current_apk`、`refresh_devices`、`update_preferences`、`set_last_device`、`set_adb_path`、`download_platform_tools`、`app_meta`、`suggest_ip`、`pick_apk_file`、`pick_adb_file`、`inspect_apk`、`download_apk`、`get_installed_package`、`install_apk`、`cancel_install`、`launch_app`、`pair_device`、`update_record`、`set_record_auto`、`delete_record`、`record_connect`、`record_disconnect`、`connect_manual`、`remember_device`、`open_logs_folder`、`open_config_folder`、`open_url`、`reveal_apk_folder`、`quit_app`。

---

## 🧪 测试与验证

- **IP 推测单测**（8 项）：前缀匹配历史/mDNS、来源排序、仅前缀过滤、网段推测网关/本机、精确 IP 保留并补端口、粘贴 `ip:port` 容错、非法字符为空、空输入历史优先、`arp -a` 解析。
  ```powershell
  cargo test -p apk-installer-rs suggest::tests
  ```
- **APK 解析对拍**：用 F-Droid 2.0.3 APK 与 Termux 0.118.3 APK 对比 Android SDK `aapt dump badging`：包名、versionCode/Name、min/target SDK、应用名、启动 Activity、ABI、权限数量与内容一致；图标成功提取为 PNG data URL。
  ```powershell
  cargo run -p apk-core --example probe -- path\to\app.apk
  ```
- **真实设备（只读）验证**：应用启动后自动探测到小米真机（无线调试 mDNS 串），读取型号 / Android 版本 / API / 已安装包版本；手动连接 `172.19.15.68:34041` 后记录保存为「主力手机」，重启应用后记录自动恢复为在线；修改备注名持久化；添加不可达的 `127.0.0.1:1` 记录得到「连接失败 + 拒绝原因」，修改端口为 `2` 后记录保存为 `127.0.0.1:2` 并重试；删除记录生效；添加表单输入 `127.0.0.` 时历史候选命中 `127.0.0.1:2`。
- **安装流水线（假 adb，无真机写入）**：`scripts/dev/fake_adb.rs` 编译为 `adb.exe`，临时把配置的 `adbPath` 指向它并传入 F-Droid APK：界面显示 `Fake_Phone · Android 15 · API 35` → 点击安装 → 实时日志 `Performing Streamed Install / [42%] / [100%] / Success` → 状态「安装完成」→ 1 秒后自动 `am start org.fdroid.MainActivity` → 5 秒后自动退出。
- 未在真机上执行实际安装（避免改动用户设备）；真实设备的安装/启动路径逻辑与假 adb 验证相同。

### 开发用假 adb
```powershell
rustc scripts\dev\fake_adb.rs -o scripts\dev\adb.exe   # 需 MSVC 工具链
# 临时把 %APPDATA%\ApkInstallerRs\config.json 的 adbPath 改为该 adb.exe 的绝对路径后启动应用
```
> 测试完请恢复 `adbPath`（或删除该字段让应用自动探测）。

---

## ⚠️ 已知限制与后续路线

- 仅 Windows 10/11 x64 构建与验证；x86 / ARM64 未构建。
- 需 WebView2 Runtime（Win11 自带）。
- 依赖外部 `adb.exe`（与原版一致）；未内置 ADB 协议；多版本 adb 共存时可能互相重启 server（应用会显示服务异常并可重启 ADB）。
- 不做 APK 签名校验；解析器聚焦 manifest / 资源表常用字段，少数极端资源表编码可能回退为扫描图标；本地化应用名只取默认配置。
- 安装进度为 adb 文本流（非百分比 API 精确解析），取消通过结束 adb 进程实现。
- `close_after_launch` 默认开（与原版一致）：安装并成功启动后 5 秒退出应用；可在设置关闭。
- 后续：文件关联/`apkinstaller:` 协议/共享目标、应用与进程管理页、多语言、检查更新、安装包签名展示、（可选）内置 ADB 协议与纯 Rust 图标字体渲染。

## 📄 许可与致谢

- 本项目按 **GPL-3.0-or-later** 发布（与原项目 [Paving-Base/APK-Installer](https://github.com/Paving-Base/APK-Installer) 的 GPL-3.0 许可兼容）；详见 `LICENSE`。
- 设计与功能蓝本：**Paving Base / APK-Installer** 及其贡献者。界面布局、交互流程与不少文案思路来自原项目；Rust 实现、AXML/ARSC 解析器、Tauri 前后端均为本仓库新写。
- 感谢 Android platform-tools（adb）、Tauri、React、Rust 社区。
