use crate::{
    acceleration::{Acceleration, GpuEncoder},
    checkpoint::CheckpointKey,
    level::{find_level, level_for},
    media::{detect_patch, probe},
    mp4,
    output::{deliver, output_directory, validate},
    progress::{run_pass, Log, Progress},
    timing::{encoder_time_base, verify_reordered_timestamps},
    AudioPatch, Error, Event, FrameSize, Media, Output, PassCheckpoint, Settings, Tools,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
use tempfile::NamedTempFile;
use tokio_util::sync::CancellationToken;

pub struct Conversion {
    pub source: PathBuf,
    pub directory: Option<PathBuf>,
    pub settings: Settings,
    pub log_directory: PathBuf,
    pub tools: Tools,
}

pub async fn convert(
    job: Conversion,
    cancel: CancellationToken,
    report: impl Fn(Event) + Send + Sync,
) -> Result<Output, Error> {
    convert_job(job, cancel, report, None).await
}

pub async fn convert_with_retry(
    job: Conversion,
    cancel: CancellationToken,
    report: impl Fn(Event) + Send + Sync,
    checkpoint: &mut Option<PassCheckpoint>,
) -> Result<Output, Error> {
    let result = convert_job(job, cancel, report, Some(checkpoint)).await;
    if result.is_ok() {
        *checkpoint = None;
    }
    result
}

async fn convert_job(
    job: Conversion,
    cancel: CancellationToken,
    report: impl Fn(Event) + Send + Sync,
    checkpoint: Option<&mut Option<PassCheckpoint>>,
) -> Result<Output, Error> {
    let started = Instant::now();
    let log = if job.settings.keep_logs {
        fs::create_dir_all(&job.log_directory)
            .map_err(|e| Error::io(e, "logs", "Could not create the logs folder."))?;
        let log = tempfile::Builder::new()
            .prefix("upflow-")
            .suffix(".log")
            .tempfile_in(&job.log_directory)
            .and_then(|f| f.keep().map_err(|e| e.error))
            .map_err(|e| Error::io(e, "logs", "Could not create the conversion log."))?;
        report(Event::Log {
            line: format!("Log file: {}", log.1.display()),
        });
        Some(log.0)
    } else {
        None
    };
    let mut log = Log::new(&report, log);
    let result = encode(job, &cancel, &mut log, started, checkpoint).await;
    if let Err(error) = &result {
        log.line(
            format!("{} {}", error.message, error.detail)
                .trim()
                .to_owned(),
        );
    }
    result
}

async fn encode(
    job: Conversion,
    cancel: &CancellationToken,
    log: &mut Log<'_>,
    started: Instant,
    checkpoint: Option<&mut Option<PassCheckpoint>>,
) -> Result<Output, Error> {
    check_cancel(cancel)?;
    job.settings.validate_video_bitrate()?;
    let media = probe(&job.source, &job.tools, cancel).await?;
    if detect_patch(&media.path, &media.container).await {
        return Err(Error::new(
            "alreadyPatched",
            "This video is already patched.",
            "",
        ));
    }
    check_cancel(cancel)?;
    let bitrate_kbps = job.settings.video_bitrate_kbps;
    let size = FrameSize {
        width: media.width,
        height: media.height,
    };
    let level = level_for(size, media.max_fps, bitrate_kbps)?;
    let gpu_level = find_level(size, media.max_fps, bitrate_kbps, true).unwrap_or(level);
    let time_base = encoder_time_base(&media, &job.tools, cancel).await?;
    let directory = output_directory(&job.source, job.directory.as_deref(), &job.settings)
        .expect("absolute video path has a parent")
        .to_owned();
    if !directory.is_absolute() || !directory.is_dir() {
        return Err(Error::new(
            "outputDirectory",
            "Choose an existing output folder.",
            directory.display(),
        ));
    }
    let work = tempfile::Builder::new()
        .prefix(".upflow-")
        .tempdir_in(&directory)
        .map_err(|e| {
            Error::io(
                e,
                "outputDirectory",
                "Could not write to the output folder.",
            )
        })?;
    // leave room for x264 stats and faststart, simple clips usually need less
    let expected = (media.duration * f64::from((bitrate_kbps + 160) * 125) * 1.08) as u64;
    if fs2::available_space(&directory).is_ok_and(|available| available < expected) {
        return Err(Error::new(
            "diskFull",
            "There is not enough disk space for the estimated output.",
            "",
        ));
    }
    let temp = NamedTempFile::new_in(work.path())
        .map_err(|e| {
            Error::io(
                e,
                "outputDirectory",
                "Could not create the temporary output.",
            )
        })?
        .into_temp_path();
    let temp_path: &Path = temp.as_ref();

    let encoder = Encoder {
        job: &job,
        media: &media,
        level,
        gpu_level,
        time_base,
        started,
    };
    let target = ExportTarget {
        path: temp_path,
        directory: work.path(),
    };
    let Encoded {
        media: mut output,
        frames,
        encoder: video_encoder,
        decoder,
    } = encoder.export(&target, cancel, log, checkpoint).await?;
    let gpu = video_encoder != "libx264";
    check_cancel(cancel)?;
    (log.report)(Event::Finalizing);
    let audio_patch = if output.audio_codec.is_none() {
        AudioPatch::NoAudio
    } else if output.sample_rate == Some(48_000)
        && output.channel_layout.as_deref() == Some("stereo")
    {
        check_cancel(cancel)?;
        let staged = temp_path.to_owned();
        let patched = tokio::task::spawn_blocking(move || mp4::patch_audio_tail(&staged))
            .await
            .map_err(|error| {
                Error::new(
                    "invalidOutput",
                    "Could not apply the MP4 audio patch.",
                    error,
                )
            })?
            .map_err(|error| {
                Error::io(
                    error,
                    "invalidOutput",
                    "Could not apply the MP4 audio patch.",
                )
            })?;
        if patched {
            output = probe(temp_path, &job.tools, cancel).await?;
            validate(
                &media,
                &output,
                frames,
                if gpu { gpu_level } else { level },
                gpu,
            )?;
            log.line("Applied the four-packet MP4 audio tail patch.".into());
            AudioPatch::Applied
        } else {
            AudioPatch::TooShort
        }
    } else {
        AudioPatch::NeedsStereo
    };
    check_cancel(cancel)?;
    let path = deliver(temp, &directory, &media.path)?;
    log.line(format!("Saved {}", path.display()));
    Ok(Output {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path,
        size: output.size,
        directory,
        audio_patch,
        encoder: video_encoder,
        decoder: decoder.unwrap_or("cpu"),
    })
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::cancelled())
    } else {
        Ok(())
    }
}

