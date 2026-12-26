# Comparing Sixide with KR-106

You need the source of [Ultramaster KR-106](https://github.com/kayrockscreenprinting/ultramaster_kr106),
g++, and Python with numpy. The numbers were measured against commit
bc15caee5843ab238a25d0969e68d57db2b1615f (version 2.5.13).

1. Build the driver: `./build_kr106_driver.sh KR106_FOLDER /tmp/kr106`
2. Build our side: `cargo build --release -p sixide-core --example scenario`
3. Write the scenarios: `python3 make_scenarios.py /tmp/scenarios 1000`
4. Compare: `python3 compare.py /tmp/scenarios /tmp/kr106_mended ../../target/release/examples/scenario`

`kr106_mended` is KR-106 with one fault taken out. If a chorus button goes from I to II and back within
5 milliseconds, KR-106's chorus stays silent. Sixide's comes back. The built-in sounds never do this, so
they match KR-106 as it is.

Both programs must use the same C library. Its versions round the last bit of `exp`, `sin` and `tanh` in
different ways, and then KR-106 does not match itself either.

`levels.txt` holds how loud KR-106 plays each sound. Our own tests use it, so they need no KR-106.
`make_levels.py` writes it.

## The scenario file

One command on each line.

| Line | Meaning |
|---|---|
| `rate 48000` | sample rate |
| `block 64` | samples in one buffer |
| `ftz` | treat very small numbers as zero, as both programs do in real use |
| `start 2 1` | begin: how many times the normal rate the filter runs at, and 1 for the usual oscillators or 0 for the wave tables |
| `sound 3` | choose a built-in sound: 0 to 127 are the 60's, 128 to 255 the 106's |
| `set cutoff 0.5` | set a parameter |
| `on 60 100`, `off 60` | a key |
| `wheel 127` | push the bender lever |
| `voices 6`, `velocity 1`, `retrigger 1`, `age 0.2`, `volume 0.5`, `transpose 2`, `panic` | what they say |
| `run 10` | play 10 buffers |
