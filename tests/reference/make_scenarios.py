"""Writes scenario files: every built-in sound, and random settings with random playing.

usage: make_scenarios.py OUTPUT_FOLDER NUMBER_OF_RANDOM_ONES
"""
import os
import random
import sys

folder, count = sys.argv[1], int(sys.argv[2])
os.makedirs(folder, exist_ok=True)
SLIDERS = ("lfo_rate lfo_delay vibrato width sub noise cutoff resonance vcf_env vcf_lfo vcf_keys level attack decay "
           "sustain release bend_dco bend_vcf bend_lfo glide").split()
SWITCHES = {"hpf": 4, "pulse_on": 2, "saw_on": 2, "sub_on": 2, "chorus1": 2, "chorus2": 2, "octave": 3, "lfo_mode": 2,
            "width_mode": 3, "env_down": 2, "gate": 2}


def save(name, lines):
    with open(f"{folder}/{name}.txt", "w") as f:
        f.write("\n".join(map(str, lines)) + "\n")


# Every sound: a low note, a chord, the bender and the lever, then the tails.
for n in range(256):
    save(f"sound{n:03}", [
        "rate 48000", "block 64", "start 2 1", f"sound {n}", "run 20", "on 36 100", "run 500", "off 36", "run 150",
        "on 60 100", "on 64 100", "run 3", "on 67 100", "run 700", "set bend_dco 0.2", "set bend_vcf 0.3", "set bend_lfo 0.3",
        "set bender -0.7", "run 100", "set bender 0", "wheel 127", "run 300", "wheel 0", "off 60", "run 60", "off 64",
        "off 67", "run 700"])

for n in range(count):
    r = random.Random(n)

    def slider():
        return r.choice([0, 1, r.random(), r.random(), r.random(), r.randrange(128) / 127])

    def change():
        k = r.random()
        if k < 0.6:
            return f"set {r.choice(SLIDERS)} {slider():.6f}"
        if k < 0.85:
            s = r.choice(list(SWITCHES))
            return f"set {s} {r.randrange(SWITCHES[s])}"
        return r.choice([f"set bender {r.uniform(-1, 1):.4f}", f"set tune {r.uniform(-1, 1):.4f}", f"set keys {r.randrange(3)}",
                         f"set model {r.randrange(2)}", f"age {r.random():.3f}", f"volume {r.random():.3f}",
                         f"transpose {r.randrange(-24, 37)}", f"velocity {r.randrange(2)}", f"retrigger {r.randrange(2)}",
                         f"set hold {r.randrange(2)}", f"wheel {r.choice([0, 100])}", f"voices {r.choice([1, 4, 6, 8, 10])}",
                         "panic"])

    # The wave tables take time to work out, so only some scenarios use them.
    lines = [f"rate {r.choice([44100, 48000, 48000, 88200, 96000])}", f"block {r.choice([1, 16, 37, 64, 64, 64, 128, 512])}",
             f"start {r.choice([1, 2, 2, 4])} {0 if r.random() < 0.15 else 1}"]
    block = int(lines[1].split()[1])
    if r.random() < 0.5:
        lines.append("ftz")
    if r.random() < 0.6:
        lines.append(f"sound {r.randrange(256)}")
    lines.append(f"voices {r.choice([6, 6, 8, 10])}")
    if r.random() < 0.3:
        lines += ["velocity 1"]
    lines += [change() for _ in range(r.randrange(25))]
    held = []
    for _ in range(r.randrange(10, 60)):
        for _ in range(r.randrange(4)):
            k = r.random()
            if k < 0.45:
                note = r.choice([r.randrange(128), r.randrange(36, 85), r.randrange(36, 85), r.randrange(36, 85)])
                held.append(note)
                lines.append(f"on {note} {r.randrange(1, 128)}")
            elif k < 0.8 and held:
                lines.append(f"off {held.pop(r.randrange(len(held)))}")
            else:
                lines.append(change())
        lines.append(f"run {max(1, r.randrange(4096) // block)}")
    lines += [f"off {n}" for n in held] + [f"run {20000 // block}"]
    save(f"random{n:05}", lines)
