#!/bin/sh
# Stdin scorer for `--preset strong`: mean P(AI) of several detectors on the last stdout line.
# NAB_DETECTORS picks them, e.g. "e5raid,fakespot".
d=$(cd "$(dirname "$0")" && pwd)
if [ -x "$d/.venv/Scripts/python.exe" ]; then py="$d/.venv/Scripts/python.exe"; else py="$d/.venv/bin/python"; fi
exec "$py" "$d/holdout.py" --model "${NAB_DETECTORS:-e5raid,superannotate,fakespot,desklib}" --stdin
