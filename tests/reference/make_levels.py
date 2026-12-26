"""Plays every built-in sound through the original KR-106 and writes down how loud it is.

The file it writes lets Sixide's own tests check all sounds on a computer that has no KR-106.
usage: make_levels.py KR106_DRIVER > levels.txt
"""
import os
import subprocess
import sys
import tempfile

import numpy as np

print("# How loud KR-106 plays each built-in sound: root mean square of left and right, for four parts")
print("# of 6400 samples. Two notes, C3 and G4, at 48 kHz in buffers of 64. They are let go after the third part.")
with tempfile.TemporaryDirectory() as d:
    for n in range(256):
        with open(d + "/s", "w") as f:
            f.write(f"rate 48000\nblock 64\nstart 2 1\nsound {n}\non 48 127\non 67 127\nrun 300\noff 48\noff 67\nrun 100\n")
        subprocess.run([sys.argv[1], d + "/s", d + "/o"], check=True, stderr=subprocess.DEVNULL)
        x = np.fromfile(d + "/o", np.float32).astype(float).reshape(4, 6400, 2)
        print(n, *(f"{v:.5g}" for v in np.sqrt((x**2).mean(1)).ravel()))
