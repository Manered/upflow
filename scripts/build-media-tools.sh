#!/usr/bin/env bash
# Build the pinned FFmpeg and FFprobe payload for Windows or x86-64 Linux.
set -euo pipefail
export LC_ALL=C

if [[ ${MSYSTEM:-} == UCRT64 ]]; then
  platform=windows
  executable_suffix=.exe
elif [[ $(uname -s) == Linux && $(uname -m) == x86_64 ]]; then
  platform=linux
  executable_suffix=
else
  echo 'Run this from MSYS2 UCRT64 or on x86-64 Linux.' >&2
  exit 1
fi

repository_root="$(cd "$(dirname "$0")/.." && pwd)"
if [[ $platform == windows ]]; then
  default_output_directory="$repository_root/media-tools"
else
  default_output_directory="$repository_root/media-tools-linux"
fi
output_directory="${UPFLOW_MEDIA_TOOLS_DIR:-$default_output_directory}"
source_directory="${UPFLOW_SOURCE_DIR:-}"
work_directory="$(mktemp -d)"
trap 'rm -rf "$work_directory"' EXIT

stage_directory="$work_directory/stage"
install_prefix="$work_directory/prefix"
jobs="${UPFLOW_BUILD_JOBS:-4}"
ffmpeg_tag=n7.1.5
ffmpeg_tag_object=eefb3654c445a9004712036be4ffb01a68b2c3e1
x264_commit=b35605ace3ddf7c1a5d67a2eb553f034aef41d55
nv_headers_tag=n12.1.14.0
nv_headers_commit=1889e62e2d35ff7aa9baca2bceb14f053785e6f1
amf_tag=v1.4.35
amf_commit=ba07d1b3c7c7ee0d846125cffc1d6d78a020c45a
ffmpeg_archive_hash=0f9e9d71d7cf899cc7c373a99971ff38b8c786dcdda7ef11e53195b683550440
x264_archive_hash=3670ea76a93ef2dfb7d647e42f259ce5be0d9bca73202c998161fb2f35fc1d7f
nv_headers_archive_hash=5a8293df10b26b21d488285de1c1315bcd1d30a83b3538759daeaf2be04849dd
amf_archive_hash=20e40e85c892e888e06299f1c6b4b68d9cdedeee77622df671f6868df623e9bb

required_tools=(git gcc make nasm pkg-config tar gzip sha256sum)
if [[ $platform == windows ]]; then
  required_tools+=(objdump)
else
  required_tools+=(readelf ldd)
fi
for tool in "${required_tools[@]}"; do
  command -v "$tool" >/dev/null
done
if [[ $platform == linux ]]; then
  pkg-config --exists libva libva-drm libdrm
fi

mkdir -p \
  "$stage_directory/bin" \
  "$stage_directory/licenses" \
  "$stage_directory/source" \
  "$work_directory/ffmpeg" \
  "$work_directory/x264" \
  "$work_directory/nv-codec-headers" \
  "$work_directory/amf"

use_cached_archive() {
  local name="$1"
  local expected_hash="$2"
  local destination="$stage_directory/source/$name"
  if [[ -z "$source_directory" || ! -f "$source_directory/$name" ]]; then
    return 1
  fi
  cp "$source_directory/$name" "$destination"
  printf '%s  %s\n' "$expected_hash" "$destination" | sha256sum --check --status
}

if ! use_cached_archive "ffmpeg-$ffmpeg_tag.tar.gz" "$ffmpeg_archive_hash"; then
  git init -q "$work_directory/ffmpeg-git"
  git -C "$work_directory/ffmpeg-git" fetch --depth=1 \
    https://github.com/FFmpeg/FFmpeg.git "refs/tags/$ffmpeg_tag"
  [[ "$(git -C "$work_directory/ffmpeg-git" rev-parse FETCH_HEAD)" == "$ffmpeg_tag_object" ]]
  git -C "$work_directory/ffmpeg-git" archive --format=tar "FETCH_HEAD^{commit}" \
    | gzip -n > "$stage_directory/source/ffmpeg-$ffmpeg_tag.tar.gz"
fi
tar -xzf "$stage_directory/source/ffmpeg-$ffmpeg_tag.tar.gz" -C "$work_directory/ffmpeg"