struct Encoder<'a> {
    job: &'a Conversion,
    media: &'a Media,
    level: &'static str,
    gpu_level: &'static str,
    time_base: &'static str,
    started: Instant,
}

#[derive(Clone, Copy)]
enum Pass {
    Analysis,
    SoftwareOutput,
    GpuOutput(GpuEncoder),
}

impl Pass {
    fn name(self) -> &'static str {
        match self {
            Self::GpuOutput(encoder) => encoder.name(),
            _ => "libx264",
        }
    }
}

struct Encoded {
    media: Media,
    frames: u64,
    encoder: &'static str,
    decoder: Option<&'static str>,
}

struct ExportTarget<'a> {
    path: &'a Path,
    directory: &'a Path,
}

fn can_retry(error: &Error) -> bool {
    !matches!(
        error.code,
        "cancelled" | "permissionDenied" | "diskFull" | "outputDirectory"
    )
}

fn report_decode_failure(log: &mut Log<'_>, decoder: &str, error: &Error) {
    log.line(format!(
        "GPU decoding unavailable ({decoder}): {} {}",
        error.message, error.detail
    ));
}

impl Encoder<'_> {
    async fn export(
        &self,
        target: &ExportTarget<'_>,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
        checkpoint: Option<&mut Option<PassCheckpoint>>,
    ) -> Result<Encoded, Error> {
        let acceleration =
            Acceleration::available(&self.job.tools, &self.job.settings, self.media, cancel)
                .await?;
        self.export_using(acceleration, target, cancel, log, checkpoint)
            .await
    }

    async fn export_using(
        &self,
        mut acceleration: Acceleration,
        target: &ExportTarget<'_>,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
        mut checkpoint: Option<&mut Option<PassCheckpoint>>,
    ) -> Result<Encoded, Error> {
        let mut try_gpu = self.job.settings.gpu_encoding;
        if let Some(slot) = checkpoint.as_deref_mut() {
            if let Some(saved) = slot.as_ref() {
                let cached_decoder = saved.key.decoder;
                if cached_decoder.is_none_or(|method| acceleration.decoders.contains(&method)) {
                    let key =
                        CheckpointKey::read(self.job, self.time_base, cached_decoder, cancel).await;
                    check_cancel(cancel)?;
                    if key.as_ref() == Some(&saved.key) && saved.key.files_unchanged() {
                        log.line("Reusing the completed first pass.".into());
                        Progress::resume(self.started, saved.speed, log.report);
                        let passlog = saved.directory.path().join("x264");
                        let result = self
                            .second_pass(
                                cached_decoder,
                                target,
                                saved.frames,
                                &passlog,
                                cancel,
                                log,
                            )
                            .await;
                        match (result, cached_decoder) {
                            (Err(error), Some(method)) if can_retry(&error) => {
                                report_decode_failure(log, method, &error);
                                acceleration.decoders.clear();
                                try_gpu = false;
                            }
                            (result, _) => return result,
                        }
                    }
                }
                *slot = None;
            }
        }

        if try_gpu {
            for &encoder in &acceleration.encoders {
                for decode in acceleration.decode_options(Some(encoder)) {
                    match self.gpu_export(encoder, decode, target, cancel, log).await {
                        Ok(output) => return Ok(output),
                        Err(error) if can_retry(&error) => {
                            log.line(format!(
                                "{} with {} decoding: {} {}",
                                encoder.name(),
                                decode.unwrap_or("CPU"),
                                error.message,
                                error.detail
                            ));
                            if error.code == "invalidFrameTiming" {
                                break;
                            }
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
            log.line("Using the CPU encoder.".into());
        }

        for decode in acceleration.decode_options(None) {
            let result = self
                .cpu_export(decode, target, cancel, log, checkpoint.as_deref_mut())
                .await;
            match (result, decode) {
                (Err(error), Some(method)) if can_retry(&error) => {
                    report_decode_failure(log, method, &error);
                    if let Some(slot) = checkpoint.as_deref_mut() {
                        *slot = None;
                    }
                }
                (result, _) => return result,
            }
        }
        unreachable!("CPU decoding is always tried")
    }

    async fn gpu_export(
        &self,
        encoder: GpuEncoder,
        decoder: Option<&'static str>,
        target: &ExportTarget<'_>,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
    ) -> Result<Encoded, Error> {
        let frames = self
            .run(
                Pass::GpuOutput(encoder),
                decoder,
                target.path,
                target.path,
                cancel,
                log,
            )
            .await?
            .frame;
        if self
            .media
            .frames
            .is_some_and(|input_frames| input_frames != frames)
        {
            return Err(Error::new(
                "invalidOutput",
                "GPU encoding changed the frame count.",
                "",
            ));
        }
        let media = self.verify(target, frames, true, cancel).await?;
        if matches!(encoder, GpuEncoder::Amf | GpuEncoder::MediaFoundation) {
            verify_reordered_timestamps(&media, &self.job.tools, cancel).await?;
        }
        Ok(Encoded {
            media,
            frames,
            encoder: encoder.name(),
            decoder,
        })
    }

    async fn cpu_export(
        &self,
        decoder: Option<&'static str>,
        target: &ExportTarget<'_>,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
        checkpoint: Option<&mut Option<PassCheckpoint>>,
    ) -> Result<Encoded, Error> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".upflow-pass-");
        let stats = builder
            .tempdir()
            .or_else(|_| builder.tempdir_in(target.directory))
            .map_err(|e| Error::io(e, "outputDirectory", "Could not prepare the video encoder."))?;
        let passlog = stats.path().join("x264");
        let first_pass = self.run(Pass::Analysis, decoder, &passlog, target.path, cancel, log);
        let (first, key) = if checkpoint.is_some() {
            let (key, pass) = tokio::join!(
                CheckpointKey::read(self.job, self.time_base, decoder, cancel),
                first_pass
            );
            (pass?, key)
        } else {
            (first_pass.await?, None)
        };
        let _stats = match (checkpoint, key.filter(CheckpointKey::files_unchanged)) {
            (Some(slot), Some(key)) => {
                *slot = Some(PassCheckpoint {
                    directory: stats,
                    frames: first.frame,
                    speed: first.speed,
                    key,
                });
                None
            }
            _ => Some(stats),
        };
        self.second_pass(decoder, target, first.frame, &passlog, cancel, log)
            .await
    }

    async fn second_pass(
        &self,
        decoder: Option<&'static str>,
        target: &ExportTarget<'_>,
        expected_frames: u64,
        passlog: &Path,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
    ) -> Result<Encoded, Error> {
        let frames = self
            .run(
                Pass::SoftwareOutput,
                decoder,
                passlog,
                target.path,
                cancel,
                log,
            )
            .await?
            .frame;
        if frames != expected_frames {
            return Err(Error::new(
                "encoder",
                "The encoder returned an unexpected number of frames.",
                format!("First pass: {expected_frames}, second pass: {frames}"),
            ));
        }
        let media = self.verify(target, frames, false, cancel).await?;
        Ok(Encoded {
            media,
            frames,
            encoder: "libx264",
            decoder,
        })
    }

    async fn verify(
        &self,
        target: &ExportTarget<'_>,
        frames: u64,
        using_gpu: bool,
        cancel: &CancellationToken,
    ) -> Result<Media, Error> {
        let media = probe(target.path, &self.job.tools, cancel)
            .await
            .map_err(|error| {
                if error.code == "cancelled" {
                    error
                } else {
                    Error::new(
                        "invalidOutput",
                        "The exported video could not be checked.",
                        format!("{} {}", error.message, error.detail),
                    )
                }
            })?;
        validate(
            self.media,
            &media,
            frames,
            if using_gpu {
                self.gpu_level
            } else {
                self.level
            },
            using_gpu,
        )?;
        Ok(media)
    }

    async fn run(
        &self,
        pass: Pass,
        decoder: Option<&str>,
        passlog: &Path,
        output: &Path,
        cancel: &CancellationToken,
        log: &mut Log<'_>,
    ) -> Result<Progress, Error> {
        check_cancel(cancel)?;
        let (number, total) = match pass {
            Pass::Analysis => (1, 2),
            Pass::SoftwareOutput => (2, 2),
            Pass::GpuOutput(_) => (1, 1),
        };
        let encoder = pass.name();
        let mut command = self.command(pass, decoder, passlog, output);
        let mut progress = Progress::new(number, total, encoder, self.media.duration, self.started);
        progress.emit(log.report, false);
        check_cancel(cancel)?;
        log.line(format!(
            "Pass {number} of {total} | {encoder} | Decoder: {}",
            decoder.unwrap_or("CPU")
        ));
        log.line(format!("{command:?}"));
        run_pass(&mut command, &mut progress, log, cancel).await?;
        if progress.frame == 0 {
            return Err(Error::new(
                "encoder",
                "The encoder returned an empty video.",
                "",
            ));
        }
        progress.finish(log.report);
        Ok(progress)
    }
}

mod command;

#[cfg(test)]
mod checks;
