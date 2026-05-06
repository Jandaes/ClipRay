import { useEffect, useRef, useState, useCallback } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "react-i18next";
import hljs from "highlight.js/lib/core";
import javascript from "highlight.js/lib/languages/javascript";
import typescript from "highlight.js/lib/languages/typescript";
import python from "highlight.js/lib/languages/python";
import rust from "highlight.js/lib/languages/rust";
import go from "highlight.js/lib/languages/go";
import java from "highlight.js/lib/languages/java";
import cpp from "highlight.js/lib/languages/cpp";
import c from "highlight.js/lib/languages/c";
import bash from "highlight.js/lib/languages/bash";
import sql from "highlight.js/lib/languages/sql";
import xml from "highlight.js/lib/languages/xml";
import css from "highlight.js/lib/languages/css";
import json from "highlight.js/lib/languages/json";
import yaml from "highlight.js/lib/languages/yaml";
import toml from "highlight.js/lib/languages/ini";
import "highlight.js/styles/github.css";

hljs.registerLanguage("javascript", javascript);
hljs.registerLanguage("typescript", typescript);
hljs.registerLanguage("python", python);
hljs.registerLanguage("rust", rust);
hljs.registerLanguage("go", go);
hljs.registerLanguage("java", java);
hljs.registerLanguage("cpp", cpp);
hljs.registerLanguage("c", c);
hljs.registerLanguage("bash", bash);
hljs.registerLanguage("sql", sql);
hljs.registerLanguage("html", xml);
hljs.registerLanguage("css", css);
hljs.registerLanguage("json", json);
hljs.registerLanguage("yaml", yaml);
hljs.registerLanguage("toml", toml);
import { useClips } from "./hooks/useClips";
import { useTheme } from "./hooks/useTheme";
import type { Clip } from "./types";
import Settings from "./components/Settings";
import Snippets from "./components/Snippets";

function formatTime(isoStr: string, lang: string): string {
  try {
    const d = new Date(isoStr);
    const now = new Date();
    const diffMs = now.getTime() - d.getTime();
    const diffMin = Math.floor(diffMs / 60000);
    if (diffMin < 1) return lang === "zh" ? "刚刚" : "just now";
    if (diffMin < 60) return lang === "zh" ? `${diffMin} 分钟前` : `${diffMin}m ago`;
    const diffH = Math.floor(diffMin / 60);
    if (diffH < 24) return lang === "zh" ? `${diffH} 小时前` : `${diffH}h ago`;
    return d.toLocaleDateString(lang === "zh" ? "zh-CN" : "en-US", {
      month: "short", day: "numeric", hour: "2-digit", minute: "2-digit",
    });
  } catch {
    return isoStr;
  }
}

