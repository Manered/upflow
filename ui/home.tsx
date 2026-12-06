import { Globe, Upload } from "lucide-react";
import { type CSSProperties } from "react";
import { Button } from "./components";

const homeHeadlines = [
  "Patch your TikToks with upflow",
  "Get your clips ready for TikTok",
  "Give your clips a cleaner upload",
  "Bypass TikTok re-encoding with upflow",
  "Bypass TikTok compression with upflow",
];

// lucide dropped brand marks so the github logo is just inlined here
function GithubMark() {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" />
    </svg>
  );
}

export function Home({ dragging, picking, onBrowse, onLink }: {
  dragging: boolean;
  picking: boolean;
  onBrowse: () => void;
  onLink: (url: string) => void;
}) {
  return (
    <>
      <h1 className="home-headline" aria-label={homeHeadlines[0]}>
        {homeHeadlines.map((headline, index) => (
          <span
            key={headline}
            aria-hidden="true"
            style={{ "--phrase-offset": index } as CSSProperties}
          >
            {headline}
          </span>
        ))}
      </h1>
      <button
        className={`drop-zone ${dragging ? "is-dragging" : ""}`}
        disabled={picking}
        onClick={onBrowse}
        aria-label="Browse for videos"
      >
        <span className="upload-icon">
          <Upload />
        </span>
        <strong>{dragging ? "Release to add videos" : "Drop videos here"}</strong>
        <span className="drop-hint">or browse files</span>
      </button>
      <div className="home-info">
        <div className="home-specs">
          <div className="home-spec">
            <span className="home-spec-label">Recommended input</span>
            <span className="home-spec-value">1080p @ 60 fps</span>
          </div>
          <div className="home-spec">
            <span className="home-spec-label">Supported up to</span>
            <span className="home-spec-value">4K @ 120 fps</span>
          </div>
        </div>
        <div className="home-links">
          <Button variant="ghost" className="compact" onClick={() => onLink("https://upflow.manere.dev/")}>
            <Globe />
            Website
          </Button>
          <Button variant="ghost" className="compact" onClick={() => onLink("https://github.com/Manered/upflow")}>
            <GithubMark />
            GitHub
          </Button>
        </div>
      </div>
    </>
  );
}
