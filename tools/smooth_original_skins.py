#!/usr/bin/env python3
"""Generate antialiased HD textures from the original authored character atlases.
Keep source PNGs byte-for-byte and UVs unchanged; no replacement character art.
Premultiplied alpha interpolation prevents dark fringes around transparent hair.
Integer scaling preserves texture coordinates and reaches at least 512 pixels.
"""
from pathlib import Path
from PIL import Image
import math
r = Path(__file__).resolve().parents[1]/'assets/touhou_little_maid'
src=r/'textures/entity/original_skins'
out=r/'textures/entity/original_skins_hd'
out.mkdir(parents=True,exist_ok=True)
for p in sorted(src.glob('*.png')):
    im=Image.open(p).convert('RGBA')
    scale=max(2,math.ceil(512/max(im.size)))
    size=tuple(n*scale for n in im.size)
    hd=im.convert('RGBa').resize(size,Image.Resampling.BICUBIC).convert('RGBA')
    hd.save(out/p.name,optimize=True)
    assert hd.size == size and im.getchannel('A').getextrema()==hd.getchannel('A').getextrema()
    print(p.name, im.size, '->', hd.size)
