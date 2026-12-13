import { useEffect } from "react";
import { AlertTriangle } from "lucide-react";
import { useT } from "../../shared/i18n";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message?: string;
  confirmText?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export default function ConfirmDialog({
  open,
  title,
  message,
  confirmText,
  danger = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const tr = useT();

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCancel();
      } else if (e.key === "Enter") {
        e.preventDefault();
        onConfirm();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onCancel, onConfirm]);

  if (!open) return null;
  return (
    <div className="modal-overlay" onClick={onCancel}>
      <div
        className="modal-card"
        role="dialog"
        aria-modal="true"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-card__icon">
          <AlertTriangle size={20} className={danger ? "danger" : ""} />
        </div>
        <div className="modal-card__title">{title}</div>
        {message && <div className="modal-card__msg">{message}</div>}
        <div className="modal-card__actions">
          <button className="btn" onClick={onCancel}>
            {tr("action.cancel")}
          </button>
          <button
            className={`btn ${danger ? "btn--danger" : ""}`}
            onClick={onConfirm}
          >
            {confirmText ?? tr("action.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
