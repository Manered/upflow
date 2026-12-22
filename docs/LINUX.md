# upflow on Linux

Grab the x86-64 AppImage from the [latest release](https://github.com/Manered/upflow/releases/latest). Open a terminal in the folder where you saved it.

```bash
chmod +x Upflow-*-linux-x64.AppImage
./Upflow-*-linux-x64.AppImage
```

The AppImage includes WebKitGTK, FFmpeg and FFprobe. It uses your desktop's graphics drivers.

- If FUSE is unavailable, run `./Upflow-*-linux-x64.AppImage --appimage-extract-and-run`.
- If Ubuntu reports a missing `libGLESv2.so.2`, install `libgles2`.

## Portable archive

The `.tar.gz` uses your system's GTK 3, WebKitGTK 4.1, libva and libdrm. On Debian 13 you can install the runtime libraries with `sudo apt install libwebkit2gtk-4.1-0 libva-drm2 libdrm2`.

```bash
tar -xzf Upflow-*-linux-x64-portable.tar.gz
cd Upflow
./upflow
```

Keep `upflow`, `ffmpeg` and `ffprobe` in the same folder.

## GPU support

NVIDIA needs a driver with [NVENC and NVDEC](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.0/ffmpeg-with-nvidia-gpu/index.html). AMD and Intel systems can use [VA-API](https://ffmpeg.org/ffmpeg-all.html#VAAPI-encoders) with a compatible driver and access to a render device under `/dev/dri`. [AMF](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/wiki/Build-FFmpeg-with-AMF-Support) encoding needs AMD's AMF runtime and Vulkan driver.

Open **Export details** after a conversion to see which encoder and decoder ran. If you expected the GPU and see CPU instead, open the log for that clip. It lists each backend upflow tried and any errors the driver returned.

## NixOS

With [flakes enabled](https://wiki.nixos.org/wiki/Flakes), run the prebuilt app on x86-64 Linux.

```bash
nix run github:Manered/upflow
```

To keep upflow in your app launcher, install it once with `nix profile add github:Manered/upflow`. To pin a release, append its tag, for example `github:Manered/upflow/v1.2.1`.

Starting with v1.2.1, Nix downloads the Linux portable archive, checks its hash and sets up the desktop launcher. It may download runtime libraries on the first run. The flake supplies FFmpeg and FFprobe from nixpkgs, so leave the FFmpeg path at its default. You don't need `nix-ld`.

To compile upflow yourself, run `nix run github:Manered/upflow#source`.

Set `hardware.graphics.enable = true;` in your NixOS configuration and rebuild after any driver changes. upflow loads the [host graphics drivers](https://wiki.nixos.org/wiki/Graphics) from `/run/opengl-driver`.

| GPU | NixOS configuration |
| --- | --- |
| NVIDIA | Configure the [NVIDIA driver](https://wiki.nixos.org/wiki/NVIDIA) with NVENC and NVDEC support. |
| AMD | Use Mesa [VA-API](https://wiki.nixos.org/wiki/Accelerated_Video_Playback#AMD) with access to `/dev/dri/renderD*`. |
| Intel | For [recent Intel GPUs](https://wiki.nixos.org/wiki/Accelerated_Video_Playback#Intel), set `hardware.graphics.extraPackages = [ pkgs.intel-media-driver ];`. |
| AMD with optional AMF | Add the unfree `pkgs.amf` runtime to `hardware.graphics.extraPackages` and use a compatible Vulkan driver. Keep VA-API for decoding. |

### Testing your GPU on NixOS

This optional check compiles a Rust test program. Running the desktop app skips this step. Pick the command for your driver. From a local checkout, replace `github:Manered/upflow` with `.`.

```bash
# NVIDIA
nix run github:Manered/upflow#gpu-check -- h264_nvenc cuda

# AMD or Intel with VA-API
nix run github:Manered/upflow#gpu-check -- h264_vaapi vaapi

# AMD with AMF encoding and VA-API decoding
nix run github:Manered/upflow#gpu-check -- h264_amf vaapi
```

The check exports a short clip with each combination of GPU encoding and decoding. If the driver fails and upflow switches to the CPU, the check fails too. On systems with multiple GPUs, check the log to see which device upflow picked.
