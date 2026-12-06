import { ArrowUpRight, Minus, Settings2, Square, SquaresSubtract, X } from "lucide-react";
import { type RefObject } from "react";
import { windowApi } from "./api";
import { Button, Hint } from "./components";

export function Titlebar({ version, settingsDisabled, onSettings, settingsButton, maximized, onAction }: {
  version: string | null;
  settingsDisabled: boolean;
  onSettings: () => void;
  settingsButton: RefObject<HTMLButtonElement | null>;
  maximized: boolean;
  onAction: (action: Promise<unknown>) => void;
}) {
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <ArrowUpRight />
        <span>upflow</span>
        {version && <span className="brand-version">v{version}</span>}
      </div>
      <div className="window-actions">
        <Hint label="Settings">
          <Button
            ref={settingsButton}
            variant="icon"
            className="settings-button"
            aria-label="Settings"
            disabled={settingsDisabled}
            onClick={onSettings}
          >
            <Settings2 />
          </Button>
        </Hint>
        <div className="caption-controls">
          <button
            className="caption-button"
            aria-label="Minimize"
            onClick={() => onAction(windowApi.minimize())}
          >
            <Minus />
          </button>
          <button
            className="caption-button"
            aria-label={maximized ? "Restore window" : "Maximize"}
            onClick={() => onAction(windowApi.toggleMaximize())}
          >
            {maximized ? <SquaresSubtract /> : <Square />}
          </button>
          <button
            className="caption-button"
            aria-label="Close window"
            onClick={() => onAction(windowApi.close())}
          >
            <X />
          </button>
        </div>
      </div>
    </header>
  );
}
