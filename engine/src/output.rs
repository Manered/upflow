use crate::{Error, Media, Settings};
use serde::Serialize;
use std::{
    collections::HashSet,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};
use tempfile::TempPath;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub directory: PathBuf,
    pub audio_patch: AudioPatch,
    pub audio_copied: bool,
    pub encoder: &'static str,
    pub decoder: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioPatch {
    Applied,
    NoAudio,
    TooShort,
}

pub fn plan_outputs(sources: &[PathBuf], settings: &Settings) -> Vec<Option<PathBuf>> {
    let mut reserved = HashSet::new();
    sources
        .iter()
        .map(|source| {
            let directory = output_directory(source, None, settings)?;
            (1..=10_000).find_map(|number| {
                let path = output_path(source, directory, number);
                #[cfg(windows)]
                let key = path.to_string_lossy().to_lowercase();
                #[cfg(not(windows))]
                let key = path.clone();
                (path.symlink_metadata().is_err() && reserved.insert(key)).then_some(path)
            })
        })
        .collect()
}

pub(crate) fn output_directory<'a>(
    source: &'a Path,
    requested: Option<&'a Path>,
    settings: &'a Settings,
) -> Option<&'a Path> {
    let configured = if settings.use_source_directory {
        None
    } else {
        settings.output_directory.as_deref()
    };
    requested.or(configured).or_else(|| source.parent())
}

pub(crate) fn validate(
    input: &Media,
    output: &Media,
    encoded_frames: u64,
    level: &str,
    gpu: bool,
) -> Result<(), Error> {
    // a container may estimate vfr frame rate from the span between the first and last timestamps
    let rate_tolerance = (input.fps * (2.0 / encoded_frames as f64).max(0.01)).max(0.02);
    let duration_tolerance = (2.0 / input.fps).max(0.12);
    let required_level = level
        .replace('.', "")
        .parse::<i32>()
        .expect("known h264 level");
    let level_ok = output.level.is_some_and(|found| {
        if gpu {
            found >= required_level
        } else {
            found == required_level
        }
    });

    let mut problems = Vec::new();
    if output.video_codec != "h264" {
        problems.push("the video codec isn't h264");
    }
    if output.profile.as_deref() != Some("High") {
        problems.push("the profile isn't high");
    }
    if !level_ok {
        problems.push("the encoded level doesn't match what was requested");
    }
    // FFprobe can report full-range 8-bit 4:2:0 as yuvj420p.
    if !matches!(output.pixel_format.as_deref(), Some("yuv420p" | "yuvj420p")) {
        problems.push("expected 8-bit 4:2:0 video (yuv420p or yuvj420p)");
    }
    if !output.container.split(',').any(|format| format == "mp4") {
        problems.push("the container isn't mp4");
    }
    if (output.width, output.height) != (input.width, input.height) {
        problems.push("the frame size changed");
    }
    if output.frames != Some(encoded_frames) {
        problems.push("the frame count doesn't match what was encoded");
    }
    if (input.fps - output.fps).abs() > rate_tolerance {
        problems.push("the frame rate drifted");
    }
    if (input.has_video_duration || input.audio_index.is_none())
        && (input.duration - output.duration).abs() > duration_tolerance
    {
        problems.push("the duration drifted");
    }
    if input.audio_index.is_some() && !output.can_copy_audio {
        problems.push("expected 48 kHz stereo AAC-LC audio");
    }
    if input.audio_index.is_none() && output.audio_index.is_some() {
        problems.push("audio showed up without a source");
    }
    if !problems.is_empty() {
        return Err(Error::new(
            "invalidOutput",
            "The completed video did not pass validation.",
            format!(
                "{}\nInput: {input:?}\nOutput: {output:?}\nEncoded frames: {encoded_frames}",
                problems.join("\n")
            ),
        ));
    }
    Ok(())
}

fn output_path(input: &Path, directory: &Path, attempt: u32) -> PathBuf {
    let stem = input
        .file_stem()
        .unwrap_or_else(|| std::ffi::OsStr::new("video"));
    let mut name = OsString::from(stem);
    name.push("_upflow");
    if attempt > 1 {
        name.push(format!("_{attempt}"));
    }
    name.push(".mp4");
    directory.join(name)
}

pub(crate) fn deliver(
    mut temp: TempPath,
    directory: &Path,
    input: &Path,
) -> Result<PathBuf, Error> {
    for attempt in 1..=10_000 {
        let path = output_path(input, directory, attempt);
        match temp.persist_noclobber(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => temp = error.path,
            Err(error) => {
                return Err(Error::io(
                    error.error,
                    "outputDirectory",
                    "Could not save the completed video.",
                ))
            }
        }
    }
    Err(Error::new(
        "outputDirectory",
        "Could not find an unused output filename.",
        directory.display(),
    ))
}
