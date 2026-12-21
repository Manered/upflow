import * as Dialog from "@radix-ui/react-dialog";
import * as Select from "@radix-ui/react-select";
import { Check, ChevronDown, X } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { bitrateMbps, bitrateOptionsKbps, parseBitrateMbps, recommendedBitrateKbps, type Media } from "./api";
import { Button } from "./components";
import type { Job } from "./queue";

export function BitrateChip({ job, media, onChange }: {
  job: Job;
  media: Media;
  onChange: (bitrate: number | null) => void;
}) {
  const [customOpen, setCustomOpen] = useState(false);
  const [customValue, setCustomValue] = useState("");
  const [error, setError] = useState("");
  const trigger = useRef<HTMLButtonElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const auto = recommendedBitrateKbps(media);
  const effective = job.bitrateOverride ?? auto;
  const custom = job.bitrateOverride !== undefined && !bitrateOptionsKbps.includes(job.bitrateOverride);

  function submitCustom(event: FormEvent) {
    event.preventDefault();
    const bitrate = parseBitrateMbps(customValue);
    if (bitrate === null) {
      setError("Enter a bitrate from 0.1 to 1000 Mbps, with up to 3 decimal places.");
      return;
    }
    onChange(bitrate);
    setCustomOpen(false);
  }

  return (
    <>
      <Select.Root
        value={String(job.bitrateOverride ?? "auto")}
        onValueChange={(value) => {
          if (value === "custom") {
            setCustomValue(custom ? String(effective / 1000) : "");
            setError("");
            setCustomOpen(true);
          } else {
            onChange(value === "auto" ? null : Number(value));
          }
        }}
      >
        <Select.Trigger
          ref={trigger}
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
            onCloseAutoFocus={(event) => {
              if (input.current) event.preventDefault();
            }}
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
              <Select.Item value="custom" className="bitrate-option">
                <Select.ItemText>{custom ? `Custom (${bitrateMbps(effective)} Mbps)` : "Custom…"}</Select.ItemText>
                {custom && <Check />}
              </Select.Item>
            </Select.Viewport>
          </Select.Content>
        </Select.Portal>
      </Select.Root>
      <Dialog.Root open={customOpen} onOpenChange={setCustomOpen}>
        <Dialog.Portal>
          <Dialog.Overlay className="modal-overlay" />
          <Dialog.Content
            className="modal bitrate-dialog"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              input.current?.focus();
              input.current?.select();
            }}
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              trigger.current?.focus();
            }}
          >
            <form onSubmit={submitCustom}>
              <div className="modal-header">
                <div className="modal-heading">
                  <Dialog.Title>Custom bitrate</Dialog.Title>
                  <Dialog.Description className="truncate" title={media.name}>{media.name}</Dialog.Description>
                </div>
                <Dialog.Close asChild>
                  <Button variant="icon" aria-label="Close custom bitrate"><X /></Button>
                </Dialog.Close>
              </div>
              <div className="bitrate-dialog-body">
                <label htmlFor={`bitrate-${job.id}`}>Video bitrate</label>
                <div className="bitrate-input">
                  <input
                    id={`bitrate-${job.id}`}
                    inputMode="decimal"
                    autoComplete="off"
                    ref={input}
                    value={customValue}
                    onChange={(event) => {
                      setCustomValue(event.currentTarget.value);
                      setError("");
                    }}
                    aria-invalid={Boolean(error)}
                    aria-describedby={error ? `bitrate-error-${job.id}` : `bitrate-help-${job.id}`}
                  />
                  <span>Mbps</span>
                </div>
                <p id={`bitrate-help-${job.id}`} className="bitrate-help">0.1–1000 Mbps, up to 3 decimal places.</p>
                {error && <p id={`bitrate-error-${job.id}`} className="settings-error" role="alert">{error}</p>}
              </div>
              <div className="modal-footer">
                <Dialog.Close asChild><Button>Cancel</Button></Dialog.Close>
                <Button variant="primary" type="submit">Use bitrate</Button>
              </div>
            </form>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </>
  );
}
