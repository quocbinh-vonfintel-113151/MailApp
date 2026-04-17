# Icons

Replace the placeholders referenced in `tauri.conf.json` with real icons
before shipping:

- `32x32.png`
- `128x128.png`
- `icon.ico` (Windows bundle)
- `icon.png` (tray + fallback)

You can generate a full icon set from a single 1024x1024 PNG with:

```bash
npx @tauri-apps/cli icon path/to/source.png
```

The generated icons will be dropped into this folder automatically.
