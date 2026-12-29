import { useEffect, useState } from "react";
import { api, errText } from "../api";
import { useEndpoint } from "../lib/useEndpoint";
import type { Notify, Snapshot } from "../types";
import { EndpointFields } from "./EndpointFields";
import { ConnectionGuideContent } from "./ConnectionGuide";
import { Icon } from "./Icons";
import { Modal } from "./Modal";

export interface AddDeviceInitial {
  mode: "direct" | "pair";
  host?: string;
  port?: string;
  name?: string;
}

function isValidHost(ip: string): boolean {
  const v = ip.trim();
  if (!v || /\s/.test(v) || v.startsWith("-")) return false;
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(v)) {
    return v.split(".").every((p) => Number(p) >= 0 && Number(p) <= 255);
  }
  // hostname (e.g. an mDNS name)
  return /^[A-Za-z0-9._-]+$/.test(v);
}

function validPort(port: string): number | null {
  if (!/^\d+$/.test(port)) return null;
  const n = Number(port);
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : null;
}

export function AddDeviceModal({
  open,
  initial,
  notify,
  onClose,
  refreshSnapshot,
}: {
  open: boolean;
  initial: AddDeviceInitial;
  notify: Notify;
  onClose: () => void;
  refreshSnapshot: () => Promise<Snapshot>;
}) {
  const [mode, setMode] = useState<"direct" | "pair">(initial.mode);
  const direct = useEndpoint();
  const pair = useEndpoint();
  const [nameDirect, setNameDirect] = useState("");
  const [pairCode, setPairCode] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [pairing, setPairing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pairSuccess, setPairSuccess] = useState<{ host: string; message: string } | null>(null);

  useEffect(() => {
    if (!open) return;
    setMode(initial.mode);
    setError(null);
    setPairSuccess(null);
    setPairing(false);
    setConnecting(false);
    setPairCode("");
    if (initial.mode === "direct") {
      direct.reset(initial.host ?? "", initial.port ?? "");
      pair.reset("", "");
      setNameDirect(initial.name ?? "");
    } else {
      pair.reset(initial.host ?? "", initial.port ?? "");
      direct.reset("", "");
      setNameDirect("");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, initial.mode, initial.host, initial.port, initial.name]);

  function switchMode(m: "direct" | "pair") {
    setMode(m);
    setError(null);
    setPairSuccess(null);
  }

  async function handleConnect() {
    setError(null);
    if (!isValidHost(direct.ip)) {
      setError("请输入有效的 IP 地址，例如 192.168.1.25。");
      return;
    }
    const port = validPort(direct.port);
    if (port == null) {
      setError("请输入 1–65535 之间的端口号（手机“无线调试”页面会显示当前端口）。");
      return;
    }
    setConnecting(true);
    try {
      const res = await api.connectManual(
        direct.ip.trim(),
        port,
        nameDirect.trim() ? nameDirect.trim() : null,
      );
      if (res.ok) {
        notify("已连接并保存到无线设备记录", "success");
        onClose();
        void refreshSnapshot();
      } else {
        setError(res.message);
        // The record is saved even when the attempt fails, so it can be edited.
        void refreshSnapshot();
      }
    } catch (e) {
      setError(errText(e));
    } finally {
      setConnecting(false);
    }
  }

  async function handlePair() {
    setError(null);
    setPairSuccess(null);
    if (!isValidHost(pair.ip)) {
      setError("请输入手机上“使用配对码配对设备”弹窗中显示的 IP 地址。");
      return;
    }
    const port = validPort(pair.port);
    if (port == null) {
      setError("请输入弹窗中显示的配对端口（注意：配对端口与无线调试连接端口不同）。");
      return;
    }
    if (!/^\d{6}$/.test(pairCode)) {
      setError("请输入手机上显示的 6 位数字配对码。");
      return;
    }
    setPairing(true);
    try {
      const res = await api.pairDevice(pair.ip.trim(), port, pairCode);
      if (!res.ok) {
        setError(res.message);
        return;
      }
      // Refresh mDNS; if a connect service for the same host is already
      // advertised, use it to connect immediately.
      await refreshSnapshot();
      await new Promise((r) => setTimeout(r, 800));
      const snap = await refreshSnapshot();
      const host = pair.ip.trim();
      const svc = snap?.mdns.find((m) => m.kind === "connect" && m.host === host);
      if (svc) {
        const cr = await api.connectManual(svc.host, svc.port, null);
        if (cr.ok) {
          notify("配对成功，已连接并保存设备", "success");
          onClose();
          return;
        }
        setPairSuccess({
          host,
          message: `配对成功，但使用发现的连接端口 ${svc.port} 自动连接失败：${cr.message}。可以切换到“直接连接”重试。`,
        });
      } else {
        setPairSuccess({
          host,
          message:
            "配对成功！配对端口与无线调试连接端口不同。请查看手机“无线调试”主页面显示的“IP 地址和端口”，切换到“直接连接”填入并连接。",
        });
      }
      direct.reset(host, svc ? String(svc.port) : "");
      notify("配对成功", "success");
      void refreshSnapshot();
    } catch (e) {
      setError(errText(e));
    } finally {
      setPairing(false);
    }
  }

  const footer =
    mode === "direct" ? (
      <>
        <button className="btn" onClick={onClose} disabled={connecting}>
          取消
        </button>
        <button className="btn primary" onClick={handleConnect} disabled={connecting}>
          {connecting ? (
            <>
              <span className="spin sm" /> 连接中…
            </>
          ) : (
            <>
              <Icon name="plug" size={16} /> 连接并保存
            </>
          )}
        </button>
      </>
    ) : pairSuccess ? (
      <>
        <button className="btn" onClick={onClose}>
          关闭
        </button>
        <button
          className="btn primary"
          onClick={() => {
            setPairSuccess(null);
            setError(null);
            setMode("direct");
          }}
        >
          <Icon name="link" size={16} /> 去直接连接
        </button>
      </>
    ) : (
      <>
        <button className="btn" onClick={onClose} disabled={pairing}>
          取消
        </button>
        <button className="btn primary" onClick={handlePair} disabled={pairing}>
          {pairing ? (
            <>
              <span className="spin sm" /> 配对中…
            </>
          ) : (
            <>
              <Icon name="key" size={16} /> 配对
            </>
          )}
        </button>
      </>
    );

  return (
    <Modal
      open={open}
      title="添加无线设备"
      subtitle="Android 无线调试 · 连接一次后自动记录并重连"
      onClose={() => {
        if (!connecting && !pairing) onClose();
      }}
      footer={footer}
      width={580}
    >
      <div className="tabs">
        <button
          className={`tab ${mode === "direct" ? "active" : ""}`}
          onClick={() => switchMode("direct")}
          disabled={connecting || pairing}
        >
          <Icon name="wifi" size={16} />
          直接连接
        </button>
        <button
          className={`tab ${mode === "pair" ? "active" : ""}`}
          onClick={() => switchMode("pair")}
          disabled={connecting || pairing}
        >
          <Icon name="key" size={16} />
          配对码配对
        </button>
      </div>

      {error ? (
        <div className="banner err inner">
          <Icon name="alert" size={16} />
          <div className="banner-text">
            <span>{error}</span>
          </div>
        </div>
      ) : null}

      {mode === "direct" ? (
        <div className="form-body">
          <div className="info-box">
            <Icon name="info" size={16} />
            <div>
              在手机上开启 <strong>开发者选项 → 无线调试</strong>，主页面会显示当前的
              <strong> IP 地址和端口</strong>。电脑与手机需在同一局域网。
            </div>
          </div>
          <EndpointFields form={direct} disabled={connecting} autoFocusIp onEnter={handleConnect} />
          <div className="field">
            <label className="field-label">备注名称（可选）</label>
            <input
              className="input"
              value={nameDirect}
              maxLength={40}
              onChange={(e) => setNameDirect(e.target.value)}
              placeholder="例如：我的手机 / 客厅平板"
              disabled={connecting}
            />
          </div>
          <div className="info-note">
            <Icon name="save" size={14} />
            连接成功（或失败）都会保存这条记录：之后可在设备页直接编辑 IP / 端口、手动重试，或让应用自动重连。
            {error ? " 修正上方信息后可直接重试。" : ""}
          </div>
          <details className="guide-details">
            <summary>
              <Icon name="info" size={15} /> 不知道如何开启无线调试？查看连接步骤
            </summary>
            <ConnectionGuideContent embedded initialMode="wireless" />
          </details>
        </div>
      ) : pairSuccess ? (
        <div className="form-body">
          <div className="pair-success">
            <div className="pair-success-icon">
              <Icon name="check" size={26} />
            </div>
            <div>
              <div className="pair-success-title">配对成功</div>
              <div className="pair-success-text">{pairSuccess.message}</div>
            </div>
          </div>
          <div className="info-box">
            <Icon name="info" size={16} />
            <div>
              配对（<code>adb pair</code>）只用于交换密钥，不会建立连接。连接要使用手机“无线调试”
              <strong>主页面</strong>上的端口（通常与配对弹窗中的端口不同）。配对信息会由 adb
              自动保存，无需重复配对。
            </div>
          </div>
        </div>
      ) : (
        <div className="form-body">
          <div className="info-box">
            <Icon name="info" size={16} />
            <div>
              Android 11+：进入 <strong>无线调试 → 使用配对码配对设备</strong>
              ，把弹窗里的 IP、配对端口和 6 位配对码填在下面。
            </div>
          </div>
          <EndpointFields
            form={pair}
            disabled={pairing}
            autoFocusIp
            ipLabel="配对 IP 地址"
            ipPlaceholder="例如 192.168.1.25"
            portPlaceholder="配对端口（非连接端口）"
            onEnter={handlePair}
          />
          <div className="field">
            <label className="field-label">6 位配对码</label>
            <input
              className="input code-input"
              value={pairCode}
              onChange={(e) => setPairCode(e.target.value.replace(/[^0-9]/g, "").slice(0, 6))}
              placeholder="••••••"
              inputMode="numeric"
              maxLength={6}
              disabled={pairing}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handlePair();
              }}
            />
            <div className="field-hint">配对码显示在手机的“使用配对码配对设备”弹窗中，每次打开都会变化。</div>
          </div>
          <div className="info-note">
            <Icon name="info" size={14} />
            配对成功后如果手机已广播连接服务，应用会自动连接并保存；否则请到“直接连接”填写手机主页面显示的 IP 和端口。
          </div>
          <details className="guide-details">
            <summary>
              <Icon name="info" size={15} /> 第一次配对？查看开启无线调试的完整步骤
            </summary>
            <ConnectionGuideContent embedded initialMode="wireless" />
          </details>
        </div>
      )}
    </Modal>
  );
}
