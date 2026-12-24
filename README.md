# APK 安装器 · APK Installer RS

> 原创 Windows 桌面 APK 安装器（v0.4.2）· Tauri v2 + React + 纯 Rust APK 解析与安装后端。
> 项目主页：https://github.com/Sohoad/APK-Installer-RS

把 `.apk` / `.apks` / `.xapk` / `.apkm` 通过 ADB 安装到 Android 设备。原生 Fluent / WinUI 风格界面，APK 解析、设备管理与安装流水线全部由 Rust 后端实现：

- **不含 Windows Subsystem for Android（WSA）相关功能**：不启动 WSA、不引导安装 WSA、不强制只连接 WSA。
- **APK 可直接用本应用打开**：注册为 `.apk / .apks / .xapk / .apkm` 的打开方式（"打开方式"列表可选「APK 安装器」）；NSIS 安装包自动注册，便携版在设置里一键关联；应用已运行时再次打开 APK 会复用现有窗口直接加载。
- **双击 APK 打开默认是简约小窗（高度随内容自适应，无下方空白）**：通过文件关联 / 命令行 / 再次双击 APK 打开时，窗口隐藏启动、解析完成并排版好之后才显示为简约小窗（不会先闪一下大窗口）；小窗只显示应用摘要、设备版本比对、结论、安装按钮与进度，高度由内容决定（初始约 480×381，安装中约 480×430，成功后约 480×470）。右上角有「展开完整窗口」按钮一键切到完整应用界面；完整窗口安装页也有「小窗」按钮切回。切换窗口模式时安装任务、进度与日志状态保持不变。正常启动应用（不带 APK 参数）仍是完整窗口。
- **自绘无边框标题栏（大窗、小窗一致）**：关闭系统标题栏（`decorations: false`），由应用自绘标题栏：应用图标/名称、最小化、最大化/还原（小窗时为展开完整窗口）、关闭；标题栏可拖动、双击最大化/展开。小窗内所有非交互区域（文字、卡片、空白处）均可按住拖动整个窗口；完整窗口四边与四角有透明拖拽热区可调整大小。
- **安装界面简约**：只保留图标、应用名、包名、版本（versionName + versionCode）、大小与 minSdk；权限、特性、ABI、分包、Xposed 作用域等全部收进「详情」。
- **安装前与当前设备比对（同时看 versionCode 与 versionName）**：读取设备上该包的安装状态与版本，区分「未安装 / 可更新 / 版本相同 / 设备版本更高或更新（将降级）」；versionCode 不同时以 versionCode 为准，**versionCode 相同时按 versionName 自然比较**（数字段按大整数比较，如 `v26.12.24-1129` 比 `v26.12.23-1350` 新，即使两者 versionCode 都是 17980）——此时判定为可更新并显示「更新」按钮，而不是「版本相同 / 重新安装」。降级安装自动追加 `adb -d`。
- **识别 Xposed / LSPosed 模块**：解析 `xposedmodule`、`xposeddescription`、`xposedminversion`、`xposedscope`（含 `@array` 资源作用域）与 `assets/xposed_init`；兼容旧版仅 `xposed_init` 的模块；界面显示模块徽标与摘要，详情里列出作用域包名与初始化入口类。
- **安装显示实时进度（真机验证）**：采用设备暂存会话 `pm install-create` → `adb push` 到设备 `/data/local/tmp/apk-installer-rs-<session>/`（同时轮询设备端文件大小 `stat -c %s` 得到真实已传输字节）→ `pm install-write -S <size> <session> <name> <设备端路径>` → `pm install-commit`。进度条显示设备实际收到的百分比与大小（如 `41% · 正在传输安装数据… 5.9 MB / 12.2 MB`），提交阶段显示「完成中」，成功到 100%；真机（M098FE）实测安装 F-Droid 与重装追风均成功。设备不支持会话安装时自动回退到 `adb install` / `install-multiple`，并解析其 `[ xx%]` 行（没有百分比时显示不确定进度条）。支持中途取消（结束推送子进程、清理设备暂存并 `pm install-abandon`）。
- **自动探测已连接的设备**：每 1.8 秒刷新 ADB 设备列表；显示型号、厂商、Android 版本、API 与在线/离线/未授权状态；USB、无线（mDNS）、模拟器统一展示。
- **记住手动连接过的无线调试设备**：IP、端口、备注名、自动重连开关持久化；每条记录实时显示 在线 / 连接中 / 离线 / 连接失败（含原因）/ 已暂停 / 未授权；IP 可内联编辑，输入 IP 时有自动推测候选。
- **纯 Rust 解析 APK**：内置 AXML + `resources.arsc` 解析器（含 `@array` 复杂资源表项），不依赖 `aapt`。

