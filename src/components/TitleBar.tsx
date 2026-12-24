import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon } from "./Icons";

interface Props {
  compact: boolean;
  onExpand: () => void;
}

/**
 * Custom (self-drawn) title bar used for both the compact mini installer and the
 * full window. The native decorations are disabled in tauri.conf.json, so this
 * bar provides dragging (double-click: expand in compact / maximize in full)
 * and the minimize / maximize-or-expand / close buttons.
 */
export function TitleBar({ compact, onExpand }: Props) {
  const win = getCurrentWindow();

  const isInteractive = (target: EventTarget | null) =>
    target instanceof Element && !!target.closest("button, a, input, select, textarea, [data-no-drag]");

  const onMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0 || isInteractive(e.target)) return;
    e.preventDefault();
    void win.startDragging().catch(() => {});
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    if (isInteractive(e.target)) return;
    if (compact) onExpand();
    else void win.toggleMaximize().catch(() => {});
  };

  return (
    <header
      className={`titlebar ${compact ? "compact" : ""}`}
      onMouseDown={onMouseDown}
      onDoubleClick={onDoubleClick}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="tb-brand">
        <img src="/logo.png" alt="" draggable={false} />
        <span className="tb-name">APK 安装器</span>
        {compact ? (
          <span className="compact-badge">简约安装</span>
        ) : (
          <span className="tb-version">Android 安装工具</span>
        )}
      </div>
      <div className="tb-controls" data-no-drag>
        {compact ? (
          <button
            className="tb-expand-btn"
            onClick={onExpand}
            title="切换为完整窗口：查看详情、权限、日志，以及设备与设置"
          >
            <Icon name="expand" size={14} />
            展开完整窗口
          </button>
        ) : null}
        <button
          className="tb-btn"
          onClick={() => void win.minimize().catch(() => {})}
          aria-label="最小化"
          title="最小化"
        >
          <Icon name="minimize" size={14} />
        </button>
        <button
          className="tb-btn"
          onClick={() => {
            if (compact) onExpand();
            else void win.toggleMaximize().catch(() => {});
          }}
          aria-label={compact ? "展开完整窗口" : "最大化或还原"}
          title={compact ? "展开完整窗口" : "最大化 / 还原"}
        >
          <Icon name="maximize" size={13} />
        </button>
        <button
          className="tb-btn tb-close"
          onClick={() => void win.close().catch(() => {})}
          aria-label="关闭"
          title="关闭"
        >
          <Icon name="x" size={15} />
        </button>
      </div>
    </header>
  );
}
