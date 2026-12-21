use super::*;
use crate::process;
use std::{env, fs, path::PathBuf};
#[cfg(target_os = "linux")]
use std::{process::Command as StdCommand, sync::Mutex};

fn ffmpeg_tools() -> Tools {
    Tools {
        ffmpeg: env::var_os("UPFLOW_TEST_FFMPEG").map_or_else(|| "ffmpeg".into(), PathBuf::from),
        ffprobe: env::var_os("UPFLOW_TEST_FFPROBE").map_or_else(|| "ffprobe".into(), PathBuf::from),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_gpu_paths_prefer_the_matching_decoder_and_allow_device_fallback() {
    let acceleration = Acceleration {
        decoders: vec!["vaapi", "cuda"],
        encoders: Vec::new(),
    };
    let order = |encoder| {
        acceleration
            .decode_options(Some(encoder))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        order(GpuEncoder::Nvenc),
        [Some("cuda"), Some("vaapi"), None]
    );
    assert_eq!(
        order(GpuEncoder::Vaapi),
        [Some("vaapi"), Some("cuda"), None]
    );
    assert!(can_retry(&Error::new(
        "permissionDenied",
        "Access was denied.",
        "/dev/dri/renderD128"
    )));
    assert!(!can_retry(&Error::cancelled()));
    assert!(!can_retry(&Error::new("diskFull", "Disk full.", "")));
}

#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe with libx264"]
async fn rejects_b_frames_with_flat_presentation_offsets() {
    let tools = ffmpeg_tools();
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("ordered.mp4");
    let broken = directory.path().join("bad-timestamps.mp4");
    let cancel = CancellationToken::new();
    let encode = process::capture(
        process::command(&tools.ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=160x90:r=30:d=1",
                "-c:v",
                "libx264",
                "-bf",
                "2",
                "-x264-params",
                "b-adapt=0",
            ])
            .arg(&source),
        &cancel,
    )
    .await
    .unwrap();
    assert!(encode.status.success(), "{:?}", encode.stderr);
    let remux = process::capture(
        process::command(&tools.ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&source)
            .args([
                "-c",
                "copy",
                "-bsf:v",
                "setts=pts=DTS",
                "-avoid_negative_ts",
                "make_zero",
            ])
            .arg(&broken),
        &cancel,
    )
    .await
    .unwrap();
    assert!(remux.status.success(), "{:?}", remux.stderr);
    let valid = probe(&source, &tools, &cancel).await.unwrap();
    let invalid = probe(&broken, &tools, &cancel).await.unwrap();
    assert!(valid.has_b_frames > 0 && invalid.has_b_frames > 0);
    verify_reordered_timestamps(&valid, &tools, &cancel)
        .await
        .unwrap();
    assert_eq!(
        verify_reordered_timestamps(&invalid, &tools, &cancel)
            .await
            .unwrap_err()
            .code,
        "invalidFrameTiming"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe with libx264"]
async fn unavailable_gpu_retries_with_cpu() {
    use std::os::unix::fs::PermissionsExt;

    let tools = ffmpeg_tools();
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source.mp4");
    assert!(StdCommand::new(&tools.ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30:d=1",
            "-c:v",
            "libx264"
        ])
        .arg(&source)
        .status()
        .unwrap()
        .success());

    let mock = directory.path().join("mock-ffmpeg");
    let ffmpeg = tools.ffmpeg.to_str().unwrap().replace('\'', "'\"'\"'");
    fs::write(&mock, format!(
        "#!/bin/sh\nfor arg do\n  case \"$arg\" in\n    h264_nvenc|h264_amf|h264_vaapi|vaapi|cuda) echo 'Video device unavailable' >&2; exit 1;;\n  esac\ndone\nexec '{ffmpeg}' \"$@\"\n"
    )).unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();

    let cancel = CancellationToken::new();
    let job = Conversion {
        source,
        directory: None,
        settings: Settings {
            threads: 2,
            ..Settings::default()
        },
        log_directory: directory.path().to_owned(),
        tools: Tools {
            ffmpeg: mock,
            ..tools
        },
    };
    let media = probe(&job.source, &job.tools, &cancel).await.unwrap();
    let encoder = Encoder {
        job: &job,
        media: &media,
        level: "4.2",
        gpu_level: "3.1",
        time_base: "demux",
        started: Instant::now(),
    };
    let target = ExportTarget {
        path: &directory.path().join("output.mp4"),
        directory: directory.path(),
    };
    let messages = Mutex::new(Vec::new());
    let report = |event| {
        if let Event::Log { line } = event {
            messages.lock().unwrap().push(line);
        }
    };
    let mut log = Log::new(&report, None);
    let cuda_command = encoder.command(
        Pass::GpuOutput(GpuEncoder::Nvenc),
        Some("cuda"),
        target.path,
        target.path,
    );
    let cuda_args: Vec<_> = cuda_command.as_std().get_args().collect();
    assert!(cuda_args
        .windows(2)
        .any(|args| args[0] == "-level:v" && args[1] == "auto"));
    let input = cuda_args.iter().position(|arg| *arg == "-i").unwrap();
    assert!(cuda_args[..input]
        .windows(2)
        .any(|args| args[0] == "-threads:0" && args[1] == "1"));
    assert!(cuda_args
        .windows(2)
        .any(|args| args[0] == "-pix_fmt" && args[1] == "cuda"));
    assert!(!cuda_args.contains(&std::ffi::OsStr::new("-vf")));
    let amf_command = encoder.command(
        Pass::GpuOutput(GpuEncoder::Amf),
        None,
        target.path,
        target.path,
    );
    let amf_args: Vec<_> = amf_command.as_std().get_args().collect();
    assert!(amf_args
        .windows(2)
        .any(|args| args[0] == "-bf" && args[1] == "0"));
    assert!(amf_args
        .windows(2)
        .any(|args| args[0] == "-max_b_frames" && args[1] == "0"));
    let vaapi_command = encoder.command(
        Pass::GpuOutput(GpuEncoder::Vaapi),
        None,
        target.path,
        target.path,
    );
    let vaapi_args: Vec<_> = vaapi_command.as_std().get_args().collect();
    assert!(vaapi_args
        .windows(2)
        .any(|args| args[0] == "-init_hw_device" && args[1] == "vaapi=va"));
    assert!(vaapi_args
        .windows(2)
        .any(|args| { args[0] == "-vf" && args[1] == "format=nv12,hwupload" }));
    let vaapi_decode_command = encoder.command(
        Pass::GpuOutput(GpuEncoder::Vaapi),
        Some("vaapi"),
        target.path,
        target.path,
    );
    let vaapi_decode_args: Vec<_> = vaapi_decode_command.as_std().get_args().collect();
    assert!(!vaapi_decode_args.contains(&std::ffi::OsStr::new("-vf")));
    let output = encoder
        .export_using(
            Acceleration {
                decoders: vec!["vaapi", "cuda"],
                encoders: vec![GpuEncoder::Nvenc, GpuEncoder::Amf, GpuEncoder::Vaapi],
            },
            &target,
            &cancel,
            &mut log,
            None,
        )
        .await
        .unwrap();
    let messages = messages.into_inner().unwrap().join("\n");
    let cuda = messages
        .find("Pass 1 of 1 | h264_nvenc | Decoder: cuda")
        .unwrap();
    let vaapi = messages
        .find("Pass 1 of 1 | h264_nvenc | Decoder: vaapi")
        .unwrap();
    let cpu = messages
        .find("Pass 1 of 1 | h264_nvenc | Decoder: CPU")
        .unwrap();
    assert!(cuda < vaapi && vaapi < cpu);
    let amf = messages
        .find("Pass 1 of 1 | h264_amf | Decoder: CPU")
        .unwrap();
    let vaapi_encoder = messages
        .find("Pass 1 of 1 | h264_vaapi | Decoder: vaapi")
        .unwrap();
    let x264 = messages
        .find("Pass 2 of 2 | libx264 | Decoder: CPU")
        .unwrap();
    assert!(cpu < amf && amf < vaapi_encoder && vaapi_encoder < x264);
    assert!(messages.contains("GPU decoding unavailable"));
    assert_eq!(output.encoder, "libx264");
    assert_eq!(output.decoder, None);
    assert_eq!(output.media.frames, Some(output.frames));

    let mut ten_bit = probe(&job.source, &job.tools, &cancel).await.unwrap();
    ten_bit.pixel_format = Some("yuv420p10le".into());
    let encoder = Encoder {
        media: &ten_bit,
        ..encoder
    };
    for (decoder, filter) in [
        ("vaapi", "scale_vaapi=format=nv12"),
        ("cuda", "hwdownload,format=p010le,format=nv12,hwupload"),
    ] {
        let command = encoder.command(
            Pass::GpuOutput(GpuEncoder::Vaapi),
            Some(decoder),
            target.path,
            target.path,
        );
        assert!(command.as_std().get_args().any(|arg| arg == filter));
    }
}

#[tokio::test]
#[ignore = "manual benchmark; set UPFLOW_BENCH_VIDEO to a local video"]
async fn benchmark_acceleration() {
    use sha2::{Digest, Sha256};
    use std::io;

    let directory = tempfile::tempdir().unwrap();
    let tools = ffmpeg_tools();
    let source = PathBuf::from(env::var_os("UPFLOW_BENCH_VIDEO").expect("Set UPFLOW_BENCH_VIDEO"))
        .canonicalize()
        .unwrap();
    let cancel = CancellationToken::new();
    let job = Conversion {
        source,
        directory: None,
        settings: Settings::default(),
        log_directory: directory.path().to_owned(),
        tools,
    };
    let media = probe(&job.source, &job.tools, &cancel).await.unwrap();
    let hardware = Acceleration::available(&job.tools, &job.settings, &media, &cancel)
        .await
        .unwrap();
    let time_base = encoder_time_base(&media, &job.tools, &cancel)
        .await
        .unwrap();
    let report = |event| {
        if let Event::Log { line } = event {
            if line.starts_with("Pass") {
                println!("{line}");
            }
        }
    };
    let mut log = Log::new(&report, None);
    let frame_size = FrameSize {
        width: media.width,
        height: media.height,
    };
    let target = ExportTarget {
        path: &directory.path().join("bench.mp4"),
        directory: directory.path(),
    };
    let encoder = Encoder {
        job: &job,
        media: &media,
        level: level_for(frame_size, media.max_fps, job.settings.video_bitrate_kbps).unwrap(),
        gpu_level: find_level(
            frame_size,
            media.max_fps,
            job.settings.video_bitrate_kbps,
            true,
        )
        .unwrap(),
        time_base,
        started: Instant::now(),
    };
    let mut cases = vec![("CPU", None, None)];
    if let Some(Some(decoder)) = hardware.decode_options(None).next() {
        cases.push(("GPU decoding", None, Some(decoder)));
    }
    for gpu in &hardware.encoders {
        let decoder = hardware.decode_options(Some(*gpu)).next().flatten();
        cases.push((gpu.name(), Some(*gpu), decoder));
    }

    let mut baseline = None;
    for (label, gpu, decoder) in cases {
        let start = Instant::now();
        let result = if let Some(gpu) = gpu {
            encoder
                .gpu_export(gpu, decoder, &target, &cancel, &mut log)
                .await
        } else {
            encoder
                .cpu_export(decoder, &target, &cancel, &mut log, None)
                .await
        };
        match result {
            Ok(export) => {
                let output = export.media;
                if output.can_copy_audio {
                    mp4::patch_audio_tail(target.path).unwrap();
                }
                let mut hash = Sha256::new();
                io::copy(&mut fs::File::open(target.path).unwrap(), &mut hash).unwrap();
                let hash = hash.finalize();
                let matches = &hash == baseline.get_or_insert(hash);
                println!(
                    "{}x{} | {label} | {:.2}s | {hash:x} | {}",
                    frame_size.width,
                    frame_size.height,
                    start.elapsed().as_secs_f64(),
                    if matches {
                        "same bytes"
                    } else {
                        "different bytes"
                    }
                );
            }
            Err(error) if gpu.is_some() || decoder.is_some() => {
                println!("{label}: {} {}", error.message, error.detail)
            }
            Err(error) => panic!("{error:?}"),
        }
    }
}
