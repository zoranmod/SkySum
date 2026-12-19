"""Build the SVG masters and PNG-compressed Windows resources for Skysum.

Run with Python and Pillow. Building the app uses the checked-in ICO files.
"""
import io
from pathlib import Path
import struct

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
STOPS = ((0, "#2f6dff"), (0.55, "#1fa8f5"), (1, "#12c8c0"))
# Soft folds with angled terminals. At taskbar sizes use lighter strokes
# and widen the aperture rather than scaling the application icon down.
APP = """M 14.4 6.5 L 52.55 6.5 Q 55.5 6.5 54.5 9.25
L 53.1 13.1 Q 52.45 15 50.2 15 L 23.7 15 L 36.8 29
Q 39.6 32 36.8 35 L 23.7 49 L 50.2 49 Q 52.45 49 53.1 50.9
L 54.5 54.75 Q 55.5 57.5 52.55 57.5 L 14.4 57.5
Q 10 57.5 10 53.4 Q 10 51.4 11.9 49.4 L 27.9 32 L 11.9 14.6
Q 10 12.6 10 10.6 Q 10 6.5 14.4 6.5 Z"""
TRAY = """M 13 5 L 53.5 5 Q 56.5 5 55.6 7.8 L 54.8 10.2
Q 54.2 12 52.3 12 L 20.2 12 L 36.5 29.6 Q 38.8 32 36.5 34.4
L 20.2 52 L 52.3 52 Q 54.2 52 54.8 53.8 L 55.6 56.2
Q 56.5 59 53.5 59 L 13 59 Q 9 59 9 55.5 Q 9 54 10.4 52.4
L 29 32 L 10.4 11.6 Q 9 10 9 8.5 Q 9 5 13 5 Z"""


def points(path):
    values = iter(path.split())

    def point():
        return float(next(values)), float(next(values))

    for op in values:
        if op in ("M", "L"):
            x, y = point()
            yield x, y
        elif op == "Q":
            a, b = point()
            c, d = point()
            for i in range(1, 33):
                t = i / 32
                u = 1 - t
                yield (x*u*u + 2*a*t*u + c*t*t, y*u*u + 2*b*t*u + d*t*t)
            x, y = c, d
        elif op != "Z":
            raise ValueError(op)


def gradient(t):
    t = max(0, min(1, t))
    for (t0, c0), (t1, c1) in zip(STOPS, STOPS[1:]):
        if t <= t1:
            f = (t-t0)/(t1-t0)
            a, b = bytes.fromhex(c0[1:]), bytes.fromhex(c1[1:])
            return tuple(round(x*(1-f) + y*f) for x, y in zip(a, b))


def glyph(size, color=None):
    path = TRAY if color else APP
    # Supersample to preserve the diagonal edges at fractional display scales.
    extent = max(1024, 12 * size)
    mask = Image.new("L", (extent, extent))
    outline = [(round(x*extent/64), round(y*extent/64)) for x, y in points(path)]
    ImageDraw.Draw(mask).polygon(outline, 255)
    icon = Image.new("RGB", (size, size), color or "black")
    if not color:
        # The same projection as the gradient in the SVG master.
        def shade(i, j):
            x, y = (i+0.5)*64/size, (j+0.5)*64/size
            return gradient(((x-11)*40 + (57-y)*50)/4100)
        icon.putdata([shade(i, j) for j in range(size) for i in range(size)])
    alpha = mask.resize(icon.size, Image.Resampling.LANCZOS)
    # Transparent pixels carry no visible chroma and compress to a flat run.
    if not color:
        icon.paste((0, 0, 0), mask=alpha.point(lambda a: 0 if a else 255))
    icon.putalpha(alpha)
    return icon


def resource(name, color=None):
    sizes = [16, 20, 24, 32, 40, 48, 64]
    if not color:
        sizes.extend([128, 256])
    frames = []
    table = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16*len(sizes)
    for size in sizes:
        buf = io.BytesIO()
        glyph(size, color).save(buf, "PNG", optimize=True)
        data = buf.getvalue()
        table += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        frames.append(data)
    (ROOT / (name + ".ico")).write_bytes(table + b"".join(frames))


def svg(name, path, brand):
    contents = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">']
    if brand:
        contents.append('  <defs><linearGradient id="sum" gradientUnits="userSpaceOnUse" x1="11" y1="57" x2="51" y2="7">')
        for offset, color in STOPS:
            contents.append(f'    <stop offset="{offset}" stop-color="{color}"/>')
        contents.append("  </linearGradient></defs>")
    fill = "url(#sum)" if brand else "currentColor"
    contents.append(f'  <path fill="{fill}" d="{" ".join(path.split())}"/>')
    contents.append("</svg>\n")
    (ROOT / "design" / (name + ".svg")).write_text("\n".join(contents), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    svg("Skysum", APP, True)
    svg("Skysum-tray", TRAY, False)
    resource("Skysum")
    resource("white", "#ffffff")
    resource("black", "#1c1c1c")
