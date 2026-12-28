#!/bin/bash
# TonBau · macOS installer. Jardim Sonoro, 2026.
set -eu
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLUGINS="${HOME:?}/Library/Audio/Plug-Ins"
echo "TonBau: clearing its throat…"
put() {
  local name="${1:?}" dest="$PLUGINS/${2:?}"
  if [ -e "$DIR/$name" ]; then
    mkdir -p "$dest"
    rm -rf "${dest:?}/${name:?}"
    cp -R "$DIR/$name" "$dest/"
    xattr -cr "$dest/$name" 2>/dev/null || true
    echo "  -> $dest/$name"
  fi
}
put "TonBau.component" Components
put "TonBau.vst3" VST3
put "TonBau.clap" CLAP
# It used to be called Timbre. Two of us would be one too many.
for old in "Components/Timbre.component" "VST3/Timbre.vst3" "CLAP/Timbre.clap"; do
  if grep -qs "com.jardimsonoro" "$PLUGINS/$old/Contents/Info.plist"; then
    rm -rf "${PLUGINS:?}/$old"
    echo "  <- $old (its old name)"
  fi
done
killall -9 AudioComponentRegistrar 2>/dev/null || true
for other in "Components/TonBau.component" "VST3/TonBau.vst3" "CLAP/TonBau.clap"; do
  if [ -e "/Library/Audio/Plug-Ins/$other" ]; then
    echo "  !! There is another copy in /Library/Audio/Plug-Ins/$other. One of the two is an echo: remove that one."
  fi
done
echo "Done. Restart your DAW. It is listening."
