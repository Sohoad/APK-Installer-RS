import type { EndpointForm } from "../lib/useEndpoint";
import { suggestionSourceLabel } from "../lib/useEndpoint";
import { Icon } from "./Icons";
import { SuggestInput } from "./SuggestInput";

/** IP + port inputs with IP autocomplete and automatic port fill. */
export function EndpointFields({
  form,
  disabled,
  autoFocusIp,
  ipLabel = "IP 地址",
  ipPlaceholder = "例如 192.168.1.25",
  portPlaceholder = "5555",
  onEnter,
  compact,
}: {
  form: EndpointForm;
  disabled?: boolean;
  autoFocusIp?: boolean;
  ipLabel?: string;
  ipPlaceholder?: string;
  portPlaceholder?: string;
  onEnter?: () => void;
  compact?: boolean;
}) {
  return (
    <div className="endpoint-block">
      <div className={`endpoint-fields ${compact ? "compact" : ""}`}>
        <div className="field endpoint-ip">
          <label className="field-label">{ipLabel}</label>
          <SuggestInput
            value={form.ip}
            onChange={form.changeIp}
            onPick={form.pick}
            onSuggestions={form.onSuggestions}
            placeholder={ipPlaceholder}
            disabled={disabled}
            autoFocus={autoFocusIp}
            ariaLabel={ipLabel}
            onEnter={onEnter}
          />
        </div>
        <div className="field endpoint-port">
          <label className="field-label">端口</label>
          <input
            className="input"
            value={form.port}
            onChange={(e) => form.changePort(e.target.value)}
            placeholder={portPlaceholder}
            disabled={disabled}
            inputMode="numeric"
            autoComplete="off"
            aria-label="端口"
            onKeyDown={(e) => {
              if (e.key === "Enter" && onEnter) {
                e.preventDefault();
                onEnter();
              }
            }}
          />
        </div>
      </div>
      {form.portSource ? (
        <div className="field-hint accent">
          <Icon name="sparkles" size={14} />
          端口 {form.port} 已根据{suggestionSourceLabel(form.portSource)}自动填入，可手动修改
        </div>
      ) : (
        <div className="field-hint">
          {disabled
            ? "正在连接…"
            : "输入 IP 时会给出历史记录、mDNS 发现与本机网络的推测；选中带端口的条目会自动填好端口。"}
        </div>
      )}
    </div>
  );
}
