#!/usr/bin/env bash
# Regenerate the Microsoft Store package's logos in packaging/msix/Assets from assets/app-icon:
# the app icon, and the document icon for the file types WordKu opens. The outputs are committed.
#
# Needs: rsvg-convert (librsvg).
#
#   packaging/msix/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ICONS="$ROOT/assets/app-icon"
OUT="$ROOT/packaging/msix/Assets"
mkdir -p "$OUT"

# The icon $1, $2 px wide, in the middle of a transparent square of $3 px, to $4.
render() {
  local margin=$((($3 - $2) / 2))
  rsvg-convert -w "$2" -h "$2" --page-width "$3" --page-height "$3" --left "$margin" --top "$margin" "$1" -o "$OUT/$4"
}

APP="$ICONS/wordcraft.svg"
render "$APP" 50 50 StoreLogo.png
render "$APP" 100 100 StoreLogo.scale-200.png
render "$APP" 100 150 Square150x150Logo.png
render "$APP" 200 300 Square150x150Logo.scale-200.png
render "$APP" 44 44 Square44x44Logo.png
render "$APP" 88 88 Square44x44Logo.scale-200.png
render "$ICONS/wordku-document.svg" 44 44 DocumentLogo.png
# The taskbar, Start's list and Explorer pick by size; "unplated" is without a coloured tile behind.
for s in 16 24 32 48 256; do
  render "$APP" "$s" "$s" "Square44x44Logo.targetsize-$s.png"
  render "$APP" "$s" "$s" "Square44x44Logo.targetsize-${s}_altform-unplated.png"
  render "$APP" "$s" "$s" "Square44x44Logo.targetsize-${s}_altform-lightunplated.png"
  if [ "$s" -le 32 ]; then doc="$ICONS/wordku-document-small.svg"; else doc="$ICONS/wordku-document.svg"; fi
  render "$doc" "$s" "$s" "DocumentLogo.targetsize-$s.png"
done
