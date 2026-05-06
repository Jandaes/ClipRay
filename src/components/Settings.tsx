import { useState, useEffect, useRef, useCallback } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { useTheme, type Theme } from "../hooks/useTheme";
import { useLanguage, type Language } from "../hooks/useLanguage";
import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";

function Settings({ onClose, onOpenSnippets }: { onClose: () => void; onOpenSnippets?: () => void }) {
  const { t } = useTranslation();
  const { theme, setTheme } = useTheme();
  const { language, setLanguage } = useLanguage();
  const [autoStart, setAutoStart] = useState(false);
  const [shortcutDisplay, setShortcutDisplay] = useState("⌘⇧V");
  const [recording, setRecording] = useState(false);
  const recordRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    isEnabled().then(setAutoStart).catch(() => {});
    invoke<string>("get_current_shortcut").then((s) => {
      setShortcutDisplay(formatShortcut(s));
    }).catch(() => {});
  }, []);

  const toggleAutoStart = async () => {
    try {
      if (autoStart) {
        await disable();
        setAutoStart(false);
      } else {
        await enable();
        setAutoStart(true);
      }
    } catch (e) {
      console.error("Failed to toggle autostart:", e);
    }
  };

  const formatShortcut = (s: string): string => {
    return s
      .replace(/Command/g, "⌘").replace(/Cmd/g, "⌘")
      .replace(/Shift/g, "⇧").replace(/Control/g, "⌃")
      .replace(/Alt/g, "⌥").replace(/Option/g, "⌥")
      .replace(/\+/g, "");
  };

  const handleShortcutKeyDown = useCallback(async (e: React.KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();

    if (e.key === "Escape") {
      setRecording(false);
      return;
    }

    const parts: string[] = [];
    if (e.metaKey || e.ctrlKey) parts.push(navigator.platform.includes("Mac") ? "Command" : "Control");
    if (e.shiftKey) parts.push("Shift");
    if (e.altKey) parts.push("Alt");

    // Only register if a main key is pressed with at least one modifier
    const mainKey = e.key.length === 1 ? e.key.toUpperCase() : null;
    if (mainKey && parts.length > 0) {
      parts.push(mainKey);
      const shortcutStr = parts.join("+");
      try {
        await invoke("update_shortcut", { shortcutStr });
        setShortcutDisplay(formatShortcut(shortcutStr));
        setRecording(false);
      } catch (err) {
        console.error("Failed to update shortcut:", err);
      }
    }
  }, []);

  const themeOptions: { value: Theme; label: string }[] = [
    { value: "system", label: t("settings.themeSystem") },
    { value: "light", label: t("settings.themeLight") },
    { value: "dark", label: t("settings.themeDark") },
  ];

  const langOptions: { value: Language; label: string }[] = [
    { value: "en", label: "English" },
    { value: "zh", label: "中文" },
  ];

  return (
    <div className="flex flex-col h-screen bg-background select-none">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3 border-b border-border">
        <h2 className="text-sm font-semibold text-foreground">{t("settings.title")}</h2>
        <button
          className="text-muted-foreground hover:text-foreground transition-colors text-sm px-2 py-0.5 rounded hover:bg-accent"
          onClick={onClose}
        >
          {t("settings.close")}
        </button>
      </div>

      {/* Settings List */}
      <div className="flex-1 overflow-y-auto">
        {/* Language */}
        <div className="flex items-center justify-between px-4 py-3 border-b border-border">
          <span className="text-sm text-foreground">{t("settings.language")}</span>
          <div className="flex gap-1">
            {langOptions.map((opt) => (
              <button
                key={opt.value}
                className={`text-xs px-2.5 py-1 rounded transition-colors ${
                  language === opt.value
                    ? "bg-primary text-primary-foreground"
                    : "bg-secondary text-secondary-foreground hover:bg-accent"
                }`}
                onClick={() => setLanguage(opt.value)}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        {/* Theme */}
        <div className="flex items-center justify-between px-4 py-3 border-b border-border">
          <span className="text-sm text-foreground">{t("settings.theme")}</span>
          <div className="flex gap-1">
            {themeOptions.map((opt) => (
              <button
                key={opt.value}
                className={`text-xs px-2.5 py-1 rounded transition-colors ${
                  theme === opt.value
                    ? "bg-primary text-primary-foreground"
                    : "bg-secondary text-secondary-foreground hover:bg-accent"
                }`}
                onClick={() => setTheme(opt.value)}
              >
                {opt.label}
              </button>
            ))}
          </div>
        </div>

        {/* Shortcut */}
        <div className="flex items-center justify-between px-4 py-3 border-b border-border">
          <span className="text-sm text-foreground">{t("settings.shortcut")}</span>
          {recording ? (
            <button
              ref={recordRef}
              className="text-xs px-2.5 py-1 rounded bg-primary text-primary-foreground animate-pulse"
              onKeyDown={handleShortcutKeyDown}
              autoFocus
              onBlur={() => setRecording(false)}
            >
              {t("settings.pressKeys", "Press keys...")}
            </button>
          ) : (
            <button
              className="text-xs px-2 py-1 bg-secondary text-secondary-foreground rounded font-mono hover:bg-accent transition-colors"
              onClick={() => setRecording(true)}
            >
              {shortcutDisplay}
            </button>
          )}
        </div>

        {/* Auto-start */}
        <div className="flex items-center justify-between px-4 py-3 border-b border-border">
          <span className="text-sm text-foreground">{t("settings.autoStart")}</span>
          <button
            onClick={toggleAutoStart}
            className={`relative w-9 h-5 rounded-full transition-colors ${
              autoStart ? "bg-primary" : "bg-secondary"
            }`}
          >
            <span
              className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform ${
                autoStart ? "translate-x-4" : ""
              }`}
            />
          </button>
        </div>

        {/* Snippets */}
        {onOpenSnippets && (
          <div className="flex items-center justify-between px-4 py-3 border-b border-border">
            <span className="text-sm text-foreground">{t("snippets.title", "Snippets")}</span>
            <button
              className="text-xs px-2.5 py-1 rounded bg-secondary text-secondary-foreground hover:bg-accent transition-colors"
              onClick={onOpenSnippets}
            >
              {t("snippets.manage", "Manage")}
            </button>
          </div>
        )}

        {/* Version */}
        <div className="flex items-center justify-between px-4 py-3">
          <span className="text-sm text-muted-foreground">{t("settings.version")}</span>
          <span className="text-xs text-muted-foreground">0.1.0</span>
        </div>
      </div>
    </div>
  );
}

export default Settings;