---

## 📸 截图

由测试脚本通过 WebView2 DevTools 协议从应用窗口抓取（截图见 [docs/screenshots](docs/screenshots)）：

**双击 APK 打开的简约小窗（默认）——安装前与安装中**

![简约小窗](docs/screenshots/compact-window.png)

![小窗内的安装进度](docs/screenshots/compact-progress.png)

> 小窗截图使用假 adb（`Fake_Phone`）验证；宽度固定 480，高度随内容自适应：安装前 381（截图 960×762）、安装中 430（截图 960×860），2× 缩放。

**版本号相同但版本名更新：判定为升级（「更新」）**

![版本名升级识别](docs/screenshots/version-name-upgrade.png)

> 安装包 `v26.12.24-1129`（versionCode 17980）对比设备已装 `v26.12.23-1350`（versionCode 17980）：versionCode 相同，按版本名自然比较判定安装包更新 → 徽标「可更新」、结论「版本名较新：v26.12.23-1350 → v26.12.24-1129（versionCode 相同 17980），保留数据升级」、按钮「更新」。

**完整窗口 · 设置页（关于 → 本项目 GitHub）**

![设置页](docs/screenshots/settings-page.png)

以上截图均由本应用实际窗口抓取：简约小窗使用开发用假 adb（`Fake_Phone`）验证；完整窗口的 Xposed 详情与安装日志等内容可点小窗右上角「展开完整窗口」查看。

---

## ✨ 功能

### 小窗（简约安装窗口）与完整窗口
- **何时进入小窗**：首次启动带 APK 文件参数（资源管理器双击 / 右键「打开方式」/ 文件关联 / 命令行 `apk-installer-rs.exe <apk>`），或应用已在运行时收到第二个实例转发的 APK 路径。后端立即把主窗口调整为紧凑尺寸（宽 480，初始高 381，最小 440×320）并居中；前端 `get_launch_mode()` 判断首次启动参数，直接渲染小窗界面。第二实例则先发 `compact-requested`，解析完成后再发 `apk-external-open` 切换到新包。
- **不再闪大窗口**：主窗口在 `tauri.conf.json` 中 `visible: false` 创建。首次启动时后端在显示前就按模式设好尺寸；前端在首屏布局完成后调用 `ui_ready` 才 `show()` 窗口——带 APK 启动时还会等到 APK 解析完成、小窗高度自适应完成之后才显示；正常启动则等首批快照到达并完成首帧渲染后显示。后端另有 5 秒兜底定时器，万一前端异常也会显示窗口。
- **小窗内容**（只保留安装必需信息）：
  - 自绘标题栏：应用图标 + 「APK 安装器 · 简约安装」+ 右侧 **「展开完整窗口」** 按钮，以及最小化 / 最大化（展开完整窗口）/ 关闭按钮；按住标题栏即可拖动窗口，双击标题栏展开完整窗口；
  - 应用摘要：图标、应用名、Xposed/旧版模块或分包徽标、包名、`v版本名（versionCode） · 大小 · minSdk`；若为 Xposed 模块显示一行模块描述与作用域数量；
  - 三行对照：当前设备（型号 · 无线/USB · Android · API · 在线状态）、本安装包版本、设备已装版本与比较结果徽标；下方结论条显示安装/升级/同版本/降级/不兼容/无法读取等原因；
  - 主按钮：安装 / 更新 / 重新安装 / 降级安装 / 等待设备 / 设备版本不兼容；安装中变为「取消安装」，成功后出现「启动应用」；
  - 安装中显示实时进度条、百分比与已传输/总大小，取消/失败/成功状态与完整窗口一致；成功显示「已安装到 …」提示；
  - 底部提示「双击 APK 打开时使用简约小窗」+「查看权限、模块详情与日志」链接（同样触发展开）。
