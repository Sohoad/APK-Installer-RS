import { useEffect, useMemo, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api, errText } from "../api";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import type {
  ApkInfo,
  AppConfig,
  DownloadProgress,
  InstallResult,
  InstallStatePayload,
  InstalledPackage,
  Notify,
  PageKey,
  Snapshot,
} from "../types";
import { formatBytes, formatSpeed, baseName, dedupeDevices } from "../lib/format";
import { friendlyPermission } from "../lib/permissions";

interface Props {
  snapshot: Snapshot | null;
  config: AppConfig | null;
  apk: ApkInfo | null;
  setApk: (a: ApkInfo | null) => void;
  notify: Notify;
  onNavigate: (p: PageKey) => void;
  droppedFile: { path: string; nonce: number } | null;
  refreshSnapshot: () => Promise<Snapshot>;
  refreshConfig: () => Promise<void>;
}

type InstallUiStatus = "idle" | "installing" | "success" | "error" | "cancelled";

function DetailRow({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="detail-row">
      <div className="detail-k">{label}</div>
      <div className="detail-v">{children}</div>
    </div>
  );
}

export function InstallPage({
  snapshot,
  config,
  apk,
  setApk,
  notify,
  onNavigate,
  droppedFile,
  refreshSnapshot,
  refreshConfig,
}: Props) {
  const [loadingApk, setLoadingApk] = useState(false);
  const [apkError, setApkError] = useState<string | null>(null);
  const [url, setUrl] = useState("");
  const [downloading, setDownloading] = useState(false);
  const [downloadProg, setDownloadProg] = useState<DownloadProgress | null>(null);

  const [selectedSerial, setSelectedSerial] = useState<string | null>(null);
  const [deviceMenuOpen, setDeviceMenuOpen] = useState(false);

  const [installed, setInstalled] = useState<InstalledPackage | null>(null);
  const [checkingInstalled, setCheckingInstalled] = useState(false);
  const [installedTick, setInstalledTick] = useState(0);

  const [installStatus, setInstallStatus] = useState<InstallUiStatus>("idle");
  const [installMessage, setInstallMessage] = useState("");
  const [logs, setLogs] = useState<string[]>([]);
  const [showLogs, setShowLogs] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [lastResult, setLastResult] = useState<InstallResult | null>(null);

  const [showPerms, setShowPerms] = useState(false);
  const [showDetails, setShowDetails] = useState(false);

  const logBoxRef = useRef<HTMLDivElement>(null);
  const installing = installStatus === "installing";

  const onlineDevices = useMemo(
    () => dedupeDevices(snapshot?.devices ?? []).filter((d) => d.online),
    [snapshot?.devices],
  );
  const selectedDevice = onlineDevices.find((d) => d.serial === selectedSerial) ?? null;
  const selectedAnyDevice = snapshot?.devices.find((d) => d.serial === selectedSerial) ?? null;

  // ── event listeners ──
  useEffect(() => {
    let u1: UnlistenFn | undefined;
    let u2: UnlistenFn | undefined;
    let alive = true;
    listen<{ line: string }>("install-log", (e) => {
      setLogs((prev) => [...prev.slice(-299), e.payload.line]);
    }).then((fn) => (u1 = fn));
    listen<InstallStatePayload>("install-state", (e) => {
      const p = e.payload;
      if (p.status === "installing") {
        setInstallStatus("installing");
        setInstallMessage(p.message);
      } else if (p.status === "success") {
        setInstallStatus("success");
        setInstallMessage(p.message);
        setInstalledTick((t) => t + 1);
        void refreshSnapshot();
      } else if (p.status === "error") {
        setInstallStatus("error");
        setInstallMessage(p.message);
        setShowLogs(true);
      } else if (p.status === "cancelled") {
        setInstallStatus("cancelled");
        setInstallMessage(p.message);
      }
    }).then((fn) => (u2 = fn));
    return () => {
      alive = false;
      void alive;
      u1?.();
      u2?.();
    };
  }, [refreshSnapshot]);

  // ── dropped files from App ──
  useEffect(() => {
    if (droppedFile?.path) {
      void openFile(droppedFile.path);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [droppedFile?.nonce]);

  // ── keep selected device valid; prefer the remembered last device ──
  useEffect(() => {
    if (onlineDevices.length === 0) {
      if (selectedSerial !== null) setSelectedSerial(null);
      return;
    }
    if (selectedSerial && onlineDevices.some((d) => d.serial === selectedSerial)) return;
    const preferred = config?.lastDevice
      ? onlineDevices.find((d) => d.serial === config.lastDevice)
      : undefined;
    setSelectedSerial(preferred ? preferred.serial : onlineDevices[0].serial);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snapshot?.devices, config?.lastDevice]);

  useEffect(() => {
    if (selectedSerial) {
      api.setLastDevice(selectedSerial).catch(() => {});
    }
  }, [selectedSerial]);

  // ── query installed version of the selected app on the selected device ──
  useEffect(() => {
    let cancelled = false;
    if (!apk || !selectedSerial || !selectedDevice) {
      setInstalled(null);
      setCheckingInstalled(false);
      return;
    }
    setCheckingInstalled(true);
    api
      .getInstalledPackage(selectedSerial, apk.packageName)
      .then((r) => {
        if (cancelled) return;
        setInstalled(r);
        setCheckingInstalled(false);
      })
      .catch(() => {
        if (cancelled) return;
        setInstalled(null);
        setCheckingInstalled(false);
      });
    return () => {
      cancelled = true;
    };
  }, [apk, selectedSerial, selectedDevice, installedTick]);

  // ── auto scroll install log ──
  useEffect(() => {
    const el = logBoxRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [logs, showLogs]);

  // ── actions ──
  async function openFile(path: string) {
    if (installStatus === "installing") {
      notify("安装进行中，暂不能更换安装包", "info");
      return;
    }
    setLoadingApk(true);
    setApkError(null);
    try {
      const info = await api.inspectApk(path);
      setApk(info);
      setInstallStatus("idle");
      setInstallMessage("");
      setLogs([]);
      setShowLogs(false);
      setLastResult(null);
      setInstalled(null);
      if (info.warnings?.length) {
        notify(`安装包已解析，但有 ${info.warnings.length} 条提示（可在“详情”中查看）`, "info");
      }
    } catch (e) {
      setApk(null);
      setApkError(errText(e));
    } finally {
      setLoadingApk(false);
    }
  }

  async function pickFile() {
    if (installing) return;
    try {
      const p = await api.pickApkFile();
      if (p) await openFile(p);
    } catch (e) {
      notify(errText(e), "error");
    }
  }

  async function downloadFromUrl() {
    const u = url.trim();
    if (!u) {
      notify("请输入 APK 下载地址", "info");
      return;
    }
    if (downloading || installing) return;
    setDownloading(true);
    setDownloadProg({ received: 0, total: null, speedBps: 0, percent: null });
    setApkError(null);
    const un = await listen<DownloadProgress>("download-progress", (e) => setDownloadProg(e.payload));
    try {
      const info = await api.downloadApk(u);
      setApk(info);
      setUrl("");
      setInstallStatus("idle");
      setInstallMessage("");
      setLogs([]);
      setInstalled(null);
      notify("下载完成并解析成功", "success");
    } catch (e) {
      setApkError(errText(e));
    } finally {
      un();
      setDownloading(false);
      setDownloadProg(null);
    }
  }

  async function handleInstall() {
    if (!apk || !selectedSerial || installing || !selectedDevice) return;
    if (selectedDevice.sdk != null && apk.minSdk > selectedDevice.sdk) return;
    setInstallStatus("installing");
    setInstallMessage("正在准备安装…");
    setLogs([]);
    setShowLogs(true);
    setLastResult(null);
    try {
      const res = await api.installApk(selectedSerial);
      setLastResult(res);
      setInstallMessage(res.message);
      if (res.ok) {
        setInstallStatus("success");
        setInstalledTick((t) => t + 1);
        notify(res.launched ? "安装成功，已启动应用" : "安装成功", "success");
        void refreshSnapshot();
      } else if (res.cancelled) {
        setInstallStatus("cancelled");
        notify("已取消安装", "info");
      } else {
        setInstallStatus("error");
        setShowLogs(true);
        notify(res.message, "error");
        setInstalledTick((t) => t + 1);
      }
    } catch (e) {
      const msg = errText(e);
      setInstallStatus("error");
      setInstallMessage(msg);
      setShowLogs(true);
      notify(msg, "error");
    }
  }

  async function cancelInstall() {
    try {
      const ok = await api.cancelInstall();
      if (ok) notify("正在取消安装…", "info");
    } catch (e) {
      notify(errText(e), "error");
    }
  }

  async function launchInstalled() {
    if (!apk || !selectedSerial || launching) return;
    setLaunching(true);
    try {
      const res = await api.launchApp(selectedSerial, apk.packageName, apk.launchableActivity);
      if (res.ok) notify("已发送启动请求", "success");
      else notify(res.message, "error");
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setLaunching(false);
    }
  }

  function copyText(text: string, what: string) {
    if (navigator.clipboard?.writeText) {
      navigator.clipboard
        .writeText(text)
        .then(() => notify(`已复制${what}`, "success"))
        .catch(() => notify(`复制失败，请手动选择复制`, "error"));
    } else {
      notify("当前环境不支持剪贴板", "error");
    }
  }

  // ── derived install action ──
  const blocked = !!(apk && selectedDevice?.sdk != null && apk.minSdk > selectedDevice.sdk);
  const action: "install" | "update" | "reinstall" =
    !installed || !apk
      ? "install"
      : installed.versionCode < apk.versionCode
        ? "update"
        : "reinstall";
  const canInstall = !!apk && !!selectedDevice && !blocked && !checkingInstalled && !installing;
  const primaryIcon =
    installStatus === "installing"
      ? "clock"
      : action === "install"
        ? "download"
        : action === "update"
          ? "sparkles"
          : "refresh";
  const primaryLabel = installing
    ? "安装中…"
    : blocked
      ? "设备版本不兼容"
      : !selectedDevice
        ? "等待设备"
        : checkingInstalled
          ? "检查中…"
          : action === "install"
            ? "安装"
            : action === "update"
              ? "更新"
              : "重新安装";
  const deviceName = selectedDevice
    ? selectedDevice.model || selectedDevice.serial
    : selectedAnyDevice?.model || selectedSerial || "设备";

  const statusTitle =
    installStatus === "success"
      ? "安装完成"
      : installStatus === "error"
        ? "安装失败"
        : installStatus === "cancelled"
          ? "已取消安装"
          : action === "install"
            ? `安装 ${apk?.appName ?? ""}`
            : action === "update"
              ? `更新 ${apk?.appName ?? ""}`
              : `重新安装 ${apk?.appName ?? ""}`;

  const statusSub = (() => {
    if (!apk) return "";
    if (blocked && selectedDevice?.sdk != null)
      return `设备 Android API ${selectedDevice.sdk} 低于应用要求的最低 API ${apk.minSdk}，无法安装。`;
    if (!selectedDevice) return "没有在线的 Android 设备。请先在“设备管理”中连接设备。";
    if (checkingInstalled) return "正在检查设备上已安装的版本…";
    if (action === "install")
      return `设备上未安装此应用，将安装到 ${deviceName}${selectedDevice.androidVersion ? `（Android ${selectedDevice.androidVersion}）` : ""}。`;
    if (action === "update")
      return `设备上已安装 v${installed?.versionName ?? installed?.versionCode}（versionCode ${installed?.versionCode}），将升级到 v${apk.versionName}（${apk.versionCode}）。`;
    return `设备上已安装 ${installed?.versionName ?? installed?.versionCode}（versionCode ${installed?.versionCode}），将覆盖安装并保留应用数据。`;
  })();

  return (
    <div className="page install-page">
      <header className="page-head">
        <div>
          <h1>安装应用</h1>
          <p>把 APK 安装到已连接的 Android 设备 · 纯 Rust 解析，无需 aapt</p>
        </div>
        <div className="head-actions">
          <div className="device-picker-wrap">
            <button
              className={`device-picker ${selectedDevice ? "" : "empty"}`}
              onClick={() => setDeviceMenuOpen((v) => !v)}
              aria-haspopup="listbox"
              aria-expanded={deviceMenuOpen}
            >
              <span className={`status-dot ${selectedDevice ? "ok" : onlineDevices.length ? "ok" : "muted"}`} />
              <span className="dp-text">
                <span className="dp-main">
                  {selectedDevice ? selectedDevice.model || selectedDevice.serial : "未连接设备"}
                </span>
                <span className="dp-sub">
                  {selectedDevice
                    ? `${selectedDevice.wireless ? "无线" : "USB"}${
                        selectedDevice.androidVersion ? ` · Android ${selectedDevice.androidVersion}` : ""
                      }${selectedDevice.sdk ? ` · API ${selectedDevice.sdk}` : ""}`
                    : onlineDevices.length
                      ? "点击选择设备"
                      : "点击管理设备"}
                </span>
              </span>
              <Icon name="chevronDown" size={16} />
            </button>
            {deviceMenuOpen ? (
              <>
                <div className="menu-scrim" onClick={() => setDeviceMenuOpen(false)} />
                <div className="device-menu" role="listbox">
                  <div className="menu-title">选择安装目标</div>
                  {onlineDevices.length === 0 ? (
                    <div className="menu-empty">没有检测到在线设备</div>
                  ) : (
                    onlineDevices.map((d) => (
                      <button
                        key={d.serial}
                        className={`device-menu-item ${d.serial === selectedSerial ? "selected" : ""}`}
                        onClick={() => {
                          setSelectedSerial(d.serial);
                          setDeviceMenuOpen(false);
                        }}
                      >
                        <span className="dmi-icon">
                          <Icon name={d.wireless ? "wifi" : "usb"} size={18} />
                        </span>
                        <span className="dmi-text">
                          <span className="dmi-title">{d.model || d.serial}</span>
                          <span className="dmi-sub">
                            {d.serial}
                            {d.androidVersion ? ` · Android ${d.androidVersion}` : ""}
                            {d.sdk ? ` · API ${d.sdk}` : ""}
                          </span>
                        </span>
                        {d.serial === selectedSerial ? <Icon name="check" size={16} /> : null}
                      </button>
                    ))
                  )}
                  <button
                    className="menu-foot"
                    onClick={() => {
                      setDeviceMenuOpen(false);
                      onNavigate("devices");
                    }}
                  >
                    <Icon name="settings" size={15} />
                    管理设备 / 添加无线设备
                  </button>
                </div>
              </>
            ) : null}
          </div>
          {!apk ? (
            <button className="btn" onClick={pickFile} disabled={loadingApk}>
              <Icon name="file" size={16} />
              选择应用
            </button>
          ) : null}
        </div>
      </header>

      {apkError ? (
        <div className="banner err">
          <Icon name="alert" size={18} />
          <div className="banner-text">
            <strong>无法打开安装包</strong>
            <span>{apkError}</span>
          </div>
          {!apk ? (
            <button className="btn sm" onClick={pickFile}>
              重新选择
            </button>
          ) : (
            <button className="icon-btn" onClick={() => setApkError(null)} aria-label="关闭提示">
              <Icon name="x" size={16} />
            </button>
          )}
        </div>
      ) : null}

      {loadingApk ? (
        <div className="card loading-card">
          <div className="big-spinner" />
          <div>
            <div className="loading-title">正在解析安装包…</div>
            <div className="loading-sub">读取 AndroidManifest、资源表与图标，大文件或分包包可能需要几秒</div>
          </div>
        </div>
      ) : !apk ? (
        <div className="drop-card">
          <div className="drop-art">
            <div className="drop-art-glow" />
            <div className="drop-art-tile">
              <Icon name="package" size={56} strokeWidth={1.5} />
            </div>
            <div className="drop-art-badge">
              <Icon name="download" size={20} />
            </div>
          </div>
          <h2>选择或拖入安装包</h2>
          <p className="drop-desc">
            支持 <code>.apk</code> <code>.apks</code> <code>.xapk</code> <code>.apkm</code> ·
            自动解析应用名、图标、权限、SDK 与分包信息
          </p>
          <div className="drop-actions">
            <button className="btn primary lg" onClick={pickFile}>
              <Icon name="folder" size={18} />
              选择应用
            </button>
          </div>
          {config?.lastApkPath ? (
            <button className="last-apk" onClick={() => openFile(config.lastApkPath as string)}>
              <Icon name="clock" size={14} />
              继续上次：{baseName(config.lastApkPath)}
            </button>
          ) : null}
          <div className="url-row">
            <div className="url-input-wrap">
              <Icon name="globe" size={16} />
              <input
                className="input bare"
                placeholder="或粘贴 APK 下载地址（https://…）"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void downloadFromUrl();
                }}
                disabled={downloading}
                spellCheck={false}
              />
            </div>
            <button className="btn" onClick={downloadFromUrl} disabled={downloading || !url.trim()}>
              {downloading ? (
                <>
                  <span className="spin sm" />
                  下载中…
                </>
              ) : (
                "下载并解析"
              )}
            </button>
          </div>
          {downloading && downloadProg ? (
            <div className="dl-progress">
              <div className="progress slim">
                <div
                  className="progress-fill accent"
                  style={{
                    width: `${downloadProg.percent ?? 0}%`,
                    transition: downloadProg.percent == null ? "none" : undefined,
                  }}
                />
              </div>
              <div className="dl-meta">
                <span>
                  {formatBytes(downloadProg.received)}
                  {downloadProg.total ? ` / ${formatBytes(downloadProg.total)}` : ""}
                </span>
                <span>
                  {downloadProg.percent != null ? `${downloadProg.percent.toFixed(0)}% · ` : ""}
                  {formatSpeed(downloadProg.speedBps)}
                </span>
              </div>
            </div>
          ) : null}
          <div className="drop-foot">
            <Icon name="shield" size={14} />
            解析在本机完成，不上传任何文件。安装通过 ADB 执行。
          </div>
        </div>
      ) : (
        <div className="install-grid">
          <section className="card app-card">
            <div className="app-top">
              <div className="app-icon">
                {apk.iconDataUrl ? (
                  <img src={apk.iconDataUrl} alt={`${apk.appName} 图标`} />
                ) : (
                  <span>{(apk.appName || "A").slice(0, 1).toUpperCase()}</span>
                )}
              </div>
              <div className="app-info">
                <div className="app-title-row">
                  <h2>{apk.appName}</h2>
                  {apk.isBundle ? (
                    <span className="tag accent">分包 · {apk.splits.length + 1} 个 APK</span>
                  ) : null}
                </div>
                <div className="app-package">
                  <span>{apk.packageName}</span>
                  <button
                    className="icon-btn tiny"
                    onClick={() => copyText(apk.packageName, "包名")}
                    title="复制包名"
                  >
                    <Icon name="copy" size={14} />
                  </button>
                </div>
                <div className="chips">
                  <span className="chip strong">v{apk.versionName}</span>
                  <span className="chip">versionCode {apk.versionCode}</span>
                  <span className="chip">minSdk {apk.minSdk}</span>
                  <span className="chip">targetSdk {apk.targetSdk}</span>
                </div>
              </div>
              <div className="app-side-actions">
                <button className="btn ghost sm" onClick={pickFile} disabled={installing}>
                  <Icon name="refresh" size={15} />
                  更换
                </button>
                <button className="btn ghost sm" onClick={() => setShowDetails(true)}>
                  <Icon name="info" size={15} />
                  详情
                </button>
              </div>
            </div>

            <div className="app-meta-grid">
              <div className="meta-item">
                <span className="meta-k">安装包大小</span>
                <span className="meta-v">{formatBytes(apk.packageSize)}</span>
              </div>
              <div className="meta-item">
                <span className="meta-k">支持架构</span>
                <span className="meta-v">{apk.abis.length ? apk.abis.join(" · ") : "通用"}</span>
              </div>
              <div className="meta-item">
                <span className="meta-k">启动入口</span>
                <span className="meta-v mono" title={apk.launchableActivity ?? ""}>
                  {apk.launchableActivity ? apk.launchableActivity.split("/").pop() : "无"}
                </span>
              </div>
              <div className="meta-item">
                <span className="meta-k">安装位置</span>
                <span className="meta-v">设备用户空间（ADB）</span>
              </div>
            </div>

            <div className="perm-block">
              <div className="perm-head">
                <span className="section-label">
                  <Icon name="shield" size={15} />
                  权限
                </span>
                <span className="perm-count">{apk.permissions.length} 项</span>
                {apk.permissions.length > 3 ? (
                  <button className="link-btn" onClick={() => setShowPerms(true)}>
                    查看全部
                    <Icon name="chevronRight" size={14} />
                  </button>
                ) : null}
              </div>
              <div className="perm-chips">
                {apk.permissions.slice(0, 3).map((p) => (
                  <span key={p} className="perm-chip" title={p}>
                    {friendlyPermission(p)}
                  </span>
                ))}
                {apk.permissions.length > 3 ? (
                  <button className="perm-chip more" onClick={() => setShowPerms(true)}>
                    +{apk.permissions.length - 3}
                  </button>
                ) : null}
                {apk.permissions.length === 0 ? (
                  <span className="muted small">该应用未声明权限</span>
                ) : null}
              </div>
            </div>
          </section>

          <section className="card action-card">
            <div className="action-head">
              <div className={`action-icon ${installStatus === "success" ? "ok" : installStatus === "error" ? "err" : ""}`}>
                <Icon
                  name={
                    installStatus === "success"
                      ? "check"
                      : installStatus === "error"
                        ? "alert"
                        : action === "install"
                          ? "download"
                          : action === "update"
                            ? "sparkles"
                            : "refresh"
                  }
                  size={24}
                />
              </div>
              <div className="action-titles">
                <div className="action-title">{statusTitle}</div>
                <div className={`action-sub ${blocked ? "danger" : ""}`}>{statusSub}</div>
              </div>
            </div>

            {blocked ? (
              <div className="banner warn inner">
                <Icon name="alert" size={16} />
                <div className="banner-text">
                  <span>
                    设备 SDK {selectedDevice?.sdk} 低于 <code>minSdk {apk.minSdk}</code>，安装会被系统拒绝。
                  </span>
                </div>
              </div>
            ) : null}

            <div className="action-buttons">
              {installing ? (
                <button className="btn danger lg" onClick={cancelInstall}>
                  <Icon name="stop" size={16} />
                  取消安装
                </button>
              ) : (
                <button
                  className="btn primary lg grow"
                  onClick={handleInstall}
                  disabled={!canInstall}
                >
                  <Icon name={primaryIcon} size={18} />
                  {primaryLabel}
                </button>
              )}
              {installStatus === "success" && apk.launchableActivity ? (
                <button
                  className="btn lg"
                  onClick={launchInstalled}
                  disabled={!selectedDevice || launching}
                >
                  <Icon name="play" size={16} />
                  {launching ? "启动中…" : "启动应用"}
                </button>
              ) : null}
            </div>

            {installStatus !== "idle" ? (
              <div className="install-progress-block">
                <div className="progress-row">
                  <div className={`progress ${installing ? "indeterminate" : ""}`}>
                    <div
                      className={`progress-fill ${
                        installStatus === "success"
                          ? "ok"
                          : installStatus === "error" || installStatus === "cancelled"
                            ? "err"
                            : "accent"
                      }`}
                      style={{
                        width: installStatus === "success" || installStatus === "error" ? "100%" : undefined,
                      }}
                    />
                  </div>
                  <span className={`progress-label st-${installStatus}`}>
                    {installing ? "正在安装" : installStatus === "success" ? "成功" : installStatus === "error" ? "失败" : "已取消"}
                  </span>
                </div>
                <div className="install-message">{installMessage}</div>
                {(logs.length > 0 || lastResult?.output?.length) ? (
                  <div className="log-head">
                    <span>
                      <Icon name="terminal" size={14} /> 安装日志（{logs.length || lastResult?.output.length || 0}）
                    </span>
                    <button className="link-btn" onClick={() => setShowLogs((v) => !v)}>
                      {showLogs ? "收起" : "展开"}
                    </button>
                  </div>
                ) : null}
                {showLogs ? (
                  <div className="log-box" ref={logBoxRef}>
                    {(logs.length ? logs : lastResult?.output ?? []).map((l, i) => (
                      <div key={i} className="log-line">
                        {l}
                      </div>
                    ))}
                  </div>
                ) : null}
              </div>
            ) : null}

            {installStatus === "success" ? (
              <div className="success-note">
                <Icon name="check" size={15} />
                {apk.appName} 已安装到 {deviceName}
                {lastResult?.launched ? "，并已在设备上启动。" : "。"}
              </div>
            ) : null}

            <div className="action-foot">
              <span className="foot-item">
                <Icon name="info" size={13} />
                使用 <code>adb install -r -t</code>
                {apk.isBundle ? " / install-multiple" : ""}（保留数据、允许测试包）
              </span>
            </div>
          </section>
        </div>
      )}

      {/* permissions modal */}
      <Modal
        open={showPerms && !!apk}
        title={apk ? `${apk.appName} 的权限` : ""}
        subtitle={apk ? `共 ${apk.permissions.length} 项 · 来自 AndroidManifest.xml` : undefined}
        onClose={() => setShowPerms(false)}
        width={560}
      >
        {apk ? (
          <>
            <div className="perm-list">
              {apk.permissions.map((p, i) => (
                <div className="perm-row" key={p}>
                  <span className="perm-idx">{i + 1}</span>
                  <div className="perm-text">
                    <div className="perm-name">{friendlyPermission(p)}</div>
                    <div className="perm-raw">{p}</div>
                  </div>
                </div>
              ))}
              {apk.permissions.length === 0 ? (
                <div className="muted">该应用未声明任何权限。</div>
              ) : null}
            </div>
            {apk.features.length > 0 ? (
              <>
                <div className="section-label" style={{ marginTop: 18 }}>
                  <Icon name="sparkles" size={15} /> 硬件 / 软件特性
                </div>
                <div className="perm-chips" style={{ marginTop: 8 }}>
                  {apk.features.map((f) => (
                    <span key={f} className="perm-chip" title={f}>
                      {f.replace("android.hardware.", "").replace("android.software.", "")}
                    </span>
                  ))}
                </div>
              </>
            ) : null}
          </>
        ) : null}
      </Modal>

      {/* details modal */}
      <Modal
        open={showDetails && !!apk}
        title={apk ? `${apk.appName} · 安装包详情` : ""}
        subtitle={apk ? apk.packagePath : undefined}
        onClose={() => setShowDetails(false)}
        width={640}
      >
        {apk ? (
          <div className="details-body">
            <div className="detail-grid">
              <DetailRow label="应用名称">{apk.appName}</DetailRow>
              <DetailRow label="包名">
                <span className="mono">{apk.packageName}</span>
              </DetailRow>
              <DetailRow label="版本">
                {apk.versionName} <span className="muted">（versionCode {apk.versionCode}）</span>
              </DetailRow>
              <DetailRow label="SDK">
                minSdk {apk.minSdk} · targetSdk {apk.targetSdk}
                {apk.compileSdk ? ` · compileSdk ${apk.compileSdk}` : ""}
              </DetailRow>
              <DetailRow label="启动组件">
                <span className="mono">{apk.launchableActivity ?? "无"}</span>
              </DetailRow>
              <DetailRow label="支持架构">{apk.abis.length ? apk.abis.join(", ") : "未包含原生库"}</DetailRow>
              <DetailRow label="权限 / 特性">
                {apk.permissions.length} 项权限 · {apk.features.length} 项特性
              </DetailRow>
              <DetailRow label="安装包大小">
                {formatBytes(apk.packageSize)}
                {apk.isBundle ? `（base APK ${formatBytes(apk.baseSize)}）` : ""}
              </DetailRow>
              <DetailRow label="原始文件">
                <span className="mono break">{apk.packagePath}</span>
                <button
                  className="link-btn"
                  onClick={() => api.revealApkFolder(apk.packagePath).catch((e) => notify(errText(e), "error"))}
                >
                  <Icon name="folder" size={13} /> 打开所在文件夹
                </button>
              </DetailRow>
              {apk.isBundle ? (
                <DetailRow label="Base APK">
                  <span className="mono break">{apk.basePath}</span>
                </DetailRow>
              ) : null}
            </div>

            {apk.isBundle && apk.splits.length > 0 ? (
              <>
                <div className="section-label" style={{ marginTop: 18 }}>
                  <Icon name="package" size={15} /> 分包列表（{apk.splits.length} 个 split + 1 个 base）
                </div>
                <div className="split-table">
                  <div className="split-row split-head">
                    <span>文件名</span>
                    <span>split 名称</span>
                    <span>大小</span>
                  </div>
                  <div className="split-row">
                    <span className="mono">{baseName(apk.basePath)}</span>
                    <span className="muted">base</span>
                    <span>{formatBytes(apk.baseSize)}</span>
                  </div>
                  {apk.splits.map((s) => (
                    <div className="split-row" key={s.path}>
                      <span className="mono">{s.name}</span>
                      <span className="mono muted">{s.splitName || "—"}</span>
                      <span>{formatBytes(s.size)}</span>
                    </div>
                  ))}
                </div>
              </>
            ) : null}

            {apk.warnings.length > 0 ? (
              <>
                <div className="section-label" style={{ marginTop: 18 }}>
                  <Icon name="alert" size={15} /> 解析提示
                </div>
                <div className="warn-list">
                  {apk.warnings.map((w, i) => (
                    <div key={i}>{w}</div>
                  ))}
                </div>
              </>
            ) : null}

            <div className="detail-note">
              <Icon name="shield" size={15} />
              以上信息由内置的纯 Rust AXML / ARSC 解析器直接读取自安装包，不依赖 aapt，也不进行签名校验。
            </div>
          </div>
        ) : null}
      </Modal>
    </div>
  );
}
