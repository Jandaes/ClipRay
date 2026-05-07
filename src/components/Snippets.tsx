import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { Snippet } from "../types";
import DragRegion from "./DragRegion";
import PromptDialog from "./PromptDialog";

function Snippets({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const [snippets, setSnippets] = useState<Snippet[]>([]);
  const [editing, setEditing] = useState<Snippet | null>(null);
  const [name, setName] = useState("");
  const [content, setContent] = useState("");
  const [language, setLanguage] = useState("");
  const [tags, setTags] = useState("");
  const [search, setSearch] = useState("");
  const [promptConfig, setPromptConfig] = useState<{ message: string; resolve: (v: string | null) => void } | null>(null);

  const customPrompt = useCallback((message: string): Promise<string | null> => {
    return new Promise((resolve) => {
      setPromptConfig({ message, resolve });
    });
  }, []);

  const load = useCallback(async () => {
    try {
      const list = await invoke<Snippet[]>("get_snippets");
      setSnippets(list);
    } catch (e) {
      console.error("Failed to load snippets:", e);
    }
  }, []);

  useEffect(() => { load(); }, [load]);

  const handleSave = async () => {
    if (!name.trim() || !content.trim()) return;
    try {
      if (editing) {
        await invoke("update_snippet", {
          id: editing.id, name: name.trim(), content,
          language: language || null, tags: tags || null,
        });
      } else {
        await invoke("save_snippet", {
          name: name.trim(), content,
          language: language || null, tags: tags || null,
        });
      }
      resetForm();
      load();
    } catch (e) {
      console.error("Failed to save snippet:", e);
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await invoke("delete_snippet", { id });
      load();
    } catch (e) {
      console.error("Failed to delete snippet:", e);
    }
  };

  const handleUse = async (snippet: Snippet) => {
    try {
      // Check for {{variables}} and prompt replacement
      const matches = snippet.content.match(/\{\{(\w+)\}\}/g);
      if (matches) {
        const vars = Array.from(new Set(matches.map(m => m.replace(/[{}]/g, ""))));
        const replacements: Record<string, string> = {};
        for (const v of vars) {
          const val = await customPrompt(`${t("snippets.variable", "Variable")}: {{${v}}}`);
          if (val === null) return; // cancelled
          replacements[v] = val;
        }
        const rendered = await invoke<string>("render_snippet", {
          template: snippet.content,
          variables: replacements,
        });
        await invoke("paste_clip", { content: rendered });
      } else {
        await invoke("paste_clip", { content: snippet.content });
      }
      onClose();
    } catch (e) {
      console.error("Failed to use snippet:", e);
    }
  };

  const startEdit = (s: Snippet) => {
    setEditing(s);
    setName(s.name);
    setContent(s.content);
    setLanguage(s.language || "");
    setTags(s.tags || "");
  };

  const resetForm = () => {
    setEditing(null);
    setName("");
    setContent("");
    setLanguage("");
    setTags("");
  };

  const filtered = search
    ? snippets.filter(s =>
        s.name.toLowerCase().includes(search.toLowerCase()) ||
        s.content.toLowerCase().includes(search.toLowerCase()) ||
        (s.tags || "").toLowerCase().includes(search.toLowerCase())
      )
    : snippets;

  return (
    <div className="flex flex-col h-full relative">
      {/* Header */}
      <DragRegion className="flex items-center justify-between px-4 py-3 border-b border-border">
        <h2 className="text-sm font-semibold text-foreground">{t("snippets.title", "Snippets")}</h2>
        <button
          className="text-muted-foreground hover:text-foreground transition-colors text-sm px-2 py-0.5 rounded hover:bg-accent"
          onClick={onClose}
        >
          {t("settings.close")}
        </button>
      </DragRegion>

      <div className="flex flex-1 overflow-hidden">
        {/* Left: Snippet List */}
        <div className="w-1/2 flex flex-col border-r border-border">
          <div className="px-3 py-2 border-b border-border">
            <input
              type="text"
              className="w-full bg-transparent text-sm text-foreground placeholder:text-muted-foreground outline-none"
              placeholder={t("snippets.search", "Search snippets...")}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              autoFocus
            />
          </div>
          <div className="flex-1 overflow-y-auto">
            {filtered.length === 0 ? (
              <div className="flex items-center justify-center h-full text-xs text-muted-foreground">
                {t("snippets.empty", "No snippets yet")}
              </div>
            ) : (
              filtered.map((s) => (
                <div
                  key={s.id}
                  className={`group px-3 py-2 cursor-pointer border-b border-border/30 hover:bg-accent/50 ${
                    editing?.id === s.id ? "bg-accent" : ""
                  }`}
                  onClick={() => startEdit(s)}
                >
                  <div className="flex items-center justify-between">
                    <span className="text-sm font-medium text-foreground truncate">{s.name}</span>
                    <div className="flex gap-1 opacity-0 group-hover:opacity-100">
                      <button
                        className="text-[10px] px-1.5 py-0.5 rounded bg-primary text-primary-foreground"
                        onClick={(e) => { e.stopPropagation(); handleUse(s); }}
                      >
                        {t("actions.paste")}
                      </button>
                      <button
                        className="text-[10px] px-1.5 py-0.5 rounded bg-destructive text-white"
                        onClick={(e) => { e.stopPropagation(); handleDelete(s.id); }}
                      >
                        {t("actions.delete")}
                      </button>
                    </div>
                  </div>
                  <p className="text-[11px] text-muted-foreground truncate mt-0.5 font-mono">
                    {s.content.slice(0, 60)}
                  </p>
                  {s.tags && (
                    <div className="flex flex-wrap gap-1 mt-1">
                      {s.tags.split(",").map((tag, i) => (
                        <span key={i} className="text-[9px] bg-secondary text-secondary-foreground px-1 py-0.5 rounded">
                          {tag.trim()}
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        </div>

        {/* Right: Editor */}
        <div className="w-1/2 flex flex-col p-3 gap-2">
          <input
            type="text"
            className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
            placeholder={t("snippets.namePlaceholder", "Snippet name")}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <input
            type="text"
            list="lang-presets"
            className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
            placeholder={t("snippets.language", "Language")}
            value={language}
            onChange={(e) => setLanguage(e.target.value)}
          />
          <datalist id="lang-presets">
            <option value="javascript" />
            <option value="typescript" />
            <option value="python" />
            <option value="rust" />
            <option value="go" />
            <option value="java" />
            <option value="c" />
            <option value="cpp" />
            <option value="bash" />
            <option value="sql" />
            <option value="html" />
            <option value="css" />
            <option value="json" />
            <option value="yaml" />
            <option value="toml" />
            <option value="plaintext" />
          </datalist>
          <input
            type="text"
            className="w-full bg-secondary text-sm text-foreground px-2 py-1.5 rounded outline-none placeholder:text-muted-foreground"
            placeholder={t("snippets.tagsPlaceholder", "Tags (comma separated)")}
            value={tags}
            onChange={(e) => setTags(e.target.value)}
          />
          <textarea
            className="flex-1 bg-secondary text-sm font-mono text-foreground px-2 py-1.5 rounded outline-none resize-none placeholder:text-muted-foreground"
            placeholder={t("snippets.contentPlaceholder", "Content (use {{variable}} for placeholders)")}
            value={content}
            onChange={(e) => setContent(e.target.value)}
          />
          <div className="flex gap-2">
            <button
              className="flex-1 text-xs py-1.5 rounded bg-primary text-primary-foreground hover:bg-primary/80 disabled:opacity-50"
              onClick={handleSave}
              disabled={!name.trim() || !content.trim()}
            >
              {editing ? t("snippets.update", "Update") : t("snippets.save", "Save")}
            </button>
            {editing && (
              <button
                className="text-xs px-3 py-1.5 rounded bg-secondary text-secondary-foreground hover:bg-accent"
                onClick={resetForm}
              >
                {t("snippets.cancel", "Cancel")}
              </button>
            )}
          </div>
        </div>
      </div>
      {promptConfig && (
        <PromptDialog
          message={promptConfig.message}
          onResult={(v) => { promptConfig.resolve(v); setPromptConfig(null); }}
        />
      )}
    </div>
  );
}

export default Snippets;