if ! use_cached_archive "x264-$x264_commit.tar.gz" "$x264_archive_hash"; then
  git init -q "$work_directory/x264-git"
  x264_url=https://code.videolan.org/videolan/x264.git
  if ! git -C "$work_directory/x264-git" fetch --depth=1 "$x264_url" "$x264_commit"; then
    git -C "$work_directory/x264-git" fetch --no-tags "$x264_url" refs/heads/stable
  fi
  git -C "$work_directory/x264-git" archive --format=tar "$x264_commit" \
    | gzip -n > "$stage_directory/source/x264-$x264_commit.tar.gz"
fi
tar -xzf "$stage_directory/source/x264-$x264_commit.tar.gz" -C "$work_directory/x264"

if ! use_cached_archive "nv-codec-headers-$nv_headers_tag.tar.gz" "$nv_headers_archive_hash"; then
  git init -q "$work_directory/nv-codec-headers-git"
  git -C "$work_directory/nv-codec-headers-git" fetch --depth=1 \
    https://github.com/FFmpeg/nv-codec-headers.git "refs/tags/$nv_headers_tag"
  [[ "$(git -C "$work_directory/nv-codec-headers-git" rev-parse 'FETCH_HEAD^{commit}')" == "$nv_headers_commit" ]]
  git -C "$work_directory/nv-codec-headers-git" archive --format=tar "$nv_headers_commit" \
    | gzip -n > "$stage_directory/source/nv-codec-headers-$nv_headers_tag.tar.gz"
fi
tar -xzf "$stage_directory/source/nv-codec-headers-$nv_headers_tag.tar.gz" -C "$work_directory/nv-codec-headers"
make -C "$work_directory/nv-codec-headers" PREFIX="$install_prefix" install

if ! use_cached_archive "amf-headers-$amf_tag.tar.gz" "$amf_archive_hash"; then
  git init -q "$work_directory/amf-git"
  git -C "$work_directory/amf-git" fetch --depth=1 \
    https://github.com/GPUOpen-LibrariesAndSDKs/AMF.git "refs/tags/$amf_tag"
  [[ "$(git -C "$work_directory/amf-git" rev-parse 'FETCH_HEAD^{commit}')" == "$amf_commit" ]]
  git -C "$work_directory/amf-git" archive --format=tar "$amf_commit" LICENSE.txt amf/public/include \
    | gzip -n > "$stage_directory/source/amf-headers-$amf_tag.tar.gz"
fi
tar -xzf "$stage_directory/source/amf-headers-$amf_tag.tar.gz" -C "$work_directory/amf"
cp -R "$work_directory/amf/amf/public/include" "$install_prefix/include/AMF"

x264_options=(--prefix="$install_prefix" --enable-static --disable-cli)
if [[ $platform == windows ]]; then
  x264_options+=(--host=x86_64-w64-mingw32)
else
  x264_options+=(--enable-pic)
fi
(
  cd "$work_directory/x264"
  ./configure "${x264_options[@]}"
  make -j"$jobs"
  make install
)

ffmpeg_options=(
  --prefix="$install_prefix"
  --arch=x86_64
  --enable-gpl
  --enable-libx264
  --disable-autodetect
  --enable-ffnvcodec
  --enable-nvdec
  --enable-nvenc
  --enable-amf
  --disable-network
  --disable-shared
  --enable-static
  --disable-doc
  --disable-debug
  --disable-ffplay
  --pkg-config-flags=--static
  --extra-cflags="-I$install_prefix/include"
)
if [[ $platform == windows ]]; then
  ffmpeg_options+=(
    --target-os=mingw32
    --enable-d3d11va
    --enable-mediafoundation
    --extra-ldflags=-static
  )
else
  ffmpeg_options+=(
    --enable-vaapi
    --enable-libdrm
    --extra-ldflags="-L$install_prefix/lib"
  )
fi
(
  cd "$work_directory/ffmpeg"
  export PKG_CONFIG_PATH="$install_prefix/lib/pkgconfig"
  ./configure "${ffmpeg_options[@]}"
  make -j"$jobs" "ffmpeg$executable_suffix" "ffprobe$executable_suffix"
  install -m 755 "ffmpeg$executable_suffix" "ffprobe$executable_suffix" "$stage_directory/bin/"
)