function ClipItem({
  clip,
  selected,
  onSelect,
  onPaste,
  onDelete,
  onTogglePin,
  onHover,
  onSaveSnippet,
  index,
}: {
  clip: Clip;
  selected: boolean;
  onSelect: () => void;
  onPaste: (content: string) => void;
  onDelete: (id: string) => void;
  onTogglePin: (id: string) => void;
  onHover: (clip: Clip, rect: DOMRect) => void;
  onSaveSnippet: (clip: Clip) => void;
  index: number;
}) {
  const { t } = useTranslation();
  const hoverTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const itemRef = useRef<HTMLDivElement>(null);
  const isImage = clip.clip_type === "image";

  const preview = isImage
    ? t("clipTypes.image", "Image")
    : clip.content.replace(/\n/g, " ").slice(0, 100);

  const typeColor: Record<string, string> = {
    text: "text-muted-foreground",
    code: "text-blue-500",
    link: "text-green-500",
    file: "text-orange-500",
    image: "text-purple-500",
  };

  const handleMouseEnter = () => {
    hoverTimerRef.current = setTimeout(() => {
      const rect = itemRef.current?.getBoundingClientRect();
      if (rect) onHover(clip, rect);
    }, 300);
  };

  const handleMouseLeave = () => {
    if (hoverTimerRef.current) clearTimeout(hoverTimerRef.current);
  };

  return (
    <div
      ref={itemRef}
      className={`group cursor-pointer transition-colors ${
        selected ? "bg-accent" : "hover:bg-accent/50"
      }`}
      onClick={onSelect}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
    >
      <div className="relative flex items-center gap-2 px-3 h-8">
        {clip.is_pinned && (
          <span className="text-[10px] text-yellow-500 flex-shrink-0">&#x1F4CC;</span>
        )}
        <span
          className={`text-[10px] flex-shrink-0 ${typeColor[clip.clip_type] || typeColor.text}`}
        >
          {t(`clipTypes.${clip.clip_type}`, clip.clip_type)}
        </span>
        {isImage ? (
          <div className="flex-1 flex items-center gap-1.5">
            <svg className="w-4 h-4 text-purple-500 flex-shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z" />
            </svg>
            <span className="text-sm text-muted-foreground italic">{t("clipTypes.image", "Image")}</span>
          </div>
        ) : (
          <p className="flex-1 text-sm font-mono text-foreground truncate pr-2">
            {preview}
          </p>
        )}
        {index < 9 && !isImage && (
          <span className="text-[10px] text-muted-foreground/40 font-mono flex-shrink-0 ml-auto">
            {index + 1}
          </span>
        )}
        <div className="absolute right-1 top-0 bottom-0 flex items-center gap-1 bg-gradient-to-l from-background via-background/95 to-transparent pl-4 opacity-0 group-hover:opacity-100 transition-opacity">
          <button
            className="text-[10px] px-1.5 py-0.5 rounded bg-primary text-primary-foreground hover:bg-primary/80"
            onClick={(e) => { e.stopPropagation(); onPaste(clip.content); }}
          >
            {t("actions.paste")}
          </button>
          <button
            className="text-[10px] px-1.5 py-0.5 rounded bg-secondary text-secondary-foreground hover:bg-secondary/80"
            onClick={(e) => { e.stopPropagation(); onTogglePin(clip.id); }}
          >
            {clip.is_pinned ? t("actions.unpin") : t("actions.pin")}
          </button>
          <button
            className="text-[10px] px-1.5 py-0.5 rounded bg-destructive text-white hover:bg-destructive/80"
            onClick={(e) => { e.stopPropagation(); onDelete(clip.id); }}
          >
            {t("actions.delete")}
          </button>
          <button
            className="text-[10px] px-1.5 py-0.5 rounded bg-secondary text-secondary-foreground hover:bg-secondary/80"
            onClick={(e) => { e.stopPropagation(); onSaveSnippet(clip); }}
            title={t("actions.saveSnippet", "Save as Snippet")}
          >
            {t("actions.snippet", "Snippet")}
          </button>
        </div>
      </div>
    </div>
  );
}

function HighlightedCode({ code, language }: { code: string; language?: string | null }) {
  const codeRef = useRef<HTMLElement>(null);

  useEffect(() => {
    if (codeRef.current) {
      if (language && language !== "plaintext") {
        codeRef.current.textContent = code;
        hljs.highlightElement(codeRef.current);
      } else {
        const result = hljs.highlightAuto(code);
        codeRef.current.innerHTML = result.value;
      }
    }
  }, [code, language]);

  return (
    <pre className="flex-1 overflow-y-auto p-3 text-xs font-mono whitespace-pre-wrap break-all">
      <code ref={codeRef} className={`language-${language || "plaintext"}`}>
        {code}
      </code>
    </pre>
  );
}

