#!/usr/bin/env python3
"""Makes SKANPro's icons from the owner's logo: red round glasses with big
eyes and pink cheeks (assets/brand/skanpro-logo-source.png, 1100 x 1100,
as he sent it on 2026-12-08).

    python3 tools/icon/make.py

Writes:
  assets/brand/skanpro-logo.png     the logo cut out, cropped, 1024 px wide
  assets/pages/logo.webp            the logo, 256 px wide, for small places
  assets/pages/logo-lens.webp       the new tab page's logo without pupils
  assets/pages/logo-pupils.webp     ... and the pupils alone (the eyes move)
  assets/icons/skanpro.ico          Windows: 16 to 256 px in one file
  assets/icons/skanpro.png          512 px, for everything else
  assets/icons/skanpro.icns         macOS: the glasses on a light plate
Needs Pillow with WebP.

The source has a soft white glow around the glasses that shows as a grey
box on a dark taskbar: it is cut away here, outside the frame only (the
lenses keep their glass). The small sizes leave out the cheeks, which are
pink smudges at 16 px, and get a touch of sharpening.

On the new tab page the eyes follow the pointer: the pupils are cut out
onto a layer of their own, and the glass under them is filled in smoothly
from its edge (a Laplace fill, which leaves no seam on a gradient).
"""
import io
import pathlib
import struct

from PIL import Image, ImageDraw, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets" / "brand" / "skanpro-logo-source.png"
ICONS = ROOT / "assets" / "icons"


def cut_out(source):
    """The logo without the glow around it: what lies outside the frame and
    is not coloured goes."""
    import numpy as np

    pixels = np.array(source).astype(np.int32)
    rgb, alpha = pixels[..., :3], pixels[..., 3]
    coloured = (alpha > 100) & ((rgb.max(axis=2) - rgb.min(axis=2)) > 30)
    near = Image.fromarray((coloured * 255).astype(np.uint8), "L").filter(ImageFilter.MaxFilter(3))
    outside = near.copy()
    ImageDraw.floodfill(outside, (0, 0), 128)
    keep = (np.array(outside) != 128).astype(np.uint8) * 255
    soft = np.array(Image.fromarray(keep, "L").filter(ImageFilter.GaussianBlur(0.7))).astype(np.float32) / 255.0
    out = np.array(source).copy()
    out[..., 3] = (alpha * soft).round().astype(np.uint8)
    picture = Image.fromarray(out, "RGBA")
    return picture.crop(picture.getbbox())


def without_cheeks(logo):
    """The glasses alone: the cheeks are the pink below the frame."""
    import numpy as np

    pixels = np.array(logo)
    rows = np.where((pixels[..., 3] > 8).any(axis=1))[0]
    # The frame ends where a run of empty rows begins, above the cheeks.
    empty = [y for y in range(len(pixels)) if not (pixels[y, :, 3] > 8).any()]
    frame_end = min((y for y in empty if y > rows[0]), default=len(pixels))
    return logo.crop((0, 0, logo.width, frame_end)).crop(logo.crop((0, 0, logo.width, frame_end)).getbbox())


def grow(mask, n):
    """A boolean mask grown by (n - 1) / 2 pixels."""
    import numpy as np

    return np.array(Image.fromarray((mask * 255).astype(np.uint8)).filter(ImageFilter.MaxFilter(n))) > 127


def eyes(wide):
    """The logo (1024 px wide) as two layers: the glasses with empty lenses,
    and the pupils on their own."""
    import numpy as np

    a = np.array(wide).astype(np.float64)
    h, w = a.shape[:2]
    r, g, b, al = a[..., 0], a[..., 1], a[..., 2], a[..., 3]
    dark = (al > 200) & (r > 80) & (r < 200) & (g < 100) & (b < 120) & (r - g > 60)
    pupils = np.zeros((h, w), bool)
    # A point inside each pupil (the middle of each lens).
    for seed in ((round(w * 0.264), round(h * 0.43)), (round(w * 0.723), round(h * 0.43))):
        assert dark[seed[1], seed[0]], f"no pupil at {seed}"
        found = Image.fromarray((dark * 255).astype(np.uint8)).copy()
        ImageDraw.floodfill(found, seed, 128)
        pupil = np.array(found) == 128
        # The white glints inside the pupil are holes: everything that the
        # outside cannot reach belongs to the pupil.
        rest = Image.fromarray((~pupil * 255).astype(np.uint8)).copy()
        ImageDraw.floodfill(rest, (0, 0), 128)
        pupils |= pupil | (np.array(rest) == 255)

    # The glass under the pupils, filled from its edge: red-black
    # over-relaxation of Laplace's equation, inside a box around both.
    hole = grow(pupils, 9)
    ys, xs = np.nonzero(hole)
    y0, y1, x0, x1 = ys.min() - 2, ys.max() + 3, xs.min() - 2, xs.max() + 3
    box = a[y0:y1, x0:x1, :3].copy()
    inside = hole[y0:y1, x0:x1]
    edge = grow(hole, 5)[y0:y1, x0:x1] & ~inside
    for c in range(3):
        box[..., c][inside] = box[..., c][edge].mean()
    yy, xx = np.mgrid[0:inside.shape[0], 0:inside.shape[1]]
    for _ in range(1500):
        for part in (inside & ((yy + xx) % 2 == 0), inside & ((yy + xx) % 2 == 1)):
            around = (np.roll(box, 1, 0) + np.roll(box, -1, 0) + np.roll(box, 1, 1) + np.roll(box, -1, 1)) / 4.0
            box[part] += 1.94 * (around[part] - box[part])
    lens = a.copy()
    lens[y0:y1, x0:x1, :3] = box
    lens[..., 3][hole] = 255
    # A whisper of grain, so the fill is not flatter than the glass around it.
    lens[..., :3][hole] += np.random.default_rng(7).normal(0, 0.8, (h, w, 1))[hole]

    keep = grow(pupils, 5)
    soft = np.array(Image.fromarray((keep * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.8))).astype(np.float64) / 255
    alone = a.copy()
    alone[..., 3] = a[..., 3] * soft
    as_image = lambda x: Image.fromarray(np.clip(x, 0, 255).round().astype(np.uint8))
    return as_image(lens), as_image(alone)


