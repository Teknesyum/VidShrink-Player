#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "kullanim: Cevrimdisi.sh <rid> <etiket> <varlik klasoru> <cikti klasoru>" >&2
  exit 2
fi
RID=$1
TAG=$2
varlik=$(realpath "$3")
mkdir -p "$4"
cikti=$(realpath "$4")
if [ -n "$(ls -A "$cikti")" ]; then
  echo "Cikti klasoru bos degil: $cikti" >&2
  exit 1
fi
MPV_COMMIT=69e63f425a

case "$RID" in
  win-x64)
    FFMPEG_URL=https://github.com/GyanD/codexffmpeg/releases/download/9.0/ffmpeg-9.0-full_build.zip
    FFMPEG_DIR=ffmpeg-9.0-full_build
    FFMPEG_SHA256=05f4251bce9293c2ab492cb17ca7724a0ffd0d06c881ba2ee83b82a89c2fc740
    FFPROBE_SHA256=51e0780cd881f83749b029ed716cbb841c2eac6289f418050f2f2961b158896b
    FFMPEG_SOURCE=https://ffmpeg.org/releases/ffmpeg-9.0.tar.xz
    FFMPEG_BUILD=https://github.com/GyanD/codexffmpeg/releases/tag/9.0
    LIBMPV_URL=https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/libmpv-2-x86_64-20260903.zip
    LIBMPV_ZIP_SHA256=1fc71846bd6e63d280e4f52d212f6f80695339e98632698930cf4ffe9f4bdbad
    LIBMPV_SHA256=673e6397920ab64a9c5b3a618f7f16d38854efe72b58665f1f84e4e873b763a4
    VULKAN_URL=https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/vulkan-1-x86_64-1.4.357.0.zip
    VULKAN_ZIP_SHA256=38a05198c4bb467bf81dc17731a5a9f7f79147e80fdae638a18da23f4d9a8ae9
    VULKAN_SHA256=cd862090370454630b31b174e3d4eb474fda38ea034998d1fe1767b0c99a8696
    ;;
  win-arm64)
    FFMPEG_URL=https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-08-31-13-27/ffmpeg-n9.0.1-11-ge47273f4d9-winarm64-gpl-9.0.zip
    FFMPEG_DIR=ffmpeg-n9.0.1-11-ge47273f4d9-winarm64-gpl-9.0
    FFMPEG_SHA256=a169b9d26b2380be66211022525c9ac16affc923ba05b561024e57c5ed4281f9
    FFPROBE_SHA256=6b0b738a2df0186811f240a7036cd1279c0a08991981adecceefe6a2c2b2236c
    FFMPEG_SOURCE=https://github.com/FFmpeg/FFmpeg/tree/e47273f4d9
    FFMPEG_BUILD=https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27
    LIBMPV_URL=https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/libmpv-2-aarch64-20260903.zip
    LIBMPV_ZIP_SHA256=a0dfcf27fa8468e4c52170779b27cec3a6bf2be57eac2e021ec6d39d36228156
    LIBMPV_SHA256=3bfc5a042cc6ebe45ace74992dbc135ee84e3e1b33afac070f8902a2d64a22e9
    VULKAN_URL=https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/vulkan-1-aarch64-1.4.357.0.zip
    VULKAN_ZIP_SHA256=2495aea7ef927005cb34609a74a379537f9a154beb9f308b2fefd13c5b72c38b
    VULKAN_SHA256=cc5dd0bec8a7afef013c61ddd511d31500a3b3a45c229150a9ae73ead708ab76
    ;;
  *)
    echo "Bilinmeyen rid: $RID" >&2
    exit 2
    ;;
esac

pinler="$(dirname "$(realpath "$0")")/../../rust/crates/vidshrink-core/src/setup/pins.rs"
for ozet in "$FFMPEG_SHA256" "$FFPROBE_SHA256" "$LIBMPV_SHA256" "$VULKAN_SHA256"; do
  if ! grep -q "$ozet" "$pinler"; then
    echo "Kurucu bu ozeti tanimiyor: $ozet" >&2
    exit 1
  fi
done

cd "$(mktemp -d)"

check() {
  echo "$2  $1" | sha256sum -c -
}
entry() {
  unzip -Z1 "$1" | grep -E "$2" | head -1 || true
}
b=bundle
mkdir -p "$b/tools/ffmpeg" "$b/tools/libmpv" "$b/licenses" dl

cp "$varlik/VidShrinkPlayer-Setup.exe" "$b/"
for f in "vidshrink-$RID.zip" "vidshrink-launcher-$RID.zip" "checksums-$RID.txt"; do
  cp "$varlik/$f" "$b/"
done
( cd "$b" && grep -E "  (vidshrink-$RID\.zip|vidshrink-launcher-$RID\.zip)$" "checksums-$RID.txt" | sha256sum -c - )
printf 'tag=%s\nrid=%s\n' "$TAG" "$RID" > "$b/vidshrink-offline.txt"

