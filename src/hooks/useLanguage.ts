import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";

export type Language = "en" | "zh";

const trayLabels: Record<Language, { show: string; quit: string }> = {
  en: { show: "Show ClipRay", quit: "Quit" },
  zh: { show: "显示 ClipRay", quit: "退出" },
};

export function useLanguage() {
  const { i18n } = useTranslation();

  const language = (i18n.language as Language) || "en";

  const updateTray = useCallback((lang: Language) => {
    const labels = trayLabels[lang] || trayLabels.en;
    invoke("update_tray_menu", { showLabel: labels.show, quitLabel: labels.quit }).catch(() => {});
  }, []);

  const setLanguage = useCallback((lang: Language) => {
    i18n.changeLanguage(lang);
    localStorage.setItem("clipray-language", lang);
    updateTray(lang);
  }, [i18n, updateTray]);

  return { language, setLanguage, updateTray };
}
