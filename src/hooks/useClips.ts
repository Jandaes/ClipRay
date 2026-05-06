import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Clip } from "../types";

export function useClips(aiMode: boolean = false) {
  const [clips, setClips] = useState<Clip[]>([]);
  const [query, setQuery] = useState("");
  const loadingRef = useRef(false);

  const loadClips = useCallback(async () => {
    if (loadingRef.current) return;
    try {
      loadingRef.current = true;
      const result = await invoke<Clip[]>("get_clips", { offset: 0, limit: 100 });
      setClips(result);
    } catch (e) {
      console.error("Failed to load clips:", e);
    } finally {
      loadingRef.current = false;
    }
  }, []);

  const searchClips = useCallback(async (q: string) => {
    try {
      loadingRef.current = true;
      const result = await invoke<Clip[]>("search_clips", { query: q });
      setClips(result);
    } catch (e) {
      console.error("Failed to search clips:", e);
    } finally {
      loadingRef.current = false;
    }
  }, []);

  const semanticSearch = useCallback(async (q: string, allClips: Clip[]) => {
    try {
      loadingRef.current = true;
      const clipsJson = JSON.stringify(allClips);
      const matchedIds = await invoke<string>("search_semantic", {
        query: q,
        clipsJson,
      });
      const ids: string[] = JSON.parse(matchedIds);
      if (ids.length === 0) {
        setClips([]);
      } else {
        setClips(allClips.filter((c) => ids.includes(c.id)));
      }
    } catch (e) {
      console.error("Failed to semantic search:", e);
    } finally {
      loadingRef.current = false;
    }
  }, []);

  // Poll for new clips every 500ms (only when no search query)
  useEffect(() => {
    loadClips();
    const interval = setInterval(() => {
      if (!query.trim()) loadClips();
    }, 500);
    return () => clearInterval(interval);
  }, [loadClips, query]);

  // Debounced search
  useEffect(() => {
    if (!query.trim()) return;
    const debounce = setTimeout(async () => {
      if (aiMode) {
        // For AI mode, use all current clips as context
        await semanticSearch(query, clips);
      } else {
        await searchClips(query);
      }
    }, 300);
    return () => clearTimeout(debounce);
  }, [query, aiMode, clips, searchClips, semanticSearch]);

  const deleteClip = useCallback(async (id: string) => {
    await invoke("delete_clip", { id });
    setClips((prev) => prev.filter((c) => c.id !== id));
  }, []);

  const togglePin = useCallback(async (id: string) => {
    const pinned = await invoke<boolean>("toggle_pin", { id });
    setClips((prev) =>
      prev.map((c) => (c.id === id ? { ...c, is_pinned: pinned } : c))
    );
  }, []);

  const clearClips = useCallback(async () => {
    await invoke("clear_clips");
    setClips((prev) => prev.filter((c) => c.is_pinned));
  }, []);

  const pasteClip = useCallback(async (content: string) => {
    await invoke("paste_clip", { content });
  }, []);

  return {
    clips,
    query,
    setQuery,
    loading: loadingRef.current,
    deleteClip,
    togglePin,
    clearClips,
    pasteClip,
    refresh: loadClips,
  };
}
