#!/usr/bin/env bash
# assert-keyframes.sh FILE INTERVAL_S — fail unless the video stream's
# keyframe gaps never exceed INTERVAL_S (+0.5s slack for the final
# fragment tail). Prints the max gap either way (ADVANCED-PLAN A0.3).
set -euo pipefail
FILE="${1:?usage: assert-keyframes.sh FILE INTERVAL_S}"
INTERVAL="${2:?usage: assert-keyframes.sh FILE INTERVAL_S}"
MAXGAP="$(ffprobe -v error -select_streams v:0 -show_entries packet=pts_time,flags -of csv=p=0 "$FILE" \
  | awk -F, '$2 ~ /K/ {print $1}' \
  | python3 -c "
import sys
times = [float(x) for x in sys.stdin.read().split() if x.strip()]
if len(times) < 2:
    print('inf')
else:
    print(max(b - a for a, b in zip(times, times[1:])))
")"
OK="$(python3 -c "
gap, iv = float('$MAXGAP') if '$MAXGAP' != 'inf' else 1e18, float('$INTERVAL')
print('1' if gap <= iv + 0.5 else '0')")"
if [ "$OK" = "1" ]; then
  echo "PASS keyframes $FILE max-gap ${MAXGAP}s <= ${INTERVAL}s (+0.5 slack)"
else
  echo "FAIL keyframes $FILE: max gap ${MAXGAP}s exceeds ${INTERVAL}s (+0.5 slack)" >&2
  exit 1
fi
