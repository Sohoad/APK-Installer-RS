export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export function formatSpeed(bps: number): string {
  return `${formatBytes(bps)}/s`;
}

export function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

/** Formats a unix-ms timestamp as local "MM-DD HH:mm". */
export function formatTime(ts: number | null | undefined): string {
  if (!ts) return "—";
  const d = new Date(ts);
  if (Number.isNaN(d.getTime()) || d.getFullYear() < 2000) return "—";
  return `${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function isOnlineState(state: string): boolean {
  return state === "device";
}

/**
 * A wireless phone can show up twice in `adb devices` (one transport for the
 * mDNS serial, one for an explicit ip:port connection). Collapse those entries
 * for display, preferring the first (online entries are sorted first upstream).
 */
export function dedupeDevices<
  T extends {
    serial: string;
    online: boolean;
    recordId: string | null;
  },
>(devices: T[]): T[] {
  const sorted = [...devices].sort((a, b) => Number(b.online) - Number(a.online));
  const seen = new Set<string>();
  const out: T[] = [];
  for (const d of sorted) {
    const key = d.recordId ? `rec:${d.recordId}` : `serial:${d.serial}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(d);
  }
  return out;
}

export function stateLabel(state: string): string {
  switch (state) {
    case "device":
      return "在线";
    case "offline":
      return "离线";
    case "unauthorized":
      return "未授权";
    case "no_permissions":
      return "无访问权限";
    case "recovery":
      return "Recovery 模式";
    case "sideload":
      return "Sideload 模式";
    case "bootloader":
      return "Bootloader 模式";
    case "authorizing":
      return "等待授权";
    case "connecting":
      return "连接中";
    default:
      return state || "未知";
  }
}

export function recordStatusLabel(status: string): string {
  switch (status) {
    case "online":
      return "在线";
    case "connecting":
      return "连接中";
    case "offline":
      return "离线";
    case "failed":
      return "连接失败";
    case "paused":
      return "已暂停";
    case "unauthorized":
      return "未授权";
    default:
      return "未连接";
  }
}

export function recordStatusClass(status: string): string {
  switch (status) {
    case "online":
      return "ok";
    case "connecting":
      return "busy";
    case "failed":
      return "err";
    case "paused":
      return "warn";
    case "unauthorized":
      return "warn";
    default:
      return "muted";
  }
}
