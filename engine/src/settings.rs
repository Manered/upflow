use crate::Error;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) const DEFAULT_VIDEO_BITRATE_KBPS: u32 = 16_600;
pub(crate) const MIN_VIDEO_BITRATE_KBPS: u32 = 100;
pub(crate) const MAX_VIDEO_BITRATE_KBPS: u32 = 1_000_000;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub output_directory: Option<PathBuf>,
    pub use_source_directory: bool,
    pub threads: u16,
    pub gpu_decoding: bool,
    pub gpu_encoding: bool,
    pub video_bitrate_kbps: u32,
    pub keep_logs: bool,
    pub ffmpeg_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            output_directory: None,
            use_source_directory: true,
            threads: 16,
            gpu_decoding: true,
            gpu_encoding: true,
            video_bitrate_kbps: DEFAULT_VIDEO_BITRATE_KBPS,
            keep_logs: false,
            ffmpeg_path: None,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if !(1..=256).contains(&settings.threads) {
            settings.threads = 16;
        }
        if !valid_video_bitrate(settings.video_bitrate_kbps) {
            settings.video_bitrate_kbps = DEFAULT_VIDEO_BITRATE_KBPS;
        }
        let has_valid_output_directory = settings
            .output_directory
            .as_ref()
            .is_some_and(|path| path.is_absolute());
        if !has_valid_output_directory {
            settings.output_directory = None;
            settings.use_source_directory = true;
        }
        let has_valid_ffmpeg_path = settings
            .ffmpeg_path
            .as_ref()
            .is_some_and(|path| path.is_absolute());
        if !has_valid_ffmpeg_path {
            settings.ffmpeg_path = None;
        }
        settings
    }

    pub fn save(&self, path: &Path) -> Result<(), Error> {
        self.validate_video_bitrate()?;
        if !(1..=256).contains(&self.threads) {
            return Err(Error::new(
                "settings",
                "Enter a thread count from 1 to 256.",
                "",
            ));
        }
        let has_valid_output_directory = self.use_source_directory
            || self
                .output_directory
                .as_ref()
                .is_some_and(|path| path.is_absolute() && path.is_dir());
        if !has_valid_output_directory {
            return Err(Error::new(
                "outputDirectory",
                "Choose an existing output folder.",
                "",
            ));
        }
        let has_valid_ffmpeg_path = self.ffmpeg_path.as_ref().is_none_or(|path| {
            path.is_absolute() && path.metadata().is_ok_and(|m| crate::is_executable(&m))
        });
        if !has_valid_ffmpeg_path {
            return Err(Error::new(
                "missingTool",
                "Choose a valid FFmpeg executable.",
                "",
            ));
        }
        self.write(path)
    }

    pub(crate) fn validate_video_bitrate(&self) -> Result<(), Error> {
        if valid_video_bitrate(self.video_bitrate_kbps) {
            Ok(())
        } else {
            Err(Error::new(
                "settings",
                "Enter a video bitrate from 0.1 to 1000 Mbps.",
                "",
            ))
        }
    }

    fn write(&self, path: &Path) -> Result<(), Error> {
        let directory = path.parent().expect("settings path has a parent");
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(directory)?;
            let mut temp = tempfile::NamedTempFile::new_in(directory)?;
            serde_json::to_writer_pretty(temp.as_file_mut(), self)?;
            temp.write_all(b"\n")?;
            temp.as_file().sync_all()?;
            temp.persist(path).map_err(|e| e.error)?;
            Ok(())
        };
        write().map_err(|e| Error::io(e, "settings", "Could not save settings."))
    }
}

fn valid_video_bitrate(bitrate_kbps: u32) -> bool {
    (MIN_VIDEO_BITRATE_KBPS..=MAX_VIDEO_BITRATE_KBPS).contains(&bitrate_kbps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_bitrate_round_trips() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let settings = Settings {
            video_bitrate_kbps: 27_321,
            ..Settings::default()
        };

        settings.save(&path).unwrap();

        assert_eq!(Settings::load(&path).video_bitrate_kbps, 27_321);
    }

    #[test]
    fn bitrate_range_is_inclusive() {
        for bitrate in [MIN_VIDEO_BITRATE_KBPS, MAX_VIDEO_BITRATE_KBPS] {
            Settings {
                video_bitrate_kbps: bitrate,
                ..Settings::default()
            }
            .validate_video_bitrate()
            .unwrap();
        }

        for bitrate in [MIN_VIDEO_BITRATE_KBPS - 1, MAX_VIDEO_BITRATE_KBPS + 1] {
            let error = Settings {
                video_bitrate_kbps: bitrate,
                ..Settings::default()
            }
            .validate_video_bitrate()
            .unwrap_err();
            assert_eq!(error.code, "settings");
        }
    }

    #[test]
    fn invalid_saved_bitrate_uses_default() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        fs::write(&path, r#"{"videoBitrateKbps":99}"#).unwrap();

        assert_eq!(
            Settings::load(&path).video_bitrate_kbps,
            DEFAULT_VIDEO_BITRATE_KBPS
        );
    }
}
