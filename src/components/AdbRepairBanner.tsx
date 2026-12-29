import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errText } from "../api";
import type { DownloadProgress, Notify, Snapshot } from "../types";
import { formatBytes, formatSpeed } from "../lib/format";
import { Icon } from "./Icons";

interface Props {
  adb: Snapshot["adb"] | undefined;
  notify: Notify;
  /** Called after a successful install so the caller can refresh snapshot/config. */
  onRepaired: () => void | Promise<void>;
  /** Optional: choose an already-downloaded adb.exe manually. */
  onPickAdb?: () => void;
  picking?: boolean;
  compact?: boolean;
}

/**
 * Shown wherever ADB is required when the local environment is missing or the
 * ADB server cannot start. One click downloads Google's official
 * platform-tools, extracts them into the app data directory, switches the app
 * to that adb.exe and restarts ADB — no admin rights / manual PATH needed.
 */
export function AdbRepairBanner({ adb, notify, onRepaired, onPickAdb, picking, compact = false }: Props) {
  const [busy, setBusy] = useState(false);
  const [prog, setProg] = useState<DownloadProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const unRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    return () => {
      unRef.current?.();
      unRef.current = null;
    };
  }, []);

  if (!adb) return null;
  const missing = !adb.available;
  const serviceIssue = adb.available && !adb.serverOk;
  if (!missing && !serviceIssue) return null;

  async function repair() {
    if (busy) return;
    setBusy(true);
    setError(null);
    setProg({ received: 0, total: null, speedBps: 0, percent: null });
    try {
      unRef.current?.();
      const un = await listen<DownloadProgress>("adb-download", (e) => setProg(e.payload));
      unRef.current = un;
      const res = await api.downloadPlatformTools();
      if (res.ok) {
        notify(res.message, "success");
      } else {
        setError(res.message);
        notify(res.message, "error");
      }
      await onRepaired();
    } catch (e) {
      const msg = errText(e);
      setError(msg);
      notify(msg, "error");
    } finally {
      unRef.current?.();
      unRef.current = null;
      setBusy(false);
      setProg(null);
    }
  }

  const title = missing ? "缺少 ADB 环境，无法安装或连接设备" : "ADB 服务未正常运行";
  const desc = missing
    ? adb.error || "未检测到可用的 adb.exe。可一键自动安装 ADB 环境，无需手动配置。"
    : adb.error || "已找到 adb.exe，但 ADB 服务未能正常启动。可修复 ADB 环境（重新安装 platform-tools）。";

  return (
    <div className={`card adb-banner missing adb-repair-banner ${compact ? "compact" : ""}`}>
      <div className="adb-banner-icon">
        <Icon name="plug" size={22} />
      </div>
      <div className="adb-banner-text">
        <div className="adb-banner-title">{title}</div>
        <div className="adb-banner-desc">{desc}</div>
        <div className="adb-repair-hint">
          {missing
            ? "点击「安装 ADB 环境」会下载 Google 官方 platform-tools 并解压到应用数据目录，随后自动切换到新 adb 并启动 ADB 服务（不需要管理员权限，也不用改 PATH）。"
            : "点击「修复 ADB 环境」会重新下载并安装 platform-tools，再切换并重启 ADB 服务。"}
        </div>
        {busy && prog ? (
          <div className="dl-progress inline">
            <div className="progress slim">
              <div
                className={`progress-fill accent ${prog.percent == null ? "indeterminate" : ""}`}
                style={prog.percent != null ? { width: `${prog.percent}%` } : undefined}
              />
            </div>
            <div className="dl-meta">
              <span>
                {formatBytes(prog.received)}
                {prog.total ? ` / ${formatBytes(prog.total)}` : ""}
                {prog.percent != null ? ` · ${prog.percent.toFixed(0)}%` : ""}
              </span>
              <span>{formatSpeed(prog.speedBps)}</span>
            </div>
          </div>
        ) : null}
        {error ? (
          <div className="adb-repair-error">
            <Icon name="alert" size={14} /> 安装失败：{error}（请检查网络后重试，或选择已下载的 adb.exe）
          </div>
        ) : null}
      </div>
      <div className="adb-banner-actions">
        <button className="btn sm primary" onClick={repair} disabled={busy || !!picking}>
          {busy ? (
            <>
              <span className="spin sm" /> 正在安装 ADB 环境…
            </>
          ) : (
            <>
              <Icon name="download" size={15} /> {missing ? "安装 ADB 环境" : "修复 ADB 环境"}
            </>
          )}
        </button>
        {onPickAdb && !compact ? (
          <button className="btn sm" onClick={onPickAdb} disabled={busy || !!picking}>
            {picking ? <span className="spin sm" /> : <Icon name="folder" size={15} />}
            选择 adb.exe
          </button>
        ) : null}
      </div>
    </div>
  );
}