- **高度随内容自适应（没有底部空白）**：`InstallPage` 在小窗模式下用 `ResizeObserver` 测量 `.compact-shell` 自然高度，加上标题栏高度后调用后端 `set_compact_height(height)` 把窗口高度精确设成「标题栏 + 内容」；内容变化（出现进度条、成功提示、换包、报错）时自动跟着变高/变矮（夹在 320–900 之间）。实测初始 381、安装中 430、成功 470，三种状态 `document.scrollHeight == clientHeight == innerHeight`，内容底部正好是窗口底部内边距。
- **整窗可拖动**：小窗内除按钮/链接/输入框等交互元素外，任意区域（应用名、版本信息、对照行、结论条、进度文字、空白处）按下鼠标左键都会调用 Tauri `startDragging()` 拖动整个窗口；标题栏同样可拖动。小窗宽度固定 480 且高度自动贴合，因此不提供边缘拖拽缩放。
- **展开 / 收起**：小窗点「展开完整窗口」（标题栏按钮、最大化按钮或底部链接）→ 调后端 `set_window_mode(false)`：窗口恢复为 `1120×740`（最小 `920×620`）、居中，显示完整界面（侧边栏、详情、权限、日志、设备管理、设置等）；完整窗口安装页右上角「小窗」按钮 → `set_window_mode(true)` 切回小窗并自动贴合高度。两种模式共用同一个 `InstallPage` 组件实例，仅布局分支不同，所以**切换不会丢失正在进行的安装、进度、日志或已解析的安装包**。
- **自绘标题栏与窗口控制（大小窗共用）**：`decorations: false` 去掉系统标题栏；`TitleBar.tsx` 自绘：左为应用图标 + 「APK 安装器」（大窗附「Android 安装工具」，小窗附「简约安装」徽标），右为窗口控制按钮（最小化 / 最大化或展开完整窗口 / 关闭，关闭悬停变红）。大窗最大化按钮调用 `toggleMaximize()`（可最大化/还原），双击标题栏同样切换；小窗最大化按钮与双击标题栏都展开为完整窗口。拖拽/最小化/最大化/关闭通过 Tauri window API，权限在 `capabilities/default.json` 显式声明（`allow-start-dragging`、`allow-start-resize-dragging`、`allow-minimize`、`allow-toggle-maximize`、`allow-close`）。
- **完整窗口边缘缩放**：无边框窗口无法依赖系统边框拖拽，因此大窗在四边/四角渲染了 8 个透明 `.resize-handle` 热区，按下后调用 `startResizeDragging('North'|'SouthEast'|…)` 实现鼠标缩放；小窗不显示这些热区。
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
  | 已装 versionCode **等于** 安装包，且安装包 versionName **更新** | 可更新（版本名较新） | 「更新」`-r -t` 覆盖升级并保留数据 |
  | 已装 versionCode **等于** 安装包，且安装包 versionName **更旧** | 设备版本更新，将降级 | 「降级安装」追加 `-d`（允许降级，保留数据；个别系统/签名限制可能失败） |
  | 已装 versionCode **等于** 安装包，且 versionName 相同（或设备未返回版本名） | 版本相同 | 「重新安装」覆盖安装并保留数据 |
  | 已装 versionCode **高于** 安装包 | 设备版本更高，将降级 | 「降级安装」追加 `-d`（允许降级，保留数据；个别系统/签名限制可能失败） |
  | 读取失败/设备离线 | 未知 / 等待设备 | 提示具体原因；读取失败时仍可尝试安装，以设备返回为准 |
  - 同时显示设备型号、Android 版本、API、安装包版本与设备已装版本（版本名 + versionCode）。
  - 版本名比较实现于 `src/lib/version.ts`：`compareAppVersions` 先比 versionCode，相等再比 versionName；`compareVersionNames` 将字符串拆成数字段/字母段/分隔符并自然比较（大整数比较、忽略前导 `v`/`V`、尾部 `.0` 视为等价）。小窗与完整窗口的对照行、徽标、结论文案、差值与主按钮全部使用同一判定结果。
  - 读取结果与选中设备/安装包/刷新 tick 绑定，不会每次设备轮询都重复 dumpsys。
  - 设备 API 低于 `minSdk` 时禁用安装并提示；成功后刷新比对结果。
