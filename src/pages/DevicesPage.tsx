import { useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errText } from "../api";
import { AddDeviceModal, type AddDeviceInitial } from "../components/AddDeviceModal";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { RecordCard } from "../components/RecordCard";
import type {
  AppConfig,
  DownloadProgress,
  MdnsService,
  Notify,
  RecordView,
  Snapshot,
} from "../types";
import { dedupeDevices, formatBytes, formatSpeed, isOnlineState, stateLabel } from "../lib/format";

interface Props {
  snapshot: Snapshot | null;
  config: AppConfig | null;
  notify: Notify;
  refreshSnapshot: () => Promise<Snapshot>;
  refreshConfig: () => Promise<void>;
}

const DIRECT_INITIAL: AddDeviceInitial = { mode: "direct" };

export function DevicesPage({ snapshot, config, notify, refreshSnapshot, refreshConfig }: Props) {
  const [refreshing, setRefreshing] = useState(false);
  const [addOpen, setAddOpen] = useState(false);
  const [addInitial, setAddInitial] = useState<AddDeviceInitial>(DIRECT_INITIAL);
  const [addKey, setAddKey] = useState(0);

  const [adbDownloading, setAdbDownloading] = useState(false);
  const [adbProg, setAdbProg] = useState<DownloadProgress | null>(null);
  const [pickingAdb, setPickingAdb] = useState(false);
  const [restartingAdb, setRestartingAdb] = useState(false);

  const [rememberBusy, setRememberBusy] = useState<string | null>(null);
  const [mdnsBusy, setMdnsBusy] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<RecordView | null>(null);
  const [deleting, setDeleting] = useState(false);

  const adb = snapshot?.adb;
  const devices = useMemo(
    () => dedupeDevices(snapshot?.devices ?? []),
    [snapshot?.devices],
  );
  const records = snapshot?.records ?? [];
  const mdns = snapshot?.mdns ?? [];

  async function refresh() {
    if (refreshing) return;
    setRefreshing(true);
    try {
      await api.refreshDevices();
      await refreshSnapshot();
      await refreshConfig();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setTimeout(() => setRefreshing(false), 350);
    }
  }

  function openAddDirect() {
    setAddInitial({ ...DIRECT_INITIAL });
    setAddKey((k) => k + 1);
    setAddOpen(true);
  }

  function useForPair(m: MdnsService) {
    setAddInitial({ mode: "pair", host: m.host, port: String(m.port) });
    setAddKey((k) => k + 1);
    setAddOpen(true);
  }

  async function setDefault(serial: string) {
    try {
      await api.setLastDevice(serial);
      await refreshConfig();
      notify("已设为当前安装设备", "success");
    } catch (e) {
      notify(errText(e), "error");
    }
  }

  async function remember(serial: string) {
    if (rememberBusy) return;
    setRememberBusy(serial);
    try {
      const res = await api.rememberDevice(serial);
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setRememberBusy(null);
    }
  }

  async function connectMdns(m: MdnsService) {
    const key = `${m.host}:${m.port}`;
    if (mdnsBusy) return;
    setMdnsBusy(key);
    try {
      const res = await api.connectManual(m.host, m.port, null);
      if (res.ok) notify(`已连接 ${res.message.replace(/^已连接\s*/, "")}`.replace(/^已连接\s*$/, "已连接"), "success");
      else notify(res.message, "error");
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setMdnsBusy(null);
    }
  }

  async function pickAdb() {
    if (pickingAdb) return;
    setPickingAdb(true);
    try {
      const p = await api.pickAdbFile();
      if (!p) return;
      const res = await api.setAdbPath(p);
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshConfig();
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setPickingAdb(false);
    }
  }

  async function restartAdb() {
    if (restartingAdb) return;
    setRestartingAdb(true);
    try {
      const res = await api.setAdbPath(config?.adbPath ?? null);
      if (res.ok) notify("ADB 服务已重新启动", "success");
      else notify(res.message, "error");
      await refreshConfig();
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setRestartingAdb(false);
    }
  }

  async function downloadAdb() {
    if (adbDownloading) return;
    setAdbDownloading(true);
    setAdbProg({ received: 0, total: null, speedBps: 0, percent: null });
    const un = await listen<DownloadProgress>("adb-download", (e) => setAdbProg(e.payload));
    try {
      const res = await api.downloadPlatformTools();
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      await refreshConfig();
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      un();
      setAdbDownloading(false);
      setAdbProg(null);
    }
  }

  async function confirmDelete() {
    if (!deleteTarget || deleting) return;
    setDeleting(true);
    try {
      const res = await api.deleteRecord(deleteTarget.id);
      if (res.ok) notify(res.message, "success");
      else notify(res.message, "error");
      setDeleteTarget(null);
      await refreshSnapshot();
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setDeleting(false);
    }
  }

  const onlineCount = devices.filter((d) => d.online).length;

  return (
    <div className="page devices-page">
      <header className="page-head">
        <div>
          <h1>设备</h1>
          <p>自动探测已连接的 ADB 设备，并记住你连接过的无线调试设备</p>
        </div>
        <div className="head-actions">
          <button className="btn" onClick={refresh} disabled={refreshing}>
            <Icon name="refresh" size={16} className={refreshing ? "spin" : ""} />
            刷新
          </button>
          <button className="btn primary" onClick={openAddDirect}>
            <Icon name="plus" size={16} />
            添加设备
          </button>
        </div>
      </header>

      {/* ADB status */}
      {!snapshot ? (
        <div className="card adb-banner">
          <span className="spin" />
          <div className="adb-banner-text">正在读取 ADB 状态…</div>
        </div>
      ) : !adb?.available ? (
        <div className="card adb-banner missing">
          <div className="adb-banner-icon">
            <Icon name="plug" size={22} />
          </div>
          <div className="adb-banner-text">
            <div className="adb-banner-title">未找到可用的 adb.exe</div>
            <div className="adb-banner-desc">
              {adb?.error ??
                "请安装 Android platform-tools，或在“设置”中手动选择 adb.exe 路径。"}
            </div>
            {adbDownloading && adbProg ? (
              <div className="dl-progress inline">
                <div className="progress slim">
                  <div
                    className="progress-fill accent"
                    style={{ width: `${adbProg.percent ?? 0}%` }}
                  />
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
          <div className="adb-banner-actions">
            <button className="btn sm primary" onClick={downloadAdb} disabled={adbDownloading}>
              {adbDownloading ? (
                <>
                  <span className="spin sm" /> 下载中…
                </>
              ) : (
                <>
                  <Icon name="download" size={15} /> 下载 platform-tools
                </>
              )}
            </button>
            <button className="btn sm" onClick={pickAdb} disabled={pickingAdb}>
              <Icon name="folder" size={15} /> 选择 adb.exe
            </button>
          </div>
        </div>
      ) : (
        <div className="adb-strip">
          <span className="status-dot ok" />
          <span className="adb-strip-title">ADB {adb.version || ""}</span>
          <span className="adb-path mono" title={adb.path ?? ""}>
            {adb.path}
          </span>
          <span className="grow" />
          <span className={`tag ${adb.serverOk ? "ok" : "warn"}`}>
            {adb.serverOk ? "服务运行中" : "服务异常"}
          </span>
          <button className="link-btn" onClick={restartAdb} disabled={restartingAdb}>
            <Icon name="refresh" size={13} className={restartingAdb ? "spin" : ""} /> 重启 ADB
          </button>
        </div>
      )}

      {adb && adb.available && adb.error ? (
        <div className="banner warn">
          <Icon name="alert" size={17} />
          <div className="banner-text">
            <span>{adb.error}</span>
          </div>
        </div>
      ) : null}

      {/* Connected devices */}
      <section className="section">
        <div className="section-head">
          <div className="section-title">
            <Icon name="devices" size={18} />
            已连接的设备
            <span className="count-badge">{onlineCount}</span>
          </div>
          <div className="section-desc">ADB 实时列表 · 每 1.8 秒自动刷新</div>
        </div>
        {devices.length === 0 ? (
          <div className="empty-note">
            <Icon name="phone" size={20} />
            <div>
              <strong>没有检测到 ADB 设备</strong>
              <div>
                USB 连接：在手机上开启“开发者选项 → USB 调试”，并在弹窗中允许此电脑。
                无线连接：点击右上角“添加设备”，填写手机“无线调试”页面上的 IP 和端口。
              </div>
            </div>
          </div>
        ) : (
          <div className="list">
            {devices.map((d) => {
              const online = isOnlineState(d.state);
              const isDefault = d.serial === config?.lastDevice;
              const cls = online
                ? "ok"
                : d.state === "unauthorized"
                  ? "warn"
                  : d.state === "offline"
                    ? "muted"
                    : "err";
              return (
                <div className={`card device-card ${online ? "" : "inactive"}`} key={d.serial}>
                  <div className={`dev-icon ${d.wireless ? "wireless" : ""}`}>
                    <Icon name={d.wireless ? "wifi" : "usb"} size={22} />
                  </div>
                  <div className="dev-body">
                    <div className="dev-title-line">
                      <span className="dev-title">{d.model || d.product || d.serial}</span>
                      <span className={`status-pill ${cls}`}>
                        <span className={`status-dot ${cls}`} />
                        {online ? "在线" : stateLabel(d.state)}
                      </span>
                      <span className="tag outline">{d.wireless ? "无线调试" : "USB"}</span>
                      {d.saved ? (
                        <span className="tag accent">
                          <Icon name="save" size={12} /> 已保存
                        </span>
                      ) : null}
                    </div>
                    <div className="dev-sub">
                      <span className="mono">{d.serial}</span>
                      {d.manufacturer ? <span> · {d.manufacturer}</span> : null}
                      {d.androidVersion ? <span> · Android {d.androidVersion}</span> : null}
                      {d.sdk ? <span> · API {d.sdk}</span> : null}
                    </div>
                    {d.state === "unauthorized" ? (
                      <div className="dev-hint warn">
                        <Icon name="alert" size={14} />
                        请在手机屏幕上勾选“一律允许”并允许 USB 调试，然后刷新。
                      </div>
                    ) : null}
                    {d.state === "offline" ? (
                      <div className="dev-hint">
                        ADB 显示为离线。无线设备可在下方记录中点击“连接”重试；USB 设备请重新插拔数据线。
                      </div>
                    ) : null}
                    {d.state === "no_permissions" ? (
                      <div className="dev-hint warn">
                        <Icon name="lock" size={14} />
                        系统拒绝访问该 USB 设备（驱动或权限问题）。
                      </div>
                    ) : null}
                  </div>
                  <div className="dev-actions">
                    {online ? (
                      isDefault ? (
                        <span className="current-tag">
                          <Icon name="check" size={14} /> 当前设备
                        </span>
                      ) : (
                        <button className="btn sm" onClick={() => setDefault(d.serial)}>
                          设为当前
                        </button>
                      )
                    ) : null}
                    {d.wireless && !d.saved && online ? (
                      <button
                        className="btn sm primary-soft"
                        onClick={() => remember(d.serial)}
                        disabled={rememberBusy !== null}
                        title="保存为可自动重连的无线设备记录"
                      >
                        {rememberBusy === d.serial ? (
                          <span className="spin sm" />
                        ) : (
                          <Icon name="save" size={15} />
                        )}
                        记住设备
                      </button>
                    ) : null}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Saved wireless records */}
      <section className="section">
        <div className="section-head">
          <div className="section-title">
            <Icon name="save" size={18} />
            已保存的无线设备
            <span className="count-badge">{records.length}</span>
          </div>
          <div className="section-desc">连接过的 IP:端口 会被记住 · 可编辑、可自动重连、实时显示状态</div>
        </div>
        {records.length === 0 ? (
          <div className="empty-note">
            <Icon name="wifi" size={20} />
            <div>
              <strong>还没有保存的无线设备</strong>
              <div>
                点击“添加设备”连接一次后，IP、端口、名称和自动重连设置都会保存下来；下次启动时自动重连并显示在线 / 连接中 / 失败原因。
              </div>
            </div>
          </div>
        ) : (
          <div className="list">
            {records.map((rec) => (
              <RecordCard
                key={rec.id}
                rec={rec}
                notify={notify}
                onChanged={() => void refreshSnapshot()}
                onRequestDelete={(r) => setDeleteTarget(r)}
              />
            ))}
          </div>
        )}
      </section>

      {/* mDNS discovery */}
      <section className="section">
        <div className="section-head">
          <div className="section-title">
            <Icon name="search" size={18} />
            附近设备（mDNS 发现）
            <span className="count-badge">{mdns.length}</span>
          </div>
          <div className="section-desc">来自 adb mdns services · 手机开启“无线调试”后可能出现</div>
        </div>
        {mdns.length === 0 ? (
          <div className="empty-note subtle">
            <Icon name="search" size={18} />
            <div>
              <div>
                暂未发现 mDNS 广播。请确认手机已开启“无线调试”，并与电脑处于同一局域网；也可以直接在“添加设备”里手动填写 IP 和端口。
              </div>
            </div>
          </div>
        ) : (
          <div className="list">
            {mdns.map((m) => {
              const saved = records.some((r) => r.host === m.host && r.port === m.port);
              const key = `${m.host}:${m.port}`;
              return (
                <div className="card mdns-card" key={`${m.name}-${m.kind}-${key}`}>
                  <div className={`dev-icon ${m.kind === "connect" ? "wireless" : "pair"}`}>
                    <Icon name={m.kind === "connect" ? "wifi" : "key"} size={20} />
                  </div>
                  <div className="dev-body">
                    <div className="dev-title-line">
                      <span className="dev-title mono">{m.name}</span>
                      <span className="tag outline">{m.kind === "connect" ? "可连接" : "配对服务"}</span>
                      {saved ? <span className="tag accent">已保存</span> : null}
                    </div>
                    <div className="dev-sub">
                      <span className="mono">
                        {m.host}:{m.port}
                      </span>
                      <span> · {m.service}</span>
                    </div>
                  </div>
                  <div className="dev-actions">
                    {m.kind === "connect" ? (
                      <button
                        className="btn sm primary-soft"
                        onClick={() => connectMdns(m)}
                        disabled={mdnsBusy !== null}
                      >
                        {mdnsBusy === key ? <span className="spin sm" /> : <Icon name="plug" size={15} />}
                        连接并保存
                      </button>
                    ) : (
                      <button className="btn sm" onClick={() => useForPair(m)}>
                        <Icon name="key" size={15} />
                        用于配对
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <AddDeviceModal
        key={addKey}
        open={addOpen}
        initial={addInitial}
        notify={notify}
        onClose={() => setAddOpen(false)}
        refreshSnapshot={refreshSnapshot}
      />

      <Modal
        open={!!deleteTarget}
        title="删除设备记录？"
        subtitle={deleteTarget ? deleteTarget.address : undefined}
        onClose={() => {
          if (!deleting) setDeleteTarget(null);
        }}
        width={440}
        footer={
          <>
            <button className="btn" onClick={() => setDeleteTarget(null)} disabled={deleting}>
              取消
            </button>
            <button className="btn danger" onClick={confirmDelete} disabled={deleting}>
              {deleting ? <span className="spin sm" /> : <Icon name="trash" size={15} />}
              删除记录
            </button>
          </>
        }
      >
        <div className="confirm-text">
          {deleteTarget?.name ? (
            <>
              将删除 <strong>{deleteTarget.name}</strong>（{deleteTarget.address}）。
            </>
          ) : (
            <>将删除 {deleteTarget?.address} 的记录。</>
          )}
          删除后不会再自动重连该设备；如果它当前在线，应用会尝试断开这条无线连接。你可以随时重新添加。
        </div>
      </Modal>
    </div>
  );
}
