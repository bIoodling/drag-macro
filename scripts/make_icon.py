"""Rebuild a multi-resolution native .ico from the user's original supplied image."""
from __future__ import annotations

import base64
from io import BytesIO
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
raw = base64.b64decode((ROOT / "assets/icon_source.b64").read_text().strip())
image = Image.open(BytesIO(raw)).convert("RGBA")
# Increase the working canvas with antialiased scaling, preserving original alpha.
image = image.resize((1024, 1024), Image.Resampling.LANCZOS)
image.save(
    ROOT / "assets/offhours.ico",
    format="ICO",
    sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40),
           (48, 48), (64, 64), (96, 96), (128, 128), (256, 256)],
)
print("Generated assets/offhours.ico with 16-256 px sizes")
