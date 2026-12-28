#!/bin/bash
# Learns the factory sounds from VSCO 2 Community Edition, which its authors
# (Versilian Studios) have given to the public domain (CC0):
#   git clone https://github.com/sgossner/VSCO-2-CE
#   tools/factory.sh path/to/VSCO-2-CE
# Writes factory/*.tonbau and src/factory_files.rs. No recording ends up in
# here: a sound is some five thousand numbers.
set -eu
V="$(cd "${1:?where is VSCO-2-CE?}" && pwd)"
cd "$(dirname "$0")/.."
cargo build --release --no-default-features --bin tonbau-render
R=target/release/tonbau-render
rm -f factory/*.tonbau
n=0
learn() {
  local name="$1"; shift
  n=$((n + 1))
  local out; out="factory/$name.tonbau"
  $R learn "$out" first=4 "$@"
  LIST="${LIST:-}$(printf '\n    include_bytes!("../factory/%s.tonbau"),' "$name")"
}
S="$V/Strings"; W="$V/Woodwinds"; B="$V/Brass"; P="$V/Percussion"
learn "Violin" "$S/Solo Violin/Arco Vib/"*.wav
learn "Cellos" "$S/Cello Section/susvib/"*.wav
learn "Contrabass" "$S/Solo Contrabass/SusVib/"*.wav
learn "Flute" "$W/Flute/susvib/"*.wav "$W/Flute/expvib/"*.wav
learn "Oboe" "$W/Oboe/Vib/"*.wav
learn "Clarinet" "$W/Clarinet/susLong/"*.wav
learn "Bassoon" "$W/Bassoon/vib/"*.wav
learn "Trumpet" "$B/Trumpet/sus/"*.wav "$B/Trumpet/susvib/"*.wav
learn "Harmon Mute" "$B/Trumpet/harmonM-sus/"*.wav
learn "Trombone" "$B/Tenor Trombone/sus/"*.wav
learn "Horn" "$B/F Horn/sus/"*.wav
learn "Pipe Organ" "$V/Keys/Organ/Loud/"*.wav
learn "Upright Piano" "$V/Keys/Upright Nr1/"*.wav
learn "Harp" "$S/Harp/"*.wav
learn "Marimba" "$P/Marimba/"*.wav
learn "Snare Roll" "$P/Snare2-rollSN"*.wav
learn "Tambourine" "$P/Tamb1-Roll"*.wav
printf '// Written by tools/factory.sh; do not edit.\nstatic FILES: &[&[u8]] = &[%s\n];\n' "$LIST" > src/factory_files.rs
ls -l factory | awk '{s += $5} END {print n " sounds, " s " bytes"}' n="$n"
