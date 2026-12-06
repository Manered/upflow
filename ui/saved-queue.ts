import { bitrateOptionsKbps } from "./api";

export type SavedVideo = { path: string; bitrate?: number };

const storageKey = "upflow.queue.v1";

export function readQueue(): SavedVideo[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(stored)) return [];
    const paths = new Set<string>();
    return stored.flatMap((item): SavedVideo[] => {
      if (typeof item?.path !== "string" || !item.path.trim()) return [];
      const key = item.path.toLowerCase();
      if (paths.has(key)) return [];
      paths.add(key);
      const bitrate = item.bitrate;
      return [{
        path: item.path,
        bitrate: bitrateOptionsKbps.includes(bitrate) ? bitrate : undefined,
      }];
    });
  } catch {
    return [];
  }
}

export function writeQueue(snapshot: string) {
  localStorage.setItem(storageKey, snapshot);
}
