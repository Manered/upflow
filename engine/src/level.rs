use crate::{Error, FrameSize};

pub(crate) fn level_for(
    size: FrameSize,
    max_fps: f64,
    bitrate_kbps: u32,
) -> Result<&'static str, Error> {
    if !size.width.is_multiple_of(2) || !size.height.is_multiple_of(2) {
        return Err(Error::new(
            "unsupportedDimensions",
            "This video needs even width and height for H.264.",
            "",
        ));
    }
    find_level(size, max_fps, bitrate_kbps, false).ok_or_else(|| {
        Error::new(
            "unsupportedDimensions",
            "This resolution and frame rate exceed H.264 limits.",
            "",
        )
    })
}

pub(crate) fn find_level(
    size: FrameSize,
    max_fps: f64,
    bitrate_kbps: u32,
    allow_lower: bool,
) -> Option<&'static str> {
    let width = u64::from(size.width.div_ceil(16));
    let height = u64::from(size.height.div_ceil(16));
    let frame = width * height;
    let levels = [
        ("3.1", 3_600, 108_000, 17_500),
        ("3.2", 5_120, 216_000, 25_000),
        ("4.0", 8_192, 245_760, 25_000),
        ("4.1", 8_192, 245_760, 62_500),
        ("4.2", 8_704, 522_240, 62_500),
        ("5.0", 22_080, 589_824, 168_750),
        ("5.1", 36_864, 983_040, 300_000),
        ("5.2", 36_864, 2_073_600, 300_000),
        ("6.0", 139_264, 4_177_920, 300_000),
        ("6.1", 139_264, 8_355_840, 600_000),
        ("6.2", 139_264, 16_711_680, 1_000_000),
    ];
    // every level here has room for at least two reference frames at max frame size
    // the per dimension limit is sqrt(8 * max frame size) macroblocks
    levels
        .into_iter()
        .skip(if allow_lower { 0 } else { 4 })
        .find(|&(_, max_frame, max_mbps, max_bitrate)| {
            frame <= max_frame
                && width.max(height).pow(2) <= 8 * max_frame
                && frame as f64 * max_fps <= max_mbps as f64
                && bitrate_kbps <= max_bitrate
        })
        .map(|(level, _, _, _)| level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_bitrate_selects_the_required_level() {
        let size = FrameSize {
            width: 1_920,
            height: 1_080,
        };

        assert_eq!(level_for(size, 60.0, 27_321).unwrap(), "4.2");
        assert_eq!(level_for(size, 60.0, 70_000).unwrap(), "5.0");
        assert_eq!(level_for(size, 60.0, 1_000_000).unwrap(), "6.2");
        assert!(level_for(size, 60.0, 1_000_001).is_err());
    }
}
