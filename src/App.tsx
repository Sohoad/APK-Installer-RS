import { useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errText } from "./api";
import { Icon } from "./components/Icons";
import { TitleBar } from "./components/TitleBar";
import { InstallPage } from "./pages/InstallPage";
import { DevicesPage } from "./pages/DevicesPage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  ApkInfo,
  AppConfig,
  AppMeta,
  Notify,
  PageKey,
  Snapshot,
} from "./types";

interface ToastItem {
  id: number;
  message: string;
  type: "info" | "success" | "error";
}

const NAV_ITEMS: { key: PageKey; label: string; icon: string }[] = [
  { key: "install", label: "安装应用", icon: "download" },
  { key: "devices", label: "设备管理", icon: "devices" },
  { key: "settings", label: "设置", icon: "settings" },
];

function fallbackSnapshot(error: unknown): Snapshot {
  return {
    adb: {
      available: false,
      path: null,
      version: null,
      serverOk: false,
      error: errText(error),
    },
    devices: [],
    records: [],
    mdns: [],
    installing: false,
    now: Date.now(),
  };
}

function looksLikeApk(path: string): boolean {
  const p = path.trim();
  // `.apk.1`, `.apk.2` ... and `.apk.1s` are APKs received through WeChat.
  return /\.(apk|apks|xapk|apkm)$/i.test(p) || /\.apk\.\d+s?$/i.test(p);
}

type ResizeDir = "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";
const RESIZE_HANDLES: { cls: string; dir: ResizeDir }[] = [
  { cls: "n", dir: "North" },
  { cls: "s", dir: "South" },
  { cls: "e", dir: "East" },
  { cls: "w", dir: "West" },
  { cls: "ne", dir: "NorthEast" },
  { cls: "nw", dir: "NorthWest" },
  { cls: "se", dir: "SouthEast" },
  { cls: "sw", dir: "SouthWest" },
];

/** Invisible edge/corner grips so the frameless full window stays resizable. */
function ResizeHandles() {
  const win = getCurrentWindow();
  return (
    <>
      {RESIZE_HANDLES.map(({ cls, dir }) => (
        <div
          key={cls}
          className={`resize-handle rh-${cls}`}
          onMouseDown={(e) => {
            if (e.button !== 0) return;
            e.preventDefault();
            void win.startResizeDragging(dir).catch(() => {});
          }}
        />
      ))}
    </>
  );
}

