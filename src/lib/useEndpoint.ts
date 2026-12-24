import { useCallback, useRef, useState } from "react";
import type { IpSuggestion } from "../types";

export interface EndpointForm {
  ip: string;
  port: string;
  sugs: IpSuggestion[];
  /** Source label of an auto-filled port, or null when manually typed. */
  portSource: string | null;
  changeIp: (v: string) => void;
  changePort: (v: string) => void;
  pick: (s: IpSuggestion) => void;
  onSuggestions: (list: IpSuggestion[]) => void;
  reset: (ip?: string, port?: string) => void;
  setIpDirect: (v: string) => void;
  setPortDirect: (v: string) => void;
}

export const SOURCE_LABELS: Record<string, string> = {
  history: "历史记录",
  mdns: "mDNS 发现",
  connected: "已连接设备",
  lan: "本机网络",
  guess: "推测",
  input: "当前输入",
};

export function suggestionSourceLabel(source: string): string {
  return SOURCE_LABELS[source] ?? source;
}

/**
 * State for an editable "IP : port" endpoint pair.
 * When the user types an IP that matches a saved record or an mDNS service,
 * the port is filled automatically (and can still be edited manually).
 */
export function useEndpoint(initialIp = "", initialPort = ""): EndpointForm {
  const [ip, setIp] = useState(initialIp);
  const [port, setPort] = useState(initialPort);
  const [sugs, setSugs] = useState<IpSuggestion[]>([]);
  const [portSource, setPortSource] = useState<string | null>(null);
  const ipRef = useRef(ip);
  const portRef = useRef(port);
  const autoPortRef = useRef("");
  ipRef.current = ip;
  portRef.current = port;

  const onSuggestions = useCallback((list: IpSuggestion[]) => {
    setSugs(list);
    const curIp = ipRef.current.trim();
    const curPort = portRef.current;
    if (!curIp) return;
    // Do not override a port the user typed manually.
    if (curPort !== "" && curPort !== autoPortRef.current) return;
    const hit = list.find(
      (s) => s.ip === curIp && s.port != null && s.source !== "input" && s.source !== "guess",
    );
    if (hit && hit.port != null) {
      const p = String(hit.port);
      if (curPort !== p) {
        autoPortRef.current = p;
        setPort(p);
        setPortSource(hit.source);
      }
    }
  }, []);

  const changeIp = useCallback((raw: string) => {
    // Support pasting "192.168.1.25:44429" into the IP field.
    let val = raw;
    let pastedPort: string | null = null;
    const m = raw.match(/^([0-9.]+):(\d{1,5})$/);
    if (m) {
      val = m[1];
      pastedPort = m[2];
    }
    if (val !== ipRef.current) {
      setSugs([]);
      if (autoPortRef.current && portRef.current === autoPortRef.current) {
        autoPortRef.current = "";
        setPort("");
      }
      setPortSource(null);
    }
    setIp(val);
    if (pastedPort) {
      autoPortRef.current = pastedPort;
      setPort(pastedPort);
      setPortSource("input");
    }
  }, []);

  const changePort = useCallback((v: string) => {
    const clean = v.replace(/[^0-9]/g, "").slice(0, 5);
    if (clean !== autoPortRef.current) {
      autoPortRef.current = "";
      setPortSource(null);
    }
    setPort(clean);
  }, []);

  const pick = useCallback((s: IpSuggestion) => {
    setSugs([]);
    setIp(s.ip);
    if (s.port != null) {
      autoPortRef.current = String(s.port);
      setPort(String(s.port));
      setPortSource(s.source);
    } else if (portRef.current === autoPortRef.current) {
      autoPortRef.current = "";
      setPort("");
      setPortSource(null);
    }
  }, []);

  const reset = useCallback((i = "", p = "") => {
    ipRef.current = i;
    portRef.current = p;
    setIp(i);
    setPort(p);
    setSugs([]);
    autoPortRef.current = "";
    setPortSource(null);
  }, []);

  const setIpDirect = useCallback((v: string) => {
    ipRef.current = v;
    setIp(v);
    setSugs([]);
  }, []);

  const setPortDirect = useCallback((v: string) => {
    portRef.current = v;
    autoPortRef.current = "";
    setPort(v);
    setPortSource(null);
  }, []);

  return {
    ip,
    port,
    sugs,
    portSource,
    changeIp,
    changePort,
    pick,
    onSuggestions,
    reset,
    setIpDirect,
    setPortDirect,
  };
}
