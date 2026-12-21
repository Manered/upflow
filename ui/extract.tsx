import { FolderOutput } from "lucide-react";
import { isWindows } from "./api";

const windowsSteps = [
  "Right-click the ZIP and choose “Extract All…”.",
  "Open the new Upflow folder.",
  "Double-click Upflow.exe in there.",
];

const linuxSteps = [
  "Extract the .tar.gz archive.",
  "Open the new Upflow folder.",
  "Run ./upflow from that folder.",
];

export function ExtractScreen() {
  const steps = isWindows ? windowsSteps : linuxSteps;
  return (
    <main className="extract">
      <div className="extract-card">
        <span className="extract-icon">
          <FolderOutput />
        </span>
        <h1>Extract upflow first</h1>
        <p className="extract-copy">
          {isWindows
            ? "Windows only pulled Upflow.exe out of the ZIP, so the tools it needs are still inside."
            : "Keep ffmpeg and ffprobe beside upflow and make sure all three files have permission to run."}
        </p>
        <ol className="extract-steps">
          {steps.map((step, index) => (
            <li key={step}>
              <span className="extract-step-number">{index + 1}</span>
              {step}
            </li>
          ))}
        </ol>
      </div>
    </main>
  );
}
