#!/bin/bash
# Render the app and status icons from the approved SVG on macOS.
# Requires rsvg-convert, ImageMagick, and iconutil.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MARK="$ROOT/assets/design/limita-mark.svg"
SHARED="$ROOT/assets/shared"
MAC="$ROOT/macos/Limita/Resources/Assets.xcassets/AppIcon.appiconset"
WINDOWS="$ROOT/windows/app/src-tauri/icons"
WORK="$(mktemp -d)"
trap 'find "$WORK" -depth -delete' EXIT

for size in 18 36 54; do
    name="status-$size.png"
    if [ "$size" = 54 ]; then name="status.png"; fi
    rsvg-convert -w "$size" -h "$size" "$MARK" -o "$SHARED/$name"
done

# Embed the same paths in a smaller viewport inside the app icon background.
python3 - "$MARK" > "$WORK/app.svg" <<'PY'
from sys import argv
from xml.etree import ElementTree as ET

ns = 'http://www.w3.org/2000/svg'
mark = ET.parse(argv[1]).getroot()
app = ET.Element('svg', xmlns=ns, viewBox='0 0 1024 1024')
ET.SubElement(app, 'rect', x='32', y='32', width='960', height='960', rx='176', fill='#171A1E')
paths = ET.SubElement(app, 'g', fill='#FFFFFF', transform='translate(192 192) scale(10)')
for path in mark.findall(f'{{{ns}}}path'):
    ET.SubElement(paths, 'path', d=path.attrib['d'])
print(ET.tostring(app, encoding='unicode'))
PY

render() {
    rsvg-convert -w "$1" -h "$1" "$WORK/app.svg" -o "$2"
}

mkdir "$WORK/Limita.iconset"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        name="icon_${size}x${size}"
        if [ "$scale" = 2 ]; then name="${name}@2x"; fi
        render "$((size * scale))" "$MAC/$name.png"
        cp "$MAC/$name.png" "$WORK/Limita.iconset/$name.png"
    done
done

iconutil -c icns "$WORK/Limita.iconset" -o "$WINDOWS/icon.icns"
ico_frames=()
for size in 16 24 32 48 64 128 256; do
    frame="$WORK/ico-$size.png"
    render "$size" "$frame"
    ico_frames+=("$frame")
done
magick "${ico_frames[@]}" "$WINDOWS/icon.ico"

"$ROOT/scripts/sync-assets.sh"
