import { useEffect, useState } from "react";
import { Icon } from "./Icons";
import { Modal } from "./Modal";

export type GuideMode = "wireless" | "usb";

interface ContentProps {
  /** Controlled mode (used by the modal); omit to let the content manage its own tabs. */
  mode?: GuideMode;
  onModeChange?: (m: GuideMode) => void;
  initialMode?: GuideMode;
  /** Render with tighter spacing when embedded inside another form. */
  embedded?: boolean;
}

/**
 * Step-by-step connection guidance for real Android devices. Covers Android 11+
 * wireless debugging (pairing port vs connect port), USB debugging and the
 * usual OEM / authorization pitfalls. The steps are written for real users,
 * not as a generic placeholder.
 */
export function ConnectionGuideContent({
  mode: controlledMode,
  onModeChange,
  initialMode = "wireless",
  embedded = false,
}: ContentProps) {
  const [innerMode, setInnerMode] = useState<GuideMode>(initialMode);
  useEffect(() => {
    setInnerMode(initialMode);
  }, [initialMode]);
  const mode = controlledMode ?? innerMode;
  const setMode = (m: GuideMode) => {
    if (controlledMode === undefined) setInnerMode(m);
    onModeChange?.(m);
  };

  return (
    <div className={`guide-content ${embedded ? "embedded" : ""}`}>
      <div className="tabs guide-tabs">
        <button
          className={`tab ${mode === "wireless" ? "active" : ""}`}
          onClick={() => setMode("wireless")}
        >
          <Icon name="wifi" size={16} />
          无线调试（推荐 · Android 11+）
        </button>
        <button className={`tab ${mode === "usb" ? "active" : ""}`} onClick={() => setMode("usb")}>
          <Icon name="usb" size={16} />
          USB 调试
        </button>
      </div>

      {mode === "wireless" ? (
        <>
          <div className="info-box guide-intro">
            <Icon name="info" size={16} />
            <div>
              <strong>无线调试需要 Android 11 及以上</strong>，并且手机与电脑连接<strong>同一个 Wi-Fi</strong>
              （同一路由器，关闭访客网络 / AP 隔离；电脑不要开会接管局域网流量的 VPN / 代理）。
              Android 10 及更早系统没有“无线调试”菜单，请改用下方的 USB 调试。
            </div>
          </div>

          <ol className="guide-steps">
            <li>
              <div className="guide-step-title">打开开发者选项</div>
              <div className="guide-step-text">
                手机进入「设置 → 关于手机」，连续点击<strong>「版本号」7 次</strong>
                （部分机型是「MIUI 版本」「OS 版本」），按提示输入锁屏密码，直到提示“您已处于开发者模式”。
              </div>
            </li>
            <li>
              <div className="guide-step-title">开启无线调试</div>
              <div className="guide-step-text">
                返回「设置 → 系统 → 开发者选项」（小米/红米：设置 → 更多设置 → 开发者选项；OPPO/一加/realme：设置 →
                其他设置 → 开发者选项）。打开 <strong>USB 调试</strong> 和 <strong>无线调试</strong>
                。首次打开会弹出“允许无线调试？”之类的系统确认，选择允许。
              </div>
            </li>
            <li>
              <div className="guide-step-title">在手机上生成配对码</div>
              <div className="guide-step-text">
                点进「无线调试」→ 选择 <strong>「使用配对码配对设备」</strong>
                。手机会显示 <strong>6 位配对码</strong>、IP 地址和一个<strong>配对端口</strong>。
                <strong>保持这个弹窗不要关闭</strong>，切到电脑操作。
              </div>
            </li>
            <li>
              <div className="guide-step-title">在电脑上配对</div>
              <div className="guide-step-text">
                回到本应用「设备」页 → 点「添加设备」→ 选择「配对码配对」，填写手机弹窗里的 IP
                地址、配对端口和 6 位配对码，点击「配对」。配对成功只代表交换了调试密钥，还不会建立连接。
              </div>
            </li>
            <li>
              <div className="guide-step-title">用连接端口建立连接</div>
              <div className="guide-step-text">
                关闭配对弹窗，回到手机的「无线调试」主页面，查看 <strong>「IP 地址和端口」</strong>
                ——这里的端口是<strong>连接端口</strong>（通常与配对端口不同）。在应用里切换到「直接连接」，填入 IP
                地址和这个连接端口，点击「连接并保存」。如果应用下方“附近设备”已经发现可连接服务，也可以直接点“连接并保存”。
              </div>
            </li>
            <li>
              <div className="guide-step-title">允许这台电脑调试</div>
              <div className="guide-step-text">
                首次连接时手机可能弹出“允许此电脑调试？”。勾选<strong>“一律允许使用这台计算机进行调试”</strong>
                并点允许；连接成功后应用会把该设备保存为无线记录，下次自动重连。
              </div>
            </li>
          </ol>

          <div className="guide-tip">
            <Icon name="alert" size={15} />
            <div>
              <strong>两个端口不要填反：</strong>配对弹窗里的端口只用于「配对」；无线调试主页面的端口才用于「连接」。
              如果路由器重新分配了手机 IP 或端口，在设备页对应记录里点“编辑”改成新值即可。
            </div>
          </div>
        </>
      ) : (
        <>
          <div className="info-box guide-intro">
            <Icon name="info" size={16} />
            <div>
              最稳妥的首次连接方式。USB 调试授权后也可以在本机命令行执行 <code>adb tcpip 5555</code> 切换到无线
              （需要手机和电脑在同一 Wi-Fi，再用 <code>adb connect 手机IP:5555</code>）。
            </div>
          </div>

          <ol className="guide-steps">
            <li>
              <div className="guide-step-title">用支持数据传输的 USB 线连接电脑</div>
              <div className="guide-step-text">
                部分附带的线只能充电，无法传输数据；请换一根数据线，或换一个 USB 口重试。连接后手机通知栏出现 USB
                用途提示时，选择“传输文件 / MTP”（多数机型保持默认即可）。
              </div>
            </li>
            <li>
              <div className="guide-step-title">打开开发者选项</div>
              <div className="guide-step-text">
                手机进入「设置 → 关于手机」，连续点击<strong>「版本号」7 次</strong>（部分机型是「MIUI
                版本」「OS 版本」），输入锁屏密码后提示“您已处于开发者模式”。
              </div>
            </li>
            <li>
              <div className="guide-step-title">开启 USB 调试</div>
              <div className="guide-step-text">
                进入「设置 → 系统 → 开发者选项」，打开 <strong>USB 调试</strong>。部分品牌还有额外开关：
                小米/红米需打开 <strong>「USB 安装」</strong>（可能要求插入 SIM 卡、登录小米账号并联网）；
                OPPO/一加/realme 部分系统需打开「禁止权限监控」或「USB 调试（安全设置）」，按系统提示完成验证。
              </div>
            </li>
            <li>
              <div className="guide-step-title">在手机上允许 USB 调试</div>
              <div className="guide-step-text">
                弹出“允许 USB 调试吗？”时，勾选<strong>“一律允许使用这台计算机进行调试”</strong>，再点「允许」。
                如果没弹窗：解锁手机后重新插拔数据线，或到开发者选项里点「撤销 USB 调试授权」再重插。
              </div>
            </li>
            <li>
              <div className="guide-step-title">在应用里确认设备</div>
              <div className="guide-step-text">
                设备页出现<strong>已授权 / 在线</strong>的设备即可安装应用。若显示“未授权”，解锁手机确认弹窗后点“刷新”；若一直没有设备，
                换线 / 换 USB 口，或在 Windows 设备管理器里检查驱动（带黄色感叹号时安装手机品牌官方 USB 驱动）。
              </div>
            </li>
          </ol>

          <div className="guide-tip">
            <Icon name="info" size={15} />
            <div>
              安装时提示 <code>INSTALL_FAILED_USER_RESTRICTED</code> 或“安装被拒绝”：请确认已打开上面的“USB
              安装”（小米/红米）或允许“通过 USB 安装应用”，并在手机屏幕上确认安装提示。
            </div>
          </div>
        </>
      )}

      <div className="guide-faq">
        <div className="guide-faq-title">
          <Icon name="alert" size={15} /> 常见问题
        </div>
        <div className="guide-faq-item">
          <strong>无线配对失败 / 超时：</strong>确认电脑和手机在同一个 Wi-Fi；关闭电脑的 VPN / 代理；确认填的是配对弹窗里的
          IP 和端口；保持手机配对弹窗不要关闭；再试一次（配对码每次打开都会变化）。
        </div>
        <div className="guide-faq-item">
          <strong>无线调试开关灰掉 / 找不到：</strong>Android 10 及以下没有无线调试功能；部分小米/红米机型要求插入 SIM
          卡、登录小米账号并连接 Wi-Fi 后才会启用无线调试，按系统提示操作。
        </div>
        <div className="guide-faq-item">
          <strong>设备显示 offline：</strong>USB 设备请重新插拔数据线；无线设备请重新打开手机“无线调试”并在设备记录里点“连接”重试，或在应用里重启 ADB。
        </div>
        <div className="guide-faq-item">
          <strong>Android 10 及以下怎么无线连接：</strong>先用 USB 线连接并授权，然后在电脑命令行执行
          <code>adb tcpip 5555</code>，再执行 <code>adb connect 手机IP:5555</code>（手机和电脑需在同一 Wi-Fi）。
        </div>
      </div>
    </div>
  );
}

