import { FolderOutput } from "lucide-react";

const steps = [
  "Right-click the ZIP and choose “Extract All…”.",
  "Open the new Upflow folder.",
  "Double-click Upflow.exe in there.",
];

export function ExtractScreen() {
  return (
    <main className="extract">
      <div className="extract-card">
        <span className="extract-icon">
          <FolderOutput />
        </span>
        <h1>Extract upflow first</h1>
        <p className="extract-copy">
          Windows only pulled Upflow.exe out of the ZIP, so the tools it needs are still
          inside.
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
