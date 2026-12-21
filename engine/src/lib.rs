mod acceleration;
mod checkpoint;
mod encode;
mod level;
mod media;
mod mp4;
mod output;
mod process;
mod progress;
mod settings;
mod timing;

pub use checkpoint::PassCheckpoint;
pub use encode::{convert, convert_with_retry, Conversion};
pub use media::{inspect, FrameSize, Media};
pub use output::{plan_outputs, AudioPatch, Output};
pub use progress::Event;
pub use settings::{Settings, Theme};

use serde::Serialize;
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Error {
    pub code: &'static str,
    pub message: &'static str,
    pub detail: String,
}

impl Error {
    pub fn new(code: &'static str, message: &'static str, detail: impl ToString) -> Self {
        Self {
            code,
            message,
            detail: detail.to_string(),
        }
    }

    pub fn io(error: io::Error, code: &'static str, message: &'static str) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull => {
                Self::new("diskFull", "There is not enough disk space.", error)
            }
            io::ErrorKind::PermissionDenied => Self::new(
                "permissionDenied",
                "Access was denied. Check the file or folder permissions.",
                error,
            ),
            _ => Self::new(code, message, error),
        }
    }

    pub fn cancelled() -> Self {
        Self::new("cancelled", "Conversion cancelled.", "")
    }
}

#[derive(Clone)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Tools {
    pub fn locate(settings: &Settings) -> Result<Self, Error> {
        let executable = std::env::current_exe()
            .map_err(|e| Error::io(e, "missingTool", "Could not locate the video tools."))?;
        let directory = executable.parent().expect("executable has a parent");
        #[cfg(all(target_os = "linux", debug_assertions))]
        if !directory.join("ffmpeg").exists() && !directory.join("ffprobe").exists() {
            let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../media-tools-linux/bin");
            if built.is_dir() {
                return Self::from_directory(settings, &built);
            }
        }
        Self::from_directory(settings, directory)
    }

    fn from_directory(settings: &Settings, executable_directory: &Path) -> Result<Self, Error> {
        let suffix = std::env::consts::EXE_SUFFIX;
        let ffmpeg = settings
            .ffmpeg_path
            .clone()
            .unwrap_or_else(|| executable_directory.join(format!("ffmpeg{suffix}")));
        let sibling = ffmpeg.with_file_name(format!("ffprobe{suffix}"));
        let ffprobe = if sibling.is_file() {
            sibling
        } else {
            executable_directory.join(format!("ffprobe{suffix}"))
        };
        for path in [&ffmpeg, &ffprobe] {
            let meta = std::fs::metadata(path).map_err(|e| {
                Error::io(
                    e,
                    "missingTool",
                    "FFmpeg or FFprobe is missing. Keep both tools beside upflow.",
                )
            })?;
            if !is_executable(&meta) {
                return Err(Error::new(
                    "missingTool",
                    "Make sure FFmpeg and FFprobe are executable files.",
                    path.display(),
                ));
            }
        }
        Ok(Self { ffmpeg, ffprobe })
    }
}

fn is_executable(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn linux_requires_executable_tools_and_prefers_a_matching_probe() {
        let bundled = tempfile::tempdir().unwrap();
        let custom = tempfile::tempdir().unwrap();
        let tool = |dir: &Path, name: &str| {
            let path = dir.join(name);
            fs::write(&path, "#!/bin/sh\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let mut settings = Settings::default();
        let ffmpeg = tool(bundled.path(), "ffmpeg");
        assert!(Tools::from_directory(&settings, bundled.path()).is_err());
        let ffprobe = tool(bundled.path(), "ffprobe");
        let tools = Tools::from_directory(&settings, bundled.path()).unwrap();
        assert_eq!(tools.ffmpeg, ffmpeg);
        assert_eq!(tools.ffprobe, ffprobe);

        let selected = tool(custom.path(), "custom ffmpeg");
        settings.ffmpeg_path = Some(selected.clone());
        let tools = Tools::from_directory(&settings, bundled.path()).unwrap();
        assert_eq!(tools.ffmpeg, selected);
        assert_eq!(tools.ffprobe, ffprobe);
        let sibling = tool(custom.path(), "ffprobe");
        assert_eq!(
            Tools::from_directory(&settings, bundled.path())
                .unwrap()
                .ffprobe,
            sibling
        );

        fs::set_permissions(&selected, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Tools::from_directory(&settings, bundled.path()).is_err());
        assert_eq!(
            settings
                .save(&custom.path().join("settings.json"))
                .unwrap_err()
                .code,
            "missingTool"
        );
    }
}
