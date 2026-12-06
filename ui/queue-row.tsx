import * as Select from "@radix-ui/react-select";
import { Check, ChevronDown, CircleAlert, CircleSlash, FileVideo, LoaderCircle } from "lucide-react";
import type { ReactNode } from "react";
import { fileLabel, fpsLabel, frameSizeLabel, remainingLabel, sizeLabel, timeLabel } from "./format";
import { bitrateMbps, bitrateOptionsKbps, recommendedBitrateKbps, type Media } from "./api";
import { isFinished, jobBitrate, type Job } from "./queue";
import { Hint } from "./components";

// what one file costs on disk at its bitrate, before converting
function exportEstimate(item: Job): number | null {
  if (!item.media || isFinished(item) || item.status === "alreadyPatched") return null;
  const bitrate = jobBitrate(item);
  if (!bitrate) return null;
  const audioKbps = item.media.audioCodec ? 160 : 0;
  return (bitrate + audioKbps) * 125 * item.media.duration;
}

function BitrateChip({ job, media, onChange }: {
  job: Job;
  media: Media;
  onChange: (bitrate: number | null) => void;
}) {
  const auto = recommendedBitrateKbps(media);
  const effective = job.bitrateOverride ?? auto;
  return (
    <Select.Root
      value={job.bitrateOverride === undefined ? "auto" : String(job.bitrateOverride)}
      onValueChange={(value) => onChange(value === "auto" ? null : Number(value))}
    >
      <Select.Trigger
        className="bitrate-chip"
        aria-label={`Bitrate for ${media.name}`}
        disabled={job.status === "encoding"}
      >
        <Select.Value>{bitrateMbps(effective)} Mbps</Select.Value>
        <Select.Icon asChild><ChevronDown /></Select.Icon>
      </Select.Trigger>
      <Select.Portal>
        <Select.Content
          className="bitrate-menu"
          position="popper"
          sideOffset={6}
          collisionPadding={10}
        >
          <Select.Viewport className="bitrate-options">
            <Select.Item value="auto" className="bitrate-option">
              <Select.ItemText>Auto ({bitrateMbps(auto)} Mbps)</Select.ItemText>
              <Select.ItemIndicator asChild><Check /></Select.ItemIndicator>
            </Select.Item>
            {bitrateOptionsKbps.map((kbps) => (
              <Select.Item key={kbps} value={String(kbps)} className="bitrate-option">
                <Select.ItemText>{bitrateMbps(kbps)} Mbps</Select.ItemText>
                <Select.ItemIndicator asChild><Check /></Select.ItemIndicator>
              </Select.Item>
            ))}
          </Select.Viewport>
        </Select.Content>
      </Select.Portal>
    </Select.Root>
  );
}

export function QueueRow({ item, onBitrateChange, eta, children }: {
  item: Job;
  onBitrateChange?: (bitrate: number | null) => void;
  eta?: number | null;
  children: ReactNode;
}) {
  const encoding = item.status === "encoding";
  const progress = encoding ? item.progress : undefined;
  const name = item.output?.name ?? item.media?.name ?? fileLabel(item.path);
  const metadata = item.media
    ? [frameSizeLabel(item.media), fpsLabel(item.media.fps), timeLabel(item.media.duration)]
    : [];
  if (item.output) metadata.push(sizeLabel(item.output.size));
  const checking = item.status === "pending" || item.status === "checking";
  const status = item.status === "pending" ? "Waiting to check file" : "Checking file";
  const phase = item.finalizing ? "Finishing" : "Converting";
  const percent = item.finalizing ? 100 : Math.floor(progress?.percent ?? 0);
  const estimate = exportEstimate(item);

  const audio = item.media;
  let notice: string | undefined;
  if (item.status === "alreadyPatched") notice = "Already patched";
  else if (item.output && item.output.audioPatch !== "applied") notice = "Audio patch skipped";
  else if (!item.output && audio && !item.issue) {
    if (!audio.audioCodec) notice = "No audio to patch";
    else if (audio.sampleRate !== 48000 || audio.channelLayout !== "stereo") notice = "Audio patch needs 48 kHz stereo";
  }

  return (
    <li className="queue-row">
      <div className="queue-item">
        <div className="file-summary">
          <span className="file-icon">
            <FileVideo />
          </span>
          <div className="file-copy">
            <div className="file-title">
              <strong className="truncate" title={item.output?.path ?? item.path}>
                {name}
              </strong>
              {(checking || encoding) && (
                <span className="file-status" role="status" aria-label={checking ? status : phase}>
                  <LoaderCircle className="spinner" aria-hidden="true" />
                </span>
              )}
              {(item.status === "ready" || item.status === "complete") && (
                <Hint label={item.status === "ready" ? "Ready" : "Exported"}>
                  <span
                    className="file-status"
                    tabIndex={0}
                    role="img"
                    aria-label={item.status === "ready" ? "Ready" : "Exported"}
                  >
                    <Check />
                  </span>
                </Hint>
              )}
              {item.status === "cancelled" && (
                <Hint label="Cancelled">
                  <span className="file-status" tabIndex={0} role="img" aria-label="Cancelled">
                    <CircleSlash />
                  </span>
                </Hint>
              )}
              {item.status === "failed" && (
                <Hint label="Failed">
                  <span className="file-status is-error" tabIndex={0} role="img" aria-label="Failed">
                    <CircleAlert />
                  </span>
                </Hint>
              )}
            </div>
            {metadata.length > 0 ? (
              <div className="file-meta">
                {metadata.map((value) => (
                  <span key={value}>{value}</span>
                ))}
                {estimate !== null && (
                  <>
                    <span className="bitrate-separator" aria-hidden="true" />
                    <span className="row-estimate" title="Estimated export size">
                      {sizeLabel(estimate)}
                    </span>
                  </>
                )}
                {item.media && !isFinished(item) && item.status !== "alreadyPatched" && onBitrateChange && (
                  <>
                    <span className="bitrate-separator" aria-hidden="true" />
                    <BitrateChip
                      job={item}
                      media={item.media}
                      onChange={onBitrateChange}
                    />
                  </>
                )}
              </div>
            ) : (
              checking && (
                <div className="metadata-skeleton" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </div>
              )
            )}
          </div>
        </div>
        <div className="row-actions">{children}</div>
      </div>
      {notice && <p className="row-issue">{notice}</p>}
      {item.issue && <p className="row-issue">{item.issue.message}</p>}
      {encoding && (
        <div className="row-progress">
          <div className="progress-timing">
            <span>
              {phase}
              {!item.finalizing && eta != null && (
                <>
                  <span className="bitrate-separator" aria-hidden="true" />
                  <span>{remainingLabel(eta)} left</span>
                </>
              )}
            </span>
            {(progress || item.finalizing) && <strong>{percent}%</strong>}
          </div>
          <progress
            max={100}
            value={progress || item.finalizing ? percent : undefined}
            aria-label="File progress"
          />
        </div>
      )}
    </li>
  );
}
