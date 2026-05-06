import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import en from "./en";
import zh from "./zh";

const savedLang = localStorage.getItem("clipray-language") || "en";

i18n.use(initReactI18next).init({
  resources: {
    en: { translation: en },
    zh: { translation: zh },
  },
  lng: savedLang,
  fallbackLng: "en",
  interpolation: {
    escapeValue: false,
  },
});

// Update tray menu with localized labels on startup
const trayLabels: Record<string, { show: string; quit: string }> = {
  en: { show: en.tray.show, quit: en.tray.quit },
  zh: { show: zh.tray.show, quit: zh.tray.quit },
};
const labels = trayLabels[savedLang] || trayLabels.en;
invoke("update_tray_menu", { showLabel: labels.show, quitLabel: labels.quit }).catch(() => {});

export default i18n;