curl -fsSL --retry 3 -o dl/ffmpeg.zip "$FFMPEG_URL"
unzip -q -j dl/ffmpeg.zip "$FFMPEG_DIR/bin/ffmpeg.exe" "$FFMPEG_DIR/bin/ffprobe.exe" -d "$b/tools/ffmpeg"
check "$b/tools/ffmpeg/ffmpeg.exe" "$FFMPEG_SHA256"
check "$b/tools/ffmpeg/ffprobe.exe" "$FFPROBE_SHA256"
license=$(entry dl/ffmpeg.zip "^$FFMPEG_DIR/(LICENSE|COPYING)[^/]*$")
if [ -z "$license" ]; then
  echo "ffmpeg arsivinde lisans metni yok: $FFMPEG_URL" >&2
  exit 1
fi
unzip -p dl/ffmpeg.zip "$license" > "$b/licenses/ffmpeg-LICENSE.txt"
grep -q "GNU GENERAL PUBLIC LICENSE" "$b/licenses/ffmpeg-LICENSE.txt"
rm dl/ffmpeg.zip

curl -fsSL --retry 3 -o dl/libmpv.zip "$LIBMPV_URL"
check dl/libmpv.zip "$LIBMPV_ZIP_SHA256"
dll=$(entry dl/libmpv.zip '(^|/)libmpv-2\.dll$')
test -n "$dll"
unzip -p dl/libmpv.zip "$dll" > "$b/tools/libmpv/libmpv-2.dll"
check "$b/tools/libmpv/libmpv-2.dll" "$LIBMPV_SHA256"

curl -fsSL --retry 3 -o dl/vulkan.zip "$VULKAN_URL"
check dl/vulkan.zip "$VULKAN_ZIP_SHA256"
unzip -p dl/vulkan.zip "$(entry dl/vulkan.zip '(^|/)vulkan-1\.dll$')" > "$b/tools/libmpv/vulkan-1.dll"
check "$b/tools/libmpv/vulkan-1.dll" "$VULKAN_SHA256"
unzip -p dl/vulkan.zip "$(entry dl/vulkan.zip '(^|/)VulkanRT-License\.txt$')" > "$b/tools/libmpv/VulkanRT-License.txt"
cp "$b/tools/libmpv/VulkanRT-License.txt" "$b/licenses/vulkan-loader-LICENSE.txt"

mpv=$(gh api "repos/mpv-player/mpv/commits/$MPV_COMMIT" --jq .sha)
gh api -H "Accept: application/vnd.github.raw" "repos/mpv-player/mpv/contents/LICENSE.GPL?ref=$mpv" > "$b/licenses/libmpv-LICENSE.GPL.txt"
gh api -H "Accept: application/vnd.github.raw" "repos/mpv-player/mpv/contents/Copyright?ref=$mpv" > "$b/licenses/libmpv-Copyright.txt"
grep -q "GNU GENERAL PUBLIC LICENSE" "$b/licenses/libmpv-LICENSE.GPL.txt"

{
  echo "VidShrink Player $TAG offline installer ($RID)"
  echo
  echo "VidShrink Player is AGPL-3.0-or-later. This archive also carries two separate programs,"
  echo "unmodified, under their own licences. They are not linked into VidShrink Player."
  echo
  echo "FFmpeg (tools/ffmpeg/ffmpeg.exe, tools/ffmpeg/ffprobe.exe): GPL-3.0-or-later build."
  echo "  Licence text: licenses/ffmpeg-LICENSE.txt"
  echo "  Binary as published by the builder: $FFMPEG_URL"
  echo "  Build: $FFMPEG_BUILD"
  echo "  Source: $FFMPEG_SOURCE"
  echo
  echo "libmpv (tools/libmpv/libmpv-2.dll): mpv $MPV_COMMIT ($mpv), GPL-2.0-or-later build."
  echo "  Licence text: licenses/libmpv-LICENSE.GPL.txt, copyright notes: licenses/libmpv-Copyright.txt"
  echo "  Binary: $LIBMPV_URL"
  echo "  Build: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20260903"
  echo "  Source: https://github.com/mpv-player/mpv/tree/$mpv"
  echo
  echo "Khronos Vulkan Loader (tools/libmpv/vulkan-1.dll): Apache-2.0."
  echo "  Licence text: licenses/vulkan-loader-LICENSE.txt"
  echo "  Binary: $VULKAN_URL"
  echo
  echo "Every file above is checked against a sha256 pinned in VidShrinkPlayer-Setup.exe"
  echo "before it is installed; a file that does not match is downloaded instead."
} > "$b/licenses/THIRD-PARTY-NOTICES.txt"

( cd "$b" && zip -qr -X "$cikti/VidShrinkPlayer-Offline-$RID.zip" . )
for f in ffmpeg-LICENSE.txt libmpv-LICENSE.GPL.txt libmpv-Copyright.txt vulkan-loader-LICENSE.txt THIRD-PARTY-NOTICES.txt; do
  cp "$b/licenses/$f" "$cikti/offline-$RID-$f"
done
( cd "$cikti" && sha256sum -- * ) > "checksums-offline-$RID.txt"
mv "checksums-offline-$RID.txt" "$cikti/"
cat "$cikti/checksums-offline-$RID.txt"
unzip -l "$cikti/VidShrinkPlayer-Offline-$RID.zip"
