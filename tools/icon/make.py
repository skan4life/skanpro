#!/usr/bin/env python3
"""Draws SKANPro's icon: the dock, with one tab hopping out of it.

    python3 tools/icon/make.py

Writes assets/icons/skanpro.ico (Windows: 16 to 256 px in one file),
skanpro.icns (macOS) and skanpro.png (512 px, for everything else). The
pictures are made here from a few rectangles, so there is no master file
to keep: change the numbers below and run it again. Needs Pillow.

Every size is drawn for itself on whole pixels (only the curves are
smoothed), so that the small ones on a taskbar stay sharp.
"""
import io
import pathlib
import struct

from PIL import Image, ImageDraw

OUT = pathlib.Path(__file__).resolve().parents[2] / "assets" / "icons"
SMOOTH = 8  # each pixel is drawn as 8 x 8 and averaged

GRAPHITE_TOP = (45, 45, 51)
GRAPHITE_BOTTOM = (28, 28, 32)
RIM = (255, 255, 255, 22)
GLASS = (255, 255, 255, 44)        # the dock: a little glass
TAB = (255, 255, 255, 150)         # tabs at rest
HOP = (255, 198, 41, 255)          # the one that hops

TURN = 10  # degrees the hopping tab is turned, where there are pixels for it

# Hand-set for the sizes where one pixel is a tenth of the picture: the
# plate's inset and radius, the dock (x0, y0, x1, y1), the tabs at rest
# (side, y0 and the x0 of each), the hopping tab (x0, y0, side). The
# smallest has room for three tabs only.
SMALL = {
    16: dict(inset=0, radius=4, dock=(2, 9, 14, 13), tabs=(2, 10, (7, 11)), hop=(2, 3, 4)),
    20: dict(inset=0, radius=5, dock=(2, 11, 18, 15), tabs=(2, 12, (3, 11, 15)), hop=(6, 4, 4)),
    24: dict(inset=1, radius=5, dock=(2, 14, 22, 19), tabs=(3, 15, (3, 13, 18)), hop=(7, 6, 5)),
    32: dict(inset=1, radius=7, dock=(3, 18, 29, 26), tabs=(4, 20, (5, 17, 23)), hop=(10, 8, 6)),
}


def layout(size):
    """The picture's parts for a size, in whole pixels."""
    if size in SMALL:
        return dict(SMALL[size], turn=0)
    px = lambda part: round(part * size)
    dock = (px(0.15), px(0.535), size - px(0.15), px(0.765))
    side = px(0.115)
    places = [px(0.26), px(0.42), px(0.58), px(0.74)]  # the middle of each place in the dock
    hop = px(0.19)
    return dict(
        inset=px(0.04),
        radius=px(0.215),
        dock=dock,
        tabs=(side, (dock[1] + dock[3] - side) // 2, tuple(x - side // 2 for x in places if x != places[1])),
        # The second tab is out of its place, in the air above the dock.
        hop=(places[1] - hop // 2, dock[1] - px(0.03) - hop, hop),
        turn=TURN,
    )


def draw(size):
    parts = layout(size)
    big = size * SMOOTH
    # A rectangle given in pixels of the picture, as the pen wants it (the
    # pen counts the far edge in).
    box = lambda x0, y0, x1, y1: (round(x0 * SMOOTH), round(y0 * SMOOTH), round(x1 * SMOOTH) - 1, round(y1 * SMOOTH) - 1)

    # The plate: graphite, a shade lighter at the top.
    shade = Image.new("RGBA", (1, 256))
    for y in range(256):
        shade.putpixel((0, y), tuple(round(a + (b - a) * y / 255) for a, b in zip(GRAPHITE_TOP, GRAPHITE_BOTTOM)) + (255,))
    inset = parts["inset"]
    plate = box(inset, inset, size - inset, size - inset)
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).rounded_rectangle(plate, radius=parts["radius"] * SMOOTH, fill=255)
    picture = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    picture.paste(shade.resize((big, big), Image.BILINEAR), (0, 0), mask)

    # What lies on it is drawn on a layer of its own, so that the glass
    # mixes with the plate instead of replacing it.
    layer = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    pen = ImageDraw.Draw(layer)
    if size >= 40:
        # A rim of light, so that the plate keeps its outline on a dark taskbar.
        pen.rounded_rectangle(plate, radius=parts["radius"] * SMOOTH, outline=RIM, width=max(1, round(size / 128)) * SMOOTH)
    x0, y0, x1, y1 = parts["dock"]
    pen.rounded_rectangle(box(x0, y0, x1, y1), radius=(y1 - y0) * SMOOTH // 2, fill=GLASS)
    side, tab_y, places = parts["tabs"]
    corner = lambda side: (max(1, round(side * 0.28)) if side > 2 else 0) * SMOOTH
    for x in places:
        pen.rounded_rectangle(box(x, tab_y, x + side, tab_y + side), radius=corner(side), fill=TAB)
    picture = Image.alpha_composite(picture, layer)

    # The hopping tab, on a sheet twice its size so that turning it cuts
    # nothing off.
    hx, hy, hop = parts["hop"]
    sheet = Image.new("RGBA", (hop * 2 * SMOOTH, hop * 2 * SMOOTH), (0, 0, 0, 0))
    ImageDraw.Draw(sheet).rounded_rectangle(box(hop / 2, hop / 2, hop * 1.5, hop * 1.5), radius=corner(hop), fill=HOP)
    if parts["turn"]:
        sheet = sheet.rotate(parts["turn"], resample=Image.BICUBIC)
    picture.alpha_composite(sheet, (round((hx - hop / 2) * SMOOTH), round((hy - hop / 2) * SMOOTH)))
    # Each pixel becomes the plain average of its 8 x 8: nothing rings
    # around the edges that sit on whole pixels.
    return picture.resize((size, size), Image.BOX)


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
        # A bitmap header (its height counts the mask too), the pixels
        # bottom row first as blue, green, red, alpha, then a mask of one
        # bit per pixel that nothing reads any more, rows padded to 32 bits.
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
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "skanpro.ico").write_bytes(ico([draw(size) for size in (16, 20, 24, 32, 40, 48, 64, 256)]))
    draw(512).save(OUT / "skanpro.png")
    # macOS wants its icon on a 1024 canvas with air around it.
    mac = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    mac.paste(draw(824), (100, 100))
    mac.save(OUT / "skanpro.icns", format="ICNS")
    print("wrote", ", ".join(sorted(p.name for p in OUT.iterdir())))


if __name__ == "__main__":
    main()
