#!/usr/bin/env python3
"""Generate MailApp icons: an envelope on a rounded accent-color tile.

Writes into ../src-tauri/icons:
  icon.png              (1024x1024 master, no badge)
  128x128.png / 32x32.png
  icon.ico              (multi-size)
  icon-badge.png        (generic red dot, no number)
  icon-badge.ico
  icon-badge-1.png ... icon-badge-9.png   (counted badges)
  icon-badge-9plus.png                    (10+ variant)

Renders at 8x supersample and downsamples with LANCZOS for clean edges.
"""

from __future__ import annotations
from pathlib import Path
from typing import Optional
from PIL import Image, ImageDraw, ImageFilter, ImageFont

MASTER = 1024
SCALE = 8
ACCENT = (194, 65, 12, 255)       # #c2410c (paper accent)
CREAM = (250, 247, 242, 255)      # envelope face
FLAP = (198, 180, 148, 255)       # envelope flap (noticeably darker tan)
CREASE = (132, 110, 80, 255)      # crease along the flap V edges
BADGE_RED = (220, 38, 38, 255)    # #dc2626
BADGE_RING = (255, 255, 255, 255)
BADGE_TEXT = (255, 255, 255, 255)

OUT_DIR = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def load_bold_font(px: int) -> ImageFont.FreeTypeFont:
    """Try bold fonts in order of preference; fall back to default bitmap."""
    for name in ("segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"):
        try:
            return ImageFont.truetype(name, px)
        except OSError:
            continue
    # Very last resort -- not pretty but won't crash.
    return ImageFont.load_default()


def render(size: int, badge: Optional[str] = None) -> Image.Image:
    """Render the envelope tile. `badge` values:
      - None          → no badge
      - ""            → plain red dot (no text)
      - "1".."9"      → red dot with that digit
      - "9+"          → red dot with 9+ (slightly smaller font so it fits)
    """
    s = size * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Rounded accent-colored tile
    pad = int(s * 0.02)
    tile_radius = int(s * 0.22)
    d.rounded_rectangle((pad, pad, s - pad, s - pad), radius=tile_radius, fill=ACCENT)

    # Envelope geometry
    env_w = int(s * 0.78)
    env_h = int(s * 0.58)
    env_x = (s - env_w) // 2
    env_y = (s - env_h) // 2 + int(s * 0.02)
    body_radius = int(s * 0.04)

    # Soft drop shadow
    shadow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow_layer)
    offset = int(s * 0.015)
    sd.rounded_rectangle(
        (env_x + offset, env_y + offset, env_x + env_w + offset, env_y + env_h + offset),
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

    # Flap
    flap_apex_x = env_x + env_w // 2
    flap_apex_y = env_y + int(env_h * 0.58)
    tl = (env_x, env_y)
    tr = (env_x + env_w, env_y)
    d.polygon([tl, (flap_apex_x, flap_apex_y), tr], fill=FLAP)

    # Crease along V
    stroke = max(int(s * 0.010), 4)
    d.line([tl, (flap_apex_x, flap_apex_y)], fill=CREASE, width=stroke)
    d.line([(flap_apex_x, flap_apex_y), tr], fill=CREASE, width=stroke)

    if badge is not None:
        badge_r = int(s * 0.18)
        ring = int(s * 0.035)
        margin = int(s * 0.015)
        cx = s - badge_r - margin
        cy = badge_r + margin
        # White ring
        d.ellipse(
            (cx - badge_r - ring, cy - badge_r - ring,
             cx + badge_r + ring, cy + badge_r + ring),
            fill=BADGE_RING,
        )
        # Red dot
        d.ellipse(
            (cx - badge_r, cy - badge_r, cx + badge_r, cy + badge_r),
            fill=BADGE_RED,
        )
        # Optional text
        if badge:
            # 1-char ("1".."9") gets a fatter font; "9+" is 2 chars, needs smaller.
            font_size = int(badge_r * (1.5 if len(badge) == 1 else 1.1))
            font = load_bold_font(font_size)
            # Nudge down slightly -- most fonts render digits above the visual
            # center of the glyph box.
            d.text((cx, cy + int(s * 0.008)), badge,
                   fill=BADGE_TEXT, font=font, anchor="mm")

    return img.resize((size, size), Image.LANCZOS)


def render_overlay(size: int, badge: str) -> Image.Image:
    """Just the badge -- a red disc with white ring + text, transparent
    elsewhere. Used by Windows ITaskbarList3::SetOverlayIcon, which
    composites this onto the bottom-right corner of the main taskbar
    icon."""
    s = size * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Leave ~2px margin for the ring to breathe
    r = int(s * 0.44)
    cx = s // 2
    cy = s // 2
    ring = int(s * 0.045)

    d.ellipse(
        (cx - r - ring, cy - r - ring, cx + r + ring, cy + r + ring),
        fill=BADGE_RING,
    )
    d.ellipse(
        (cx - r, cy - r, cx + r, cy + r),
        fill=BADGE_RED,
    )
    if badge:
        font_size = int(r * (1.6 if len(badge) == 1 else 1.2))
        font = load_bold_font(font_size)
        d.text((cx, cy + int(s * 0.015)), badge,
               fill=BADGE_TEXT, font=font, anchor="mm")

    return img.resize((size, size), Image.LANCZOS)


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    ico_sizes = [(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]

    # Plain icon (no badge)
    master = render(MASTER)
    master.save(OUT_DIR / "icon.png")
    for size in (128, 32):
        render(size).save(OUT_DIR / f"{size}x{size}.png")
    master.save(OUT_DIR / "icon.ico", format="ICO", sizes=ico_sizes)
    print("wrote icon.png / 128 / 32 / ico")

    # Generic dot badge (no number) — kept for compatibility / fallback.
    master = render(MASTER, badge="")
    master.save(OUT_DIR / "icon-badge.png")
    master.save(OUT_DIR / "icon-badge.ico", format="ICO", sizes=ico_sizes)
    print("wrote icon-badge.png / ico")

    # Numbered full icons (window title bar + preview thumbnail)
    for n in range(1, 10):
        master = render(MASTER, badge=str(n))
        master.save(OUT_DIR / f"icon-badge-{n}.png")
        master.save(OUT_DIR / f"icon-badge-{n}.ico", format="ICO", sizes=ico_sizes)
        print(f"wrote icon-badge-{n}.png / ico")

    master = render(MASTER, badge="9+")
    master.save(OUT_DIR / "icon-badge-9plus.png")
    master.save(OUT_DIR / "icon-badge-9plus.ico", format="ICO", sizes=ico_sizes)
    print("wrote icon-badge-9plus.png / ico")

    # Overlay-only icons for Windows taskbar SetOverlayIcon (just the badge,
    # no envelope). Generated at a decent resolution; Windows scales to 16x16
    # as needed.
    for n in range(1, 10):
        render_overlay(128, str(n)).save(OUT_DIR / f"overlay-{n}.png")
        print(f"wrote overlay-{n}.png")
    render_overlay(128, "9+").save(OUT_DIR / "overlay-9plus.png")
    print("wrote overlay-9plus.png")


if __name__ == "__main__":
    main()
