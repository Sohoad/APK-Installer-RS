export type Theme = "system" | "light" | "dark";

export interface MdnsService {
  name: string;
  kind: "connect" | "pair" | string;
  service: string;
  host: string;
  port: number;
}

export interface AdbStatus {
  available: boolean;
  path: string | null;
  version: string | null;
  serverOk: boolean;
  error: string | null;
}

export interface DeviceView {
  serial: string;
  state: string;
  online: boolean;
  wireless: boolean;
  model: string | null;
  manufacturer: string | null;
  androidVersion: string | null;
  sdk: number | null;
  product: string | null;
  transportId: string | null;
  host: string | null;
  port: number | null;
  saved: boolean;
  recordId: string | null;
}

export type RecordStatus =
  | "online"
  | "offline"
  | "connecting"
  | "failed"
  | "paused"
  | "unauthorized"
  | "unknown";

export interface RecordView {
  id: string;
  host: string;
  port: number;
  address: string;
  name: string | null;
  autoConnect: boolean;
  paused: boolean;
  status: RecordStatus;
  message: string | null;
  lastError: string | null;
  serial: string | null;
  matchedSerial: string | null;
  model: string | null;
  androidVersion: string | null;
  lastConnectedAt: number | null;
  lastSeenAt: number | null;
  createdAt: number;
}

export interface Snapshot {
  adb: AdbStatus;
  devices: DeviceView[];
  records: RecordView[];
  mdns: MdnsService[];
  installing: boolean;
  now: number;
}

export interface StoredDevice {
  id: string;
  host: string;
  port: number;
  name: string | null;
  autoConnect: boolean;
  paused: boolean;
  serial: string | null;
  status: string;
}

export interface AppConfig {
  adbPath: string | null;
  theme: Theme;
  autoReconnect: boolean;
  autoOpenApp: boolean;
  closeAfterLaunch: boolean;
  lastDevice: string | null;
  devices: StoredDevice[];
  lastApkPath: string | null;
}

export interface SplitApk {
  name: string;
  splitName: string;
  path: string;
  size: number;
}

export interface XposedInfo {
  kind: "xposed" | "legacy" | string;
  declared: boolean;
  hasInitAsset: boolean;
  description: string | null;
  minVersion: string | null;
  scope: string[];
  initEntries: string[];
}

export interface ApkInfo {
  appName: string;
  packageName: string;
  versionName: string;
  versionCode: number;
  minSdk: number;
  targetSdk: number;
  compileSdk: number | null;
  launchableActivity: string | null;
  permissions: string[];
  features: string[];
  abis: string[];
  iconDataUrl: string | null;
  packageSize: number;
  baseSize: number;
  splitName: string | null;
  isSplit: boolean;
  isBundle: boolean;
  splits: SplitApk[];
  basePath: string;
  packagePath: string;
  warnings: string[];
  xposed: XposedInfo | null;
}

export interface FileAssocStatus {
  registered: boolean;
  exePath: string;
  command: string | null;
  extensions: string[];
  defaultExtensions: string[];
  effectiveDefault: string | null;
  effectiveIsOurs: boolean;
}

export interface InstalledPackage {
  versionCode: number;
  versionName: string | null;
}

export interface ActionResult {
  ok: boolean;
  message: string;
  recordId: string | null;
  serial: string | null;
}

export interface IpSuggestion {
  ip: string;
  port: number | null;
  source: string;
  title: string | null;
}

export interface InstallResult {
  ok: boolean;
  message: string;
  cancelled: boolean;
  launched: boolean | null;
  output: string[];
}

export interface AppMeta {
  version: string;
  configPath: string;
  logDir: string;
  adbPath: string | null;
  adbVersion: string | null;
}

export interface InstallStatePayload {
  status: "installing" | "success" | "error" | "cancelled" | string;
  message: string;
  serial: string | null;
  percent: number | null;
  stage: string | null;
}

export interface DownloadProgress {
  received: number;
  total: number | null;
  speedBps: number;
  percent: number | null;
}

export type PageKey = "install" | "devices" | "settings";
export type Notify = (message: string, type?: "info" | "success" | "error") => void;
