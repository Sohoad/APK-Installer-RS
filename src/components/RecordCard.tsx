import { useState } from "react";
import { api, errText } from "../api";
import type { Notify, RecordView } from "../types";
import {
  formatTime,
  recordStatusClass,
  recordStatusLabel,
} from "../lib/format";
import { useEndpoint } from "../lib/useEndpoint";
import { EndpointFields } from "./EndpointFields";
import { Icon } from "./Icons";
import { Switch } from "./Switch";

export function RecordCard({
  rec,
  notify,
  onChanged,
  onRequestDelete,
}: {
  rec: RecordView;
  notify: Notify;
  onChanged: () => void;
  onRequestDelete: (rec: RecordView) => void;
}) {
  const form = useEndpoint(rec.host, String(rec.port));
  const [editing, setEditing] = useState(false);
  const [editName, setEditName] = useState("");
  const [editAuto, setEditAuto] = useState(true);
  const [editError, setEditError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [busy, setBusy] = useState<"connect" | "disconnect" | "auto" | null>(null);

  const cls = recordStatusClass(rec.status);
  const connecting = rec.status === "connecting" || busy === "connect";
  const title = rec.name || rec.model || rec.host;
  const subtitleBits: string[] = [];
  if (rec.model && rec.name) subtitleBits.push(rec.model);
  if (rec.androidVersion) subtitleBits.push(`Android ${rec.androidVersion}`);

  function startEdit() {
    form.reset(rec.host, String(rec.port));
    setEditName(rec.name ?? "");
    setEditAuto(rec.autoConnect);
    setEditError(null);
    setEditing(true);
  }

  function cancelEdit() {
    if (saving) return;
    setEditing(false);
    setEditError(null);
  }

  async function saveEdit() {
    setEditError(null);
    const host = form.ip.trim();
    if (!host || /\s/.test(host)) {
      setEditError("请输入有效的 IP 地址。");
      return;
    }
    if (!/^\d+$/.test(form.port)) {
      setEditError("请输入 1–65535 之间的端口号。");
      return;
    }
    const port = Number(form.port);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      setEditError("请输入 1–65535 之间的端口号。");
      return;
    }
    setSaving(true);
    try {
      const res = await api.updateRecord({
        id: rec.id,
        host,
        port,
        name: editName.trim() ? editName.trim() : null,
        autoConnect: editAuto,
      });
      onChanged();
      if (res.ok) {
        notify(res.message || "设备信息已更新", "success");
        setEditing(false);
      } else {
        // The record itself is saved even when the connection attempt fails;
        // keep the editor open with the backend's explanation.
        setEditError(res.message);
        notify("已保存，但连接失败", "error");
      }
    } catch (e) {
      setEditError(errText(e));
    } finally {
      setSaving(false);
    }
  }

  async function connect() {
    if (busy) return;
    setBusy("connect");
    try {
      const res = await api.recordConnect(rec.id);
      if (res.ok) notify(res.message || "已连接", "success");
      else notify(res.message || "连接失败", "error");
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setBusy(null);
      onChanged();
    }
  }

  async function disconnect() {
    if (busy) return;
    setBusy("disconnect");
    try {
      const res = await api.recordDisconnect(rec.id);
      if (res.ok) notify(res.message || "已断开", "info");
      else notify(res.message || "断开失败", "error");
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setBusy(null);
      onChanged();
    }
  }

  async function toggleAuto(v: boolean) {
    setBusy("auto");
    try {
      const res = await api.setRecordAuto(rec.id, v);
      if (!res.ok) notify(res.message, "error");
      else notify(res.message, "info");
    } catch (e) {
      notify(errText(e), "error");
    } finally {
      setBusy(null);
      onChanged();
    }
  }

  return (
    <div className={`card record-card rec-${cls} ${editing ? "editing" : ""}`}>
      <div className="rec-main">
        <div className={`rec-state ${cls}`}>
          {rec.status === "connecting" ? (
            <span className="spin" />
          ) : (
            <Icon
              name={
                rec.status === "online"
                  ? "wifi"
                  : rec.status === "failed"
                    ? "alert"
                    : rec.status === "paused"
                      ? "power"
                      : "wifi"
              }
              size={20}
            />
          )}
        </div>

        <div className="rec-body">
          {editing ? (
            <div className="rec-edit">
              <EndpointFields form={form} disabled={saving} autoFocusIp compact />
              <div className="rec-edit-row">
                <div className="field">
                  <label className="field-label">备注名称（可选）</label>
                  <input
                    className="input"
                    value={editName}
                    maxLength={40}
                    onChange={(e) => setEditName(e.target.value)}
                    placeholder={rec.model || "例如：我的手机"}
                    disabled={saving}
                  />
                </div>
                <label className="inline-switch">
                  <Switch
                    checked={editAuto}
                    onChange={setEditAuto}
                    disabled={saving}
                    ariaLabel="自动重连"
                  />
                  <span>自动重连</span>
                </label>
              </div>
              {editError ? (
                <div className="banner err inner">
                  <Icon name="alert" size={16} />
                  <div className="banner-text">
                    <span>{editError}</span>
                  </div>
                </div>
              ) : null}
              <div className="rec-edit-actions">
                <button className="btn sm" onClick={cancelEdit} disabled={saving}>
                  取消
                </button>
                <button className="btn sm primary" onClick={saveEdit} disabled={saving}>
                  {saving ? (
                    <>
                      <span className="spin sm" /> 保存并连接…
                    </>
                  ) : form.ip.trim() !== rec.host || Number(form.port) !== rec.port ? (
                    <>
                      <Icon name="save" size={15} /> 保存并连接
                    </>
                  ) : (
                    <>
                      <Icon name="save" size={15} /> 保存设置
                    </>
                  )}
                </button>
              </div>
            </div>
          ) : (
            <>
              <div className="rec-title-line">
                <span className="rec-title">{title}</span>
                <span className="rec-addr mono">{rec.address}</span>
                <span className={`status-pill ${cls}`}>
                  <span className={`status-dot ${cls} ${rec.status === "connecting" ? "pulse" : ""}`} />
                  {recordStatusLabel(rec.status)}
                </span>
                {!rec.autoConnect ? <span className="tag">仅手动连接</span> : null}
                {rec.paused ? <span className="tag warn">自动重连已暂停</span> : null}
              </div>
              <div className="rec-sub">
                {subtitleBits.length > 0 ? <span>{subtitleBits.join(" · ")}</span> : null}
                {rec.status !== "online" && rec.status !== "failed" && rec.message ? (
                  <span className="rec-msg">{rec.message}</span>
                ) : null}
                {rec.lastConnectedAt ? (
                  <span className="rec-time">
                    <Icon name="clock" size={13} /> 上次连接 {formatTime(rec.lastConnectedAt)}
                  </span>
                ) : (
                  <span className="rec-time muted">尚未成功连接过</span>
                )}
              </div>
              {rec.status === "failed" && rec.lastError ? (
                <div className="rec-error">
                  <Icon name="alert" size={14} />
                  <span>{rec.lastError}</span>
                </div>
              ) : null}
            </>
          )}
        </div>

        {!editing ? (
          <div className="rec-actions">
            {rec.paused ? (
              <button
                className="btn sm primary-soft"
                onClick={connect}
                disabled={busy !== null || rec.status === "connecting"}
                title="清除暂停标记并立即连接"
              >
                {connecting ? <span className="spin sm" /> : <Icon name="play" size={14} />}
                恢复自动重连
              </button>
            ) : null}
            {rec.status === "online" ? (
              <button className="btn sm" onClick={disconnect} disabled={busy !== null}>
                {busy === "disconnect" ? <span className="spin sm" /> : <Icon name="power" size={15} />}
                断开
              </button>
            ) : !rec.paused ? (
              <button
                className="btn sm primary-soft"
                onClick={connect}
                disabled={busy !== null || rec.status === "connecting"}
              >
                {connecting ? <span className="spin sm" /> : <Icon name="plug" size={15} />}
                {rec.status === "connecting" ? "连接中…" : "连接"}
              </button>
            ) : null}
            <button className="icon-btn" onClick={startEdit} title="编辑 IP / 端口 / 名称" aria-label="编辑设备">
              <Icon name="edit" size={17} />
            </button>
            <button
              className="icon-btn danger"
              onClick={() => onRequestDelete(rec)}
              title="删除记录"
              aria-label="删除设备记录"
            >
              <Icon name="trash" size={17} />
            </button>
          </div>
        ) : null}
      </div>

      {!editing ? (
        <div className="rec-foot">
          <label className="inline-switch">
            <Switch
              checked={rec.autoConnect}
              onChange={(v) => void toggleAuto(v)}
              disabled={busy !== null}
              ariaLabel="自动重连"
            />
            <span>自动重连</span>
          </label>
          <span className="rec-foot-sep" />
          <span className="rec-foot-text">
            {rec.autoConnect
              ? rec.paused
                ? "已手动断开；点击“恢复自动重连”后继续后台重连"
                : "离线时自动在后台尝试重连（带退避）"
              : "仅在你点击“连接”时尝试连接"}
          </span>
          {rec.serial && !rec.serial.includes(":") ? (
            <span className="rec-serial mono" title={rec.serial}>
              {rec.serial}
            </span>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
