#!/usr/bin/env bash
set -euo pipefail

[ $# -eq 4 ] || { echo "Kullanim: $0 <surum> <rid> <varlik klasoru> <sonuc klasoru>" >&2; exit 2; }
surum=$1 rid=$2 varlik=$(cd "$3" && pwd)
mkdir -p "$4"; sonuc=$(cd "$4" && pwd)
depo=$(cd "$(dirname "$0")/../.." && pwd)
gecici=$(mktemp -d)
gercek=$(command -v curl)

mkdir -p "$gecici/bin"
cat > "$gecici/bin/curl" <<K
#!/bin/sh
adres= hedef= onceki=
for a in "\$@"; do
    [ "\$onceki" = -o ] && hedef=\$a
    case "\$a" in https://*) adres=\$a ;; esac
    onceki=\$a
done
case "\$adres" in
    https://api.github.com/*/releases/latest) cp "$gecici/release.json" "\$hedef" ;;
    */releases/download/v$surum/*) cp "$varlik/\${adres##*/}" "\$hedef" ;;
    *) exec "$gercek" "\$@" ;;
esac
K
chmod +x "$gecici/bin/curl"
{
    printf '{\n  "tag_name": "v%s",\n' "$surum"
    for ad in "vidshrink-$rid.zip" "checksums-$rid.txt"; do printf '  {"name": "%s"}\n' "$ad"; done
    printf '}\n'
} > "$gecici/release.json"

PATH="$gecici/bin:$PATH" sh "$depo/install-vidshrink.sh" | tee "$sonuc/kurulum.txt"
bag="$HOME/.local/bin/vidshrink"
kurulu=$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$bag")
[ -x "$kurulu" ] || { echo "Kurulan uygulama yok: $kurulu" >&2; exit 1; }
komut="$(dirname "$kurulu")/vidshrink"
[ -x "$komut" ] || { echo "Komut satiri araci yok: $komut" >&2; exit 1; }

video="$gecici/deneme.mp4"
ffmpeg -loglevel error -f lavfi -i testsrc2=s=1280x720:r=30:d=40 -f lavfi -i sine=d=40 -pix_fmt yuv420p "$video"
"$komut" kucult "$video" --target 1 --fast --output "$gecici/kucuk.mp4" > "$sonuc/komut.txt" 2>&1 || { cat "$sonuc/komut.txt"; exit 1; }
[ -s "$gecici/kucuk.mp4" ] || { cat "$sonuc/komut.txt"; exit 1; }

"$kurulu" "$video" > "$sonuc/uygulama.txt" 2>&1 &
surec=$!
sleep 20
if ! kill -0 "$surec" 2>/dev/null; then
    echo "Uygulama 20 saniyeden once kapandi:" >&2
    cat "$sonuc/uygulama.txt" >&2
    exit 1
fi
case "$rid" in
    osx-*) screencapture -x "$sonuc/ekran.png" ;;
    *) import -window root "$sonuc/ekran.png" ;;
esac
kill "$surec"
wait "$surec" 2>/dev/null || true
cat "$sonuc/uygulama.txt"

sh "$depo/install-vidshrink.sh" --uninstall
if [ -e "$bag" ] || [ -e "$kurulu" ]; then echo "Kaldirma dosya birakti" >&2; exit 1; fi
