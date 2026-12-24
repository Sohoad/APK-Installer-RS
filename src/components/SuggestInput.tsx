import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { IpSuggestion } from "../types";
import { suggestionSourceLabel } from "../lib/useEndpoint";

/**
 * IPv4 input with live autocomplete. Suggestions come from the Rust backend:
 * saved wireless records, mDNS services, connected ADB devices, the ARP table
 * and local-subnet guesses. Supports ↑/↓/Enter/Esc.
 */
export function SuggestInput({
  value,
  onChange,
  onPick,
  onSuggestions,
  placeholder,
  autoFocus,
  disabled,
  invalid,
  ariaLabel,
  id,
  onEnter,
}: {
  value: string;
  onChange: (v: string) => void;
  onPick: (s: IpSuggestion) => void;
  onSuggestions?: (list: IpSuggestion[]) => void;
  placeholder?: string;
  autoFocus?: boolean;
  disabled?: boolean;
  invalid?: boolean;
  ariaLabel?: string;
  id?: string;
  onEnter?: () => void;
}) {
  const [sugs, setSugs] = useState<IpSuggestion[]>([]);
  const [focused, setFocused] = useState(false);
  const [hi, setHi] = useState(0);
  const seqRef = useRef(0);
  const cbRef = useRef(onSuggestions);
  cbRef.current = onSuggestions;
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (autoFocus) {
      const t = setTimeout(() => inputRef.current?.focus(), 60);
      return () => clearTimeout(t);
    }
  }, [autoFocus]);

  useEffect(() => {
    if (disabled) {
      setSugs([]);
      return;
    }
    const seq = ++seqRef.current;
    const timer = setTimeout(async () => {
      try {
        const list = await api.suggestIp(value.trim());
        if (seq !== seqRef.current) return;
        setSugs(list);
        setHi(0);
        cbRef.current?.(list);
      } catch {
        if (seq !== seqRef.current) return;
        setSugs([]);
        cbRef.current?.([]);
      }
    }, 110);
    return () => clearTimeout(timer);
  }, [value, disabled]);

  const open = focused && !disabled && sugs.length > 0;

  const choose = (s: IpSuggestion) => {
    onPick(s);
    setFocused(false);
    setHi(0);
  };

  return (
    <div className={`sg-wrap ${open ? "open" : ""}`}>
      <input
        ref={inputRef}
        id={id}
        className={`input sg-input ${invalid ? "invalid" : ""}`}
        value={value}
        onChange={(e) => {
          setFocused(true);
          onChange(e.target.value);
        }}
        onFocus={() => setFocused(true)}
        onBlur={() => setTimeout(() => setFocused(false), 120)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" && open) {
            e.preventDefault();
            setHi((h) => (h + 1) % sugs.length);
          } else if (e.key === "ArrowUp" && open) {
            e.preventDefault();
            setHi((h) => (h - 1 + sugs.length) % sugs.length);
          } else if (e.key === "Enter") {
            if (open) {
              e.preventDefault();
              choose(sugs[hi] ?? sugs[0]);
            } else if (onEnter) {
              e.preventDefault();
              onEnter();
            }
          } else if (e.key === "Escape") {
            setFocused(false);
          } else if (e.key === "Tab") {
            setFocused(false);
          }
        }}
        placeholder={placeholder}
        autoComplete="off"
        spellCheck={false}
        disabled={disabled}
        aria-label={ariaLabel}
        inputMode="decimal"
      />
      {open ? (
        <div className="sg-menu" role="listbox" aria-label="IP 推测建议">
          {sugs.map((s, i) => (
            <div
              key={`${s.ip}:${s.port ?? ""}:${s.source}`}
              role="option"
              aria-selected={i === hi}
              className={`sg-item ${i === hi ? "active" : ""}`}
              onMouseEnter={() => setHi(i)}
              onMouseDown={(e) => {
                e.preventDefault();
                choose(s);
              }}
            >
              <span className={`sg-dot src-${s.source}`} />
              <span className="sg-main">
                <span className="sg-ip">
                  {s.ip}
                  {s.port != null ? <span className="sg-port">:{s.port}</span> : null}
                </span>
                <span className="sg-meta">
                  {suggestionSourceLabel(s.source)}
                  {s.title ? ` · ${s.title}` : ""}
                </span>
              </span>
              {s.port != null ? <span className="sg-fill">点击填入</span> : null}
            </div>
          ))}
          <div className="sg-foot">↑↓ 选择 · Enter 确认 · Esc 关闭</div>
        </div>
      ) : null}
    </div>
  );
}
