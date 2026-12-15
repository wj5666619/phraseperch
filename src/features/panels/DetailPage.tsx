import { useCallback, useEffect, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import PanelShell from "../../shared/components/PanelShell";
import DetailPane from "../detail/DetailPane";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";
import { useT, normalizeLang, I18nProvider, type Lang } from "../../shared/i18n";
import { applyAppearance } from "../../shared/appearance";

function detailId(): number {
  const m = window.location.hash.match(/#detail\/(\d+)/);
  return m ? Number(m[1]) : NaN;
}

function DetailInner() {
  const t = useT();
  const win = getCurrentWindow();
  const [entry, setEntry] = useState<ClipboardEntry | null>(null);

  const load = useCallback((id: number) => {
    if (Number.isNaN(id)) return;
    api
      .getEntry(id)
      .then(setEntry)
      .catch(() => setEntry(null));
  }, []);

  useEffect(() => {
    load(detailId());
  }, [load]);

  // 跟随主窗选中条目切换；详情窗已开时由主窗广播 entry-selected。
  useEffect(() => {
    let un: (() => void) | undefined;
    listen<{ id: number }>("entry-selected", (e) => {
      load(e.payload.id);
    }).then((u) => (un = u));
    return () => {
      un?.();
    };
  }, [load]);

  const handleChanged = () => {
    void emit("entries-changed", {});
    load(detailId());
  };

  const handleDelete = (id: number) => {
    void api.deleteEntry(id);
    void emit("entries-changed", {});
    setEntry(null);
  };

  return (
    <PanelShell title={t("detail.title")}>
      <DetailPane
        entry={entry}
        onClose={() => void win.close()}
        onChanged={handleChanged}
        onDelete={handleDelete}
      />
    </PanelShell>
  );
}

export default function DetailPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => {
      setLang(normalizeLang(s.language));
      applyAppearance(s);
    });
  }, []);
  return (
    <I18nProvider lang={lang}>
      <DetailInner />
    </I18nProvider>
  );
}
