#!/bin/bash
# TonBau · macOS uninstaller. It has nothing more to say.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/TonBau.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/TonBau.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/TonBau.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "TonBau has gone quiet. It will not repeat what it has heard."
