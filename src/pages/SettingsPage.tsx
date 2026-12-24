import { useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errText } from "../api";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Switch } from "../components/Switch";
import type {
  AppConfig,
  AppMeta,
  DownloadProgress,
  Notify,
  Snapshot,
  Theme,
} from "../types";
import { formatBytes, formatSpeed } from "../lib/format";

interface Props {
  config: AppConfig | null;
  snapshot: Snapshot | null;
  meta: AppMeta | null;
  notify: Notify;
  refreshAll: () => Promise<void>;
}

function SettingRow({
  title,
  desc,
  icon,
  children,
}: {
  title: string;
  desc?: React.ReactNode;
  icon?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="setting-row">
      {icon ? (
        <div className="setting-icon">
          <Icon name={icon} size={19} />
        </div>
      ) : null}
      <div className="setting-text">
        <div className="setting-title">{title}</div>
        {desc ? <div className="setting-desc">{desc}</div> : null}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

export function SettingsPage({ config, snapshot, meta, notify, refreshAll }: Props) {
  const [adbBusy, setAdbBusy] = useState<string | null>(null);
  const [adbProg, setAdbProg] = useState<DownloadProgress | null>(null);
  const [confirmQuit, setConfirmQuit] = useState(false);

  async function patch(p: Parameters<typeof api.updatePreferences>[0]) {
    try {
      await api.updatePreferences(p);
      await refreshAll();
    } catch (e) {
      notify(errText(e), "error");
    }
  }

  async function autoDetectAdb() {
    setAdbBusy("auto");
    try {
      const res = await api.setAdbPath(null);
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshAll();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setAdbBusy(null);
    }
  }

  async function pickAdb() {
    setAdbBusy("pick");
    try {
      const p = await api.pickAdbFile();
      if (!p) return;
      const res = await api.setAdbPath(p);
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshAll();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setAdbBusy(null);
    }
  }

  async function downloadAdb() {
    if (adbBusy) return;
    setAdbBusy("download");
    setAdbProg({ received: 0, total: null, speedBps: 0, percent: null });
    const un = await listen<DownloadProgress>("adb-download", (e) => setAdbProg(e.payload));
    try {
      const res = await api.downloadPlatformTools();
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshAll();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      un();
      setAdbBusy(null);
      setAdbProg(null);
    }
  }

  async function restartAdb() {
    setAdbBusy("restart");
    try {
      const res = await api.setAdbPath(config?.adbPath ?? null);
      if (res.ok) notify("ADB 服务已重新启动", "success");
      else notify(res.message, "error");
      await refreshAll();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setAdbBusy(null);
    }
  }

  async function quiet(fn: () => Promise<unknown>) {
    try {
      await fn();
    } catch (e) {
      notify(errText(e), "error");
    }
  }

  const theme: Theme = config?.theme ?? "system";
  const adb = snapshot?.adb;

  return (
    <div className="page settings-page">
      <header className="page-head">
        <div>
          <h1>设置</h1>
          <p>外观、安装行为、ADB 路径与无线调试记录</p>
        </div>
      </header>

      <section className="card settings-card">
        <div className="settings-card-head">
          <Icon name="sun" size={18} />
          <span>外观</span>
        </div>
        <SettingRow
          title="主题"
          desc="浅色 / 深色 / 跟随系统。会立即应用并保存。"
          icon="monitor"
        >
          <div className="segmented" role="radiogroup" aria-label="主题">
            {(
              [
                { key: "system", label: "跟随系统", icon: "monitor" },
                { key: "light", label: "浅色", icon: "sun" },
                { key: "dark", label: "深色", icon: "moon" },
              ] as { key: Theme; label: string; icon: string }[]
            ).map((t) => (
              <button
                key={t.key}
                role="radio"
                aria-checked={theme === t.key}
                className={`seg-btn ${theme === t.key ? "active" : ""}`}
                onClick={() => void patch({ theme: t.key })}
              >
                <Icon name={t.icon} size={15} />
                {t.label}
              </button>
            ))}
          </div>
        </SettingRow>
      </section>

      <section className="card settings-card">
        <div className="settings-card-head">
          <Icon name="download" size={18} />
          <span>安装行为</span>
        </div>
        <SettingRow
          title="安装完成后自动启动应用"
          desc="仅在应用声明了可启动的 Activity 时生效。安装成功 1 秒后通过 am start 启动。"
          icon="play"
        >
          <Switch
            checked={config?.autoOpenApp ?? true}
            onChange={(v) => void patch({ autoOpenApp: v })}
            ariaLabel="安装完成后自动启动应用"
          />
        </SettingRow>
        <SettingRow
          title="自动启动后关闭安装器"
          desc="成功启动应用约 5 秒后退出本程序。仅在上一项开启时生效。"
          icon="power"
        >
          <Switch
            checked={config?.closeAfterLaunch ?? true}
            onChange={(v) => void patch({ closeAfterLaunch: v })}
            disabled={!(config?.autoOpenApp ?? true)}
            ariaLabel="自动启动后关闭安装器"
          />
        </SettingRow>
      </section>

      <section className="card settings-card">
        <div className="settings-card-head">
          <Icon name="wifi" size={18} />
          <span>设备与无线调试</span>
        </div>
        <SettingRow
          title="自动重连已保存的无线设备"
          desc="后台按退避间隔（6 秒 → 12 秒 → 24 秒 → 45 秒）重试离线记录；每条记录还可单独关闭“自动重连”。手动断开后会暂停该记录的自动重连，直到再次点击“连接”。"
          icon="refresh"
        >
          <Switch
            checked={config?.autoReconnect ?? true}
            onChange={(v) => void patch({ autoReconnect: v })}
            ariaLabel="自动重连已保存的无线设备"
          />
        </SettingRow>
        <SettingRow
          title="ADB 服务"
          desc={
            adb?.available
              ? `当前使用 adb ${adb.version ?? ""}${adb.serverOk ? "，服务运行中" : "，服务似乎未正常运行"}。`
              : "尚未找到可用的 adb。"
          }
          icon="plug"
        >
          <button
            className="btn sm"
            onClick={restartAdb}
            disabled={adbBusy !== null || !adb?.available}
          >
            {adbBusy === "restart" ? <span className="spin sm" /> : <Icon name="refresh" size={15} />}
            重启 ADB
          </button>
        </SettingRow>
        <SettingRow
          title="记忆的设备记录"
          desc={`已保存 ${config?.devices.length ?? 0} 条无线设备记录。可在“设备”页编辑 IP / 端口、删除或切换自动重连。`}
          icon="save"
        >
          <button className="btn sm" onClick={() => window.dispatchEvent(new CustomEvent("app:navigate", { detail: "devices" }))}>
            <Icon name="devices" size={15} />
            前往设备页
          </button>
        </SettingRow>
      </section>

      <section className="card settings-card">
        <div className="settings-card-head">
          <Icon name="terminal" size={18} />
          <span>ADB 工具</span>
        </div>
        <div className="adb-path-box">
          <div className="adb-path-label">当前 adb.exe 路径</div>
          <div className="adb-path-value mono" title={adb?.path ?? ""}>
            {adb?.path ?? "未找到 — 点击下方“选择 adb.exe”或“下载 platform-tools”"}
          </div>
          {adbProg ? (
            <div className="dl-progress inline">
              <div className="progress slim">
                <div className="progress-fill accent" style={{ width: `${adbProg.percent ?? 0}%` }} />
              </div>
              <div className="dl-meta">
                <span>
                  {formatBytes(adbProg.received)}
                  {adbProg.total ? ` / ${formatBytes(adbProg.total)}` : ""}
                </span>
                <span>{formatSpeed(adbProg.speedBps)}</span>
              </div>
            </div>
          ) : null}
        </div>
        <div className="settings-actions-row">
          <button className="btn sm" onClick={autoDetectAdb} disabled={adbBusy !== null}>
            {adbBusy === "auto" ? <span className="spin sm" /> : <Icon name="search" size={15} />}
            自动探测
          </button>
          <button className="btn sm" onClick={pickAdb} disabled={adbBusy !== null}>
            {adbBusy === "pick" ? <span className="spin sm" /> : <Icon name="folder" size={15} />}
            选择 adb.exe…
          </button>
          <button className="btn sm" onClick={downloadAdb} disabled={adbBusy !== null}>
            {adbBusy === "download" ? <span className="spin sm" /> : <Icon name="download" size={15} />}
            下载 platform-tools
          </button>
        </div>
        <div className="setting-note">
          <Icon name="info" size={14} />
          探测顺序：设置中保存的路径 → 环境变量 <code>ADB</code> → <code>%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe</code> →
          应用数据目录 → <code>PATH</code>。下载源为 Google 官方 platform-tools 压缩包，解压到应用本地数据目录。
        </div>
      </section>

      <section className="card settings-card">
        <div className="settings-card-head">
          <Icon name="info" size={18} />
          <span>关于</span>
        </div>
        <div className="about-grid">
          <div className="about-logo">
            <img src="/logo.png" alt="APK 安装器图标" />
          </div>
          <div className="about-text">
            <div className="about-title">
              APK 安装器 <span className="tag accent">Rust 复刻版 v{meta?.version ?? "0.1.0"}</span>
            </div>
            <div className="about-desc">
              <a
                href="#"
                onClick={(e) => {
                  e.preventDefault();
                  void quiet(() => api.openUrl("https://github.com/Paving-Base/APK-Installer"));
                }}
              >
                Paving-Base/APK-Installer
              </a>{" "}
              的 Rust 重写版本：Tauri v2 + React 界面，APK / 分包解析完全由内置的纯 Rust
              AXML/ARSC 解析器完成（不依赖 aapt）。按需求移除了 WSA 管理，强化了无线调试设备的记录、状态显示与 IP 自动推测。
            </div>
            <div className="about-meta">
              <div>
                <span className="muted">配置文件</span>
                <span className="mono break">{meta?.configPath ?? "—"}</span>
              </div>
              <div>
                <span className="muted">日志目录</span>
                <span className="mono break">{meta?.logDir ?? "—"}</span>
              </div>
            </div>
          </div>
        </div>
        <div className="settings-actions-row">
          <button className="btn sm" onClick={() => void quiet(() => api.openLogsFolder())}>
            <Icon name="folder" size={15} /> 打开日志目录
          </button>
          <button className="btn sm" onClick={() => void quiet(() => api.openConfigFolder())}>
            <Icon name="folder" size={15} /> 打开配置目录
          </button>
          <button
            className="btn sm"
            onClick={() => void quiet(() => api.openUrl("https://github.com/Paving-Base/APK-Installer"))}
          >
            <Icon name="external" size={15} /> 原项目 GitHub
          </button>
          <span className="grow" />
          <button className="btn sm danger-ghost" onClick={() => setConfirmQuit(true)}>
            <Icon name="power" size={15} /> 退出应用
          </button>
        </div>
      </section>

      <Modal
        open={confirmQuit}
        title="退出 APK 安装器？"
        onClose={() => setConfirmQuit(false)}
        width={420}
        footer={
          <>
            <button className="btn" onClick={() => setConfirmQuit(false)}>
              取消
            </button>
            <button className="btn danger" onClick={() => void api.quitApp()}>
              <Icon name="power" size={15} /> 退出
            </button>
          </>
        }
      >
        <div className="confirm-text">
          退出后后台设备监控会停止，也不会再自动重连无线设备；已保存的设备记录不会丢失。
        </div>
      </Modal>
    </div>
  );
}
