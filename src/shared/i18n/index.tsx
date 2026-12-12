import { createContext, useCallback, useContext, type ReactNode } from "react";
import { zhDict } from "./zh";
import { enDict } from "./en";

export type Lang = "zh" | "en";

const DICTS: Record<Lang, Record<string, string>> = {
  zh: zhDict,
  en: enDict,
};

export function normalizeLang(raw?: string): Lang {
  return raw === "en" ? "en" : "zh";
}

interface I18nValue {
  lang: Lang;
  t: (key: string) => string;
}

const I18nCtx = createContext<I18nValue>({ lang: "zh", t: (k) => k });

export function I18nProvider({
  lang,
  children,
}: {
  lang: Lang;
  children: ReactNode;
}) {
  const dict = DICTS[lang];
  const t = useCallback(
    (key: string) => dict[key] ?? zhDict[key] ?? key,
    [dict]
  );
  return <I18nCtx.Provider value={{ lang, t }}>{children}</I18nCtx.Provider>;
}

export function useT() {
  return useContext(I18nCtx).t;
}

export function useLang(): Lang {
  return useContext(I18nCtx).lang;
}
