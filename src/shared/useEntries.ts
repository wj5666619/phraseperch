import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type ListParams } from "../shared/ipc";
import type { ClipboardEntry } from "../shared/types";

export function useEntries() {
  const [entries, setEntries] = useState<ClipboardEntry[]>([]);
  const [loading, setLoading] = useState(false);

  const reload = useCallback(async (params: ListParams = {}) => {
    setLoading(true);
    try {
      const list = await api.listEntries(params);
      setEntries(list);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    reload();
    let unlisten: (() => void) | undefined;
    let unlistenUpdated: (() => void) | undefined;
    let unlistenRemoved: (() => void) | undefined;
    let unlistenCleared: (() => void) | undefined;
    listen<ClipboardEntry>("entry-added", (e) => {
      setEntries((prev) => {
        // 同一条事件重复投递时按 id 兜底去重，避免列表重复堆积
        if (prev.some((p) => p.id === e.payload.id)) return prev;
        return [e.payload, ...prev];
      });
    }).then((u) => {
      unlisten = u;
    });
    listen<ClipboardEntry>("entry-updated", (e) => {
      setEntries((prev) => {
        const idx = prev.findIndex((p) => p.id === e.payload.id);
        if (idx < 0) return prev;
        const next = [...prev];
        next[idx] = e.payload;
        return next;
      });
    }).then((u) => {
      unlistenUpdated = u;
    });
    listen<number>("entry-removed", (e) => {
      setEntries((prev) => prev.filter((p) => p.id !== e.payload));
    }).then((u) => {
      unlistenRemoved = u;
    });
    listen("history-cleared", () => setEntries([])).then((u) => {
      unlistenCleared = u;
    });
    return () => {
      unlisten?.();
      unlistenUpdated?.();
      unlistenRemoved?.();
      unlistenCleared?.();
    };
  }, [reload]);

  const upsert = useCallback((entry: ClipboardEntry) => {
    setEntries((prev) => {
      const idx = prev.findIndex((p) => p.id === entry.id);
      if (idx >= 0) {
        const next = [...prev];
        next[idx] = entry;
        return next;
      }
      return [entry, ...prev];
    });
  }, []);

  const remove = useCallback((id: number) => {
    setEntries((prev) => prev.filter((p) => p.id !== id));
  }, []);

  const togglePin = useCallback(async (id: number) => {
    await api.togglePin(id);
    const entry = await api.getEntry(id);
    upsert(entry);
  }, [upsert]);

  const toggleFavorite = useCallback(async (id: number) => {
    await api.toggleFavorite(id);
    const entry = await api.getEntry(id);
    upsert(entry);
  }, [upsert]);

  const removeEntry = useCallback(
    async (id: number) => {
      await api.deleteEntry(id);
      remove(id);
    },
    [remove]
  );

  return {
    entries,
    loading,
    reload,
    upsert,
    remove,
    togglePin,
    toggleFavorite,
    removeEntry,
  };
}
