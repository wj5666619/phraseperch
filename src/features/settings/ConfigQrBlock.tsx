import { useState } from "react";
import { QRCodeCanvas } from "qrcode.react";

interface ConfigQrBlockProps {
  value: string;
  ready: boolean;
  title: string;
  hint: string;
  emptyHint: string;
  revealLabel: string;
  revealHint: string;
}

/** 配置分享二维码：承载凭据，默认隐藏，点击后才在屏幕上显示。 */
export function ConfigQrBlock({
  value,
  ready,
  title,
  hint,
  emptyHint,
  revealLabel,
  revealHint,
}: ConfigQrBlockProps) {
  const [revealed, setRevealed] = useState(false);
  const shown = ready && revealed;

  return (
    <div className="config-qr">
      <div className="config-qr__code">
        {shown ? (
          <QRCodeCanvas value={value} size={80} level="M" includeMargin={false} />
        ) : ready ? (
          <button
            type="button"
            className="config-qr__reveal"
            onClick={() => setRevealed(true)}
          >
            {revealLabel}
          </button>
        ) : (
          <div className="config-qr__placeholder" aria-hidden="true" />
        )}
        <div className="config-qr__label">SCAN ME</div>
      </div>
      <div className="config-qr__meta">
        <div className="config-qr__title">{title}</div>
        <div className="config-qr__hint">{!ready ? emptyHint : shown ? hint : revealHint}</div>
      </div>
    </div>
  );
}
