import { useEffect, useState } from "react";
import PanelShell from "../../shared/components/PanelShell";
import StickerManager from "../sticker/StickerManager";
import { api } from "../../shared/ipc";
import { useT, normalizeLang, I18nProvider, type Lang } from "../../shared/i18n";
import { applyAppearance } from "../../shared/appearance";

function StickerInner() {
  const t = useT();
  return (
    <PanelShell title={t("drawer.sticker")}>
      <StickerManager />
    </PanelShell>
  );
}

export default function StickerManagerPage() {
  const [lang, setLang] = useState<Lang>("zh");
  useEffect(() => {
    api.getSettings().then((s) => {
      setLang(normalizeLang(s.language));
      applyAppearance(s);
    });
  }, []);
  return (
    <I18nProvider lang={lang}>
      <StickerInner />
    </I18nProvider>
  );
}
