"""Read optional stock editor thumbnails from a local KSP 1 installation."""

from hashlib import sha256

from .config import base_variant_index


def _source(game_data, cfg, part):
    # KSP replaces underscores in internal part names with dots. Numbered
    # thumbnails follow the variant order, including nonzero base variants.
    stem = part.get("name").replace("_", ".") + "_icon"
    if "/" in stem or "\\" in stem:
        raise ValueError("invalid thumbnail name")
    variants = next((m for m in part.nodes("MODULE") if m.get("name") == "ModulePartVariants"), None)
    suffixes = (str(base_variant_index(variants)), "") if variants else ("",)
    # Some parts keep @thumbs beside their configuration instead of at Parts/.
    for directory in cfg.parents:
        for suffix in suffixes:
            path = directory / "@thumbs" / f"{stem}{suffix}.png"
            if path.is_file() and path.resolve().is_relative_to(game_data):
                return path
        if directory.name == "Parts":
            break
    raise ValueError("missing thumbnail")


def bake_thumbnail(game_data, cfg, part, output, fields, result):
    from PIL import Image

    result["thumbnail"] = None
    try:
        source = _source(game_data, cfg, part)
        with Image.open(source, formats=["PNG"]) as image:
            if max(image.size) > 2048:
                raise ValueError("oversized thumbnail")
            rgba = image.convert("RGBA")
        bounds = rgba.getchannel("A").getbbox()
        if bounds is None:
            raise ValueError("empty thumbnail")
        # Crop off-centre icons first. Pillow resamples RGBA with premultiplied
        # alpha, then restores straight alpha for the top-down UI texture.
        icon = rgba.crop(bounds)
        scale = 120 / max(icon.size)
        size = tuple(max(1, round(length * scale)) for length in icon.size)
        tile = Image.new("RGBA", (128, 128))
        tile.paste(icon.resize(size, Image.Resampling.LANCZOS),
                   tuple((128 - length) // 2 for length in size))
    except (OSError, SyntaxError, ValueError, Image.DecompressionBombError) as error:
        result["notes"].append(f"thumbnail skipped ({error})")
        return

    pixels = tile.tobytes()
    name = f"models/{sha256(pixels).hexdigest()[:16]}.thumb"
    path = output / name
    if path.exists() and path.read_bytes() != pixels:
        raise ValueError("thumbnail ID collision")
    path.write_bytes(pixels)
    fields["thumbnail"] = name
    result["thumbnail"] = source.relative_to(game_data).as_posix()
