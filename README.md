<h1 align="center">
  <img src="shell/icons/icon.png" width="36" align="absmiddle" alt=""> upflow
</h1>

<p align="center">
  <a href="https://github.com/Manered/upflow/releases/latest"><strong>Download for Windows &amp; Linux</strong></a>
  &nbsp; · &nbsp; <a href="https://upflow.manere.dev/">Website</a>
  &nbsp; · &nbsp; <a href="docs/PATCHING.md">How the patch works</a>
</p>

<p align="center">
  <img src="docs/images/social-preview.png" width="760" alt="The upflow queue during a conversion">
</p>

upflow prepares clips for TikTok without changing the resolution or frame rate. Drop in `montage.mp4`, hit **Convert**, and you'll find `montage_upflow.mp4` next to the original.

## Download

- On **Windows**, extract the [portable ZIP](https://github.com/Manered/upflow/releases/latest) and open `Upflow.exe`.
- On **Linux**, make the [AppImage](https://github.com/Manered/upflow/releases/latest) executable and run it. There's also a [portable archive](docs/LINUX.md#portable-archive).
- On **NixOS** with flakes enabled, run `nix run github:Manered/upflow` for the prebuilt app.

## Features

- Each clip gets a recommended bitrate. Click the **Mbps** value to set your own.
- You can switch GPU encoding and decoding on or off separately. The CPU takes over when needed.
- upflow copies 48 kHz stereo AAC-LC audio without re-encoding and converts other audio to match.
- Reopen upflow and your unfinished clips are still queued with the bitrates you picked.

## How it works

The workaround for TikTok's video compression is in the audio. After encoding the video as H.264, upflow [replaces the last four audio packets](docs/PATCHING.md) with about 85 ms of silence.

Clips without audio still export, but there's nothing to patch. TikTok can still re-encode a patched upload.

## Credits

Thanks to [@scaredcat719](https://github.com/scaredcat719) for testing upflow on NixOS and catching a bug with full-range recordings.

---

[Linux and NixOS setup](docs/LINUX.md) · [GPU support](docs/BUILDING.md#gpu-support) · [Building from source](docs/BUILDING.md) · [GPL-3.0](LICENSE)
