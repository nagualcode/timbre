#!/bin/bash
# Timbre · macOS uninstaller. It has nothing more to say.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/Timbre.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/Timbre.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/Timbre.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Timbre has gone quiet. It will not repeat what it has heard."
