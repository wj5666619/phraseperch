import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { useT } from "../../shared/i18n";

interface Props {
  open: boolean;
  title: string;
  placeholder?: string;
  confirmText?: string;
  onConfirm: (text: string) => void;
  onCancel: () => void;
}

export default function TextInputDialog({
  open,
  title,
  placeholder,
  confirmText,
  onConfirm,
  onCancel,
}: Props) {
  const tr = useT();
  const [text, setText] = useState("");

  useEffect(() => {
    if (open) setText("");
  }, [open]);

  if (!open) return null;

  const submit = () => {
    const value = text.trim();
    if (!value) return;
    onConfirm(value);
  };

  return (
    <div className="modal-overlay" onClick={onCancel}>
      <div
        className="modal-card"
        role="dialog"
        aria-modal="true"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-card__title">{title}</div>
        <textarea
          autoFocus
          rows={6}
          className="text-input-dialog__field"
          placeholder={placeholder}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) submit();
            if (e.key === "Escape") onCancel();
          }}
        />
        <div className="modal-card__actions">
          <button className="btn" onClick={onCancel}>
            {tr("action.cancel")}
          </button>
          <button className="btn" onClick={submit} disabled={!text.trim()}>
            <Plus size={15} /> {confirmText ?? tr("action.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