- **设备暂存会话安装（默认路径）**：
  1. `pm install-create -r -t [-d] -S <总字节>` → 解析 `Success: created install session [id]`。
  2. 在设备上创建本次会话的暂存目录 `/data/local/tmp/apk-installer-rs-<session>/`。
  3. 对 base 与每个 split：`adb -s <serial> push <本地 apk> <设备暂存路径>` 走 adb sync 协议（二进制安全，真机哈希一致）；推送期间每 ~85ms 执行 `adb shell stat -c %s <设备暂存路径>` 读取设备端已落盘字节，累计后发出 `install-state { status:"installing", percent, stage:"upload", message:"正在传输安装数据… x / total" }`，进度 0–85%。实测 12.2 MB 的 F-Droid 推送期间设备端大小从 0 持续增长到 12.2 MB。
  4. 推完一个文件后执行 `pm install-write -S <字节数> <session> <base.apk|split_i.apk> <设备暂存路径>`（由设备端 `pm` 读取已推送的文件，不再通过 `adb shell` stdin 传二进制）。
  5. 所有文件写完后 `pm install-commit <session>`：先发 `percent=90, stage:"commit"`（界面显示「完成中」）；成功后 `percent=100, status:"success"`。
  6. 无论成功、失败还是取消，都尽力 `rm -rf` 删除设备暂存目录；取消时结束 `adb push` 子进程并 `pm install-abandon <session>`，状态「已取消安装」。
  - 每一步的 stdout/stderr 仍逐行进入日志区（`install-log`）。
  - **为什么不用 `pm install-write … -` + stdin 流式写？** v0.3 曾用 `adb shell pm install-write … -` 从 stdin 喂 APK。在 Windows 上 `adb.exe shell` 的 stdin 转发对二进制/大流量不可靠：实测 12.2 MB 数据经 `adb shell cat > 文件` 只到达 1135 字节；`pm install-write -` 虽打印 `Success: streamed 12774751 bytes`，但提交时报 `INSTALL_PARSE_FAILED_NOT_APK`，并且最后一块 WriteFile 常收到 `os error 232（管道正在被关闭）`。改为 `adb push` 到设备端 + `stat` 轮询进度后，真机 F-Droid（12,774,751 bytes）安装成功、设备端 `versionCode=2000053 / versionName=2.0.3`，用户提供的追风 APK（3,532,089 bytes，versionCode 17980）覆盖重装成功、`lastUpdateTime` 更新，均无残留暂存目录。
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
- 关于：版本、简介、配置文件/日志路径、打开目录、本项目 GitHub（https://github.com/Sohoad/APK-Installer-RS）、退出。

### 功能范围与暂未包含
| 能力 | 当前状态 |
|---|---|
| WSA 管理、仅 WSA 模式、WSA 启动引导 | 不包含（专注 ADB 安装，设计取舍） |
| 文件关联 / 用本应用打开 APK | ✅ 已实现（.apk/.apks/.xapk/.apkm 打开方式、安装包自动注册、设置内一键注册/解除、单实例转发） |
| `apkinstaller:` 协议、Windows 共享目标、协议回传结果 | ⚠️ 未实现（文件打开入口已就绪） |
| 拖拽 / URL 下载 / 命令行打开 | ✅ 已有 |
| 应用与进程管理工具页、在线检查更新、远端公告、多语言 | ⚠️ 后续版本；当前仅简体中文界面 |
| 签名校验 / 签名信息 | ❌ 不做 |
| 手动挑选分包 UI | ⚠️ 自动解析合并，无手动挑选 |

---

## 🚀 快速开始

