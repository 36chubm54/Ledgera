"""Pack the PNGs that build-assets.js renders into a multi-size Windows .ico."""

import sys

from PIL import Image

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]

out_dir = sys.argv[1]
images = [Image.open(f"{out_dir}/icon-{size}.png").convert("RGBA") for size in SIZES]
images[-1].save(
    f"{out_dir}/ledgera.ico",
    sizes=[image.size for image in images],
    append_images=images[:-1],
)