def square(logo, size, air):
    """The logo in the middle of a square, `air` of the side left on each side."""
    inner = size * (1 - 2 * air)
    scale = inner / max(logo.width, logo.height)
    w, h = max(1, round(logo.width * scale)), max(1, round(logo.height * scale))
    small = logo.resize((w, h), Image.LANCZOS)
    if size <= 32:
        small = small.filter(ImageFilter.UnsharpMask(radius=0.6, percent=60, threshold=0))
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    out.alpha_composite(small, ((size - w) // 2, (size - h) // 2))
    return out


def icon(logo, glasses, size):
    return square(glasses if size <= 32 else logo, size, 0.02 if size <= 32 else 0.04)


def plate(logo, size):
    """macOS: the glasses on a light rounded plate, in the grid Apple asks for
    (824 of 1024, corners of about 185)."""
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    side = round(size * 824 / 1024)
    x0 = (size - side) // 2
    shade = Image.new("RGBA", (1, 256))
    for y in range(256):
        t = y / 255
        shade.putpixel((0, y), (round(255 - 8 * t), round(250 - 14 * t), round(250 - 12 * t), 255))
    mask = Image.new("L", (side, side), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, side - 1, side - 1), radius=round(side * 0.225), fill=255)
    out.paste(shade.resize((side, side), Image.BILINEAR), (x0, x0), mask)
    out.alpha_composite(square(logo, side, 0.08), (x0, x0))
    return out


def ico(pictures):
    """An .ico file the way every tool reads it: the small pictures as plain
    bitmaps, the 256 px one as a PNG."""
    blobs = []
    for picture in pictures:
        size = picture.width
        if size >= 256:
            data = io.BytesIO()
            picture.save(data, format="PNG", optimize=True)
            blobs.append(data.getvalue())
            continue
        rows = picture.transpose(Image.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
        mask = bytes(((size + 31) // 32) * 4) * size
        blobs.append(struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(rows) + len(mask), 0, 0, 0, 0) + rows + mask)
    out = struct.pack("<HHH", 0, 1, len(pictures))
    offset = 6 + 16 * len(pictures)
    for picture, blob in zip(pictures, blobs):
        size = picture.width % 256  # 256 is written as 0
        out += struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    return out + b"".join(blobs)


def main():
    logo = cut_out(Image.open(SOURCE).convert("RGBA"))
    glasses = without_cheeks(logo)
    wide = logo.resize((1024, round(logo.height * 1024 / logo.width)), Image.LANCZOS)
    wide.save(ROOT / "assets" / "brand" / "skanpro-logo.png", optimize=True)
    pages = ROOT / "assets" / "pages"
    half = lambda picture, width: picture.resize((width, round(picture.height * width / picture.width)), Image.LANCZOS)
    half(logo, 256).save(pages / "logo.webp", format="WEBP", quality=90, method=6)
    lens, pupils = eyes(wide)
    half(lens, 512).save(pages / "logo-lens.webp", format="WEBP", quality=90, method=6)
    half(pupils, 512).save(pages / "logo-pupils.webp", format="WEBP", lossless=True, method=6)
    ICONS.mkdir(parents=True, exist_ok=True)
    (ICONS / "skanpro.ico").write_bytes(ico([icon(logo, glasses, size) for size in (16, 20, 24, 32, 40, 48, 64, 256)]))
    icon(logo, glasses, 512).save(ICONS / "skanpro.png", optimize=True)
    plate(logo, 1024).save(ICONS / "skanpro.icns", format="ICNS")
    print("logo", logo.size, "glasses", glasses.size)


if __name__ == "__main__":
    main()