export default function App() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [meta, setMeta] = useState<AppMeta | null>(null);
  const [page, setPage] = useState<PageKey>("install");
  const [apk, setApk] = useState<ApkInfo | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [dragOver, setDragOver] = useState(false);
  const [droppedFile, setDroppedFile] = useState<{ path: string; nonce: number } | null>(null);
  // Compact mini-installer mode: default when an APK is opened via double-click
  // / "Open with" / file association; the expand button switches to the full app.
  const [compact, setCompact] = useState(false);
  // null = still asking the backend how this instance was launched
  const [launchMode, setLaunchMode] = useState<boolean | null>(null);
  const readySent = useRef(false);

  const toastId = useRef(0);
  const snapRef = useRef<Snapshot | null>(null);
  snapRef.current = snapshot;

  const notify = useCallback<Notify>((message, type = "info") => {
    const id = ++toastId.current;
    setToasts((prev) => [...prev.slice(-3), { id, message, type }]);
    window.setTimeout(
      () => setToasts((prev) => prev.filter((x) => x.id !== id)),
      type === "error" ? 6500 : 3800,
    );
  }, []);

  // The window is created hidden; reveal it only after the first layout is ready
  // (in compact mode: after the APK is parsed and the height is auto-fitted).
  const sendReady = useCallback(() => {
    if (readySent.current) return;
    readySent.current = true;
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        void api.uiReady().catch(() => {});
      });
    });
  }, []);

  const refreshSnapshot = useCallback(async (): Promise<Snapshot> => {
    try {
      const s = await api.getSnapshot();
      setSnapshot(s);
      snapRef.current = s;
      return s;
    } catch (e) {
      if (snapRef.current) return snapRef.current;
      const fb = fallbackSnapshot(e);
      setSnapshot(fb);
      return fb;
    }
  }, []);

  const refreshConfig = useCallback(async () => {
    try {
      setConfig(await api.getConfig());
    } catch {
      /* ignore transient errors */
    }
  }, []);

  const setWindowMode = useCallback(
    async (next: boolean) => {
      try {
        await api.setWindowMode(next);
        setCompact(next);
        if (next) setPage("install");
      } catch (e) {
        notify(errText(e), "error");
      }
    },
    [notify],
  );

  const refreshAll = useCallback(async () => {
    await Promise.all([
      refreshSnapshot(),
      refreshConfig(),
      api
        .appMeta()
        .then(setMeta)
        .catch(() => {}),
    ]);
  }, [refreshSnapshot, refreshConfig]);

  // initial load
  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  // backend pushes snapshots; polling is a cheap safety net
  useEffect(() => {
    let un: UnlistenFn | undefined;
    let alive = true;
    listen<Snapshot>("state-changed", (e) => {
      snapRef.current = e.payload;
      setSnapshot(e.payload);
    }).then((fn) => {
      if (alive) un = fn;
      else fn();
    });
    const timer = window.setInterval(() => {
      void refreshSnapshot();
    }, 6000);
    return () => {
      alive = false;
      un?.();
      window.clearInterval(timer);
    };
  }, [refreshSnapshot]);

  // APK opened from the command line (or another backend source)
  useEffect(() => {
    let alive = true;
    let u1: UnlistenFn | undefined;
    let u2: UnlistenFn | undefined;
    api
      .getCurrentApk()
      .then((info) => {
        if (alive && info) setApk((prev) => prev ?? info);
      })
      .catch(() => {});
    // First launch triggered by opening an APK file → start in compact mode
    // (the backend already resized the window in setup).
    api
      .getLaunchMode()
      .then((m) => {
        if (!alive) return;
        setLaunchMode(m);
        if (m) {
          setCompact(true);
          setPage("install");
        }
      })
      .catch(() => {
        if (alive) setLaunchMode(false);
      });
    const unlisteners: UnlistenFn[] = [];
    const addListener = <T,>(event: string, handler: (payload: T) => void) => {
      listen<T>(event, (e) => handler(e.payload)).then((fn) => {
        if (alive) unlisteners.push(fn);
        else fn();
      });
    };
    addListener<ApkInfo>("apk-inspected", (info) => {
      setApk(info);
      setPage("install");
    });
    // Opened via double-click / "Open with" / file association / second instance:
    // always show the compact mini-installer with the new package.
    addListener<ApkInfo>("apk-external-open", (info) => {
      setApk(info);
      setPage("install");
      setCompact(true);
    });
    addListener<null>("compact-requested", () => {
      setCompact(true);
      setPage("install");
    });
    addListener<string>("apk-error", (msg) => {
      notify(`无法打开安装包：${msg}`, "error");
      window.setTimeout(sendReady, 300);
    });
    return () => {
      alive = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [notify, sendReady]);

  // Reveal the hidden window at the right moment:
  //  - normal launch: after the first snapshot arrived and the full layout painted;
  //  - APK double-click launch: after the compact layout has loaded the APK and
  //    auto-fitted its height (so there is no big-window flash and no blank area).
  useEffect(() => {
    if (launchMode === null) return;
    if (!launchMode) {
      if (!snapshot) return;
      const t = window.setTimeout(sendReady, 40);
      return () => window.clearTimeout(t);
    }
    if (apk) {
      const t = window.setTimeout(sendReady, 200);
      return () => window.clearTimeout(t);
    }
  }, [launchMode, apk, snapshot, sendReady]);

  // small cross-page navigation events (e.g. settings → devices)
  useEffect(() => {
    const onNav = (e: Event) => {
      const d = (e as CustomEvent).detail;
      if (d === "install" || d === "devices" || d === "settings") setPage(d);
    };
    window.addEventListener("app:navigate", onNav);
    return () => window.removeEventListener("app:navigate", onNav);
  }, []);

  // theme
  useEffect(() => {
    const theme = config?.theme ?? "system";
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = theme === "dark" || (theme === "system" && mq.matches);
      document.documentElement.dataset.theme = dark ? "dark" : "light";
      document.documentElement.style.colorScheme = dark ? "dark" : "light";
    };
    apply();
    if (theme === "system") {
      mq.addEventListener("change", apply);
      return () => mq.removeEventListener("change", apply);
    }
  }, [config?.theme]);

  // drag & drop anywhere in the window
  useEffect(() => {
    let un: UnlistenFn | undefined;
    let dead = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === "enter" || p.type === "over") {
          setDragOver(true);
        } else if (p.type === "drop") {
          setDragOver(false);
          const path = p.paths?.[0];
          if (!path) return;
          if (!looksLikeApk(path)) {
            notify("请拖入 .apk / .apk.1 / .apk.1s（微信）/ .apks / .xapk / .apkm 安装包", "info");
            return;
          }
          setPage("install");
          setDroppedFile({ path, nonce: Date.now() });
        } else if (p.type === "leave") {
          setDragOver(false);
        }
      })
      .then((fn) => {
        if (dead) fn();
        else un = fn;
      });
    return () => {
      dead = true;
      un?.();
    };
  }, [notify]);

  const adb = snapshot?.adb;
  const onlineCount = (snapshot?.devices ?? []).filter((d) => d.online).length;
  const adbOk = !!adb?.available;

  return (
    <div className={`app-shell ${compact ? "compact-mode" : ""}`}>
      <TitleBar compact={compact} onExpand={() => void setWindowMode(false)} />
      <div className="shell-body">
        <aside className="sidebar">
          <nav className="nav" aria-label="主导航">
          {NAV_ITEMS.map((item) => (
            <button
              key={item.key}
              className={`nav-item ${page === item.key ? "active" : ""}`}
              onClick={() => setPage(item.key)}
              aria-current={page === item.key ? "page" : undefined}
            >
              <span className="nav-icon">
                <Icon name={item.icon} size={19} />
              </span>
              <span className="nav-label">{item.label}</span>
              {item.key === "devices" && onlineCount > 0 ? (
                <span className="nav-badge">{onlineCount}</span>
              ) : null}
              {item.key === "install" && apk ? <span className="nav-dot" title="已载入安装包" /> : null}
            </button>
          ))}
          </nav>

          <div className="sidebar-spacer" />

          <div className="solve-tip">
          <div className="solve-tip-title">
            <Icon name="sparkles" size={15} /> 无线调试小贴士
          </div>
          <div className="solve-tip-text">
            手机开启“无线调试”后，添加一次 IP 和端口即可。应用会记住它，并在断线后自动重连；输入
            IP 时还会从历史记录和本机网络里推测候选地址。
          </div>
          </div>

          <div className="side-status">
          <div className="side-status-row">
            <span
              className={`status-dot ${adbOk ? (onlineCount > 0 ? "ok" : "warn") : "err"}`}
            />
            <span className="side-status-title">
              {!snapshot
                ? "正在读取 ADB…"
                : !adbOk
                  ? "ADB 未就绪"
                  : onlineCount > 0
                    ? `${onlineCount} 台设备在线`
                    : "ADB 就绪 · 无设备"}
            </span>
          </div>
          <div className="side-status-sub">
            {adbOk ? `adb ${adb?.version ?? ""}` : "请在设备页或设置中配置 adb.exe"}
          </div>
          </div>
        </aside>

        <main className="app-main">
          {page === "install" || compact ? (
            <InstallPage
              snapshot={snapshot}
              config={config}
              apk={apk}
              setApk={setApk}
              notify={notify}
              onNavigate={setPage}
              droppedFile={droppedFile}
              refreshSnapshot={refreshSnapshot}
              refreshConfig={refreshConfig}
              compact={compact}
              onSetCompact={setWindowMode}
            />
          ) : page === "devices" ? (
            <DevicesPage
              snapshot={snapshot}
              config={config}
              notify={notify}
              refreshSnapshot={refreshSnapshot}
              refreshConfig={refreshConfig}
            />
          ) : (
            <SettingsPage
              config={config}
              snapshot={snapshot}
              meta={meta}
              notify={notify}
              refreshAll={refreshAll}
            />
          )}
        </main>
      </div>

      {!compact ? <ResizeHandles /> : null}

      <div className="toast-stack" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.type}`}>
            <span className="toast-icon">
              <Icon
                name={t.type === "success" ? "check" : t.type === "error" ? "alert" : "info"}
                size={17}
              />
            </span>
            <span className="toast-text">{t.message}</span>
            <button
              className="toast-close"
              onClick={() => setToasts((prev) => prev.filter((x) => x.id !== t.id))}
              aria-label="关闭提示"
            >
              <Icon name="x" size={14} />
            </button>
          </div>
        ))}
      </div>

      {dragOver ? (
        <div className="drag-overlay">
          <div className="drag-box">
            <div className="drag-icon">
              <Icon name="package" size={44} strokeWidth={1.5} />
            </div>
            <div className="drag-title">松开鼠标以解析安装包</div>
            <div className="drag-sub">支持 .apk / .apk.1 / .apk.1s（微信）/ .apks / .xapk / .apkm</div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
