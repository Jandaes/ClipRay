import { useState, useEffect, useRef, useCallback } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { useTheme, type Theme } from "../hooks/useTheme";
import { useLanguage, type Language } from "../hooks/useLanguage";
import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";

type TabKey = "general" | "storage" | "appearance" | "advanced" | "ai" | "sync";

const CLIP_TYPES = ["text", "code", "link", "file", "image"] as const;

function Settings({ onClose, onOpenSnippets }: { onClose: () => void; onOpenSnippets?: () => void }) {
  const { t } = useTranslation();
  const { theme, setTheme } = useTheme();
  const { language, setLanguage } = useLanguage();
  const [activeTab, setActiveTab] = useState<TabKey>("general");
  const [autoStart, setAutoStart] = useState(false);
  const [shortcutDisplay, setShortcutDisplay] = useState("⌘⇧V");
  const [recording, setRecording] = useState(false);
  const [historyLimit, setHistoryLimit] = useState(0);
  const [paused, setPaused] = useState(false);
  const [clipFilters, setClipFilters] = useState<string[]>(CLIP_TYPES.map(String));
  const [storageSize, setStorageSize] = useState("...");
  const [aiEnabled, setAiEnabled] = useState(false);
  const [aiEndpoint, setAiEndpoint] = useState("https://api.openai.com/v1");
  const [aiModel, setAiModel] = useState("gpt-4o-mini");
  const [aiApiKey, setAiApiKey] = useState("");
  const [aiTestStatus, setAiTestStatus] = useState<"" | "testing" | "ok" | "error">("");
  // Sync state
  const [syncEnabled, setSyncEnabled] = useState(false);
  const [syncWebdavUrl, setSyncWebdavUrl] = useState("");
  const [syncWebdavUsername, setSyncWebdavUsername] = useState("");
  const [syncWebdavPassword, setSyncWebdavPassword] = useState("");
  const [syncLanEnabled, setSyncLanEnabled] = useState(false);
  const [syncDeviceName, setSyncDeviceName] = useState("");
  const [syncEncryptionPwd, setSyncEncryptionPwd] = useState("");
  const [syncTestStatus, setSyncTestStatus] = useState<"" | "testing" | "ok" | "error">("");
  const [syncLanPeers, setSyncLanPeers] = useState<{ id: string; name: string; ip: string; port: number; connected: boolean }[]>([]);
  const [syncLanScanning, setSyncLanScanning] = useState(false);
  const [syncManualIp, setSyncManualIp] = useState("");
  const [syncManualPort, setSyncManualPort] = useState("52413");
  const [syncManualStatus, setSyncManualStatus] = useState<"" | "connecting" | "ok" | "error">("");
  const recordRef = useRef<HTMLButtonElement>(null);
  const savedShortcutRef = useRef("Command+Shift+V");

  useEffect(() => {
    isEnabled().then(setAutoStart).catch(() => {});
    invoke<string>("get_current_shortcut").then((s) => {
      setShortcutDisplay(formatShortcut(s));
      savedShortcutRef.current = s;
    }).catch(() => {});
    invoke<number>("get_history_limit").then(setHistoryLimit).catch(() => {});
    invoke<boolean>("is_monitoring").then((monitoring) => {
      setPaused(!monitoring);
    }).catch(() => {});
    invoke<string[]>("get_clip_filters").then(setClipFilters).catch(() => {});
    invoke<string>("get_storage_size").then(setStorageSize).catch(() => {});
    invoke<{ enabled: boolean; endpoint: string; model: string; api_key: string }>("ai_config_get").then((cfg) => {
      setAiEnabled(cfg.enabled);
      setAiEndpoint(cfg.endpoint);
      setAiModel(cfg.model);
      setAiApiKey(cfg.api_key);
    }).catch(() => {});
    // Load sync config
    invoke<{ enabled: boolean; webdav: { url: string; username: string; password: string }; lan_enabled: boolean; device_name: string; encryption_password: string }>("sync_get_config").then((cfg) => {
      setSyncEnabled(cfg.enabled);
      setSyncWebdavUrl(cfg.webdav.url);
      setSyncWebdavUsername(cfg.webdav.username);
      setSyncWebdavPassword(cfg.webdav.password);
      setSyncLanEnabled(cfg.lan_enabled);
      setSyncDeviceName(cfg.device_name);
      setSyncEncryptionPwd(cfg.encryption_password);
    }).catch(() => {});
  }, []);

  // Refresh storage size when switching to storage tab
  useEffect(() => {
    if (activeTab === "storage") {
      invoke<string>("get_storage_size").then(setStorageSize).catch(() => {});
    }
  }, [activeTab]);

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

  const handleHistoryLimitChange = async (val: number) => {
    setHistoryLimit(val);
    try {
      await invoke("set_history_limit", { limit: val });
    } catch (e) {
      console.error("Failed to set history limit:", e);
    }
  };

  const toggleMonitoring = async () => {
    try {
      const newMonitoring = await invoke<boolean>("toggle_monitoring");
      setPaused(!newMonitoring);
    } catch (e) {
      console.error("Failed to toggle monitoring:", e);
    }
  };

  const toggleClipFilter = async (type: string) => {
    const newFilters = clipFilters.includes(type)
      ? clipFilters.filter((f) => f !== type)
      : [...clipFilters, type];
    if (newFilters.length === 0) return; // at least one must be enabled
    setClipFilters(newFilters);
    try {
      await invoke("set_clip_filters", { filters: newFilters });
    } catch (e) {
      console.error("Failed to set clip filters:", e);
    }
  };

  const saveAiConfig = async () => {
    try {
      await invoke("ai_config_set", {
        enabled: aiEnabled,
        endpoint: aiEndpoint,
        model: aiModel,
        apiKey: aiApiKey,
      });
    } catch (e) {
      console.error("Failed to save AI config:", e);
    }
  };

  const testSyncConnection = async () => {
    if (!syncWebdavUrl.trim()) {
      setSyncTestStatus("error");
      return;
    }
    setSyncTestStatus("testing");
    try {
      await invoke("sync_test_webdav", {
        url: syncWebdavUrl,
        username: syncWebdavUsername,
        password: syncWebdavPassword,
      });
      setSyncTestStatus("ok");
    } catch (e) {
      console.error("Sync connection test failed:", e);
      setSyncTestStatus("error");
    }
  };

  const scanLanDevices = async () => {
    setSyncLanScanning(true);
    try {
      const peers = await invoke<{ id: string; name: string; ip: string; port: number; connected: boolean }[]>("sync_browse_devices");
      setSyncLanPeers(peers);
    } catch (e) {
      console.error("LAN scan failed:", e);
      setSyncLanPeers([]);
    } finally {
      setSyncLanScanning(false);
    }
  };

  const manualLanConnect = async () => {
    if (!syncManualIp.trim()) return;
    setSyncManualStatus("connecting");
    try {
      await invoke("sync_manual_connect", {
        ip: syncManualIp,
        port: parseInt(syncManualPort) || 52413,
      });
      setSyncManualStatus("ok");
      setTimeout(() => setSyncManualStatus(""), 3000);
    } catch (e) {
      console.error("Manual connect failed:", e);
      setSyncManualStatus("error");
      setTimeout(() => setSyncManualStatus(""), 3000);
    }
  };

  const saveSyncConfig = async () => {
    try {
      await invoke("sync_set_webdav", {
        url: syncWebdavUrl,
        username: syncWebdavUsername,
        password: syncWebdavPassword,
      });
      await invoke("sync_set_lan", {
        enabled: syncLanEnabled,
        deviceName: syncDeviceName,
      });
      await invoke("sync_set_encryption_password", {
        password: syncEncryptionPwd,
      });
    } catch (e) {
      console.error("Failed to save sync config:", e);
    }
  };

  const toggleSyncEnabled = async () => {
    const newVal = !syncEnabled;
    setSyncEnabled(newVal);
    try {
      await invoke("sync_set_enabled", { enabled: newVal });
    } catch (e) {
      console.error("Failed to toggle sync:", e);
    }
  };

  const testAiConnection = async () => {
    if (!aiApiKey.trim()) {
      setAiTestStatus("error");
      return;
    }
    setAiTestStatus("testing");
    try {
      await invoke("ai_test_connection", {
        endpoint: aiEndpoint,
        model: aiModel,
        apiKey: aiApiKey,
      });
      setAiTestStatus("ok");
    } catch (e) {
      console.error("AI connection test failed:", e);
      setAiTestStatus("error");
    }
  };

  const formatShortcut = (s: string): string => {
    return s
      .replace(/Command/g, "⌘").replace(/Cmd/g, "⌘")
      .replace(/Shift/g, "⇧").replace(/Control/g, "⌃")
      .replace(/Alt/g, "⌥").replace(/Option/g, "⌥")
      .replace(/\+/g, "");
  };

  const startRecording = async () => {
    try {
      await invoke("unregister_shortcut");
    } catch (e) {
      console.error("Failed to unregister shortcut:", e);
    }
    setRecording(true);
  };

  const handleShortcutKeyDown = useCallback(async (e: React.KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();

    if (e.key === "Escape") {
      try {
        await invoke("update_shortcut", { shortcutStr: savedShortcutRef.current });
        setShortcutDisplay(formatShortcut(savedShortcutRef.current));
      } catch (err) {
        console.error("Failed to re-register shortcut:", err);
      }
      setRecording(false);
      return;
    }

    const parts: string[] = [];
    if (e.metaKey || e.ctrlKey) parts.push(navigator.platform.includes("Mac") ? "Command" : "Control");
    if (e.shiftKey) parts.push("Shift");
    if (e.altKey) parts.push("Alt");

    const mainKey = e.key.length === 1 ? e.key.toUpperCase() : null;
    if (mainKey && parts.length > 0) {
      parts.push(mainKey);
      const shortcutStr = parts.join("+");
      try {
        await invoke("update_shortcut", { shortcutStr });
        setShortcutDisplay(formatShortcut(shortcutStr));
        savedShortcutRef.current = shortcutStr;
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

  const tabs: { key: TabKey; label: string }[] = [
    { key: "general", label: t("settings.tabGeneral") },
    { key: "storage", label: t("settings.tabStorage") },
    { key: "appearance", label: t("settings.tabAppearance") },
    { key: "advanced", label: t("settings.tabAdvanced") },
    { key: "ai", label: t("settings.tabAI") },
    { key: "sync", label: t("settings.tabSync") },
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

      {/* Tabs */}
      <div className="flex border-b border-border">
        {tabs.map((tab) => (
          <button
            key={tab.key}
            className={`flex-1 text-xs py-2 transition-colors ${
              activeTab === tab.key
                ? "text-foreground border-b-2 border-primary"
                : "text-muted-foreground hover:text-foreground"
            }`}
            onClick={() => setActiveTab(tab.key)}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {/* Tab Content */}
      <div className="flex-1 overflow-y-auto">
        {activeTab === "general" && (
          <>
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
                  onClick={startRecording}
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

            {/* Pause Monitoring */}
            <div className="flex items-center justify-between px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground">{t("settings.pauseMonitor")}</span>
              <button
                onClick={toggleMonitoring}
                className={`relative w-9 h-5 rounded-full transition-colors ${
                  paused ? "bg-primary" : "bg-secondary"
                }`}
              >
                <span
                  className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform ${
                    paused ? "translate-x-4" : ""
                  }`}
                />
              </button>
            </div>
          </>
        )}

        {activeTab === "storage" && (
          <>
            {/* History Limit */}
            <div className="flex items-center justify-between px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground">{t("settings.historyLimit")}</span>
              <div className="flex items-center gap-1.5">
                <input
                  type="number"
                  min={0}
                  max={9999}
                  className="w-16 bg-secondary text-sm text-foreground px-2 py-1 rounded outline-none text-right"
                  value={historyLimit}
                  onChange={(e) => handleHistoryLimitChange(parseInt(e.target.value) || 0)}
                />
                <span className="text-[10px] text-muted-foreground">{t("settings.historyUnlimited")}</span>
              </div>
            </div>

            {/* Storage Used */}
            <div className="flex items-center justify-between px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground">{t("settings.storageUsed")}</span>
              <span className="text-xs text-muted-foreground font-mono">{storageSize}</span>
            </div>

            {/* Clip Type Filters */}
            <div className="px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground block mb-2">{t("settings.clipFilters")}</span>
              <div className="flex flex-wrap gap-2">
                {CLIP_TYPES.map((type) => (
                  <label
                    key={type}
                    className="flex items-center gap-1.5 text-xs text-foreground cursor-pointer"
                  >
                    <input
                      type="checkbox"
                      className="w-3.5 h-3.5 accent-primary"
                      checked={clipFilters.includes(type)}
                      onChange={() => toggleClipFilter(type)}
                    />
                    {t(`clipTypes.${type}`, type)}
                  </label>
                ))}
              </div>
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
          </>
        )}

        {activeTab === "appearance" && (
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
        )}

        {activeTab === "advanced" && (
          /* Version */
          <div className="flex items-center justify-between px-4 py-3">
            <span className="text-sm text-muted-foreground">{t("settings.version")}</span>
            <span className="text-xs text-muted-foreground">0.1.0</span>
          </div>
        )}

        {activeTab === "ai" && (
          <>
            {/* AI Enable */}
            <div className="flex items-center justify-between px-4 py-3 border-b border-border">
              <div>
                <span className="text-sm text-foreground block">{t("settings.aiEnabled")}</span>
                <span className="text-[10px] text-muted-foreground">{t("settings.aiEnabledDesc")}</span>
              </div>
              <button
                onClick={() => {
                  const newVal = !aiEnabled;
                  setAiEnabled(newVal);
                  invoke("ai_config_set", {
                    enabled: newVal,
                    endpoint: aiEndpoint,
                    model: aiModel,
                    apiKey: aiApiKey,
                  }).catch(console.error);
                }}
                className={`relative w-9 h-5 rounded-full transition-colors ${
                  aiEnabled ? "bg-primary" : "bg-secondary"
                }`}
              >
                <span
                  className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform ${
                    aiEnabled ? "translate-x-4" : ""
                  }`}
                />
              </button>
            </div>

            {/* API Endpoint */}
            <div className="px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground block mb-1">{t("settings.aiEndpoint")}</span>
              <input
                type="text"
                className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                placeholder={t("settings.aiEndpointPlaceholder")}
                value={aiEndpoint}
                onChange={(e) => setAiEndpoint(e.target.value)}
                onBlur={saveAiConfig}
              />
            </div>

            {/* Model */}
            <div className="px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground block mb-1">{t("settings.aiModel")}</span>
              <input
                type="text"
                className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                placeholder={t("settings.aiModelPlaceholder")}
                value={aiModel}
                onChange={(e) => setAiModel(e.target.value)}
                onBlur={saveAiConfig}
              />
            </div>

            {/* API Key */}
            <div className="px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground block mb-1">{t("settings.aiApiKey")}</span>
              <input
                type="password"
                className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                placeholder={t("settings.aiApiKeyPlaceholder")}
                value={aiApiKey}
                onChange={(e) => setAiApiKey(e.target.value)}
                onBlur={saveAiConfig}
              />
            </div>

            {/* Test Connection */}
            <div className="px-4 py-3">
              <button
                className={`text-xs px-3 py-1.5 rounded transition-colors ${
                  aiTestStatus === "ok"
                    ? "bg-green-600 text-white"
                    : aiTestStatus === "error"
                    ? "bg-red-600 text-white"
                    : aiTestStatus === "testing"
                    ? "bg-primary/50 text-primary-foreground animate-pulse"
                    : "bg-primary text-primary-foreground hover:bg-primary/80"
                }`}
                onClick={testAiConnection}
                disabled={aiTestStatus === "testing" || !aiApiKey.trim()}
              >
                {aiTestStatus === "testing"
                  ? t("settings.aiTesting")
                  : aiTestStatus === "ok"
                  ? t("settings.aiConnected")
                  : aiTestStatus === "error"
                  ? t("settings.aiConnFailed")
                  : t("settings.aiTestConn")}
              </button>
            </div>
          </>
        )}

        {activeTab === "sync" && (
          <>
            {/* Sync Enable */}
            <div className="flex items-center justify-between px-4 py-3 border-b border-border">
              <div>
                <span className="text-sm text-foreground block">{t("settings.syncEnabled")}</span>
                <span className="text-[10px] text-muted-foreground">{t("settings.syncEnabledDesc")}</span>
              </div>
              <button
                onClick={toggleSyncEnabled}
                className={`relative w-9 h-5 rounded-full transition-colors ${
                  syncEnabled ? "bg-primary" : "bg-secondary"
                }`}
              >
                <span
                  className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform ${
                    syncEnabled ? "translate-x-4" : ""
                  }`}
                />
              </button>
            </div>

            {/* WebDAV Section */}
            <div className="px-4 py-3 border-b border-border">
              <span className="text-sm text-foreground block mb-2">{t("settings.syncWebDAV")}</span>

              <div className="mb-2">
                <span className="text-[10px] text-muted-foreground block mb-0.5">{t("settings.syncWebDAVUrl")}</span>
                <input
                  type="text"
                  className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                  placeholder={t("settings.syncWebDAVUrlPlaceholder")}
                  value={syncWebdavUrl}
                  onChange={(e) => setSyncWebdavUrl(e.target.value)}
                  onBlur={saveSyncConfig}
                />
              </div>

              <div className="mb-2">
                <span className="text-[10px] text-muted-foreground block mb-0.5">{t("settings.syncWebDAVUsername")}</span>
                <input
                  type="text"
                  className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                  value={syncWebdavUsername}
                  onChange={(e) => setSyncWebdavUsername(e.target.value)}
                  onBlur={saveSyncConfig}
                />
              </div>

              <div className="mb-2">
                <span className="text-[10px] text-muted-foreground block mb-0.5">{t("settings.syncWebDAVPassword")}</span>
                <input
                  type="password"
                  className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                  value={syncWebdavPassword}
                  onChange={(e) => setSyncWebdavPassword(e.target.value)}
                  onBlur={saveSyncConfig}
                />
              </div>

              <button
                className={`text-xs px-3 py-1.5 rounded transition-colors ${
                  syncTestStatus === "ok"
                    ? "bg-green-600 text-white"
                    : syncTestStatus === "error"
                    ? "bg-red-600 text-white"
                    : syncTestStatus === "testing"
                    ? "bg-primary/50 text-primary-foreground animate-pulse"
                    : "bg-primary text-primary-foreground hover:bg-primary/80"
                }`}
                onClick={testSyncConnection}
                disabled={syncTestStatus === "testing" || !syncWebdavUrl.trim()}
              >
                {syncTestStatus === "testing"
                  ? t("settings.syncTesting")
                  : syncTestStatus === "ok"
                  ? t("settings.syncConnOk")
                  : syncTestStatus === "error"
                  ? t("settings.syncConnFailed")
                  : t("settings.syncTestConn")}
              </button>
            </div>

            {/* LAN Section */}
            <div className="px-4 py-3 border-b border-border">
              <div className="flex items-center justify-between mb-3">
                <span className="text-sm text-foreground">{t("settings.syncLAN")}</span>
                <button
                  onClick={() => {
                    setSyncLanEnabled(!syncLanEnabled);
                    setTimeout(saveSyncConfig, 0);
                  }}
                  className={`relative w-9 h-5 rounded-full transition-colors ${
                    syncLanEnabled ? "bg-primary" : "bg-secondary"
                  }`}
                >
                  <span
                    className={`absolute top-0.5 left-0.5 w-4 h-4 rounded-full bg-white transition-transform ${
                      syncLanEnabled ? "translate-x-4" : ""
                    }`}
                  />
                </button>
              </div>

              <div className="mb-2">
                <span className="text-[10px] text-muted-foreground block mb-0.5">{t("settings.syncDeviceName")}</span>
                <input
                  type="text"
                  className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                  placeholder={t("settings.syncDeviceNamePlaceholder")}
                  value={syncDeviceName}
                  onChange={(e) => setSyncDeviceName(e.target.value)}
                  onBlur={saveSyncConfig}
                />
              </div>

              {/* Discovered Devices */}
              {syncLanEnabled && (
                <>
                  <div className="flex items-center justify-between mb-2 mt-3">
                    <span className="text-xs text-foreground">{t("settings.syncDiscoveredDevices")} ({syncLanPeers.length})</span>
                    <button
                      onClick={scanLanDevices}
                      disabled={syncLanScanning}
                      className="text-[10px] px-2 py-1 bg-secondary text-secondary-foreground rounded hover:bg-accent transition-colors disabled:opacity-50"
                    >
                      {syncLanScanning ? t("settings.syncScanning") : t("settings.syncScan")}
                    </button>
                  </div>

                  {syncLanPeers.length === 0 && !syncLanScanning && (
                    <p className="text-[10px] text-muted-foreground mb-2">{t("settings.syncNoDevices")}</p>
                  )}

                  {syncLanPeers.map((peer) => (
                    <div key={peer.id} className="flex items-center justify-between py-1.5 border-b border-border/50 last:border-0">
                      <div>
                        <span className="text-xs text-foreground block">{peer.name}</span>
                        <span className="text-[10px] text-muted-foreground">{peer.ip}:{peer.port}</span>
                      </div>
                      <span className="text-[10px] text-green-500">{t("settings.syncOnline")}</span>
                    </div>
                  ))}

                  {/* Manual Connect */}
                  <div className="mt-3 pt-3 border-t border-border">
                    <span className="text-[10px] text-muted-foreground block mb-1.5">{t("settings.syncManualConnect")}</span>
                    <div className="flex gap-1.5">
                      <input
                        type="text"
                        className="flex-1 bg-secondary text-xs text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                        placeholder={t("settings.syncManualIp")}
                        value={syncManualIp}
                        onChange={(e) => setSyncManualIp(e.target.value)}
                      />
                      <input
                        type="text"
                        className="w-16 bg-secondary text-xs text-foreground px-2 py-1.5 rounded outline-none text-center"
                        placeholder="52413"
                        value={syncManualPort}
                        onChange={(e) => setSyncManualPort(e.target.value)}
                      />
                      <button
                        onClick={manualLanConnect}
                        disabled={syncManualStatus === "connecting" || !syncManualIp.trim()}
                        className={`text-[10px] px-2 py-1.5 rounded transition-colors disabled:opacity-50 ${
                          syncManualStatus === "ok"
                            ? "bg-green-600 text-white"
                            : syncManualStatus === "error"
                            ? "bg-red-600 text-white"
                            : syncManualStatus === "connecting"
                            ? "bg-primary/50 text-primary-foreground animate-pulse"
                            : "bg-primary text-primary-foreground hover:bg-primary/80"
                        }`}
                      >
                        {syncManualStatus === "ok"
                          ? t("settings.syncConnected")
                          : syncManualStatus === "error"
                          ? t("settings.syncConnectFailed")
                          : t("settings.syncConnect")}
                      </button>
                    </div>
                  </div>
                </>
              )}
            </div>

            {/* Encryption Password */}
            <div className="px-4 py-3">
              <span className="text-sm text-foreground block mb-1">{t("settings.syncEncryption")}</span>
              <span className="text-[10px] text-muted-foreground block mb-1">{t("settings.syncEncryptionDesc")}</span>
              <input
                type="password"
                className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
                placeholder={t("settings.syncEncryptionPlaceholder")}
                value={syncEncryptionPwd}
                onChange={(e) => setSyncEncryptionPwd(e.target.value)}
                onBlur={saveSyncConfig}
              />
            </div>
          </>
        )}
      </div>
    </div>
  );
}

export default Settings;
