use crate::media::{ffmpeg_error, LOCAL_FORMATS, Media};
use crate::{process, Error, Tools};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

pub(crate) async fn verify_reordered_timestamps(
    media: &Media,
    tools: &Tools,
    cancel: &CancellationToken,
) -> Result<(), Error> {
    if media.has_b_frames == 0 {
        return Ok(());
    }

    #[derive(Deserialize)]
    struct Packet {
        pts: i64,
        dts: i64,
    }
    #[derive(Deserialize)]
    struct PacketProbe {
        packets: Vec<Packet>,
    }

    let output = process::capture(
        process::command(&tools.ffprobe)
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                LOCAL_FORMATS,
                "-select_streams",
            ])
            .arg(media.video_index.to_string())
            .args(["-show_entries", "packet=pts,dts", "-of", "json", "-i"])
            .arg(&media.path),
        cancel,
    )
    .await?;
    if !output.status.success() {
        return Err(ffmpeg_error(
            &String::from_utf8_lossy(&output.stderr),
            "invalidOutput",
            "Could not check the exported frame timing.",
        ));
    }
    let data: PacketProbe = serde_json::from_slice(&output.stdout).map_err(|e| {
        Error::new(
            "invalidOutput",
            "Could not read the exported frame timing.",
            e,
        )
    })?;

    // reordered frames need real presentation offsets, some windows drivers emit
    // b frames but give every packet the same one, which then looks broken
    if let Some((first, rest)) = data.packets.split_first() {
        let offset = i128::from(first.pts) - i128::from(first.dts);
        if rest
            .iter()
            .any(|packet| i128::from(packet.pts) - i128::from(packet.dts) != offset)
        {
            return Ok(());
        }
    }
    Err(Error::new(
        "invalidFrameTiming",
        "GPU encoding produced frames with incorrect playback timing.",
        "",
    ))
}

pub(crate) async fn encoder_time_base(
    media: &Media,
    tools: &Tools,
    cancel: &CancellationToken,
) -> Result<&'static str, Error> {
    if media.fps != 60.0 || media.max_fps != 60.0 {
        return Ok("demux");
    }
    let ticks_per_frame = media.time_base.split_once('/').and_then(|(num, den)| {
        let divisor = num.parse::<i64>().ok()?.checked_mul(60)?;
        let ticks = den.parse::<i64>().ok()?;
        (divisor > 0 && ticks >= divisor && ticks % divisor == 0).then(|| ticks / divisor)
    });
    let Some(ticks_per_frame) = ticks_per_frame else {
        return Ok("demux");
    };

    // only match the reference 60 fps sps timing when rounding can't shift a frame
    let result = process::capture(
        process::command(&tools.ffprobe)
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                LOCAL_FORMATS,
                "-select_streams",
            ])
            .arg(media.video_index.to_string())
            .args([
                "-show_packets",
                "-show_entries",
                "packet=pts",
                "-of",
                "csv=p=0",
                "-i",
            ])
            .arg(&media.path),
        cancel,
    )
    .await;
    let output = match result {
        Ok(output) if output.status.success() => output.stdout,
        Err(error) if error.code == "cancelled" => return Err(error),
        _ => return Ok("demux"),
    };
    let pts = String::from_utf8_lossy(&output);
    let on_grid = !pts.is_empty()
        && pts.lines().all(|line| {
            line.parse::<i64>()
                .is_ok_and(|ticks| ticks % ticks_per_frame == 0)
        });
    Ok(if on_grid { "1:60" } else { "demux" })
}
