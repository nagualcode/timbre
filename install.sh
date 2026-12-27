#!/bin/bash
# Timbre · macOS installer. Jardim Sonoro, 2026.
set -eu
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLUGINS="${HOME:?}/Library/Audio/Plug-Ins"
echo "Timbre: clearing its throat…"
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
put "Timbre.component" Components
put "Timbre.vst3" VST3
put "Timbre.clap" CLAP
killall -9 AudioComponentRegistrar 2>/dev/null || true
for other in "Components/Timbre.component" "VST3/Timbre.vst3" "CLAP/Timbre.clap"; do
  if [ -e "/Library/Audio/Plug-Ins/$other" ]; then
    echo "  !! There is another copy in /Library/Audio/Plug-Ins/$other. One of the two is an echo: remove that one."
  fi
done
echo "Done. Restart your DAW. It is listening."
