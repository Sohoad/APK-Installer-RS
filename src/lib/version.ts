/**
 * Version comparison helpers.
 *
 * Android's `versionCode` is usually the authoritative monotonic counter, but
 * some apps keep the same versionCode while shipping a newer build in
 * `versionName` (e.g. date-style names such as `26.12.24-1129` vs
 * `26.12.23-1350`). The relation therefore compares versionCode first, and
 * when both codes are equal it falls back to a natural comparison of the
 * version names.
 */

export type VersionCmp = "outdated" | "same" | "newer";

export interface VersionedApp {
  versionCode: number;
  versionName: string;
}

export interface InstalledVersioned {
  versionCode: number;
  versionName?: string | null;
}

/** Strips surrounding spaces and a leading `v`/`V` when followed by a digit. */
export function normalizeVersionName(name: string): string {
  return name.trim().replace(/^[vV](?=\d)/, "");
}

function isSeparator(token: string): boolean {
  return !/^\d+$/.test(token) && !/^[A-Za-z]+$/.test(token);
}

function tokenize(name: string): string[] {
  return normalizeVersionName(name).match(/\d+|[A-Za-z]+|[^A-Za-z0-9]+/g) ?? [];
}

/**
 * Natural version-name comparison. Returns > 0 when `a` is newer than `b`,
 * < 0 when older, 0 when equivalent. Numeric runs are compared as big integers
 * (so `1129 > 1130` is false and `24 > 23` is true, no float/parseInt limits),
 * trailing zeros are treated as equivalent (`1.0` == `1.0.0`).
 */
export function compareVersionNames(a: string, b: string): number {
  const ta = tokenize(a);
  const tb = tokenize(b);
  const max = Math.max(ta.length, tb.length);
  for (let i = 0; i < max; i++) {
    const x = ta[i];
    const y = tb[i];
    if (x === undefined && y === undefined) return 0;
    if (x === undefined) {
      if (/^\d+$/.test(y!)) {
        if (BigInt(y!) === 0n) continue;
        return -1;
      }
      if (isSeparator(y!)) continue;
      return -1;
    }
    if (y === undefined) {
      if (/^\d+$/.test(x)) {
        if (BigInt(x) === 0n) continue;
        return 1;
      }
      if (isSeparator(x)) continue;
      return 1;
    }
    if (isSeparator(x) || isSeparator(y)) {
      if (x !== y) return x < y ? -1 : 1;
      continue;
    }
    const dx = /^\d+$/.test(x);
    const dy = /^\d+$/.test(y);
    if (dx && dy) {
      const nx = BigInt(x);
      const ny = BigInt(y);
      if (nx !== ny) return nx > ny ? 1 : -1;
      continue;
    }
    if (dx !== dy) return dx ? 1 : -1;
    const lx = x.toLowerCase();
    const ly = y.toLowerCase();
    if (lx !== ly) return lx > ly ? 1 : -1;
  }
  return 0;
}

/**
 * Compares the package to be installed against what is installed on the device.
 *  - versionCode differs → higher versionCode wins (`outdated` = package is an upgrade);
 *  - versionCode equal → compare versionName naturally (`outdated` = package has newer name);
 *  - versionCode equal and installed versionName unknown → `same` (legacy behaviour).
 */
export function compareAppVersions(apk: VersionedApp, installed: InstalledVersioned): VersionCmp {
  if (apk.versionCode !== installed.versionCode) {
    return apk.versionCode > installed.versionCode ? "outdated" : "newer";
  }
  const have = installed.versionName?.trim();
  if (!have) return "same";
  const cmp = compareVersionNames(apk.versionName, have);
  return cmp > 0 ? "outdated" : cmp < 0 ? "newer" : "same";
}
