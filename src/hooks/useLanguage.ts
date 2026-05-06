import { useCallback } from "react";
import { useTranslation } from "react-i18next";

export type Language = "en" | "zh";

export function useLanguage() {
  const { i18n } = useTranslation();

  const language = (i18n.language as Language) || "en";

  const setLanguage = useCallback((lang: Language) => {
    i18n.changeLanguage(lang);
    localStorage.setItem("clipray-language", lang);
  }, [i18n]);

  return { language, setLanguage };
}
