#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Turns the app-icons artifact's files (brand-src/icons, digests in brand.json) into the formats
Tauri bundles: PNGs for Linux, .icns for macOS, .ico for Windows. Formats only: the art is the
artifact's, scaled by whole factors with nearest-neighbour where it is pixel art."""
from pathlib import Path
from PIL import Image

src, out = Path("brand-src/icons"), Path("src-tauri/icons")
out.mkdir(parents=True, exist_ok=True)
pixel = Image.open(src / "icon-512.png").convert("RGBA")  # pixel art: whole-factor nearest scaling
for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png"), (512, "icon.png")]:
    pixel.resize((size, size), Image.Resampling.NEAREST).save(out / name)
mac = Image.open(src / "mac.png").convert("RGBA")  # 1024, drawn for macOS
mac.save(out / "icon.icns", sizes=[(s, s) for s in (16, 32, 64, 128, 256, 512, 1024)])
win = Image.open(src / "win.png").convert("RGBA")  # 256, drawn for Windows
win.save(out / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
# NSIS takes its wizard art as BMP: the artifact's header (150x57) and wizard sidebar (164x314).
Image.open(src / "header.png").convert("RGB").save(out / "nsis-header.bmp")
Image.open(src / "wizard.png").convert("RGB").save(out / "nsis-sidebar.bmp")
