"""Render Nexus' existing vector emblem into native installer artwork."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "packaging/artwork"
OUT.mkdir(exist_ok=True)
font = Path("C:/Windows/Fonts/segoeui.ttf")
bold = Path("C:/Windows/Fonts/seguisb.ttf")
def label(draw, pos, text, size, color, weight=False):
    draw.text(pos, text, font=ImageFont.truetype(str(bold if weight else font), size), fill=color)
def emblem(draw, cx, cy, r):
    gold=(231,200,135)
    draw.line([(cx,cy-r),(cx+r,cy),(cx,cy+r),(cx-r,cy),(cx,cy-r)], fill=gold,width=5)
    draw.line([(cx-r*.42,cy+r*.42),(cx-r*.42,cy-r*.42),(cx+r*.42,cy+r*.42),(cx+r*.42,cy-r*.42)],fill=gold,width=5)
img=Image.new("RGB",(480,918)); d=ImageDraw.Draw(img)
for y in range(img.height):
    f=y/img.height
    d.line([(0,y),(480,y)],fill=(int(16+13*f),int(21+15*f),int(28+17*f)))
for r in [140,190,240,290,340]:
    d.line([(240,260-r),(240+r,260),(240,260+r),(240-r,260),(240,260-r)],fill=(41,47,56),width=2)
emblem(d,240,260,95)
label(d,(52,460),"WARFRAME",26,(165,174,188))
label(d,(48,492),"NEXUS",70,(231,200,135),True)
d.line([(52,601),(428,601)],fill=(107,96,72),width=2)
label(d,(52,633),"YOUR NEXT",28,(240,242,244))
label(d,(52,674),"OBJECTIVE — CLOSER.",25,(240,242,244))
label(d,(52,810),"LOCAL COMPANION",20,(165,174,188))
img.save(OUT/"sidebar.png")
small=Image.new("RGB",(128,128),(16,21,28)); emblem(ImageDraw.Draw(small),64,64,43);small.save(OUT/"header.png")
