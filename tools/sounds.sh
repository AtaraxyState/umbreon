#!/bin/sh
# Makes sounds/ from the freedesktop sound theme, at the loudness Noctalia plays them: half, to the power 2.2.
cd "$(dirname "$0")/.." && mkdir -p sounds
while read -r name from; do
  ffmpeg -v error -y -i "/usr/share/sounds/freedesktop/stereo/$from.oga" -af volume=0.2176 -ar 48000 -ac 2 -c:a pcm_s16le -bitexact -map_metadata -1 "sounds/$name.wav" </dev/null
done <<L
volume audio-volume-change
message message
plug device-added
unplug device-removed
capture camera-shutter
L
