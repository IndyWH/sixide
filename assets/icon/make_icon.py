#!/usr/bin/env python3
"""Draws the icon: sixide.png, sixide.ico and sixide-64.rgba. Needs cairocffi and Pillow."""
import io
import os

import cairocffi as cairo
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))


def color(c, h):
    c.set_source_rgb(*(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)))


def box(c, x, y, w, h, r):
    c.new_sub_path()
    for cx, cy, a in ((x + w - r, y + r, -1), (x + w - r, y + h - r, 0), (x + r, y + h - r, 1), (x + r, y + r, 2)):
        c.arc(cx, cy, r, a * 1.5707963, (a + 1) * 1.5707963)
    c.close_path()


def draw(size):
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    c = cairo.Context(s)
    c.scale(size / 512, size / 512)
    box(c, 16, 16, 480, 480, 84)
    c.clip()
    color(c, "3b3b38")
    c.paint()
    color(c, "a3201c")
    c.rectangle(0, 0, 512, 104)
    c.fill()
    for x, at in ((132, 0.28), (256, 0.78), (380, 0.5)):
        top, bottom = 142, 372
        color(c, "e9e6da")
        for k in range(6):
            c.rectangle(x - 44, top + 20 + k * (bottom - top - 40) / 5 - 3, 88, 6)
        c.fill()
        color(c, "3b3b38")
        c.rectangle(x - 18, top, 36, bottom - top)
        c.fill()
        color(c, "050505")
        box(c, x - 9, top, 18, bottom - top, 6)
        c.fill()
        y = top + at * (bottom - top - 52)
        color(c, "0b0b0a")
        box(c, x - 40, y, 80, 52, 8)
        c.fill()
        color(c, "ffffff")
        c.rectangle(x - 38, y + 22, 76, 9)
        c.fill()
    for i, h in enumerate(("8fc4bd", "f0a43c", "e4dcb4")):
        color(c, h)
        box(c, 88 + i * 124, 402, 88, 48, 10)
        c.fill()
    b = io.BytesIO()
    s.write_to_png(b)
    return Image.open(io.BytesIO(b.getvalue())).convert("RGBA")


big = draw(512)
big.save(os.path.join(HERE, "sixide.png"))
sizes = [16, 24, 32, 48, 64, 128, 256]
draw(256).save(os.path.join(HERE, "sixide.ico"), sizes=[(n, n) for n in sizes], append_images=[draw(n) for n in sizes[:-1]])
with open(os.path.join(HERE, "sixide-64.rgba"), "wb") as f:
    f.write(draw(64).tobytes())
