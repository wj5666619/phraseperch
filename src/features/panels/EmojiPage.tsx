import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import EmojiPicker from "../emoji/EmojiPicker";
import { api } from "../../shared/ipc";
import { normalizeLang, I18nProvider, type Lang } from "../../shared/i18n";
import { applyAppearance } from "../../shared/appearance";

function EmojiInner() {
  const win = getCurrentWindow();
  return (
    <div className="panel-shell app-shell">
      <EmojiPicker embedded onClose={() => void win.close()} />
    </div>
  );
}

export default function EmojiPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => {
      setLang(normalizeLang(s.language));
      applyAppearance(s);
    });
  }, []);
  return (
    <I18nProvider lang={lang}>
      <EmojiInner />
    </I18nProvider>
  );
}
