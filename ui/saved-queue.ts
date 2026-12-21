import { isWindows, validBitrateKbps } from "./api";

export type SavedVideo = { path: string; bitrate?: number };

const storageKey = "upflow.queue.v1";

export function readQueue(): SavedVideo[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(stored)) return [];
    const paths = new Set<string>();
    return stored.flatMap((item): SavedVideo[] => {
      if (typeof item?.path !== "string" || !item.path.trim()) return [];
      const key = pathKey(item.path);
      if (paths.has(key)) return [];
      paths.add(key);
      const bitrate = validBitrateKbps(item.bitrate) ? item.bitrate : undefined;
      return [{ path: item.path, bitrate }];
    });
  } catch {
    return [];
  }
}

export function pathKey(path: string) {
  return isWindows ? path.toLowerCase() : path;
}

export function writeQueue(snapshot: string) {
  localStorage.setItem(storageKey, snapshot);
}
