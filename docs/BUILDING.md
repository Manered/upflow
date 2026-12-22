# Building upflow

Run these commands from the root of the repository. The Windows and Linux packages include their own copies of FFmpeg and FFprobe. The Nix build gets both from nixpkgs.

## Windows

You need [Rust](https://rustup.rs) with the MSVC toolchain, [Node.js](https://nodejs.org) 22.12+, [MSYS2](https://www.msys2.org) and [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads) with **Desktop development with C++** and a Windows SDK.

Build the bundled FFmpeg and x264 from an **MSYS2 UCRT64** shell.

```bash
pacman -S --needed git make tar gzip mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-nasm mingw-w64-ucrt-x86_64-pkgconf
bash scripts/build-media-tools.sh
```

Then package the app from PowerShell.

```powershell
rustup default stable-x86_64-pc-windows-msvc
.\scripts\package-windows.ps1
```

The ZIP lands in `release\`. The [media tools notice](../licenses/MEDIA-TOOLS.md) lists the exact FFmpeg, x264 and AMF sources that get bundled.

## Linux x86-64

Use stable [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.12+. Build the media tools and UI on the same distribution. For [AppImage compatibility](https://v2.tauri.app/distribute/appimage/#limitations), use an older glibc baseline such as Ubuntu 22.04. Install the build tools and [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#linux), then run the packaging script.

```bash
sudo apt install build-essential git nasm pkg-config binutils libva-dev libdrm-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev \
  file curl wget patchelf desktop-file-utils squashfs-tools
bash scripts/build-media-tools.sh
bash scripts/package-linux.sh --appimage
```

The AppImage and portable archive land in `release/`. Set `UPFLOW_TEST_ENCODER` and `UPFLOW_TEST_DECODER` on the packaging command to test the tools extracted from the finished AppImage. Omit `--appimage` for the archive alone. For development, run `npm ci` and `npm run tauri -- dev` after building the media tools. Debug builds can load them directly from `media-tools-linux/bin/`.

## NixOS

With [flakes enabled](https://wiki.nixos.org/wiki/Flakes), use `#source` to build your checkout. The default package uses the prebuilt Linux release.

```bash
nix run .#source
nix build .#source
nix flake check
```

`nix build .#source` creates `./result/bin/upflow`. The flake checks both packages and runs the media tests. To test against your own graphics driver, run the [GPU check](LINUX.md#testing-your-gpu-on-nixos) separately.

### Preparing a release

Build the Linux portable archive first. Set the release hash in `flake.nix` to the output of `nix hash file release/Upflow-<version>-linux-x64-portable.tar.gz`. Before publishing, run the following from the repository root, replacing the version with the one you're releasing.

```bash
nix-store --add-fixed sha256 release/Upflow-1.2.1-linux-x64-portable.tar.gz
nix flake check
nix run .
```

Upload that exact archive to the corresponding GitHub release. Repacking the archive changes its hash.

## GPU support

| Platform | H.264 encoding | Video decoding |
| --- | --- | --- |
| Windows | NVENC, AMD AMF, Media Foundation | Direct3D 11, NVDEC |
| Linux | NVENC, AMD AMF, VA-API | VA-API, NVDEC |

GPU encoding and decoding are on by default. You can turn either one off in **Settings**. Open **Export details** to see which encoder and decoder handled a clip. For driver requirements, see [Linux and NixOS setup](LINUX.md#gpu-support).

### Test the Linux GPU backends

Set the encoder and decoder you expect upflow to use. This example checks NVIDIA. For AMD or Intel, use `h264_vaapi` and `vaapi`. For AMD with AMF, use `h264_amf` and `vaapi`.

The test exports a clip four times, once for each combination of the two GPU switches. It fails if upflow falls back to the CPU when you asked for the GPU.

```bash
UPFLOW_TEST_FFMPEG="$PWD/media-tools-linux/bin/ffmpeg" \
UPFLOW_TEST_FFPROBE="$PWD/media-tools-linux/bin/ffprobe" \
UPFLOW_TEST_ENCODER=h264_nvenc UPFLOW_TEST_DECODER=cuda \
  cargo test --locked -p upflow-engine linux_acceleration_switches -- --ignored
```

## Test media conversion

Run `cargo test --locked -p upflow-engine` for the unit tests.

Run the end-to-end tests as a regular user so the read-only folder test can exercise file permissions. Point `UPFLOW_TEST_FFMPEG` and `UPFLOW_TEST_FFPROBE` at the binaries you want to test. If the bundled FFmpeg lacks the encoders needed to create test clips, set `UPFLOW_FIXTURE_FFMPEG` to a full FFmpeg build with libx265 and libvpx-vp9. upflow still uses the selected test binaries for conversion.

```bash
cargo test --locked -p upflow-engine --test transcode -- --ignored --skip linux_acceleration_switches
```

The tests cover audio packet preservation, resampling, surround downmixing, silent videos, custom bitrates, timing and cancellation.