if [[ $platform == windows ]]; then
  for tool in "$stage_directory/bin/"*.exe; do
    objdump -f "$tool" | awk '/file format pei-x86-64/{found=1} END {exit !found}'
    if objdump -p "$tool" | awk '/DLL Name:/{print tolower($NF)}' | grep -Eq '^lib(winpthread|gcc|stdc\+\+)'; then
      echo "Unexpected MinGW runtime dependency in $(basename "$tool")." >&2
      exit 1
    fi
  done
else
  for tool in "$stage_directory/bin/ffmpeg" "$stage_directory/bin/ffprobe"; do
    readelf -h "$tool" | grep -Eq 'Class:[[:space:]]+ELF64'
    readelf -h "$tool" | grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64'
    if ldd "$tool" | grep -q 'not found'; then
      echo "Missing runtime library in $(basename "$tool")." >&2
      ldd "$tool" >&2
      exit 1
    fi
  done
fi

cp "$work_directory/ffmpeg"/COPYING.* "$stage_directory/licenses/"
cp "$work_directory/x264/COPYING" "$stage_directory/licenses/x264-GPL-2.0.txt"
cp "$work_directory/amf/LICENSE.txt" "$stage_directory/licenses/AMD-AMF.txt"
cp "$repository_root/scripts/build-media-tools.sh" "$stage_directory/source/"
{
  printf 'Platform: %s\nFFmpeg tag: %s (%s)\nx264 commit: %s\nnv-codec-headers tag: %s (%s)\nAMF headers tag: %s (%s)\n\n' \
    "$platform" "$ffmpeg_tag" "$ffmpeg_tag_object" "$x264_commit" "$nv_headers_tag" "$nv_headers_commit" \
    "$amf_tag" "$amf_commit"
  gcc --version
  nasm -v
  if [[ $platform == linux ]]; then
    pkg-config --modversion libva libdrm
  fi
  "$stage_directory/bin/ffmpeg$executable_suffix" -version
  "$stage_directory/bin/ffprobe$executable_suffix" -version
  if [[ $platform == linux ]]; then
    printf '\nDynamic dependencies:\n'
    ldd "$stage_directory/bin/ffmpeg"
  fi
} > "$stage_directory/licenses/media-build.txt"

ffmpeg="$stage_directory/bin/ffmpeg$executable_suffix"
ffprobe="$stage_directory/bin/ffprobe$executable_suffix"
encoders="$("$ffmpeg" -hide_banner -encoders)"
if [[ $platform == windows ]]; then
  awk '$2 == "h264_nvenc" { nv = 1 } $2 == "h264_amf" { amf = 1 } $2 == "h264_mf" { mf = 1 } END { exit !(nv && amf && mf) }' <<< "$encoders"
  "$ffmpeg" -hide_banner -hwaccels | awk '/^d3d11va[[:space:]]*$/ { found = 1 } END { exit !found }'
else
  awk '$2 == "h264_nvenc" { nv = 1 } $2 == "h264_amf" { amf = 1 } $2 == "h264_vaapi" { va = 1 } END { exit !(nv && amf && va) }' <<< "$encoders"
  "$ffmpeg" -hide_banner -hwaccels \
    | awk '/^cuda[[:space:]]*$/ { cuda = 1 } /^vaapi[[:space:]]*$/ { va = 1 } END { exit !(cuda && va) }'
fi
"$ffmpeg" -hide_banner -h decoder=hevc \
  | awk '/Supported hardware devices:.*[[:space:]]cuda([[:space:]]|$)/ { found = 1 } END { exit !found }'

"$ffmpeg" -v error -f lavfi -i 'testsrc2=s=64x64:r=25:d=1' \
  -c:v libx264 -f mp4 "$work_directory/check.mp4"
[[ "$("$ffprobe" -v error -select_streams v:0 -show_entries stream=codec_name -of csv=p=0 "$work_directory/check.mp4" | tr -d '\r')" == h264 ]]

mkdir -p "$output_directory"
cp -R "$stage_directory/bin" "$stage_directory/licenses" "$stage_directory/source" "$output_directory/"
printf '%s media tools created at %s\n' "$platform" "$output_directory"
