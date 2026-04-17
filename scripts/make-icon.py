#!/usr/bin/env python3
"""Generate MailApp icons: an envelope on a rounded accent-color tile.

Writes into ../src-tauri/icons:
  icon.png          (1024x1024 master)
  128x128.png
  32x32.png
  icon.ico          (multi-size: 16, 32, 48, 64, 128, 256)

Renders at 4x and downsamples with LANCZOS for anti-aliased edges at
every output size. Adds a soft Gaussian drop shadow under the envelope.
"""

from __future__ import annotations
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

MASTER = 1024
SCALE = 4
ACCENT = (194, 65, 12, 255)       # #c2410c (paper accent)
CREAM = (250, 247, 242, 255)      # envelope face
FLAP = (237, 228, 214, 255)       # envelope flap (slightly darker)
INK = (30, 27, 22, 255)           # outlines

OUT_DIR = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def render(size: int) -> Image.Image:
    s = size * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Rounded accent-colored tile
    pad = int(s * 0.02)
    tile_radius = int(s * 0.22)
    d.rounded_rectangle((pad, pad, s - pad, s - pad), radius=tile_radius, fill=ACCENT)

    # Envelope geometry
    env_w = int(s * 0.64)
    env_h = int(s * 0.44)
    env_x = (s - env_w) // 2
    env_y = (s - env_h) // 2 + int(s * 0.06)
    body_radius = int(s * 0.04)

    # Soft drop shadow under envelope
    shadow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow_layer)
    shadow_offset = int(s * 0.015)
    sd.rounded_rectangle(
        (env_x + shadow_offset, env_y + shadow_offset,
         env_x + env_w + shadow_offset, env_y + env_h + shadow_offset),
        radius=body_radius,
        fill=(0, 0, 0, 90),
    )
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=int(s * 0.015)))
    img = Image.alpha_composite(img, shadow_layer)
    d = ImageDraw.Draw(img)

    # Envelope body
    d.rounded_rectangle(
        (env_x, env_y, env_x + env_w, env_y + env_h),
        radius=body_radius,
        fill=CREAM,
    )

    # Flap (V shape covering top portion of body)
    flap_apex_x = env_x + env_w // 2
    flap_apex_y = env_y + int(env_h * 0.55)
    tl = (env_x + int(s * 0.004), env_y + int(s * 0.004))
    tr = (env_x + env_w - int(s * 0.004), env_y + int(s * 0.004))
    d.polygon([tl, (flap_apex_x, flap_apex_y), tr], fill=FLAP)

    # Outlines for crispness at small sizes
    stroke = max(int(s * 0.012), 2)
    d.rounded_rectangle(
        (env_x, env_y, env_x + env_w, env_y + env_h),
        radius=body_radius,
        outline=INK,
        width=stroke,
    )
    d.line([tl, (flap_apex_x, flap_apex_y)], fill=INK, width=stroke)
    d.line([(flap_apex_x, flap_apex_y), tr], fill=INK, width=stroke)

    return img.resize((size, size), Image.LANCZOS)


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)

    master = render(MASTER)
    master.save(OUT_DIR / "icon.png", format="PNG")
    print(f"wrote {OUT_DIR / 'icon.png'}")

    for size in (128, 32):
        render(size).save(OUT_DIR / f"{size}x{size}.png", format="PNG")
        print(f"wrote {OUT_DIR / f'{size}x{size}.png'}")

    # ICO embeds multiple sizes; Pillow will downsample from the master.
    ico_sizes = [(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master.save(OUT_DIR / "icon.ico", format="ICO", sizes=ico_sizes)
    print(f"wrote {OUT_DIR / 'icon.ico'}")


if __name__ == "__main__":
    main()
