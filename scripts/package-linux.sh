#!/usr/bin/env bash
# Build the Linux portable archive and optionally package it as an AppImage.
set -euo pipefail
export LC_ALL=C

if [[ $(uname -s) != Linux || $(uname -m) != x86_64 ]]; then
  echo 'Run this script on x86-64 Linux.' >&2
  exit 1
fi

repository_root="$(cd "$(dirname "$0")/.." && pwd)"
appimage=false
if [[ ${1:-} == --appimage ]]; then
  appimage=true
  shift
fi
media_tools="${1:-$repository_root/media-tools-linux}"
output_directory="${2:-$repository_root/release}"
build_target=x86_64-unknown-linux-gnu

if [[ ! -d "$media_tools" ]]; then
  echo "Missing $media_tools. Run scripts/build-media-tools.sh first." >&2
  exit 1
fi
media_tools="$(cd "$media_tools" && pwd)"
mkdir -p "$output_directory"
output_directory="$(cd "$output_directory" && pwd)"

for required in \
  bin/ffmpeg \
  bin/ffprobe \
  licenses/COPYING.GPLv2 \
  licenses/x264-GPL-2.0.txt \
  licenses/AMD-AMF.txt \
  licenses/media-build.txt \
  source/build-media-tools.sh; do
  if [[ ! -f "$media_tools/$required" ]]; then
    echo "Missing $required. Run scripts/build-media-tools.sh first." >&2
    exit 1
  fi
done

