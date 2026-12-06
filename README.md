<div align="center">
  <a href="https://upflow.manere.dev/"><img src="shell/icons/icon.png" width="110" alt="upflow" /></a>
  <h1>
    <a href="https://upflow.manere.dev/">upflow</a>
  </h1>
  <p>Drop in a video, get out a TikTok-ready MP4.</p>
  <p>
    <a href="https://github.com/Manered/upflow"><img alt="Stars" src="https://img.shields.io/github/stars/Manered/upflow?style=social"></a>
    <a href="https://github.com/Manered/upflow/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/Manered/upflow?color=1f1f1f&label=release"></a>
    <a href="https://github.com/Manered/upflow/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/Manered/upflow/total?color=1f1f1f"></a>
    <img alt="Platform" src="https://img.shields.io/badge/platform-windows%2011-1f1f1f?logo=windows11">
    <img alt="Core" src="https://img.shields.io/badge/core-rust-1f1f1f?logo=rust">
    <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-GPL--3.0-1f1f1f"></a>
  </p>
</div>

<br />

<p align="center"><img src="upflow.gif" alt="Converting a video in upflow" width="720" /></p>

## The flex

4K at 120 fps goes in, 4K at 120 fps comes out. TikTok keeps every pixel and every frame, no re-encode mush in between. Two-pass H.264 keeps the file size sane, and your GPU does the heavy lifting when it can.

## The trick

TikTok re-encodes almost every upload, and that re-encode eats your quality. Unless the audio track ends with these fifteen bytes:

```
a0 98 00 40 01 28 00 64 00 00 03 50 00 00 38
```

Two silent low-frequency channels pretending to be stereo, hiding in the last four packets of the file. TikTok's uploader takes the bait and leaves the video alone. upflow writes those packets and rewrites the MP4 index to match. The whole thing is documented in [docs/PATCHING.md](docs/PATCHING.md), byte by byte.

## Everything else

- **A bitrate per video**, picked from the resolution and frame rate the moment the file lands in the queue. Click it in the row to override
- **GPU encoding**: NVIDIA, AMD or Media Foundation, with a fallback chain for when the GPU misbehaves
- **A queue with memory**: cancelled or interrupted exports continue where they stopped

## What it isn't

- Not an editor. No trimming, no filters, no export settings to mess with
- Not an install. It's a folder, delete it and it's gone
- Not on macOS or Linux, yet

## Download

Grab the ZIP from the [latest release](https://github.com/Manered/upflow/releases/latest), extract it and open `Upflow.exe`. Opening the exe straight from inside the ZIP isn't a disaster either: upflow notices and walks you through the extraction.

## Building from source

You need [Rust](https://rustup.rs) with the MSVC toolchain, [Node.js](https://nodejs.org) 22.12+, [MSYS2](https://www.msys2.org) and [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads) with **Desktop development with C++** and a Windows SDK.

Build the bundled FFmpeg and x264 from an **MSYS2 UCRT64** shell:

```bash
pacman -S --needed git make tar gzip mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-nasm mingw-w64-ucrt-x86_64-pkgconf
bash scripts/build-media-tools.sh
```

Then package the app from PowerShell:

```powershell
rustup default stable-x86_64-pc-windows-msvc
.\scripts\package-windows.ps1
```

The ZIP lands in `release\`. The [media tools notice](licenses/MEDIA-TOOLS.md) lists the exact FFmpeg, x264 and AMF sources that get bundled.

## Project structure

```
upflow/
├─ ui/          the interface (React, TypeScript, Tailwind)
├─ shell/       the desktop wrapper (Tauri 2): window, commands, notifications
├─ engine/      the converter (Rust): probing, two-pass encoding, the MP4 patch
├─ scripts/     media tools build and packaging
├─ docs/        the full patch story
└─ media-tools/ built FFmpeg and FFprobe (generated, not committed)
```

## License

upflow is [GPL-3.0](LICENSE). The bundled FFmpeg and x264 are GPL builds: their sources and licenses ship inside the ZIP and are listed in the [media tools notice](licenses/MEDIA-TOOLS.md).

upflow is an independent project, not affiliated with TikTok. Only upload videos you have the rights to.
