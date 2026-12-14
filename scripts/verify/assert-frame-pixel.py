#!/usr/bin/env python3
"""assert-frame-pixel.py FILE FRAME X Y R G B TOL

Extract frame FRAME (0-based) from FILE's video stream, crop the single
pixel at (X, Y), and fail unless it is within TOL per channel of
(R, G, B). Stdlib only: ffmpeg does decode+crop, we compare raw bytes.
(ADVANCED-PLAN A0.3; synthetic marker square sits at (32,32) = red.)
"""
import subprocess
import sys


def main() -> int:
    if len(sys.argv) != 9:
        print("usage: assert-frame-pixel.py FILE FRAME X Y R G B TOL", file=sys.stderr)
        return 2
    path = sys.argv[1]
    frame, x, y, r, g, b, tol = (int(v) for v in sys.argv[2:])
    # Extract the whole frame as packed RGB24 and index in Python:
    # a crop after `select` misconfigures (select drops frames before
    # crop initializes), full-frame extraction is robust for any path.
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0",
         "-show_entries", "stream=width,height", "-of", "csv=p=0", path],
        capture_output=True, text=True,
    )
    try:
        width, height = (int(v) for v in probe.stdout.strip().split(",")[:2])
    except ValueError:
        print(f"FAIL pixel: ffprobe dims for {path}: {probe.stdout!r} "
              f"{probe.stderr[:200]!r}", file=sys.stderr)
        return 1
    if not (0 <= x < width and 0 <= y < height):
        print(f"FAIL pixel: ({x},{y}) outside {width}x{height}", file=sys.stderr)
        return 1
    cmd = [
        "ffmpeg", "-v", "error", "-i", path,
        "-vf", f"select=eq(n\\,{frame})",
        "-frames:v", "1",
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
    ]
    out = subprocess.run(cmd, capture_output=True)
    need = width * height * 3
    if out.returncode != 0 or len(out.stdout) < need:
        print(f"FAIL pixel: could not extract frame {frame} from {path} "
              f"(ffmpeg rc={out.returncode}, bytes={len(out.stdout)}, need {need}): "
              f"{out.stderr.decode(errors='replace')[:200]}", file=sys.stderr)
        return 1
    i = (y * width + x) * 3
    pr, pg, pb = out.stdout[i], out.stdout[i + 1], out.stdout[i + 2]
    diffs = (abs(pr - r), abs(pg - g), abs(pb - b))
    if max(diffs) <= tol:
        print(f"PASS pixel {path} frame={frame} ({x},{y}) = ({pr},{pg},{pb}) "
              f"within ±{tol} of ({r},{g},{b})")
        return 0
    print(f"FAIL pixel {path} frame={frame} ({x},{y}): got ({pr},{pg},{pb}), "
          f"expected ({r},{g},{b}) ±{tol}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
