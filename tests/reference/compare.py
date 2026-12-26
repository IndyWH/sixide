"""Plays every scenario through both programs and compares the samples.

usage: compare.py SCENARIO_FOLDER KR106_DRIVER SIXIDE_SCENARIO_PROGRAM
"""
import concurrent.futures as cf
import glob
import os
import re
import subprocess
import sys

import numpy as np

folder, ref, new = sys.argv[1:4]


def play(exe, path, dest):
    p = subprocess.run([exe, path, dest], capture_output=True, text=True)
    if p.returncode:
        return None, 0, p.stderr[-300:]
    s = re.findall(r"seconds ([\d.e-]+)", p.stderr + p.stdout)
    return np.fromfile(dest, np.float32), float(s[-1]) if s else 0, ""


def one(path):
    a, ta, ea = play(ref, path, path + ".a")
    b, tb, eb = play(new, path, path + ".b")
    for x in (".a", ".b"):
        if os.path.exists(path + x):
            os.remove(path + x)
    return os.path.basename(path), a, b, ta, tb, ea or eb


files = sorted(glob.glob(folder + "/*.txt"))
total = same = same_files = 0
ta = tb = 0
bad = []
with cf.ThreadPoolExecutor(2) as pool:
    for name, a, b, t1, t2, err in pool.map(one, files):
        if a is None or b is None or len(a) != len(b):
            bad.append((name, err or "length"))
            continue
        ta += t1
        tb += t2
        eq = a.view(np.uint32) == b.view(np.uint32)
        total += len(a)
        same += int(eq.sum())
        if eq.all():
            same_files += 1
        else:
            i = int(np.argmin(eq))
            bad.append((name, f"first difference at sample {i} of {len(a)}, largest {np.nanmax(abs(a - b)):.3g}, "
                              f"loudest {np.nanmax(abs(a)):.3g}, not a number {int(np.isnan(a).sum())} {int(np.isnan(b).sum())}"))
print(f"{same_files} of {len(files)} scenarios identical; {same} of {total} samples identical")
print(f"time in the engine: KR-106 {ta:.2f} s, Sixide {tb:.2f} s")
for n, e in bad[:40]:
    print("  ", n, e)
