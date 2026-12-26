#!/usr/bin/env bash
# Builds two copies of kr106_driver: OUTPUT with KR-106 as it is, and OUTPUT_mended with one fault taken out.
#
# The fault: a chorus button that goes from I to II and back within 5 milliseconds leaves the chorus silent.
# Sixide does not copy it, so the random scenarios are compared with the mended copy.
# usage: build_kr106_driver.sh KR106_FOLDER OUTPUT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
g++ -std=c++17 -O2 -w -I "$1" "$here/kr106_driver.cpp" -o "$2"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -r "$1/Source" "$tmp/Source"
python3 - "$tmp/Source/DSP/KR106Chorus.h" <<'P'
import sys
s = open(sys.argv[1]).read()
old = "      mPendingMode = newMode;\n      mFadeTarget = 0.f;"
assert s.count(old) == 1
open(sys.argv[1], "w").write(s.replace(old, "      mPendingMode = newMode;\n      mFadeTarget = (newMode == mMode) ? 1.f : 0.f;"))
P
g++ -std=c++17 -O2 -w -I "$tmp" "$here/kr106_driver.cpp" -o "$2_mended"
