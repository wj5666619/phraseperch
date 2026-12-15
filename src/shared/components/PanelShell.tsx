import type { ReactNode } from "react";
import { X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useT } from "../../shared/i18n";

interface Props {
  title: string;
  children: ReactNode;
  /** 关闭按钮文案/标题；不传则用通用关闭。 */
  closeLabel?: string;
  /** 覆盖默认关闭行为（默认关闭当前窗口）。 */
  onClose?: () => void;
}

/**
 * 独立系统窗口的通用外壳：无边框标题栏（可拖拽移动）+ 关闭按钮 + 内容区。
 * 供设置 / 标签 / 表情 / 详情等独立面板页复用。
 */
export default function PanelShell({ title, children, closeLabel, onClose }: Props) {
  const t = useT();
  const win = getCurrentWindow();

  const close = () => {
    if (onClose) {
      onClose();
    } else {
      void win.close();
    }
  };

  const onBarMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest("button,input,select,textarea,a,[role='button']")) return;
    e.preventDefault();
    void win.startDragging();
  };

  return (
    <div className="panel-shell app-shell">
      <div className="panel-shell__bar" onMouseDown={onBarMouseDown}>
        <span className="panel-shell__title">{title}</span>
        <button
          className="icon-btn"
          title={closeLabel ?? t("action.close")}
          onClick={close}
        >
          <X size={16} />
        </button>
      </div>
      <div className="panel-shell__body">{children}</div>
    </div>
  );
}
