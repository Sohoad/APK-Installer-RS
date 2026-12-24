import { invoke } from "@tauri-apps/api/core";
import type {
  ActionResult,
  ApkInfo,
  AppConfig,
  AppMeta,
  FileAssocStatus,
  InstalledPackage,
  InstallResult,
  IpSuggestion,
  Snapshot,
  Theme,
} from "./types";

export const api = {
  getSnapshot: () => invoke<Snapshot>("get_snapshot"),
  getConfig: () => invoke<AppConfig>("get_config"),
  getCurrentApk: () => invoke<ApkInfo | null>("get_current_apk"),
  getLaunchMode: () => invoke<boolean>("get_launch_mode"),
  setWindowMode: (compact: boolean) => invoke<void>("set_window_mode", { compact }),
  setCompactHeight: (height: number) => invoke<void>("set_compact_height", { height }),
  uiReady: () => invoke<void>("ui_ready"),
  refreshDevices: () => invoke<Snapshot>("refresh_devices"),
  updatePreferences: (patch: {
    theme?: Theme;
    autoReconnect?: boolean;
    autoOpenApp?: boolean;
    closeAfterLaunch?: boolean;
  }) => invoke<AppConfig>("update_preferences", { patch }),
  setLastDevice: (serial: string | null) => invoke<void>("set_last_device", { serial }),
  setAdbPath: (path: string | null) => invoke<ActionResult>("set_adb_path", { path }),
  downloadPlatformTools: () => invoke<ActionResult>("download_platform_tools"),
  appMeta: () => invoke<AppMeta>("app_meta"),
  suggestIp: (input: string) => invoke<IpSuggestion[]>("suggest_ip", { input }),
  pickApkFile: () => invoke<string | null>("pick_apk_file"),
  pickAdbFile: () => invoke<string | null>("pick_adb_file"),
  inspectApk: (path: string) => invoke<ApkInfo>("inspect_apk", { path }),
  downloadApk: (url: string) => invoke<ApkInfo>("download_apk", { url }),
  getInstalledPackage: (serial: string, packageName: string) =>
    invoke<InstalledPackage | null>("get_installed_package", { serial, package: packageName }),
  installApk: (serial: string) => invoke<InstallResult>("install_apk", { serial }),
  cancelInstall: () => invoke<boolean>("cancel_install"),
  launchApp: (serial: string, packageName: string, component?: string | null) =>
    invoke<ActionResult>("launch_app", { serial, package: packageName, component: component ?? null }),
  pairDevice: (host: string, port: number, code: string) =>
    invoke<ActionResult>("pair_device", { host, port, code }),
  updateRecord: (args: {
    id: string;
    host: string;
    port: number;
    name: string | null;
    autoConnect: boolean;
  }) => invoke<ActionResult>("update_record", { args }),
  setRecordAuto: (id: string, autoConnect: boolean) =>
    invoke<ActionResult>("set_record_auto", { id, autoConnect }),
  deleteRecord: (id: string) => invoke<ActionResult>("delete_record", { id }),
  recordConnect: (id: string) => invoke<ActionResult>("record_connect", { id }),
  recordDisconnect: (id: string) => invoke<ActionResult>("record_disconnect", { id }),
  connectManual: (host: string, port: number, name?: string | null) =>
    invoke<ActionResult>("connect_manual", { host, port, name: name ?? null }),
  rememberDevice: (serial: string) => invoke<ActionResult>("remember_device", { serial }),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  openConfigFolder: () => invoke<void>("open_config_folder"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  revealApkFolder: (path: string) => invoke<void>("reveal_apk_folder", { path }),
  quitApp: () => invoke<void>("quit_app"),
  getFileAssociation: () => invoke<FileAssocStatus>("get_file_association"),
  registerFileAssociation: () => invoke<FileAssocStatus>("register_file_association"),
  unregisterFileAssociation: () => invoke<FileAssocStatus>("unregister_file_association"),
};

export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}
