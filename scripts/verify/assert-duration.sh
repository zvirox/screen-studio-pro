#!/usr/bin/env bash
# assert-duration.sh FILE SECONDS TOL — fail unless ffprobe format
# duration is within TOL seconds of SECONDS (ADVANCED-PLAN A0.3).
set -euo pipefail
FILE="${1:?usage: assert-duration.sh FILE SECONDS TOL}"
WANT="${2:?usage: assert-duration.sh FILE SECONDS TOL}"
TOL="${3:?usage: assert-duration.sh FILE SECONDS TOL}"
DUR="$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$FILE")"
OK="$(python3 -c "
import sys
d, w, t = float('$DUR'), float('$WANT'), float('$TOL')
print('1' if abs(d - w) <= t else '0')")"
if [ "$OK" = "1" ]; then
  echo "PASS duration $FILE ${DUR}s within ±${TOL}s of ${WANT}s"
else
  echo "FAIL duration $FILE: got ${DUR}s, expected ${WANT}s ±${TOL}s" >&2
  exit 1
fi
