#!/usr/bin/env python3
"""Bake the Day landscape into a 1200 px WebP and palette-tinted variants.

The previous Day window applied the same feColorMatrix values as an SVG filter.
SVG colour matrices run in linearRGB by default, so this script converts each
pixel from sRGB to linear light, applies the matrix, then converts back.
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "docs" / "design" / "assets" / "Landscape.png"
OUT_DIR = ROOT / "src" / "assets"
TARGET_WIDTH = 1200
WEBP_QUALITY = 72

# Same matrices Day used in the removed SVG filters.
PALE = (
    (0.157, 0.529, 0.053, 0.20),
    (0.170, 0.572, 0.058, 0.19),
    (0.181, 0.608, 0.061, 0.17),
)
MIST = (
    (0.166, 0.558, 0.056, 0.21),
    (0.166, 0.558, 0.056, 0.21),
    (0.168, 0.565, 0.057, 0.21),
)


def srgb_to_linear(channel: float) -> float:
    if channel <= 0.04045:
        return channel / 12.92
    return ((channel + 0.055) / 1.055) ** 2.4


def linear_to_srgb(channel: float) -> float:
    if channel <= 0.0031308:
        return 12.92 * channel
    return 1.055 * (channel ** (1.0 / 2.4)) - 0.055


def apply_matrix(image: Image.Image, matrix: tuple[tuple[float, float, float, float], ...]) -> Image.Image:
    src = image.load()
    out = Image.new("RGB", image.size)
    dest = out.load()
    width, height = image.size
    for y in range(height):
        for x in range(width):
            red, green, blue = src[x, y]
            linear = (
                srgb_to_linear(red / 255.0),
                srgb_to_linear(green / 255.0),
                srgb_to_linear(blue / 255.0),
            )
            converted = []
            for row in matrix:
                value = row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2] + row[3]
                converted.append(max(0, min(255, round(linear_to_srgb(max(0.0, value)) * 255))))
            dest[x, y] = tuple(converted)
    return out


def darkest_percentile(image: Image.Image, pct: float = 1.0) -> tuple[int, int, int]:
    pixels = list(image.get_flattened_data()) if hasattr(image, "get_flattened_data") else list(image.getdata())
    pixels.sort(key=lambda pixel: 0.2126 * pixel[0] + 0.7152 * pixel[1] + 0.0722 * pixel[2])
    index = max(0, int(len(pixels) * pct / 100.0) - 1)
    return pixels[index]


def save_webp(image: Image.Image, path: Path) -> None:
    image.save(path, "WEBP", quality=WEBP_QUALITY, method=6)
    print(f"{path.name}: {path.stat().st_size} bytes {image.size} darkest1%={darkest_percentile(image)}")


def main() -> None:
    source = Image.open(SOURCE).convert("RGB")
    height = round(source.height * TARGET_WIDTH / source.width)
    resized = source.resize((TARGET_WIDTH, height), Image.Resampling.LANCZOS)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    save_webp(resized, OUT_DIR / "Landscape.webp")
    save_webp(apply_matrix(resized, PALE), OUT_DIR / "Landscape-pale.webp")
    save_webp(apply_matrix(resized, MIST), OUT_DIR / "Landscape-mist.webp")


if __name__ == "__main__":
    main()