function DetailPanel({
  clip,
  itemRect,
  onClose,
  onPanelEnter,
}: {
  clip: Clip;
  itemRect: DOMRect;
  onClose: () => void;
  onPanelEnter?: () => void;
}) {
  const { i18n } = useTranslation();
  const [imageSrc, setImageSrc] = useState<string | null>(null);
  const isImage = clip.clip_type === "image";
  const isCode = clip.clip_type === "code";

  useEffect(() => {
    if (isImage) {
      invoke<string>("get_image", { path: clip.content })
        .then((b64) => {
          setImageSrc(`data:image/png;base64,${b64}`);
        })
        .catch(() => setImageSrc(null));
    }
  }, [clip.content, isImage]);

  // Floating overlay on the left side of the window
  const panelW = 240;
  const panelH = 300;
  const left = 4;
  const top = Math.max(44, Math.min(itemRect.top, window.innerHeight - panelH - 4));

  return createPortal(
    <div
      className="fixed z-50"
      style={{ left, top, width: panelW, maxHeight: panelH }}
      onMouseEnter={(e) => { e.stopPropagation(); onPanelEnter?.(); }}
      onMouseLeave={onClose}
    >
      <div className="bg-popover border border-border rounded-lg shadow-xl overflow-hidden flex flex-col">
        {/* Header */}
        <div className="flex items-center gap-2 px-3 py-2 border-b border-border/50 text-[11px] text-muted-foreground">
          {clip.source_app && (
            <span className="bg-secondary px-1.5 py-0.5 rounded font-medium">{clip.source_app}</span>
          )}
          {clip.language && isCode && (
            <span className="bg-primary/10 text-primary px-1.5 py-0.5 rounded font-medium">{clip.language}</span>
          )}
          <span>{formatTime(clip.created_at, i18n.language)}</span>
          {!isImage && <span className="ml-auto">{clip.content.length} chars</span>}
        </div>
        {/* Content */}
        {isImage ? (
          <div className="flex-1 overflow-y-auto p-2">
            {imageSrc ? (
              <img src={imageSrc} alt="clipboard" className="w-full rounded object-contain" />
            ) : (
              <div className="flex items-center justify-center h-20 text-xs text-muted-foreground">
                Loading...
              </div>
            )}
          </div>
        ) : isCode ? (
          <HighlightedCode code={clip.content.slice(0, 2000)} language={clip.language} />
        ) : (
          <pre className="flex-1 overflow-y-auto p-3 text-xs font-mono whitespace-pre-wrap break-all text-foreground/90">
            {clip.content.slice(0, 2000)}
          </pre>
        )}
      </div>
    </div>,
    document.body
  );
}