export function ConnectionGuideModal({
  open,
  onClose,
  initialMode = "wireless",
  onAddPair,
  onAddDirect,
  onOpenDevices,
}: {
  open: boolean;
  onClose: () => void;
  initialMode?: GuideMode;
  onAddPair?: () => void;
  onAddDirect?: () => void;
  onOpenDevices?: () => void;
}) {
  const [mode, setMode] = useState<GuideMode>(initialMode);
  useEffect(() => {
    if (open) setMode(initialMode);
  }, [open, initialMode]);

  return (
    <Modal
      open={open}
      title="设备连接引导"
      subtitle="无线调试（Android 11+）与 USB 调试的分步操作指引"
      onClose={onClose}
      width={700}
      footer={
        <>
          {onOpenDevices ? (
            <button
              className="btn"
              onClick={() => {
                onClose();
                onOpenDevices();
              }}
            >
              <Icon name="devices" size={15} /> 打开设备管理
            </button>
          ) : null}
          <span className="grow" />
          <button className="btn" onClick={onClose}>
            关闭
          </button>
          {onAddDirect ? (
            <button
              className="btn"
              onClick={() => {
                onClose();
                onAddDirect();
              }}
            >
              <Icon name="wifi" size={15} /> 直接连接
            </button>
          ) : null}
          {onAddPair ? (
            <button
              className="btn primary"
              onClick={() => {
                onClose();
                onAddPair();
              }}
            >
              <Icon name="key" size={15} /> 配对码配对
            </button>
          ) : null}
        </>
      }
    >
      <ConnectionGuideContent mode={mode} onModeChange={setMode} />
    </Modal>
  );
}
