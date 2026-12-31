#!/usr/bin/env bash
set -euo pipefail

[ $# -eq 5 ] || { echo "Kullanim: $0 <surum> <rid> <derleme klasoru> <cikti klasoru> <commit>" >&2; exit 2; }
surum=$1 rid=$2 derleme=$3 cikti=$4 commit=$5
case "$rid" in linux-x64|linux-arm64|osx-x64|osx-arm64) ;; *) echo "Bilinmeyen hedef: $rid" >&2; exit 2 ;; esac
depo=$(cd "$(dirname "$0")/../.." && pwd)

if [ -d "$cikti" ] && [ -n "$(ls -A "$cikti")" ]; then echo "Cikti klasoru bos degil: $cikti" >&2; exit 1; fi
mkdir -p "$cikti/assets" "$cikti/app"
cikti=$(cd "$cikti" && pwd)

install -m 755 "$derleme/vidshrink-player" "$cikti/app/VidShrinkPlayer"
install -m 755 "$derleme/vidshrink" "$cikti/app/vidshrink"
install -m 644 "$depo/paylasim-hedefleri.json" "$depo/src/VidShrink.App/Assets/VidShrink.png" "$cikti/app/"
case "$rid" in osx-*) install -m 755 "$depo/macos-app-bundle.sh" "$cikti/app/" ;; esac

python3 - "$cikti/app" "$surum" "$rid" "$commit" <<'P'
import datetime, hashlib, json, pathlib, sys
app, surum, rid, commit = pathlib.Path(sys.argv[1]), *sys.argv[2:]
def dosyalar():
    return sorted(p.relative_to(app).as_posix() for p in app.rglob("*") if p.is_file())
def yaz(ad, veri):
    (app / ad).write_bytes((json.dumps(veri, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))
yaz("package-files.json", sorted(dosyalar() + ["package-files.json"]))
yaz("manifest.json", {
    "version": surum, "commit": commit,
    "built": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "rid": rid,
    "files": [{"path": y, "sha256": hashlib.sha256((app / y).read_bytes()).hexdigest(), "size": (app / y).stat().st_size} for y in dosyalar()],
})
P

cp "$cikti/app/manifest.json" "$cikti/assets/manifest-$rid.json"
( cd "$cikti/app" && zip -qr "$cikti/assets/vidshrink-$rid.zip" . )
ozet() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
cd "$cikti/assets"
ozet "vidshrink-$rid.zip" "manifest-$rid.json" > "checksums-$rid.txt"
cat "checksums-$rid.txt"
ls -l
