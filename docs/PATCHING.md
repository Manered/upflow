# How upflow patches videos

The TikTok upload method in upflow changes the **last four audio packets** in an MP4. The audio track declares stereo, but those four AAC packets describe two silent low-frequency effects (LFE) channels. That mismatch at the end of the track is the core of the method.

## What happens during export

1. FFmpeg encodes the video as H.264 and selects the first audio track. If FFprobe identifies 48 kHz stereo AAC-LC, FFmpeg copies the compressed packets (`-c:a copy`). For other audio, FFmpeg decodes, resamples or mixes as needed, and encodes to AAC-LC (`-ar 48000 -ac 2 -b:a 160k`). Changing the sample rate or channel mix requires decoding. Upflow skips the patch if there is no audio or the track contains fewer than five packets.
2. upflow writes four copies of the 15-byte AAC packet below into a new `mdat` box at the end of the file. The original media bytes stay in the file.
3. upflow rewrites the audio sample tables in `moov`. The last four entries point to the new packets, and the tables record their sizes, chunk layout, and offsets. The track's stereo description, sample count, and timestamps are preserved. The video packets are untouched by the patch.

```text
a0 98 00 40 01 28 00 64 00 00 03 50 00 00 38
```

**Copied** in Export details describes the FFmpeg step. On a copied track, every packet before the last four keeps its original payload. The patch still replaces the audible end of the track with silence.

Those four packets cover about 85 ms at 48 kHz. A decoder can encounter a channel layout change near the end, so keep the original clip for further editing.

## Why the MP4 index stays at the front

The `moov` box contains the track information and tells the player where to find each packet. Upflow keeps the rewritten `moov` ahead of the media data. If the index needs more room, upflow moves the media data forward and updates the offsets. Keeping the index up front fixed desktop playback in testing.

The patch changes the file TikTok receives. What TikTok does with the audio mismatch during upload processing is unknown. **Export details** tells you whether upflow applied the patch to your file.