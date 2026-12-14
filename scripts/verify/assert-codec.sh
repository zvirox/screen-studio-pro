#!/usr/bin/env bash
# assert-codec.sh FILE v:h264|a:aac|v:hevc|v:av1|... — fail unless the
# named stream carries the expected codec (ADVANCED-PLAN A0.3).
set -euo pipefail
FILE="${1:?usage: assert-codec.sh FILE STREAM:CODEC (e.g. v:hevc)}"
SPEC="${2:?usage: assert-codec.sh FILE STREAM:CODEC (e.g. v:hevc)}"
STREAM="${SPEC%%:*}"
WANT="${SPEC#*:}"
case "$STREAM" in
  v) SEL="v:0" ;;
  a) SEL="a:0" ;;
  *) echo "FAIL: stream kind must be v or a, got '$STREAM'" >&2; exit 2 ;;
esac
GOT="$(ffprobe -v error -select_streams "$SEL" -show_entries stream=codec_name -of csv=p=0 "$FILE" | head -n 1)"
if [ "$GOT" = "$WANT" ]; then
  echo "PASS codec $FILE $SPEC"
else
  echo "FAIL codec $FILE: expected $WANT, got ${GOT:-<none>}" >&2
  exit 1
fi
