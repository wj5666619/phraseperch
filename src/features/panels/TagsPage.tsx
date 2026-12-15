import { useEffect, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import PanelShell from "../../shared/components/PanelShell";
import TagManager from "../tags/TagManager";
import { api } from "../../shared/ipc";
import type { ClipboardEntry } from "../../shared/types";
import { useT, normalizeLang, I18nProvider, type Lang } from "../../shared/i18n";
import { applyAppearance } from "../../shared/appearance";

function TagsInner() {
  const t = useT();
  const [entries, setEntries] = useState<ClipboardEntry[]>([]);

  useEffect(() => {
    api.listEntries().then(setEntries);
  }, []);

  const handleChanged = () => {
    void emit("entries-changed", {});
    void emit("settings-changed", {});
  };

  const handleSelectTag = (tag: string) => {
    void emit("tag-selected", { tag });
  };

  return (
    <PanelShell title={t("drawer.tags")}>
      <TagManager
        entries={entries}
        activeTag=""
        onSelectTag={handleSelectTag}
        onChanged={handleChanged}
      />
    </PanelShell>
  );
}

export default function TagsPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => {
      setLang(normalizeLang(s.language));
      applyAppearance(s);
    });
  }, []);
  return (
    <I18nProvider lang={lang}>
      <TagsInner />
    </I18nProvider>
  );
}
