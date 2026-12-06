use super::{Encoder, Pass};
use crate::{
    acceleration::{download_format, GpuEncoder},
    media::{null_device, LOCAL_FORMATS},
    process,
};
use std::path::Path;
use tokio::process::Command;

impl Encoder<'_> {
    pub(super) fn command(&self, pass: Pass, decoder: Option<&str>, passlog: &Path, output: &Path) -> Command {
        let media = self.media;
        let settings = &self.job.settings;
        let mut command = process::command(&self.job.tools.ffmpeg);
        command.args([
            "-hide_banner",
            "-loglevel",
            "info",
            "-nostdin",
            "-y",
            "-xerror",
            "-nostats",
            "-stats_period",
            "0.25",
            "-progress",
            "pipe:1",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            LOCAL_FORMATS,
            "-noautorotate",
        ]);
        if let Some(decoder) = decoder {
            let surface = if decoder == "cuda" { "cuda" } else { "d3d11" };
            command.args([
                format!("-hwaccel:{}", media.video_index),
                decoder.to_owned(),
                format!("-hwaccel_output_format:{}", media.video_index),
                surface.to_owned(),
            ]);
        }
        command
            .arg("-i")
            .arg(&media.path)
            .args(["-map", &format!("0:{}", media.video_index)]);
        let hardware_format = decoder.and_then(|_| download_format(media));
        let cuda_frames = decoder == Some("cuda")
            && matches!(pass, Pass::GpuOutput(GpuEncoder::Nvenc))
            && hardware_format == Some("nv12");
        if let Some(format) = hardware_format.filter(|_| !cuda_frames) {
            command
                .arg("-vf")
                .arg(format!("hwdownload,format={format}"));
        }
        if !matches!(pass, Pass::Analysis) {
            if let Some(index) = media.audio_index {
                command.args([
                    "-map",
                    &format!("0:{index}"),
                    "-c:a",
                    "aac",
                    "-profile:a",
                    "aac_low",
                    "-b:a",
                    "160k",
                ]);
            }
        }
        command.args([
            "-map_chapters",
            "-1",
            "-b:v",
            &format!("{}k", settings.video_bitrate_kbps),
            "-fps_mode:v",
            "passthrough",
            "-enc_time_base:v",
            self.time_base,
            "-g",
            "250",
        ]);
        match pass {
            Pass::GpuOutput(encoder) => {
                encoder.configure(&mut command, self.gpu_level, cuda_frames)
            }
            Pass::Analysis | Pass::SoftwareOutput => {
                let number = if matches!(pass, Pass::Analysis) {
                    "1"
                } else {
                    "2"
                };
                command.args([
                "-c:v", "libx264", "-preset", "faster",
                "-profile:v", "high", "-level:v", self.level, "-pix_fmt", "yuv420p",
                "-keyint_min", "25", "-sc_threshold", "40", "-refs", "2", "-bf", "3",
                "-x264-params", "b-adapt=1:b-pyramid=2:rc-lookahead=20:mbtree=1:aq-mode=1:aq-strength=1.0:psy-rd=1.0,0.0",
                "-threads:v", &settings.threads.to_string(), "-pass", number, "-passlogfile",
            ]).arg(passlog);
            }
        }
        if matches!(pass, Pass::Analysis) {
            command.args(["-an", "-f", "null", null_device()]);
        } else {
            command
                .args(["-movflags", "+faststart", "-f", "mp4"])
                .arg(output);
        }
        command
    }
}
