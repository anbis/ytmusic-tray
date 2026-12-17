#!/usr/bin/env python3
"""Draws the app icon «Дзиґа», a spinning vinyl record on a macOS-style rounded square:
assets/icon.png (1024x1024, for the bundle) and assets/icon-256.png (for the sign-in screen).

Needs Pillow. Run from the repository root: python3 scripts/make-icon.py
"""
import math
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SIZE = 1024
SCALE = 4  # draw large, then downsample for smooth edges
S = SIZE * SCALE
CENTER = S / 2


def squircle_mask(size, inset, exponent=5.0):
    mask = Image.new("L", (size, size), 0)
    half = (size - 2 * inset) / 2
    points = []
    for i in range(720):
        t = 2 * math.pi * i / 720
        c, s = math.cos(t), math.sin(t)
        x = half * math.copysign(abs(c) ** (2 / exponent), c)
        y = half * math.copysign(abs(s) ** (2 / exponent), s)
        points.append((size / 2 + x, size / 2 + y))
    ImageDraw.Draw(mask).polygon(points, fill=255)
    return mask


def diagonal_gradient(size, top_left, bottom_right):
    vertical = Image.linear_gradient("L")
    ramp = Image.blend(vertical, vertical.rotate(90), 0.5).transpose(Image.FLIP_LEFT_RIGHT).resize((size, size))
    a = Image.new("RGB", (size, size), top_left)
    b = Image.new("RGB", (size, size), bottom_right)
    return Image.composite(b, a, ramp)


def circle(draw, radius, **kwargs):
    draw.ellipse((CENTER - radius, CENTER - radius, CENTER + radius, CENTER + radius), **kwargs)


def main():
    inset = 100 * SCALE
    shape = squircle_mask(S, inset)

    background = diagonal_gradient(S, (255, 94, 98), (124, 58, 237)).convert("RGBA")
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((-S * 0.2, -S * 0.25, S * 0.7, S * 0.55), fill=(255, 200, 150, 90))
    background = Image.alpha_composite(background, glow.filter(ImageFilter.GaussianBlur(60 * SCALE)))

    art = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    draw = ImageDraw.Draw(art)

    disc = 300 * SCALE
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).ellipse(
        (CENTER - disc, CENTER - disc + 28 * SCALE, CENTER + disc, CENTER + disc + 28 * SCALE), fill=(40, 0, 60, 150)
    )
    art = Image.alpha_composite(art, shadow.filter(ImageFilter.GaussianBlur(30 * SCALE)))
    draw = ImageDraw.Draw(art)

    circle(draw, disc, fill=(22, 20, 28, 255))
    for r in range(disc - 18 * SCALE, 120 * SCALE, -11 * SCALE):
        shade = 34 if (r // (11 * SCALE)) % 2 else 28
        circle(draw, r, outline=(shade, shade, shade + 8, 255), width=3 * SCALE)

    # Two light wedges across the grooves read as a record turning.
    sheen = Image.new("L", (S, S), 0)
    sheen_draw = ImageDraw.Draw(sheen)
    box = (CENTER - disc, CENTER - disc, CENTER + disc, CENTER + disc)
    sheen_draw.pieslice(box, 200, 250, fill=70)
    sheen_draw.pieslice(box, 20, 70, fill=45)
    sheen = sheen.filter(ImageFilter.GaussianBlur(18 * SCALE))
    disc_mask = Image.new("L", (S, S), 0)
    circle(ImageDraw.Draw(disc_mask), disc - 4 * SCALE, fill=255)
    sheen = ImageChops.multiply(sheen, disc_mask)
    art = Image.composite(Image.new("RGBA", (S, S), (255, 255, 255, 255)), art, sheen)
    draw = ImageDraw.Draw(art)

    label = 112 * SCALE
    label_fill = diagonal_gradient(S, (255, 120, 120), (236, 72, 153)).convert("RGBA")
    label_mask = Image.new("L", (S, S), 0)
    circle(ImageDraw.Draw(label_mask), label, fill=255)
    art.paste(label_fill, (0, 0), label_mask)
    draw = ImageDraw.Draw(art)
    circle(draw, 16 * SCALE, fill=(22, 20, 28, 255))

    # Motion arcs outside the disc, like the trail of a spinning top.
    for start, end, gap, alpha in ((300, 350, 40, 230), (305, 335, 80, 140), (120, 170, 40, 230), (125, 155, 80, 140)):
        r = disc + gap * SCALE
        draw.arc((CENTER - r, CENTER - r, CENTER + r, CENTER + r), start, end, fill=(255, 255, 255, alpha), width=16 * SCALE)

    icon = Image.alpha_composite(background, art)
    icon.putalpha(ImageChops.multiply(icon.getchannel("A"), shape))

    canvas_shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    canvas_shadow.paste((0, 0, 0, 110), (0, 12 * SCALE), shape)
    canvas_shadow = canvas_shadow.filter(ImageFilter.GaussianBlur(14 * SCALE))
    result = Image.alpha_composite(canvas_shadow, icon).resize((SIZE, SIZE), Image.LANCZOS)

    out = Path("assets")
    out.mkdir(exist_ok=True)
    result.save(out / "icon.png")
    # The sign-in screen shows this one at 64 points.
    result.resize((256, 256), Image.LANCZOS).save(out / "icon-256.png")
    print("Drew assets/icon.png and assets/icon-256.png")


if __name__ == "__main__":
    main()