function App() {
  const { t } = useTranslation();
  useTheme();
  const [aiMode, setAiMode] = useState(false);
  const {
    clips, query, setQuery, loading,
    deleteClip, togglePin, clearClips, pasteClip,
  } = useClips(aiMode);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [showSettings, setShowSettings] = useState(false);
  const [showSnippets, setShowSnippets] = useState(false);
  const [hoveredClip, setHoveredClip] = useState<{ clip: Clip; rect: DOMRect } | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const unhoverTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const timer = setTimeout(() => inputRef.current?.focus(), 50);
    return () => clearTimeout(timer);
  }, [showSettings, showSnippets]);

  // Load AI config on mount
  useEffect(() => {
    invoke<{ enabled: boolean }>("ai_config_get").then((cfg) => {
      setAiMode(cfg.enabled);
    }).catch(() => {});
  }, []);

  const prevClipCountRef = useRef(clips.length);
  useEffect(() => {
    if (clips.length !== prevClipCountRef.current) {
      setSelectedIndex(0);
      prevClipCountRef.current = clips.length;
    }
  }, [clips]);

  const handleSaveSnippet = useCallback(async (clip: Clip) => {
    const name = prompt(t("snippets.namePrompt", "Enter snippet name:"));
    if (!name) return;
    try {
      await invoke("clip_to_snippet", { clipId: clip.id, name });
    } catch (e) {
      console.error("Failed to save snippet:", e);
    }
  }, [t]);

  const handlePaste = useCallback(async (content: string) => {
    try {
      await pasteClip(content);
      await invoke("toggle_window");
    } catch (e) {
      console.error("Paste failed:", e);
    }
  }, [pasteClip]);

  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (showSnippets) {
        setShowSnippets(false);
      } else if (showSettings) {
        setShowSettings(false);
      } else {
        invoke("toggle_window").catch(console.error);
      }
      return;
    }
    if (e.key === "," && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      setShowSettings((v) => !v);
      return;
    }
    if (showSettings || showSnippets) return;

    // When search input is focused, only handle navigation keys globally
    const inInput = (e.target as HTMLElement).tagName === "INPUT";

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        setSelectedIndex((i) => Math.min(i + 1, clips.length - 1));
        break;
      case "ArrowUp":
        e.preventDefault();
        setSelectedIndex((i) => Math.max(i - 1, 0));
        break;
      case "Enter": {
        e.preventDefault();
        const clip = clips[selectedIndex];
        if (clip) handlePaste(clip.content);
        break;
      }
      case "Backspace":
      case "Delete":
        if (inInput) break;
        e.preventDefault();
        if (clips[selectedIndex]) deleteClip(clips[selectedIndex].id);
        break;
      case "p":
        if (inInput) break;
        if (e.altKey || e.metaKey) {
          e.preventDefault();
          if (clips[selectedIndex]) togglePin(clips[selectedIndex].id);
        }
        break;
      case "1": case "2": case "3": case "4": case "5": case "6": case "7": case "8": case "9": {
        if (inInput) break;
        e.preventDefault();
        const idx = parseInt(e.key) - 1;
        if (clips[idx]) handlePaste(clips[idx].content);
        break;
      }
    }
  }, [showSettings, clips, selectedIndex, handlePaste, deleteClip, togglePin]);

  useEffect(() => {
    const selected = listRef.current?.children[selectedIndex] as HTMLElement;
    selected?.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  return (
    <div className="relative h-screen select-none">
      {/* Resize handles for frameless window */}
      <div className="absolute top-0 left-2 right-2 h-1 cursor-n-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("North")} />
      <div className="absolute bottom-0 left-2 right-2 h-1 cursor-s-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("South")} />
      <div className="absolute left-0 top-2 bottom-2 w-1 cursor-w-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("West")} />
      <div className="absolute right-0 top-2 bottom-2 w-1 cursor-e-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("East")} />
      <div className="absolute top-0 left-0 w-2 h-2 cursor-nw-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("NorthWest")} />
      <div className="absolute top-0 right-0 w-2 h-2 cursor-ne-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("NorthEast")} />
      <div className="absolute bottom-0 left-0 w-2 h-2 cursor-sw-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("SouthWest")} />
      <div className="absolute bottom-0 right-0 w-2 h-2 cursor-se-resize z-10" onMouseDown={() => getCurrentWindow().startResizeDragging("SouthEast")} />
      <div
        className="flex flex-col h-full bg-background/80 backdrop-blur-xl rounded-xl overflow-hidden"
        onKeyDown={handleKeyDown}
        tabIndex={0}
      >
      {showSettings ? (
        <Settings onClose={() => setShowSettings(false)} onOpenSnippets={() => { setShowSettings(false); setShowSnippets(true); }} />
      ) : showSnippets ? (
        <div className="flex flex-col h-screen bg-background select-none">
          <Snippets onClose={() => setShowSnippets(false)} />
        </div>
      ) : (
        <>
          {/* Drag region + Search Bar */}
          <div className="flex items-center border-b border-border px-3 py-2" onMouseDown={() => getCurrentWindow().startDragging()}>
            <svg className="w-4 h-4 text-muted-foreground mr-2 flex-shrink-0"
              fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2}
                d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z" />
            </svg>
            <button
              className={`p-1 rounded transition-colors flex-shrink-0 ${
                aiMode
                  ? "text-primary bg-primary/10 hover:bg-primary/20"
                  : "text-muted-foreground hover:text-foreground hover:bg-accent"
              }`}
              onClick={(e) => { e.stopPropagation(); setAiMode(!aiMode); }}
              title={t("panel.aiMode")}
            >
              <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2}
                  d="M9.663 17h4.673M12 3v1m6.364 1.636l-.707.707M21 12h-1M4 12H3m3.343-5.657l-.707-.707m2.828 9.9a5 5 0 117.072 0l-.548.547A3.374 3.374 0 0014 18.469V19a2 2 0 11-4 0v-.531c0-.895-.356-1.754-.988-2.386l-.548-.547z" />
              </svg>
            </button>
            <input
              ref={inputRef}
              type="text"
              className="flex-1 bg-transparent text-sm text-foreground placeholder:text-muted-foreground outline-none ml-1"
              placeholder={t("panel.searchPlaceholder")}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            {loading && (
              <span className="text-xs text-muted-foreground ml-2">{t("panel.loading")}</span>
            )}
            {aiMode && (
              <span className="text-[10px] text-primary ml-1 font-medium">AI</span>
            )}
            <button
              className="ml-2 p-1 text-muted-foreground hover:text-foreground transition-colors rounded hover:bg-accent"
              onClick={() => setShowSnippets(true)}
              title={t("snippets.title", "Snippets")}
            >
              <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2}
                  d="M8 7h12m0 0l-4-4m4 4l-4 4m0 6H4m0 0l4 4m-4-4l4-4" />
              </svg>
            </button>
            <button
              className="ml-1 p-1 text-muted-foreground hover:text-foreground transition-colors rounded hover:bg-accent"
              onClick={() => setShowSettings(true)}
              title={t("settings.title")}
            >
              <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2}
                  d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.066 2.573c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.573 1.066c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.066-2.573c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z" />
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
              </svg>
            </button>
          </div>

          {/* Clip List */}
          <div ref={listRef} className="flex-1 overflow-y-auto"
            onMouseLeave={() => {
              unhoverTimerRef.current = setTimeout(() => setHoveredClip(null), 150);
            }}
            onMouseEnter={() => {
              if (unhoverTimerRef.current) clearTimeout(unhoverTimerRef.current);
            }}
          >
            {clips.length === 0 ? (
              <div className="flex items-center justify-center h-full text-muted-foreground text-sm">
                {query ? t("panel.noResults") : t("panel.emptyState")}
              </div>
            ) : (
              clips.map((clip, index) => (
                <ClipItem
                  key={clip.id}
                  clip={clip}
                  selected={index === selectedIndex}
                  onSelect={() => setSelectedIndex(index)}
                  onPaste={handlePaste}
                  onDelete={deleteClip}
                  onTogglePin={togglePin}
                  onHover={(c, rect) => setHoveredClip({ clip: c, rect })}
                  onSaveSnippet={handleSaveSnippet}
                  index={index}
                />
              ))
            )}
          </div>

          {/* Floating detail panel outside list */}
          {hoveredClip && (
            <DetailPanel
              clip={hoveredClip.clip}
              itemRect={hoveredClip.rect}
              onClose={() => setHoveredClip(null)}
              onPanelEnter={() => {
                if (unhoverTimerRef.current) clearTimeout(unhoverTimerRef.current);
              }}
            />
          )}

          {/* Footer */}
          <div className="flex items-center justify-between border-t border-border px-3 py-1.5 text-[10px] text-muted-foreground">
            <span>{t("panel.clipCount", { count: clips.length })}</span>
            <div className="flex gap-3 items-center">
              <span><kbd className="px-1 bg-secondary rounded">↑↓</kbd> {t("footer.navigate")}</span>
              <span><kbd className="px-1 bg-secondary rounded">Enter</kbd> {t("footer.pasteAction")}</span>
              <span><kbd className="px-1 bg-secondary rounded">1-9</kbd> {t("footer.quickPaste")}</span>
              <span><kbd className="px-1 bg-secondary rounded">Esc</kbd> {t("footer.close")}</span>
              <button className="hover:text-destructive transition-colors" onClick={clearClips}>
                {t("panel.clearAll")}
              </button>
            </div>
          </div>
        </>
      )}
      </div>
    </div>
  );
}

export default App;
