# FFmpeg and x264

Upflow uses FFprobe to inspect inputs and verify exports. FFmpeg encodes H.264 video, copies compatible 48 kHz stereo AAC-LC audio and converts other audio to that format. The portable Windows and Linux releases ship both as separate executables. They are built from FFmpeg 7.1.5 with x264 revision `b35605a`, NVIDIA Video Codec headers `n12.1.14.0`, and AMD AMF headers `v1.4.35`. FFmpeg loads the installed graphics driver at runtime for NVENC and AMF. The Linux build also enables VA-API. The AppImage bundles libva and uses the host's DRM library and graphics drivers.

These builds include GPL components, including libx264. The bundled executables are distributed under the GNU General Public License, version 2 or later. The included licenses explain the terms and the warranty disclaimer.

## Included files

The portable archives carry these files at the top level. Inside the Linux AppImage they are under `/usr/share/doc/upflow/`, with FFmpeg and FFprobe beside Upflow in `/usr/bin/`.

- `licenses/` contains the license texts from FFmpeg, x264, and AMD AMF.
- `licenses/source/` contains the corresponding source archives and the build script. The NVIDIA and AMD header archives include their license notices.
- `licenses/media-build.txt` records the exact source revisions, toolchain versions, and build configuration.

To rebuild the Windows tools, run `scripts/build-media-tools.sh` from the source tree in MSYS2 UCRT64. The portable builds include a copy in `licenses/source/`. The same script builds the Linux tools when run on x86-64 Linux with GCC, make, NASM, pkg-config, the libva and libdrm development files, Git, tar, gzip, binutils, and libc development files installed. The resulting Linux tools use the host's glibc, libva, libdrm, and graphics driver. If you choose a different FFmpeg build in settings, that build comes with its own license notices.

Upstream project information is available from [FFmpeg](https://ffmpeg.org/legal.html) and [VideoLAN](https://www.videolan.org/developers/x264.html).