for archive in ffmpeg x264 nv-codec-headers amf-headers; do
  matches=("$media_tools/source/$archive-"*.tar.gz)
  if [[ ${#matches[@]} -ne 1 || ! -f ${matches[0]} ]]; then
    echo "Expected one source archive for $archive. Rebuild the tools." >&2
    exit 1
  fi
done

for tool in "$media_tools/bin/ffmpeg" "$media_tools/bin/ffprobe"; do
  readelf -h "$tool" | grep -Eq 'Class:[[:space:]]+ELF64'
  readelf -h "$tool" | grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64'
done

check_media_tools() {
  local bin="$1" encoders accelerators encoder decoder
  encoders="$("$bin/ffmpeg" -hide_banner -encoders)"
  accelerators="$("$bin/ffmpeg" -hide_banner -hwaccels)"
  for encoder in libx264 h264_nvenc h264_amf h264_vaapi; do
    if ! grep -Eq "^[[:space:]]*V[^[:space:]]*[[:space:]]+${encoder}[[:space:]]" <<< "$encoders"; then
      echo "Missing FFmpeg encoder $encoder. Rebuild the tools." >&2
      exit 1
    fi
  done
  for decoder in cuda vaapi; do
    if ! grep -qx "$decoder" <<< "$accelerators"; then
      echo "Missing FFmpeg hardware acceleration method $decoder." >&2
      exit 1
    fi
  done
  "$bin/ffprobe" -version >/dev/null
}
check_media_tools "$media_tools/bin"

cd "$repository_root"
npm ci
cargo test --locked -p upflow-engine
UPFLOW_TEST_FFMPEG="$media_tools/bin/ffmpeg" UPFLOW_TEST_FFPROBE="$media_tools/bin/ffprobe" \
  cargo test --locked -p upflow-engine --lib -- --ignored --skip benchmark_acceleration
npm run tauri -- build --target "$build_target" --no-bundle --ci -- --locked

metadata="$(cargo metadata --locked --no-deps --format-version 1)"
target_directory="$(node -e 'const fs=require("fs"); console.log(JSON.parse(fs.readFileSync(0,"utf8")).target_directory)' <<< "$metadata")"
version="$(node -e 'const fs=require("fs"); const m=JSON.parse(fs.readFileSync(0,"utf8")); console.log(m.packages.find((p) => p.name === "upflow").version)' <<< "$metadata")"
executable="$target_directory/$build_target/release/upflow"

readelf -h "$executable" | grep -Eq 'Class:[[:space:]]+ELF64'
readelf -h "$executable" | grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64'

temporary_build="$(mktemp -d)"
trap 'rm -rf "$temporary_build"' EXIT
application_directory="$temporary_build/Upflow"
mkdir -p "$application_directory/licenses/source" "$application_directory/shell/icons"

install -m 755 "$executable" "$application_directory/upflow"
install -m 755 "$media_tools/bin/ffmpeg" "$media_tools/bin/ffprobe" "$application_directory/"
cp -R "$media_tools/licenses/." "$application_directory/licenses/"
cp -R "$media_tools/source/." "$application_directory/licenses/source/"
install -m 644 "$repository_root/licenses/MEDIA-TOOLS.md" "$application_directory/licenses/"
cp -R "$repository_root/docs" "$application_directory/"
install -m 644 "$repository_root/shell/icons/icon.png" "$application_directory/shell/icons/"
chmod 644 "$application_directory/licenses/source/"*.tar.gz
node scripts/dependency-notices.mjs \
  "$application_directory/licenses/dependency-notices.txt" \
  "$build_target"
install -m 644 "$repository_root/README.md" "$repository_root/LICENSE" \
  "$repository_root/shell/icons/icon.png" "$application_directory/"

archive_path="$output_directory/Upflow-$version-linux-x64-portable.tar.gz"
tar -C "$temporary_build" -czf "$archive_path" Upflow
printf '%s\n' "$archive_path"

if [[ $appimage == true ]]; then
  # Tauri installs the main executable in /usr/bin. Keep both media tools
  # alongside it so current_exe() works even when the image is mounted.
  config="$(node - "$application_directory" <<'NODE'
const dir = process.argv[2];
const files = {
  "/usr/bin/ffmpeg": dir + "/ffmpeg",
  "/usr/bin/ffprobe": dir + "/ffprobe",
  "/usr/share/doc/upflow/licenses": dir + "/licenses",
  "/usr/share/doc/upflow/docs": dir + "/docs",
  "/usr/share/doc/upflow/shell/icons/icon.png": dir + "/shell/icons/icon.png",
  "/usr/share/doc/upflow/LICENSE": dir + "/LICENSE",
  "/usr/share/doc/upflow/README.md": dir + "/README.md",
};
// Some WebKitGTK releases ship a separate GPU helper alongside the web
// and network processes included by Tauri.
const helper = "/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitGPUProcess";
if (require("node:fs").existsSync(helper)) files[helper] = helper;
console.log(JSON.stringify({ bundle: { active: true, linux: { appimage: { files } } } }));
NODE
)"
  APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri -- bundle --ci --target "$build_target" \
    --bundles appimage --config "$config"
  image="$target_directory/$build_target/release/bundle/appimage/upflow_${version}_amd64.AppImage"
  (
    cd "$temporary_build"
    "$image" --appimage-extract >/dev/null
    test -x squashfs-root/usr/bin/upflow
    test -f squashfs-root/usr/share/doc/upflow/licenses/media-build.txt
    for path in README.md docs shell/icons/icon.png; do
      diff -r "$application_directory/$path" "squashfs-root/usr/share/doc/upflow/$path"
    done
    export APPDIR="$PWD/squashfs-root"
    check_media_tools "$APPDIR/usr/bin"
    if [[ -n ${UPFLOW_TEST_ENCODER:-} || -n ${UPFLOW_TEST_DECODER:-} ]]; then
      cd "$repository_root"
      UPFLOW_TEST_FFMPEG="$APPDIR/usr/bin/ffmpeg" UPFLOW_TEST_FFPROBE="$APPDIR/usr/bin/ffprobe" \
        cargo test --locked -p upflow-engine --test transcode -- --ignored --exact linux_acceleration_switches
    fi
  )
  image_path="$output_directory/Upflow-$version-linux-x64.AppImage"
  install -m 755 "$image" "$image_path"
  printf '%s\n' "$image_path"
fi
