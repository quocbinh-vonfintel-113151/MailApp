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
SCALE = 8  # supersample → clean anti-aliased edges at every output size
ACCENT = (194, 65, 12, 255)       # #c2410c (paper accent)
CREAM = (250, 247, 242, 255)      # envelope face
FLAP = (198, 180, 148, 255)       # envelope flap (noticeably darker tan)
CREASE = (132, 110, 80, 255)      # crease along the flap V edges
BADGE_RED = (220, 38, 38, 255)    # #dc2626
BADGE_RING = (255, 255, 255, 255) # white ring behind the red dot for contrast

OUT_DIR = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def render(size: int, badged: bool = False) -> Image.Image:
    s = size * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Rounded accent-colored tile
    pad = int(s * 0.02)
    tile_radius = int(s * 0.22)
    d.rounded_rectangle((pad, pad, s - pad, s - pad), radius=tile_radius, fill=ACCENT)

    # Envelope geometry -- sized to fill most of the tile
    env_w = int(s * 0.78)
    env_h = int(s * 0.58)
    env_x = (s - env_w) // 2
    env_y = (s - env_h) // 2 + int(s * 0.02)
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

    # Envelope body (bottom rectangle under the flap)
    d.rounded_rectangle(
        (env_x, env_y, env_x + env_w, env_y + env_h),
        radius=body_radius,
        fill=CREAM,
    )

    # Flap: solid triangle covering top half of the body.
    flap_apex_x = env_x + env_w // 2
    flap_apex_y = env_y + int(env_h * 0.58)
    tl = (env_x, env_y)
    tr = (env_x + env_w, env_y)
    d.polygon([tl, (flap_apex_x, flap_apex_y), tr], fill=FLAP)

    # Crease along the two V edges so the flap reads as a distinct shape
    # even at 32x32 where color contrast alone washes out. Drawn at 8x
    # supersample, so the effective stroke at 128 px output is ~1 px --
    # visible but not heavy. `d.line()` is not AA on its own; the
    # supersample step handles the smoothing.
    stroke = max(int(s * 0.010), 4)
    d.line([tl, (flap_apex_x, flap_apex_y)], fill=CREASE, width=stroke)
    d.line([(flap_apex_x, flap_apex_y), tr], fill=CREASE, width=stroke)

    if badged:
        # Unread-notification badge: solid red dot with a white ring for
        # contrast against any taskbar background, tucked into the top-right.
        badge_r = int(s * 0.18)
        ring = int(s * 0.035)
        margin = int(s * 0.015)
        cx = s - badge_r - margin
        cy = badge_r + margin
        d.ellipse(
            (cx - badge_r - ring, cy - badge_r - ring,
             cx + badge_r + ring, cy + badge_r + ring),
            fill=BADGE_RING,
        )
        d.ellipse(
            (cx - badge_r, cy - badge_r, cx + badge_r, cy + badge_r),
            fill=BADGE_RED,
        )

    return img.resize((size, size), Image.LANCZOS)


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    ico_sizes = [(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]

    for suffix, badged in (("", False), ("-badge", True)):
        master = render(MASTER, badged=badged)
        master.save(OUT_DIR / f"icon{suffix}.png", format="PNG")
        print(f"wrote icon{suffix}.png")

        if not badged:
            for size in (128, 32):
                render(size).save(OUT_DIR / f"{size}x{size}.png", format="PNG")
                print(f"wrote {size}x{size}.png")

        master.save(OUT_DIR / f"icon{suffix}.ico", format="ICO", sizes=ico_sizes)
        print(f"wrote icon{suffix}.ico")


if __name__ == "__main__":
    main()
