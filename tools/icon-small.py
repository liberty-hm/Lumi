# python tools/icon-small.py design/icon.png design/small
# Мелкие размеры значка: рисунок до самых краёв и чуть резче, чем при обычном уменьшении
import os, sys
from PIL import Image, ImageFilter
src, out = Image.open(sys.argv[1]).convert('RGBA'), sys.argv[2]
src = src.crop(src.getchannel('A').point(lambda v: 255*(v > 8)).getbbox())
S = max(src.size); box = Image.new('RGBA', (S, S)); box.paste(src, ((S-src.width)//2, (S-src.height)//2))
os.makedirs(out, exist_ok=True)
for n in (16, 20, 24, 30, 32, 36, 40, 48):
    im = box.resize((n, n), Image.LANCZOS); a = im.getchannel('A')
    im = im.convert('RGB').filter(ImageFilter.UnsharpMask(.6, 35, 0)); im.putalpha(a); im.save(f'{out}/{n}.png')