### 使用发行包（v0.4.2）
1. 在 [Releases](https://github.com/Sohoad/APK-Installer-RS/releases/latest) 下载：
   - **便携版** `APK-Installer-RS-v0.4.2-win-x64.zip` — 解压运行 `APK-Installer-RS.exe`；首次使用在「设置 → 文件关联」点「关联到本应用」。
   - **NSIS 安装包** `APK.Installer.RS_0.4.2_x64-setup.exe` — 安装时自动注册文件关联；卸载时自动清理。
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
# 产物：target\release\bundle\nsis\APK Installer RS_0.4.2_x64-setup.exe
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
│     ├─ main.rs                  # 入口、单实例转发、文件/命令行打开、小窗↔完整窗口尺寸切换、隐藏窗口 ui_ready 显示兜底、命令注册
│     ├─ config.rs                # AppConfig / SavedDevice（%APPDATA%）
│     ├─ adb.rs                   # adb 封装：devices/mdns/connect/pair/install/installed_package(Result)
│     ├─ suggest.rs               # IP 候选与推测 + 单测、ARP/网卡采集
│     ├─ state.rs                 # AppState、快照、记录↔设备匹配（含 mDNS 映射）
│     ├─ monitor.rs               # 设备轮询、详情缓存、mDNS/ARP、自动重连退避、快照推送
│     ├─ commands.rs              # Tauri 命令；安装编排：设备暂存会话（push+stat 轮询） + 回退 + 进度事件；窗口模式/高度/显示命令
│     ├─ win_assoc.rs             # 用户级文件关联注册/解除/状态（winreg + AssocQueryStringW）
│     └─ logger.rs
├─ src/                           # React + TypeScript
│  ├─ App.tsx                     # 外壳（自绘标题栏 + shell-body）、事件订阅、ui_ready 显示握手、主题、拖拽、Toast、完整窗口缩放热区
│  ├─ components/TitleBar.tsx     # 自绘无边框标题栏：拖动、双击最大化/展开、最小化/最大化/关闭
│  ├─ pages/InstallPage.tsx       # 完整窗口安装页 + 简约小窗视图（共用安装状态）、自动贴合高度、整窗拖动、版本比对、Xposed、进度
│  ├─ pages/DevicesPage.tsx       # 设备、无线记录、mDNS
│  ├─ pages/SettingsPage.tsx      # 外观、行为、设备、文件关联、ADB、关于
│  ├─ components/…                # Icon、Switch、Modal、SuggestInput、EndpointFields、AddDeviceModal、RecordCard
│  └─ styles.css                  # Fluent 风格设计系统（浅/深色）
├─ scripts/dev/fake_adb.rs        # 开发用假 adb（会话/回退/已装版本/参数追踪/慢速写入）
├─ scripts/cdp.mjs / shot.mjs     # 开发用 WebView CDP 检查与截图脚本
└─ docs/screenshots/
```

### 安装数据流（v0.4）
```
前端点击安装
  └─ install_apk(serial)
       1. 校验在线设备 / 当前 APK / 可选降级（查询设备已装 versionCode > APK → allow_downgrade）
       2. 发 install-state {installing, percent:0, stage:"create"}
       3. install_via_session:
            adb shell pm install-create -r -t [-d] -S total
            ├─ 失败/不支持 → SessionAttempt::Unsupported → install_via_stream（adb install [-d]）
            └─ 成功 → 取 session id
                mkdir -p /data/local/tmp/apk-installer-rs-<session>
                对 base+各 split：
                  adb -s S push <本地 apk> /data/local/tmp/apk-installer-rs-<session>/<name>
                  同时每 ~85ms: adb shell stat -c %s <设备路径> → 已传输字节
                  percent = (已完成文件 + 当前设备端大小)/total * 85, stage="upload"
                  取消/失败 → kill adb push + rm -rf 暂存目录 + pm install-abandon
                  push exit 0 → adb shell pm install-write -S size session name <设备路径>
                  输出 Success → 下一个文件；失败 → 清理 + abandon
                adb shell pm install-commit session （percent=90, stage="commit"）
                输出 Success → 成功；否则 Failure → 错误消息；rm -rf 设备暂存目录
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
`get_snapshot`、`get_config`、`get_current_apk`、`refresh_devices`、`update_preferences`、`set_last_device`、`set_adb_path`、`download_platform_tools`、`app_meta`、`suggest_ip`、`pick_apk_file`、`pick_adb_file`、`inspect_apk`、`download_apk`、`get_installed_package`（读取失败返回错误）、`install_apk`（真实进度/取消/降级）、`cancel_install`、`launch_app`、`pair_device`、`update_record`、`set_record_auto`、`delete_record`、`record_connect`、`record_disconnect`、`connect_manual`、`remember_device`、`open_logs_folder`、`open_config_folder`、`open_url`、`reveal_apk_folder`、`quit_app`、★`get_file_association`、★`register_file_association`、★`unregister_file_association`、★`get_launch_mode`、★`set_window_mode`、★`set_compact_height`、★`ui_ready`。

窗口相关事件：`compact-requested`（第二实例 / 打开请求，前端立即切小窗）、`apk-external-open { ApkInfo }`（CLI/文件关联/第二实例解析完成，前端载入新包并切小窗）；应用内选择/拖拽/URL 下载只发 `apk-inspected`，不会强制把小窗打开（正常完整窗口内选择文件保持完整窗口）。

---

## 🧪 测试与验证（v0.4.2）

- **品牌与关于信息（v0.4.2）**：应用内界面文本统一为 APK Installer RS 自有品牌。自绘标题栏大窗显示「APK 安装器 · Android 安装工具」，小窗显示「APK 安装器 · 简约安装」；设置 → 关于标题「APK 安装器 v0.4.2」，简介首行链接与按钮「本项目 GitHub」均指向 `https://github.com/Sohoad/APK-Installer-RS`（CDP 读取 DOM 验证 `aboutLinks=["Sohoad/APK-Installer-RS"]`、按钮含「本项目 GitHub」、页面文本无旧品牌字样）。设置页截图更新为 `docs/screenshots/settings-page.png`（2240×1480）。
- **版本名参与比较（v0.4.1，假 adb + 真实 Omini APK）**：用你截图中的 APK（`Omini-v26.12.24-1129_debug_17980.apk`，什么模块 / `xdc.sohoad.omini` / `v26.12.24-1129` / versionCode 17980）配合假 adb 返回的已装版本进行验证：
  - 已装 `v26.12.23-1350`（versionCode 17980，即你的截图场景）→ 小窗：设备已装行徽标「可更新」，结论「发现新版本，可更新 / 版本名较新：v26.12.23-1350 → v26.12.24-1129（versionCode 相同 17980），保留数据升级」，主按钮「更新」；展开完整窗口后差值标签「版本名较新 · versionCode 相同」、结论「设备上的版本名较旧（v26.12.23-1350 → v26.12.24-1129），versionCode 相同（17980）。将升级并保留数据。」、按钮「更新」。截图 `version-name-upgrade.png`（960×798，小窗高度 399 自动贴合）。
  - 已装 `v26.12.24-1130`（versionCode 17980，设备版本名更新）→ 徽标「设备版本更新」，结论「设备上的版本更新，将降级安装 / 版本名较旧…」，按钮「降级安装」。
  - 已装 `v26.12.24-1129`（code 与 name 都相同）→ 「版本相同 / 版本相同，可重新安装」，按钮「重新安装」。
  - 已装 versionCode 17979（低于安装包）→ 仍按 versionCode 判定「可更新 / 更新」。
  - `src/lib/version.ts` 纯函数断言全部通过：`v26.12.24-1129 > v26.12.23-1350`、`26.12.24-1129 < 26.12.24-1130`、`1.0 == 1.0.0`、`2.0 < 10.0`、`1.0.0-beta > 1.0.0-alpha`，以及 versionCode 不同时以 versionCode 优先的 6 组 `compareAppVersions` 用例。
  - 真机连接窗口期曾用真实 M098FE + 该 Omini APK 打开验证：APK 解析为「什么模块 v26.12.24-1129（versionCode 17980）· 62.9 MB · minSdk 29」；随后手机无线调试再次离线，界面如实显示「等待设备」，版本名比较的界面回归由上述假 adb 场景完成。
- **四项反馈问题的回归验证（v0.4，debug + release，WebView2 CDP / 真实 M098FE）**：
  - **问题 1（真机安装失败）**：用用户截图中的追风 APK（`Zephyr-v26.12.24-0941_release_17980.apk`，3,532,089 bytes）在真实 M098FE 上点「重新安装」→ 小窗进度 `0% · 准备中` → `90% · 完成中` → `100% · 成功`，成功提示「追风 已安装到 M098FE。」；设备 `dumpsys package xdc.sohoad.zephyr.app` 确认 `versionCode=17980 versionName=26.12.24-0941`、`lastUpdateTime=2026-12-24 11:25:22`（已更新），`/data/local/tmp/apk-installer-rs-*` 无残留。另在真机安装 F-Droid（12.2 MB）验证长传输：进度采样 `0% → 8% → 14% → 23% → 31% → 49% → 60% → 85% → 90% · 完成中 → 100% · 成功`，设备确认 `versionCode=2000053 versionName=2.0.3`；随后已用 `adb uninstall org.fdroid.fdroid` 卸载测试包。根因与修复见上文「设备暂存会话安装」。
  - **问题 2（小窗下方大片空白）**：小窗改为内容自适应高度。实测 `innerHeight / .compact-shell 高度 / scrollHeight / clientHeight`：安装前 `381 / 343 / 381 / 381`、安装中（40%，5.8 MB / 12.2 MB）`430 / 391 / 430 / 430`、成功 `470 / 431 / 470 / 470`；`.compact-foot` 底边位于 371 / 419 / 459（即窗口底部内边距处），无空白无滚动条。截图更新为 960×762 与 960×860（2× 缩放）。
  - **问题 3（打开 APK 先闪大窗口）**：`tauri.conf.json` 主窗口 `visible:false`、`decorations:false`。带 APK 启动日志顺序：`cli inspected org.fdroid.fdroid` → `adb ready` → `main window shown (ui_ready)`；后端在隐藏状态先调整到小窗尺寸，前端首帧与自动高度完成才 `ui_ready` 显示。CDP 查询最终 `innerWidth×innerHeight = 480×381`、`visible=true`，不再先显示 1120×740。
  - **问题 4（自绘标题栏 / 窗口控制 / 拖动）**：小窗与大窗标题栏均为自绘（`.titlebar.compact` / `.titlebar`），无系统标题栏。实测点击小窗最大化按钮 → 窗口变 `1120×740` 完整界面（标题栏变 `titlebar `，按钮 aria-label 变为「最小化 / 最大化或还原 / 关闭」）；点最大化/还原 → `is_maximized=true`、尺寸 1536×960（屏幕最大化）；再点还原 → `1120×740`、`is_maximized=false`；点最小化 → `plugin:window|is_minimized=true`；点关闭 → 进程退出。大窗存在 8 个 `.resize-handle`（四边四角 `startResizeDragging`）；小窗 `.compact-shell` 的非交互区域绑定了整窗 `startDragging()`。权限已通过 `capabilities/default.json` 授予，窗口控制调用均成功。
- **正常启动 / 小窗切换回归**：不带参数启动 → `innerWidth×innerHeight = 1120×740`、标题栏「APK 安装器 · Android 安装工具」+ 三个窗口按钮、侧边栏 `display:flex`、页面标题「安装应用」、8 个缩放热区；带 APK 参数启动为 `480×381` 小窗；小窗点「展开完整窗口」→ `1120×740`；完整安装页「小窗」→ 回小窗并重新贴合高度；带 APK 参数时日志 `window mode -> full/compact` 正常记录。
- **假 adb 推送安装（v0.4，F-Droid 12.2 MB，块间 12ms 延迟）**：小窗进度采样 `5% → 15% → 27% → 37% → 48% → 58% → 69% → 79% → 90% · 完成中 → 100% · 成功`，消息 `正在传输安装数据… 800 KB / 12.2 MB` …；小窗高度 430（安装中）→ 470（成功），无溢出；假设备暂存目录清空。慢速 25ms 延迟下在 13% 点取消 → `已取消 / 已取消安装`、按钮恢复「安装」、`abandon install session 1001: ok=true Success`、假暂存目录清空。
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
- **自动启动/自动退出（假 adb）**：v0.2/v0.3 验证完成的逻辑保持：成功后 1 秒 `am start org.fdroid.MainActivity`（ok=true），5 秒后自动退出（日志 `auto closing installer after launch`，进程已退出）。v0.4 的假 adb 推送流程下验证了安装成功、进度更新、成功状态与暂存清理；取消/降级参数见下方。
- **降级参数（v0.4 实测）**：假 adb 叠加已装 2.1.0 (2000100) 时安装 F-Droid，界面显示「设备版本更高，将降级安装」与按钮「降级安装」；argv 追踪确认 `pm install-create -r -t -d -S 12774751`、`adb -s fake-5554 push <本地 F-Droid.apk> /data/local/tmp/apk-installer-rs-1001/base.apk`、`pm install-write -S 12774751 1001 base.apk /data/local/tmp/apk-installer-rs-1001/base.apk`、`pm install-commit 1001`，最终 `100% · 成功`。
- **取消安装**：v0.4 假 adb 慢速推送中在 13% 取消 → UI「已取消安装」、`abandon install session 1001: ok=true Success`、暂存清理完成，按钮恢复可点。
- **回退路径**：假 adb 令 `pm install-create` 返回 `Error: Unknown option: -S` → 日志显示 fallback → `Performing Streamed Install / [ 42%] / [100%] / Success` → 安装完成、可启动应用。
- **真实设备上的完整安装（v0.4）**：在用户已连接的 M098FE 上完成端到端真机安装：
  - F-Droid 2.0.3（`org.fdroid.fdroid`，12,774,751 bytes）：安装会话 83268356，日志 `install session 83268356 created: 1 file(s), 12774751 bytes, downgrade=false` → `install org.fdroid.fdroid to adb-87fbd165-UfRctd._adb-tls-connect._tcp: ok (安装成功)`；设备确认 `versionCode=2000053 versionName=2.0.3`、暂存目录已清理；测试后已卸载 F-Droid。
  - 追风（`xdc.sohoad.zephyr.app`，用户截图中的 `Zephyr-v26.12.24-0941_release_17980.apk`，3,532,089 bytes，设备原已安装同版本）：安装会话 1577818733，日志 `... ok (安装成功)`；设备 `lastUpdateTime` 更新为 2026-12-24 11:25:22。
  - 失败复现（修复前旧流程）：真机上 `pm install-write -` 打印 `Success: streamed 12774751 bytes` 后写管道报 `os error 232`；接受子进程成功后 commit 报 `INSTALL_PARSE_FAILED_NOT_APK`；独立测试 `adb shell cat > 文件` 只收到 1135/12,774,751 字节。改为 push+stat 轮询后上述两次真机安装均成功。
- **文件关联**：
  - 在应用设置页点击「关联到本应用」→ 状态显示「已注册为可选打开方式」，四个扩展名亮起；注册表 `HKCU\Software\Classes\APKInstallerRS\shell\open\command` 指向本应用 exe；`Applications\apk-installer-rs.exe\SupportedTypes` 四项齐全。
  - 本机 Androws 模拟器持续占用 `.apk/.apks/.xapk` 的 HKCU 默认值为 `Androws.apk`（`.apkm` 为我们），`AssocQueryStringW` 对 `.apk` 返回空 → UI 如实显示「当前默认 未指定」，并给出右键「打开方式」指引，不篡改 UserChoice。
  - NSIS 安装包静默安装到隔离目录 `D:\DSH\Temp\_nsis_test_install` → 安装钩子写入的注册表命令指向 `…\_nsis_test_install\apk-installer-rs.exe "%1"`，`FriendlyAppName=APK Installer RS`；卸载后 ProgID / Applications / RegisteredApplications / OpenWithProgids 值全部清除，目录删除。
- **单实例打开 APK**：v0.2 release 运行中启动第二个进程并传入 XposedDemo.apk → 第二进程退出，仅保留原窗口，界面从设置页自动切回安装页并显示 Xposed 演示模块。
- **真实无线设备**：v0.2 release 启动后自动探测到 M098FE（无线 · Android 17 · API 37），记录「主力手机」在线；测试后段手机端无线调试离线（`adb mdns services` 已无广播，`adb connect` 超时），应用按退避自动重试并在记录中显示「连接超时…」的失败原因——真实反映了设备离线状态，应用本身未崩溃。

### 开发用假 adb
`scripts/dev/fake_adb.rs`（编译到 `scripts/dev/adb.exe`，仅开发测试，不随发行包发布）：
- 模拟 `version / devices / mdns / getprop / dumpsys package / adb push（分块写入 %TEMP%\\fake_adb_stage 模拟设备端落盘）/ shell stat -c %s / mkdir -p / rm -rf / pm install-create|write|commit|abandon / am start / adb install`。
- 环境变量：`FAKE_ADB_INSTALLED_VC`、`FAKE_ADB_INSTALLED_VN`（模拟已装版本）、`FAKE_ADB_NO_SESSION=1`（回退路径）、`FAKE_ADB_WRITE_DELAY_MS`（push 分块延迟，观察进度/取消）、`FAKE_ADB_ARGV_LOG`（记录 argv，验证 `-d`）。
```powershell
rustc scripts\dev\fake_adb.rs -o scripts\dev\adb.exe
# 临时将 %APPDATA%\ApkInstallerRs\config.json 的 adbPath 指向该 adb.exe，测试后恢复
```

---

## ⚠️ 已知限制与后续路线
- 仅构建/验证 Windows x64；需 WebView2 Runtime。
- 依赖外部 `adb.exe`；多版本 adb 共存时可能互相重启 server。
- **安装进度**：百分比为 `adb push` 期间轮询设备端暂存文件大小得到的实测进度（0–85%），`pm install-write` 与 `pm install-commit` 阶段分别保持当前百分比与固定 90% 直到完成（系统内部校验/优化没有可用的进度 API）；回退 `adb install` 时只有在 adb 输出 `[ xx%]` 时才有百分比，否则为不确定进度条。
- 会话安装需要设备允许向 `/data/local/tmp` 写入暂存文件（标准 adb shell 均可）；若设备不支持 `pm install-create` 会自动回退 `adb install`。完整写入/提交已在真实 M098FE（Android 17）上验证成功（F-Droid 全新安装、追风同版本覆盖重装）；更旧 Android / 特殊 ROM 仍由回退路径兜底。
- **窗口外观**：系统标题栏已关闭，由应用自绘；因此不提供 Windows 11 系统标题栏的 Snap Layouts 悬停菜单，最大化/还原请用自绘按钮或双击标题栏。小窗宽度固定 480、高度自动贴合内容（320–900 夹取），不能手动拖边缩放；完整窗口（1120×740，最小 920×620）可通过四边/四角透明热区或最大化按钮调整大小。
- 取消安装为结束 adb 子进程并尽力 `pm install-abandon`；若取消发生在 commit 阶段，系统可能已开始提交，最终以设备安装结果为准。
- **Xposed 检测**基于标准 `xposedmodule` / `xposedscope` / `assets/xposed_init` 元数据；不支持解析被刻意混淆/运行时动态注册的模块；不检测 Magisk/Zygisk/KernelSU 模块（它们是 zip 包而非 APK）。
- **文件关联**：只写 `HKCU`；Windows 10/11 `UserChoice` 受系统保护，其他应用（如 Androws）可能占用或持续重置默认值——此时本应用注册为「打开方式」可选应用，首次默认需用户在右键「打开方式」或系统默认应用中确认一次。`.apk` 以外的扩展名（.apks/.xapk/.apkm）用户直接双击通常由压缩软件打开，右键「打开方式」可强制用本应用。
- 降级安装需要设备允许（`adb -d`）；部分系统应用/签名不一致/版本回滚保护仍会失败并显示原因。
- `close_after_launch` 默认开：安装并成功启动后 5 秒退出；可在设置关闭。
- 后续：`apkinstaller:` 协议 / Windows 共享目标 / 结果回传、应用与进程管理页、多语言、检查更新、签名信息展示、内置 ADB 协议。

## 📄 许可与致谢
- **GPL-3.0-or-later**，见 `LICENSE`。
- 本项目为原创实现：Rust 后端、AXML / ARSC 解析器、Tauri + React 前后端与界面设计均在本仓库完成（https://github.com/Sohoad/APK-Installer-RS）。
- 感谢 Android platform-tools（adb）、Tauri、React、Rust 社区；Xposed 模块元数据约定来自 Xposed / LSPosed 开源生态。
