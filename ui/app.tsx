import * as Dialog from "@radix-ui/react-dialog";
import * as Tooltip from "@radix-ui/react-tooltip";
import { getVersion } from "@tauri-apps/api/app";
import { ProgressBarStatus } from "@tauri-apps/api/window";
import {
  ArrowRight,
  FolderOpen,
  Info,
  Play,
  Plus,
  RotateCcw,
  Settings2,
  Square,
  Terminal,
  Upload,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { fileLabel, remainingLabel, sizeLabel } from "./format";
import { desktop, defaults, failure, windowApi, type Settings } from "./api";
import { ExportDetails } from "./export-details";
import { LogDialog, Notifications, useNotifications } from "./feedback";
import { ExtractScreen } from "./extract";
import { Home } from "./home";
import { Titlebar } from "./titlebar";
import { isFinished, jobBitrate, useQueue, type Job } from "./queue";
import { QueueRow } from "./queue-row";
import { SettingsDialog } from "./settings-dialog";
import { Button, Hint } from "./components";

export function App() {
  const { toasts, notify, dismiss } = useNotifications();
  const [logId, setLogId] = useState<string | null>(null);
  const [detailsId, setDetailsId] = useState<string | null>(null);
  const queue = useQueue(notify, setLogId);
  const [settings, setSettings] = useState(defaults);
  const [settingsOpen, setSettingsOpen] = useState<"general" | "output" | null>(null);
  const [closePrompt, setClosePrompt] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [picking, setPicking] = useState(false);
  const [connected, setConnected] = useState(false);
  const [version, setVersion] = useState<string | null>(null);
  const [toolsMissing, setToolsMissing] = useState(false);
  const [updateVersion, setUpdateVersion] = useState<string | null>(null);
  const pickerOpen = useRef(false);
  const modalOpenRef = useRef(false);
  const toolsMissingRef = useRef(false);
  const settingsButton = useRef<HTMLButtonElement>(null);
  const convertButton = useRef<HTMLButtonElement>(null);

  const activeJob = queue.jobs.find(({ status }) => status === "encoding");
  const pendingCount = queue.jobs.filter(
    ({ status }) => status === "pending" || status === "checking" || status === "ready",
  ).length;
  const inspecting = queue.jobs.some(({ status }) => status === "pending" || status === "checking");
  const modalOpen = !!(settingsOpen || logId || detailsId || closePrompt);
  modalOpenRef.current = modalOpen;
  toolsMissingRef.current = toolsMissing;

  function windowAction(action: Promise<unknown>) {
    void action.catch((error: unknown) => notify(failure(error).message, "error"));
  }

  function closeRequested() {
    if (queue.runningRef.current) {
      setLogId(null);
      setDetailsId(null);
      setClosePrompt(true);
    } else {
      windowAction(desktop.confirmClose());
    }
  }

  async function pickVideos() {
    if (pickerOpen.current) return;
    pickerOpen.current = true;
    setPicking(true);
    setDragging(false);
    try {
      const result = await desktop.chooseVideo();
      if (typeof result === "string") queue.add([result]);
      else if (Array.isArray(result)) queue.add(result);
    } catch (error) {
      notify(failure(error).message, "error");
    } finally {
      setPicking(false);
      pickerOpen.current = false;
    }
  }

  // register the listeners once and hand them the latest callbacks through a ref
  const handlers = useRef({
    update: queue.onUpdate,
    inspect: queue.inspectPending,
    add: queue.add,
    closeRequested,
    pick: pickVideos,
    notify,
  });
  handlers.current = { update: queue.onUpdate, inspect: queue.inspectPending, add: queue.add, closeRequested, pick: pickVideos, notify };

  useEffect(() => {
    let mounted = true;
    const update = desktop.onUpdate((value) => handlers.current.update(value));
    const close = desktop.onCloseRequest(() => handlers.current.closeRequested());
    const drag = windowApi.onDragDropEvent(({ payload }) => {
      const allowed = !modalOpenRef.current && !pickerOpen.current && !toolsMissingRef.current;
      setDragging(allowed && (payload.type === "enter" || payload.type === "over"));
      if (allowed && payload.type === "drop") handlers.current.add(payload.paths);
    });
    const resize = windowApi.onResized(() => {
      void windowApi
        .isMaximized()
        .then(setMaximized)
        .catch(() => {});
    });
    const handleShortcut = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === "o" && !modalOpenRef.current) {
        event.preventDefault();
        void handlers.current.pick();
      }
    };
    window.addEventListener("keydown", handleShortcut);
    void Promise.all([
      desktop.settings().then((value) => {
        if (mounted) setSettings({ ...defaults, ...value });
      }),
      Promise.all([update, close]).then(() => {
        if (mounted) {
          setConnected(true);
          handlers.current.inspect();
        }
      }),
      drag,
      resize,
    ])
      .catch((error) => {
        if (mounted) handlers.current.notify(failure(error).message, "error");
      })
      .finally(() => {
        if (mounted) {
          void windowApi.show().catch((error) => handlers.current.notify(failure(error).message, "error"));
        }
      });
    return () => {
      mounted = false;
      window.removeEventListener("keydown", handleShortcut);
      for (const listener of [update, close, drag, resize]) {
        void listener.then((off) => off()).catch(() => {});
      }
    };
  }, []);

  useEffect(() => {
    const color = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      document.documentElement.dataset.theme =
        settings.theme === "system" ? (color.matches ? "dark" : "light") : settings.theme;
    };
    apply();
    color.addEventListener("change", apply);
    return () => color.removeEventListener("change", apply);
  }, [settings.theme]);

  useEffect(() => {
    void getVersion().then(setVersion).catch(() => {});
    void desktop.toolsMissing().then(setToolsMissing).catch(() => {});
    void desktop.latestRelease().then((release) => {
      if (release && localStorage.getItem("upflow.update.dismissed") !== release.version) {
        setUpdateVersion(release.version);
      }
    }).catch(() => {});
  }, []);

  const { running, batchProgress } = queue;
  useEffect(() => {
    if (!connected) return;
    const status = !running ? ProgressBarStatus.None
      : batchProgress === null ? ProgressBarStatus.Indeterminate
      : ProgressBarStatus.Normal;
    void windowApi.setProgressBar({ status, progress: batchProgress ?? 0 }).catch(() => {});
  }, [connected, running, batchProgress]);

  function dismissUpdate() {
    if (updateVersion) {
      try {
        localStorage.setItem("upflow.update.dismissed", updateVersion);
      } catch {
        // if this fails the banner just comes back next launch, probably fine
      }
    }
    setUpdateVersion(null);
  }

  function saveSettings(value: Settings) {
    setSettings(value);
    if (value.ffmpegPath !== settings.ffmpegPath) {
      queue.recheck();
      void desktop.toolsMissing().then(setToolsMissing).catch(() => {});
    }
  }

  async function copy(value: string, message: string) {
    try {
      await navigator.clipboard.writeText(value);
      notify(message, "success");
    } catch {
      notify("Could not copy to the clipboard.", "error");
    }
  }

  const queued = queue.jobs.filter((item) => !isFinished(item));
  const finished = queue.jobs.filter(isFinished);
  const estimate = queue.running || inspecting ? 0 : queued.reduce((bytes, item) => {
    if (!item.media || item.status === "alreadyPatched") return bytes;
    const bitrate = jobBitrate(item);
    if (!bitrate) return bytes;
    const audioKbps = item.media.audioCodec ? 160 : 0;
    return bytes + (bitrate + audioKbps) * 125 * item.media.duration;
  }, 0);
  const logTrigger = useRef<HTMLElement | null>(null);
  const logJob = queue.jobs.find(({ id }) => id === logId);
  const detailsJob = queue.jobs.find(({ id }) => id === detailsId);
  const detailsTrigger = useRef<HTMLButtonElement | null>(null);

  function renderQueueRow(item: Job) {
    const hasLogs = item.status === "encoding" || queue.logs.current.has(item.id);
    const output = item.output;
    return (
      <QueueRow
        key={item.id}
        item={item}
        eta={item.status === "encoding" ? queue.jobEta : undefined}
        onBitrateChange={(bitrate) => queue.setBitrate(item.id, bitrate)}
      >
        {item.issue && ["outputDirectory", "permissionDenied", "diskFull"].includes(item.issue.code) && (
          <Hint label="Output settings">
            <Button
              variant="icon"
              aria-label="Output settings"
              disabled={queue.running}
              onClick={() => setSettingsOpen("output")}
            >
              <Settings2 />
            </Button>
          </Hint>
        )}
        {(item.status === "failed" || item.status === "cancelled") && (
          <Hint label={item.status === "failed" ? "Retry" : "Queue again"}>
            <Button
              variant="icon"
              aria-label={item.status === "failed" ? "Retry" : "Queue again"}
              disabled={queue.running}
              onClick={() => {
                queue.retry(item.id);
                if (item.status === "failed") void queue.start(item.id);
              }}
            >
              <RotateCcw />
            </Button>
          </Hint>
        )}
        {output && (
          <>
            <Hint label="Play video">
              <Button
                variant="icon"
                aria-label="Play video"
                onClick={() => windowAction(desktop.openResult(output.path, false))}
              >
                <Play />
              </Button>
            </Hint>
            <Hint label="Show in Explorer">
              <Button
                variant="icon"
                aria-label="Show in Explorer"
                onClick={() => windowAction(desktop.openResult(output.path, true))}
              >
                <FolderOpen />
              </Button>
            </Hint>
          </>
        )}
        {output && (
          <Hint label="Export details">
            <Button
              variant="icon"
              aria-label="Export details"
              onClick={(event) => {
                detailsTrigger.current = event.currentTarget;
                setDetailsId(item.id);
              }}
            >
              <Info />
            </Button>
          </Hint>
        )}
        {hasLogs && (
          <Hint label="Logs">
            <Button
              variant="icon"
              aria-label={`Logs for ${fileLabel(item.path)}`}
              onClick={(event) => {
                logTrigger.current = event.currentTarget;
                setLogId(item.id);
              }}
            >
              <Terminal />
            </Button>
          </Hint>
        )}
        {item.status !== "encoding" && (
          <Hint label={isFinished(item) ? "Remove from finished" : "Remove from queue"}>
            <Button
              variant="icon"
              className="remove-job"
              aria-label={`Remove ${fileLabel(item.path)}`}
              onClick={() => queue.remove(item.id)}
            >
              <X />
            </Button>
          </Hint>
        )}
      </QueueRow>
    );
  }

  return (
    <Tooltip.Provider delayDuration={480} skipDelayDuration={100}>
      <div className="app">
        <Titlebar
          version={version}
          settingsDisabled={queue.running || picking || toolsMissing}
          onSettings={() => setSettingsOpen("general")}
          settingsButton={settingsButton}
          maximized={maximized}
          onAction={windowAction}
        />

        {updateVersion && !toolsMissing && (
          <div className="update-banner">
            <span className="update-text">upflow {updateVersion} is out</span>
            <Button
              variant="ghost"
              className="compact"
              onClick={() => windowAction(desktop.openUrl("https://github.com/Manered/upflow/releases/latest"))}
            >
              Get it
            </Button>
            <Button variant="icon" aria-label="Dismiss update" onClick={dismissUpdate}>
              <X />
            </Button>
          </div>
        )}

        {toolsMissing ? (
          <ExtractScreen />
        ) : (
          <>
            <main className={queue.jobs.length ? "workspace" : "workspace is-empty"}>
              <div className="content">
                {queue.jobs.length === 0 ? (
                  <Home
                    dragging={dragging}
                    picking={picking}
                    onBrowse={() => void pickVideos()}
                    onLink={(url) => windowAction(desktop.openUrl(url))}
                  />
                ) : (
                  <>
                    <section aria-labelledby="queued-title" className="queue-section">
                      <div className="queue-heading">
                        <h1 id="queued-title">
                          Queued <span className="queue-count">{queued.length}</span>
                        </h1>
                        <Button className="compact" onClick={() => void pickVideos()} disabled={picking}>
                          <Plus />
                          Add files
                        </Button>
                      </div>
                      {dragging && (
                        <div className="drop-target">
                          <Upload />
                          Release to add to queue
                        </div>
                      )}
                      {queued.length ? (
                        <ul className="queue-list">{queued.map(renderQueueRow)}</ul>
                      ) : (
                        !dragging && <p className="queue-empty">No files queued</p>
                      )}
                    </section>
                    {finished.length > 0 && (
                      <section aria-labelledby="finished-title" className="queue-section">
                        <div className="queue-heading">
                          <h2 id="finished-title">
                            Finished <span className="queue-count">{finished.length}</span>
                          </h2>
                          <Button variant="ghost" className="compact" onClick={queue.clearFinished}>
                            Clear finished
                          </Button>
                        </div>
                        <ul className="queue-list">{finished.map(renderQueueRow)}</ul>
                      </section>
                    )}
                  </>
                )}
          </div>
        </main>

        <footer className="footer">
          <div className="footer-content">
            {queue.queueTimeLeft !== null && (
              <span className="queue-eta">{remainingLabel(queue.queueTimeLeft)} left</span>
            )}
            {estimate > 0 && <span className="queue-eta" title="Estimated total export size">Est. {sizeLabel(estimate)}</span>}
            <div className="inline-actions">
              {queue.running ? (
                <>
                  {activeJob && (
                    <Button
                      variant="ghost"
                      disabled={queue.stopping || queue.cancelling || activeJob.finalizing}
                      onClick={() => void queue.cancel(false)}
                    >
                      {queue.cancelling ? "Cancelling..." : "Cancel file"}
                    </Button>
                  )}
                  <Button disabled={queue.stopping} onClick={() => void queue.cancel(true)}>
                    <Square />
                    {queue.stopping ? "Stopping..." : "Stop queue"}
                  </Button>
                </>
              ) : (
                <Button
                  ref={convertButton}
                  variant="primary"
                  disabled={!pendingCount || !connected || inspecting}
                  onClick={() => void queue.start()}
                >
                  {pendingCount > 1 ? `Convert ${pendingCount} files` : "Convert"}
                  <ArrowRight />
                </Button>
              )}
            </div>
          </div>
        </footer>
          </>
        )}

        <Notifications toasts={toasts} dismiss={dismiss} />
        {settingsOpen && (
          <SettingsDialog
            value={settings}
            outputFocus={settingsOpen === "output"}
            onClose={() => setSettingsOpen(null)}
            onSave={saveSettings}
            returnFocus={() => settingsButton.current?.focus()}
          />
        )}
        {detailsJob?.output && (
          <ExportDetails
            key={detailsJob.id}
            output={detailsJob.output}
            onClose={() => setDetailsId(null)}
            returnFocus={() => {
              if (detailsTrigger.current?.isConnected) detailsTrigger.current.focus();
              detailsTrigger.current = null;
            }}
          />
        )}
        {logJob && (
          <LogDialog
            key={logJob.id}
            name={fileLabel(logJob.path)}
            read={() => queue.logs.current.get(logJob.id)}
            onClose={() => setLogId(null)}
            returnFocus={() => {
              if (logTrigger.current?.isConnected) logTrigger.current.focus();
              logTrigger.current = null;
            }}
            onCopy={(value) => void copy(value, "Logs copied.")}
          />
        )}
        <Dialog.Root open={closePrompt} onOpenChange={setClosePrompt}>
          <Dialog.Portal>
            <Dialog.Overlay className="modal-overlay" />
            <Dialog.Content className="modal confirmation">
              <div className="modal-header">
                <Dialog.Title>Stop converting and close?</Dialog.Title>
              </div>
              <Dialog.Description className="confirmation-copy">
                The current conversion will be cancelled. Finished videos are saved.
              </Dialog.Description>
              <div className="modal-footer">
                <Dialog.Close asChild>
                  <Button>Keep converting</Button>
                </Dialog.Close>
                <Button variant="primary" onClick={() => windowAction(desktop.confirmClose())}>
                  Stop and close
                </Button>
              </div>
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      </div>
    </Tooltip.Provider>
  );
}
