import { invoke, isTauri } from "@tauri-apps/api/core";
import { sep } from "@tauri-apps/api/path";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";

export type Settings = {
  theme: "system" | "light" | "dark";
  outputDirectory: string | null;
  useSourceDirectory: boolean;
  threads: number;
  gpuDecoding: boolean;
  gpuEncoding: boolean;
  keepLogs: boolean;
  ffmpegPath: string | null;
};

export const bitrateOptionsKbps = [12_450, 16_600, 24_900, 33_200, 49_900];

const bitrateFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 3 });

export const bitrateMbps = (kbps: number) => bitrateFormat.format(kbps / 1000);

export function validBitrateKbps(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 100 && value <= 1_000_000;
}

export function parseBitrateMbps(value: string): number | null {
  const normalized = value.trim().replace(",", ".");
  if (!/^\d+(?:\.\d{1,3})?$/.test(normalized)) return null;
  const kbps = Math.round(Number(normalized) * 1000);
  return validBitrateKbps(kbps) ? kbps : null;
}

// the bitrate options double as the recommendations for 1080p 30/60/120 and
// 4k 60, so snap the calculated value to the nearest one
export function recommendedBitrateKbps({ width, height, fps }: { width: number; height: number; fps: number }) {
  const raw = 16_600 * Math.sqrt((width * height) / (1920 * 1080)) * ((fps + 60) / 120);
  return bitrateOptionsKbps.reduce(
    (best, option) => (Math.abs(option - raw) < Math.abs(best - raw) ? option : best),
  );
}

export const defaults: Settings = {
  theme: "system",
  outputDirectory: null,
  useSourceDirectory: true,
  threads: 16,
  gpuDecoding: true,
  gpuEncoding: true,
  keepLogs: false,
  ffmpegPath: null,
};

export type FrameSize = { width: number; height: number };

export type Media = FrameSize & {
  path: string;
  name: string;
  alreadyPatched: boolean;
  fps: number;
  duration: number;
  size: number;
  videoCodec: string;
  audioCodec: string | null;
  canCopyAudio: boolean;
  audioBitrateKbps: number | null;
  sampleRate: number | null;
  channelLayout: string | null;
  container: string;
};

export type AudioPatch = "applied" | "noAudio" | "tooShort";
export type Output = {
  path: string;
  name: string;
  size: number;
  directory: string;
  audioPatch: AudioPatch;
  audioCopied: boolean;
  encoder: "libx264" | "h264_nvenc" | "h264_amf" | "h264_mf" | "h264_vaapi";
  decoder: "cpu" | "d3d11va" | "cuda" | "vaapi";
};
export type Progress = {
  pass: 1 | 2;
  passes: 1 | 2;
  percent: number;
  passPercent: number;
  elapsed: number;
  speed: number | null;
  encoder: string;
};
export type Update = { jobId: string } & (
  ({ type: "progress" } & Progress) | { type: "log"; line: string } | { type: "finalizing" }
);
export type Failure = { code: string; message: string; detail: string };

export function failure(error: unknown): Failure {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return error as Failure;
  }
  return { code: "unexpected", message: "Something went wrong. Try again.", detail: String(error) };
}

// A desktop notification for a finished batch, only useful while the app is in the background.
export async function notifyExported(count: number) {
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      granted = (await requestPermission()) === "granted";
    }
    if (granted) {
      sendNotification(count === 1 ? "1 video exported" : `${count} videos exported`);
    }
  } catch {
    // notifications are optional, probably fine to ignore this
  }
}

export const windowApi = getCurrentWindow();
export const isWindows = isTauri() && sep() === "\\";

export const desktop = {
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (value: Settings) => invoke<Settings>("save_settings", { value }),
  inspect: (path: string) => invoke<Media>("inspect_media", { path }),
  convert: (jobId: string, queueId: string, path: string, bitrateKbps: number) =>
    invoke<Output>("start_conversion", { jobId, queueId, path, bitrateKbps }),
  discardCheckpoints: (queueIds: string[]) => invoke<void>("discard_checkpoints", { queueIds }),
  cancel: (jobId: string) => invoke<void>("cancel_conversion", { jobId }),
  openResult: (path: string, reveal: boolean) => invoke<void>("open_result", { path, reveal }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  confirmClose: () => invoke<void>("confirm_close"),
  latestRelease: () => invoke<{ version: string } | null>("latest_release"),
  onCloseRequest: (handle: () => void) => listen("close-requested", handle),
  onUpdate: (onUpdate: (update: Update) => void) =>
    listen<Update>("conversion-update", ({ payload }) => onUpdate(payload)),
  chooseVideo: () =>
    open({
      title: "Add videos",
      multiple: true,
      filters: [
        {
          name: "Video files",
          extensions: [
            "mp4",
            "mov",
            "mkv",
            "webm",
            "m4v",
            "avi",
            "mpg",
            "mpeg",
            "ts",
            "flv",
            "ogv",
            "wmv",
            "mxf",
            "ivf",
          ],
        },
        { name: "All files", extensions: ["*"] },
      ],
    }),
  chooseDirectory: () => open({ title: "Choose an output folder", directory: true }),
  chooseFFmpeg: () =>
    open({
      title: "Choose FFmpeg",
      filters: isWindows ? [{ name: "Executable", extensions: ["exe"] }] : undefined,
    }),
  toolsMissing: () => invoke<boolean>("tools_missing"),
};
