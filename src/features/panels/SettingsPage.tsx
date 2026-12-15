import { lazy, Suspense, useEffect, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import PanelShell from "../../shared/components/PanelShell";
import { useT, normalizeLang, I18nProvider, type Lang } from "../../shared/i18n";
import { applyAppearance } from "../../shared/appearance";
import { api } from "../../shared/ipc";

const SettingsPanel = lazy(() => import("../settings/SettingsPanel"));

function SettingsInner() {
  const t = useT();

  // 数据变更后通知主窗刷新设置 / 列表（独立窗口内不直接持有主窗状态）。
  const notifyChanged = () => {
    void emit("settings-changed", {});
    void emit("entries-changed", {});
  };

  return (
    <PanelShell title={t("drawer.settings")}>
      <Suspense fallback={null}>
        <SettingsPanel onChanged={notifyChanged} />
      </Suspense>
    </PanelShell>
  );
}

export default function SettingsPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => {
      setLang(normalizeLang(s.language));
      applyAppearance(s);
    });
  }, []);
  return (
    <I18nProvider lang={lang}>
      <SettingsInner />
    </I18nProvider>
  );
}
