import { useEffect, useMemo, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errText } from "../api";
import { AdbRepairBanner } from "../components/AdbRepairBanner";
import { ConnectionGuideModal } from "../components/ConnectionGuide";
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
import { compareAppVersions, compareVersionNames, type VersionCmp } from "../lib/version";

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
  /** Compact mini-installer layout (default when opened by double-clicking an APK). */
  compact?: boolean;
  /** Switch between compact (true) and full (false) window layout. */
  onSetCompact?: (compact: boolean) => void;
}

type InstallUiStatus = "idle" | "installing" | "success" | "error" | "cancelled";
type VersionRelation = "not_installed" | "outdated" | "same" | "newer" | "unknown" | "checking";
type VerdictTone = "ok" | "info" | "warn" | "danger" | "muted";

interface Verdict {
  tone: VerdictTone;
  title: string;
  desc: string;
}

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
  compact = false,
  onSetCompact,
}: Props) {
  const [loadingApk, setLoadingApk] = useState(false);
  const [apkError, setApkError] = useState<string | null>(null);
  const [url, setUrl] = useState("");
  const [downloading, setDownloading] = useState(false);
  const [downloadProg, setDownloadProg] = useState<DownloadProgress | null>(null);

  const [selectedSerial, setSelectedSerial] = useState<string | null>(null);
  const [deviceMenuOpen, setDeviceMenuOpen] = useState(false);

  const [installed, setInstalled] = useState<InstalledPackage | null>(null);
  const [installedError, setInstalledError] = useState<string | null>(null);
  const [checkingInstalled, setCheckingInstalled] = useState(false);
  const [installedTick, setInstalledTick] = useState(0);

  const [installStatus, setInstallStatus] = useState<InstallUiStatus>("idle");
  const [installMessage, setInstallMessage] = useState("");
  const [installPercent, setInstallPercent] = useState<number | null>(null);
  const [installStage, setInstallStage] = useState("");
  const [logs, setLogs] = useState<string[]>([]);
  const [showLogs, setShowLogs] = useState(false);
  const [launching, setLaunching] = useState(false);
  const [lastResult, setLastResult] = useState<InstallResult | null>(null);

  const [showDetails, setShowDetails] = useState(false);
  const [guideOpen, setGuideOpen] = useState(false);

  const logBoxRef = useRef<HTMLDivElement>(null);
  const compactRef = useRef<HTMLDivElement>(null);
  const installing = installStatus === "installing";

  // Compact window: measure the natural content height and ask the backend to
  // resize the window to exactly fit it (no blank area below the content).
  useEffect(() => {
    if (!compact) return;
    const el = compactRef.current;
    if (!el) return;
    let last = -1;
    let raf = 0;
    const schedule = () => {
      window.cancelAnimationFrame(raf);
      raf = window.requestAnimationFrame(() => {
        const tb = document.querySelector(".titlebar")?.getBoundingClientRect().height ?? 36;
        const content = el.getBoundingClientRect().height;
        const desired = Math.ceil(tb + content);
        if (desired > 0 && Math.abs(desired - last) >= 1) {
          last = desired;
          void api.setCompactHeight(desired).catch(() => {});
        }
      });
    };
    schedule();
    const ro = new ResizeObserver(schedule);
    ro.observe(el);
    window.addEventListener("resize", schedule);
    return () => {
      window.cancelAnimationFrame(raf);
      ro.disconnect();
      window.removeEventListener("resize", schedule);
    };
  }, [compact]);

  // In the compact window every non-interactive area (cards, text, blank space)
  // acts as a drag surface so the frameless window can be moved from anywhere.
  function handleCompactMouseDown(e: React.MouseEvent) {
    if (e.button !== 0) return;
    const target = e.target as Element | null;
    if (target && target.closest("button, a, input, select, textarea, [data-no-drag]")) return;
    e.preventDefault();
    void getCurrentWindow().startDragging().catch(() => {});
  }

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
        setInstallPercent(p.percent ?? null);
        setInstallStage(p.stage ?? "");
      } else if (p.status === "success") {
        setInstallStatus("success");
        setInstallMessage(p.message);
        setInstallPercent(100);
        setInstallStage("done");
        setInstalledTick((t) => t + 1);
        void refreshSnapshot();
      } else if (p.status === "error") {
        setInstallStatus("error");
        setInstallMessage(p.message);
        setInstallPercent(null);
        setInstallStage("error");
        setShowLogs(true);
      } else if (p.status === "cancelled") {
        setInstallStatus("cancelled");
        setInstallMessage(p.message);
        setInstallPercent(null);
        setInstallStage("cancelled");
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

  // ── external package replacement (Open with / file association / CLI) ──
  useEffect(() => {
    if (installStatus === "installing") return;
    setInstallStatus("idle");
    setInstallMessage("");
    setInstallPercent(null);
    setInstallStage("");
    setLogs([]);
    setShowLogs(false);
    setLastResult(null);
    setInstalled(null);
    setInstalledError(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [apk]);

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
  // Only re-run when the APK, the selected serial or the refresh tick changes
  // (not on every snapshot poll), so the device is not queried every 1.8s.
  useEffect(() => {
    let cancelled = false;
    if (!apk || !selectedSerial || !selectedDevice) {
      setInstalled(null);
      setInstalledError(null);
      setCheckingInstalled(false);
      return;
    }
    setCheckingInstalled(true);
    setInstalledError(null);
    api
      .getInstalledPackage(selectedSerial, apk.packageName)
      .then((r) => {
        if (cancelled) return;
        setInstalled(r);
        setCheckingInstalled(false);
      })
      .catch((e) => {
        if (cancelled) return;
        setInstalled(null);
        setInstalledError(errText(e));
        setCheckingInstalled(false);
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [apk, selectedSerial, selectedDevice?.serial, installedTick]);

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
      setInstallPercent(null);
      setInstallStage("");
      setLogs([]);
      setShowLogs(false);
      setLastResult(null);
      setInstalled(null);
      setInstalledError(null);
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
      setInstallPercent(null);
      setInstallStage("");
      setLogs([]);
      setInstalled(null);
      setInstalledError(null);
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
    setInstallPercent(0);
    setInstallStage("create");
    setLogs([]);
    setShowLogs(true);
    setLastResult(null);
    try {
      const res = await api.installApk(selectedSerial);
      setLastResult(res);
      setInstallMessage(res.message);
      if (res.ok) {
        setInstallStatus("success");
        setInstallPercent(100);
        setInstallStage("done");
        setInstalledTick((t) => t + 1);
        notify(res.launched ? "安装成功，已启动应用" : "安装成功", "success");
        void refreshSnapshot();
      } else if (res.cancelled) {
        setInstallStatus("cancelled");
        setInstallPercent(null);
        notify("已取消安装", "info");
      } else {
        setInstallStatus("error");
        setInstallPercent(null);
        setShowLogs(true);
        notify(res.message, "error");
        setInstalledTick((t) => t + 1);
      }
    } catch (e) {
      const msg = errText(e);
      setInstallStatus("error");
      setInstallMessage(msg);
      setInstallPercent(null);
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
        .catch(() => notify("复制失败，请手动选择复制", "error"));
    } else {
      notify("当前环境不支持剪贴板", "error");
    }
  }

  // ── version comparison against the selected device ──
  const blocked = !!(apk && selectedDevice?.sdk != null && apk.minSdk > selectedDevice.sdk);
  // Compare versionCode first; when both codes are equal, fall back to a natural
  // comparison of versionName (e.g. 26.12.24-1129 > 26.12.23-1350 even though
  // both use versionCode 17980).
  const versionRelation: VersionCmp | null =
    apk && installed
      ? compareAppVersions(
          { versionCode: apk.versionCode, versionName: apk.versionName },
          { versionCode: installed.versionCode, versionName: installed.versionName },
        )
      : null;
  const codeDelta = apk && installed ? apk.versionCode - installed.versionCode : 0;
  const relation: VersionRelation = !selectedDevice
    ? "unknown"
    : checkingInstalled
      ? "checking"
      : installedError
        ? "unknown"
        : !installed
          ? "not_installed"
          : !apk
            ? "unknown"
            : (versionRelation ?? "same");
  const deviceName = selectedDevice
    ? selectedDevice.model || selectedDevice.serial
    : selectedAnyDevice?.model || selectedSerial || "设备";

  const verdict: Verdict = (() => {
    if (!apk) return { tone: "muted", title: "", desc: "" };
    if (!selectedDevice)
      return { tone: "muted", title: "等待设备", desc: "没有在线的 Android 设备。请先在“设备管理”中连接设备。" };
    if (blocked && selectedDevice.sdk != null)
      return {
        tone: "danger",
        title: "设备版本不兼容",
        desc: `设备 Android API ${selectedDevice.sdk} 低于应用要求的最低 API ${apk.minSdk}，无法安装。`,
      };
    if (checkingInstalled)
      return {
        tone: "info",
        title: "正在比对设备上的版本…",
        desc: `正在读取 ${deviceName} 上 ${apk.packageName} 的安装状态与版本信息。`,
      };
    if (installedError)
      return {
        tone: "warn",
        title: "未能读取设备上的安装信息",
        desc: `${installedError}。仍可尝试安装，实际结果以设备返回为准。`,
      };
    if (!installed)
      return {
        tone: "info",
        title: "设备上未安装此应用",
        desc: `将全新安装 v${apk.versionName}（versionCode ${apk.versionCode}）到 ${deviceName}。`,
      };
    const haveName = installed.versionName ? `v${installed.versionName}` : "未知版本名";
    if (relation === "outdated" && codeDelta > 0)
      return {
        tone: "ok",
        title: "发现新版本，可更新",
        desc: `设备已安装 ${haveName}（versionCode ${installed.versionCode}），低于安装包的 v${apk.versionName}（${apk.versionCode}），共高 ${codeDelta} 个 versionCode。将升级并保留数据。`,
      };
    if (relation === "outdated")
      return {
        tone: "ok",
        title: "发现新版本，可更新",
        desc: `设备上的版本名较旧（${haveName} → v${apk.versionName}），versionCode 相同（${apk.versionCode}）。将升级并保留数据。`,
      };
    if (relation === "same")
      return {
        tone: "ok",
        title: "版本相同，可重新安装",
        desc: `设备上的版本与安装包一致（${haveName}，versionCode ${installed.versionCode}），将覆盖安装并保留数据。`,
      };
    if (codeDelta === 0)
      return {
        tone: "warn",
        title: "设备上的版本更新，将降级安装",
        desc: `设备上的版本名较新（${haveName} → 安装包 v${apk.versionName}），versionCode 相同（${apk.versionCode}）。将使用 adb -d 允许降级覆盖并保留数据；个别系统或签名限制可能导致失败。`,
      };
    return {
      tone: "warn",
      title: "设备上的版本更高，将降级安装",
      desc: `设备已安装 ${haveName}（versionCode ${installed.versionCode}），高于安装包的 v${apk.versionName}（${apk.versionCode}）。将使用 adb -d 允许降级覆盖并保留数据；个别系统或签名限制可能导致失败。`,
    };
  })();

  const verb =
    relation === "outdated"
      ? "更新"
      : relation === "same"
        ? "重新安装"
        : relation === "newer"
          ? "降级安装"
          : "安装";
  const idleAction: "install" | "update" | "reinstall" | "downgrade" =
    relation === "outdated"
      ? "update"
      : relation === "same"
        ? "reinstall"
        : relation === "newer"
          ? "downgrade"
          : "install";
  const canInstall = !!apk && !!selectedDevice && !blocked && !checkingInstalled && !installing;
  const primaryIcon =
    installStatus === "installing"
      ? "clock"
      : idleAction === "install"
        ? "download"
        : idleAction === "update"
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
          : verb;

  const statusTitle =
    installStatus === "success"
      ? "安装完成"
      : installStatus === "error"
        ? "安装失败"
        : installStatus === "cancelled"
          ? "已取消安装"
          : installStatus === "installing"
            ? `正在${verb} ${apk?.appName ?? ""}`
            : `${verb} ${apk?.appName ?? ""}`;

  const relationLabel: Record<VersionRelation, string> = {
    not_installed: "未安装",
    outdated: "可更新",
    same: "版本相同",
    newer: codeDelta < 0 ? "设备版本更高" : "设备版本更新",
    unknown: "未知",
    checking: "比对中",
  };
  const verdictIcon =
    verdict.tone === "ok"
      ? "check"
      : verdict.tone === "info"
        ? "info"
        : verdict.tone === "muted"
          ? "info"
          : "alert";

  const progressWidth =
    installStatus === "success" || installStatus === "error"
      ? "100%"
      : installPercent != null
        ? `${Math.min(100, Math.max(0, installPercent))}%`
        : undefined;
  const progressText = installing
    ? installPercent != null
      ? `${Math.round(installPercent)}%${installStage === "commit" ? " · 完成中" : installStage === "create" ? " · 准备中" : ""}`
      : "安装中"
    : installStatus === "success"
      ? "100% · 成功"
      : installStatus === "error"
        ? "失败"
        : installStatus === "cancelled"
          ? "已取消"
          : "";

  // ── Compact "mini installer" window (default for double-clicked APKs) ──
  if (compact) {
    const compactVerdict = (() => {
      if (!apk) return "";
      if (!selectedDevice) return "请连接设备，或展开完整窗口管理设备";
      if (blocked && selectedDevice.sdk != null)
        return `设备 API ${selectedDevice.sdk} 低于 minSdk ${apk.minSdk}，无法安装`;
      if (checkingInstalled) return "正在读取设备上的安装状态与版本…";
      if (installedError) return `无法读取安装状态：${installedError}`;
      if (!installed) return `将全新安装 v${apk.versionName}（${apk.versionCode}）到 ${deviceName}`;
      const have = installed.versionName ? `v${installed.versionName}` : "未知版本名";
      if (relation === "outdated")
        return codeDelta > 0
          ? `${have}（${installed.versionCode}）→ v${apk.versionName}（${apk.versionCode}），保留数据升级`
          : `版本名较新：${have} → v${apk.versionName}（versionCode 相同 ${apk.versionCode}），保留数据升级`;
      if (relation === "same") return `版本一致（${installed.versionCode}），将覆盖安装并保留数据`;
      return codeDelta < 0
        ? `设备 ${have}（${installed.versionCode}）更高，将用 adb -d 降级覆盖并保留数据`
        : `版本名较旧：${have} → v${apk.versionName}（versionCode 相同 ${apk.versionCode}），将用 adb -d 降级覆盖并保留数据`;
    })();

    return (
      <div className="compact-shell" ref={compactRef} onMouseDown={handleCompactMouseDown}>
        {apkError ? (
          <div className="banner err compact-banner">
            <Icon name="alert" size={16} />
            <div className="banner-text">
              <strong>无法打开安装包</strong>
              <span>{apkError}</span>
            </div>
            <button className="icon-btn" onClick={() => setApkError(null)} aria-label="关闭提示">
              <Icon name="x" size={14} />
            </button>
          </div>
        ) : null}

        <AdbRepairBanner
          compact
          adb={snapshot?.adb}
          notify={notify}
          onRepaired={async () => {
            await refreshSnapshot();
            await refreshConfig();
          }}
        />

        {loadingApk || (!apk && !apkError) ? (
          <div className="compact-state">
            <div className="big-spinner" />
            <div>
              <div className="compact-state-title">正在解析安装包…</div>
              <div className="compact-state-sub">读取 AndroidManifest 与资源表</div>
            </div>
          </div>
        ) : !apk ? (
          <div className="compact-state column">
            <Icon name="package" size={36} strokeWidth={1.5} />
            <div className="compact-state-title">还没有打开安装包</div>
            <div className="compact-state-sub">选择一个 APK，或展开完整窗口使用拖拽 / 下载安装。</div>
            <div className="compact-empty-actions">
              <button className="btn primary" onClick={pickFile}>
                <Icon name="folder" size={15} /> 选择应用
              </button>
              <button className="btn" onClick={() => onSetCompact?.(false)}>
                <Icon name="expand" size={15} /> 展开完整窗口
              </button>
            </div>
          </div>
        ) : (
          <div className="compact-body">
            <div className="compact-app">
              <div className="compact-icon">
                {apk.iconDataUrl ? (
                  <img src={apk.iconDataUrl} alt={`${apk.appName} 图标`} />
                ) : (
                  <span>{(apk.appName || "A").slice(0, 1).toUpperCase()}</span>
                )}
              </div>
              <div className="compact-app-info">
                <div className="compact-name-row">
                  <span className="compact-name" title={apk.appName}>
                    {apk.appName}
                  </span>
                  {apk.xposed ? (
                    <span className="tag module compact-tag-pill">
                      <Icon name="sparkles" size={11} />
                      {apk.xposed.kind === "legacy" ? "旧版 Xposed" : "Xposed 模块"}
                    </span>
                  ) : null}
                  {apk.isBundle ? <span className="tag accent compact-tag-pill">分包 · {apk.splits.length + 1}</span> : null}
                </div>
                <div className="compact-pkg" title={apk.packageName}>
                  {apk.packageName}
                </div>
                <div className="compact-ver">
                  v{apk.versionName} <em>（versionCode {apk.versionCode}）</em> · {formatBytes(apk.packageSize)} · minSdk{" "}
                  {apk.minSdk}
                </div>
              </div>
            </div>

            {apk.xposed ? (
              <div className="module-brief compact-module-brief">
                <Icon name="sparkles" size={12} />
                <span>
                  {apk.xposed.kind === "legacy" ? "旧版 Xposed 模块（assets/xposed_init）" : "Xposed / LSPosed 兼容模块"}
                  {apk.xposed.description ? ` · ${apk.xposed.description}` : ""}
                  {apk.xposed.scope.length > 0 ? ` · 作用域 ${apk.xposed.scope.length} 个应用` : ""}
                </span>
              </div>
            ) : null}

            <div className="compact-compare">
              <div className="compact-row">
                <span className="ck">当前设备</span>
                <span className="cv">
                  {selectedDevice ? (
                    <>
                      <strong>{deviceName}</strong>
                      <span className="muted">
                        {" "}
                        · {selectedDevice.wireless ? "无线" : "USB"}
                        {selectedDevice.androidVersion ? ` · Android ${selectedDevice.androidVersion}` : ""}
                        {selectedDevice.sdk ? ` · API ${selectedDevice.sdk}` : ""}
                      </span>
                    </>
                  ) : (
                    <span className="muted">未连接设备</span>
                  )}
                </span>
                <span className={`compact-online ${selectedDevice ? "on" : ""}`}>
                  <span className={`status-dot ${selectedDevice ? "ok" : "muted"}`} />
                  {selectedDevice ? "在线" : "离线"}
                </span>
              </div>
              <div className="compact-row">
                <span className="ck">安装包</span>
                <span className="cv">
                  <strong>v{apk.versionName}</strong>
                  <span className="mono muted"> ({apk.versionCode})</span>
                </span>
                <span className="compact-note">本安装包</span>
              </div>
              <div className="compact-row">
                <span className="ck">设备已装</span>
                <span className="cv">
                  {checkingInstalled ? (
                    <span className="muted">正在读取…</span>
                  ) : installedError ? (
                    <span className="text-warn">未知（读取失败）</span>
                  ) : installed ? (
                    <>
                      <strong>{installed.versionName ? `v${installed.versionName}` : "未知版本名"}</strong>
                      <span className="mono muted"> ({installed.versionCode})</span>
                    </>
                  ) : (
                    <span className="muted">未安装</span>
                  )}
                </span>
                <span className={`compare-result cr-${relation}`}>{relationLabel[relation]}</span>
              </div>
            </div>

            <div className={`verdict compact-verdict v-${verdict.tone}`}>
              <span className="verdict-icon">
                <Icon name={verdictIcon} size={14} />
              </span>
              <div className="verdict-text">
                <strong>{verdict.title}</strong>
                <span>{compactVerdict}</span>
              </div>
            </div>

            <div className="compact-actions">
              {installing ? (
                <button className="btn danger lg grow" onClick={cancelInstall}>
                  <Icon name="stop" size={16} />
                  取消安装
                </button>
              ) : (
                <button className="btn primary lg grow" onClick={handleInstall} disabled={!canInstall}>
                  <Icon name={primaryIcon} size={18} />
                  {primaryLabel}
                </button>
              )}
              {installStatus === "success" && apk.launchableActivity ? (
                <button className="btn lg" onClick={launchInstalled} disabled={!selectedDevice || launching}>
                  <Icon name="play" size={16} />
                  {launching ? "启动中…" : "启动应用"}
                </button>
              ) : null}
            </div>

            {installStatus !== "idle" ? (
              <div className="compact-progress">
                <div className="progress-row">
                  <div className={`progress ${installing && installPercent == null ? "indeterminate" : ""}`}>
                    <div
                      className={`progress-fill ${
                        installStatus === "success"
                          ? "ok"
                          : installStatus === "error" || installStatus === "cancelled"
                            ? "err"
                            : "accent"
                      }`}
                      style={{ width: progressWidth }}
                    />
                  </div>
                  <span className={`progress-label st-${installStatus}`}>{progressText}</span>
                </div>
                <div className="install-message compact-message">{installMessage}</div>
              </div>
            ) : null}

            {installStatus === "success" ? (
              <div className="success-note compact-success">
                <Icon name="check" size={15} />
                {apk.appName} 已安装到 {deviceName}
                {lastResult?.launched ? "，并已启动。" : "。"}
              </div>
            ) : null}
          </div>
        )}

        <footer className="compact-foot">
          <span>
            <Icon name="info" size={13} /> 双击 APK 打开时使用简约小窗
          </span>
          <button className="link-btn" onClick={() => onSetCompact?.(false)}>
            查看权限、模块详情与日志 <Icon name="chevronRight" size={13} />
          </button>
        </footer>
      </div>
    );
  }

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

      <AdbRepairBanner
        adb={snapshot?.adb}
        notify={notify}
        onRepaired={async () => {
          await refreshSnapshot();
          await refreshConfig();
        }}
      />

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
            支持 <code>.apk</code> <code>.apk.1</code> <code>.apk.1s</code>（微信接收文件） <code>.apks</code>{" "}
            <code>.xapk</code> <code>.apkm</code> ·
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
            解析在本机完成，不上传任何文件。安装通过 ADB 执行。也可在“设置”中把 APK 关联到本应用直接打开。
          </div>
        </div>
      ) : (
        <div className="install-stack">
          {/* ── concise package summary ── */}
          <section className="card app-card brief-card">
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
                  {apk.xposed ? (
                    <span className="tag module" title="检测到 Xposed / LSPosed 模块声明">
                      <Icon name="sparkles" size={12} />
                      {apk.xposed.kind === "legacy" ? "旧版 Xposed 模块" : "Xposed 模块"}
                    </span>
                  ) : null}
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
                <div className="app-brief">
                  <span>
                    v{apk.versionName} <em>（versionCode {apk.versionCode}）</em>
                  </span>
                  <span className="sep">·</span>
                  <span>{formatBytes(apk.packageSize)}</span>
                  <span className="sep">·</span>
                  <span>minSdk {apk.minSdk}</span>
                </div>
                {apk.xposed ? (
                  <div className="module-brief">
                    <Icon name="sparkles" size={13} />
                    <span>
                      {apk.xposed.kind === "legacy"
                        ? "旧版 Xposed 模块（assets/xposed_init）"
                        : "Xposed / LSPosed 兼容模块"}
                      {apk.xposed.description ? ` · ${apk.xposed.description}` : ""}
                      {apk.xposed.scope.length > 0 ? ` · 作用域 ${apk.xposed.scope.length} 个应用` : ""}
                    </span>
                  </div>
                ) : null}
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
                <button
                  className="btn ghost sm"
                  onClick={() => onSetCompact?.(true)}
                  title="收起为简约小窗模式"
                >
                  <Icon name="collapse" size={15} />
                  小窗
                </button>
              </div>
            </div>
          </section>

          {/* ── device comparison + install action ── */}
          <section className="card action-card">
            <div className="action-head compact">
              <div className={`action-icon ${installStatus === "success" ? "ok" : installStatus === "error" ? "err" : ""}`}>
                <Icon
                  name={
                    installStatus === "success"
                      ? "check"
                      : installStatus === "error"
                        ? "alert"
                        : idleAction === "install"
                          ? "download"
                          : idleAction === "update"
                            ? "sparkles"
                            : "refresh"
                  }
                  size={22}
                />
              </div>
              <div className="action-titles">
                <div className="action-title">{statusTitle}</div>
              </div>
            </div>

            <div className="compare-card">
              <div className="compare-row">
                <span className="compare-k">当前设备</span>
                <span className="compare-v">
                  {selectedDevice ? (
                    <>
                      <strong>{deviceName}</strong>
                      <span className="muted">
                        {" "}
                        · {selectedDevice.wireless ? "无线" : "USB"}
                        {selectedDevice.androidVersion ? ` · Android ${selectedDevice.androidVersion}` : ""}
                        {selectedDevice.sdk ? ` · API ${selectedDevice.sdk}` : ""}
                      </span>
                    </>
                  ) : (
                    <span className="muted">未连接设备</span>
                  )}
                </span>
              </div>
              <div className="compare-row">
                <span className="compare-k">安装包版本</span>
                <span className="compare-v">
                  <strong>v{apk.versionName}</strong>
                  <span className="mono muted"> versionCode {apk.versionCode}</span>
                </span>
              </div>
              <div className="compare-row">
                <span className="compare-k">设备已安装</span>
                <span className="compare-v">
                  {checkingInstalled ? (
                    <span className="muted">正在读取…</span>
                  ) : installedError ? (
                    <span className="text-warn">未知（读取失败）</span>
                  ) : installed ? (
                    <>
                      <strong>{installed.versionName ? `v${installed.versionName}` : "未知版本名"}</strong>
                      <span className="mono muted"> versionCode {installed.versionCode}</span>
                      {relation === "outdated" ? (
                        codeDelta > 0 ? (
                          <span className="delta up">安装包高 {codeDelta} 个 versionCode</span>
                        ) : (
                          <span className="delta up">版本名较新 · versionCode 相同</span>
                        )
                      ) : relation === "newer" ? (
                        codeDelta < 0 ? (
                          <span className="delta down">安装包低 {-codeDelta} 个 versionCode</span>
                        ) : (
                          <span className="delta down">版本名较旧 · versionCode 相同</span>
                        )
                      ) : null}
                    </>
                  ) : (
                    <span className="muted">未安装</span>
                  )}
                </span>
                <span className={`compare-result cr-${relation}`}>{relationLabel[relation]}</span>
              </div>
            </div>

            {verdict.title ? (
              <div className={`verdict v-${verdict.tone}`}>
                <span className="verdict-icon">
                  <Icon name={verdictIcon} size={15} />
                </span>
                <div className="verdict-text">
                  <strong>{verdict.title}</strong>
                  <span>{verdict.desc}</span>
                </div>
              </div>
            ) : null}

            {!selectedDevice ? (
              <div className="connect-cta">
                <div className="connect-cta-text">
                  <Icon name="phone" size={16} />
                  <span>
                    {snapshot?.adb && !snapshot.adb.available
                      ? "先完成上方 ADB 环境安装，再连接设备。"
                      : "没有在线设备？USB 调试与无线调试（Android 11+）的分步操作可以跟着引导完成。"}
                  </span>
                </div>
                <button className="btn sm" onClick={() => setGuideOpen(true)}>
                  <Icon name="info" size={15} /> 连接引导
                </button>
              </div>
            ) : null}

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
                <button className="btn primary lg grow" onClick={handleInstall} disabled={!canInstall}>
                  <Icon name={primaryIcon} size={18} />
                  {primaryLabel}
                </button>
              )}
              {installStatus === "success" && apk.launchableActivity ? (
                <button className="btn lg" onClick={launchInstalled} disabled={!selectedDevice || launching}>
                  <Icon name="play" size={16} />
                  {launching ? "启动中…" : "启动应用"}
                </button>
              ) : null}
            </div>

            {installStatus !== "idle" ? (
              <div className="install-progress-block">
                <div className="progress-row">
                  <div className={`progress ${installing && installPercent == null ? "indeterminate" : ""}`}>
                    <div
                      className={`progress-fill ${
                        installStatus === "success"
                          ? "ok"
                          : installStatus === "error" || installStatus === "cancelled"
                            ? "err"
                            : "accent"
                      }`}
                      style={{ width: progressWidth }}
                    />
                  </div>
                  <span className={`progress-label st-${installStatus}`}>{progressText}</span>
                </div>
                <div className="install-message">{installMessage}</div>
                {logs.length > 0 || lastResult?.output?.length ? (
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
                流式安装：<code>pm install-create → install-write → install-commit</code>（逐字节进度）；设备不支持时回退{" "}
                <code>adb install -r -t</code>
                {relation === "newer" ? "，降级时追加 -d" : ""}
              </span>
            </div>
          </section>
        </div>
      )}

      {/* details modal */}
      <Modal
        open={showDetails && !!apk}
        title={apk ? `${apk.appName} · 安装包详情` : ""}
        subtitle={apk ? apk.packagePath : undefined}
        onClose={() => setShowDetails(false)}
        width={680}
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

            {/* Xposed / LSPosed module detection */}
            {apk.xposed ? (
              <>
                <div className="section-label" style={{ marginTop: 18 }}>
                  <Icon name="sparkles" size={15} /> Xposed / LSPosed 模块检测
                </div>
                <div className="module-panel">
                  <div className="detail-grid">
                    <DetailRow label="模块类型">
                      {apk.xposed.kind === "legacy" ? "旧版 Xposed 模块（仅 assets/xposed_init）" : "Xposed 模块（LSPosed / LSPatch 兼容）"}
                    </DetailRow>
                    <DetailRow label="声明方式">
                      {apk.xposed.declared ? "AndroidManifest 中 xposedmodule=true" : "未声明 xposedmodule"}
                      {apk.xposed.hasInitAsset ? " + assets/xposed_init" : ""}
                    </DetailRow>
                    {apk.xposed.description ? <DetailRow label="模块描述">{apk.xposed.description}</DetailRow> : null}
                    {apk.xposed.minVersion ? (
                      <DetailRow label="最低框架版本">xposedminversion = {apk.xposed.minVersion}</DetailRow>
                    ) : null}
                    <DetailRow label="初始化入口">
                      {apk.xposed.initEntries.length ? (
                        <div className="code-list">
                          {apk.xposed.initEntries.map((c) => (
                            <code key={c}>{c}</code>
                          ))}
                        </div>
                      ) : (
                        <span className="muted">未在 assets/xposed_init 中列出入口类</span>
                      )}
                    </DetailRow>
                    <DetailRow label={`作用域（${apk.xposed.scope.length}）`}>
                      {apk.xposed.scope.length ? (
                        <div className="perm-chips">
                          {apk.xposed.scope.map((p) => (
                            <span className="perm-chip mono" key={p} title={p}>
                              {p}
                            </span>
                          ))}
                        </div>
                      ) : (
                        <span className="muted">未声明作用域（xposedscope），或为动态作用域</span>
                      )}
                    </DetailRow>
                  </div>
                  <div className="module-hint">
                    该 APK 声明为 Xposed 模块。如果设备未安装 Xposed / LSPosed 等框架，安装后通常不会产生效果，也没有可启动的界面。
                  </div>
                </div>
              </>
            ) : (
              <div className="module-none">
                <Icon name="info" size={14} /> 未检测到 Xposed / LSPosed 模块声明（无 xposedmodule 元数据，无 assets/xposed_init）。
              </div>
            )}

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

            <div className="section-label" style={{ marginTop: 18 }}>
              <Icon name="shield" size={15} /> 权限（{apk.permissions.length}）
            </div>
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
              {apk.permissions.length === 0 ? <div className="muted">该应用未声明任何权限。</div> : null}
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

      <ConnectionGuideModal
        open={guideOpen}
        onClose={() => setGuideOpen(false)}
        onOpenDevices={() => onNavigate("devices")}
      />
    </div>
  );
}
