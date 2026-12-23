"""The article cover: pages going round a loop, a crab checking them, one leaving as a book. No text."""
import hashlib, math, os
from PIL import Image, ImageDraw
S = 2; W, H = 1376 * S, 578 * S
PAPER, INK, BLUE, ORANGE, GREY, WHITE = "#f6f1e7", "#2b2f36", "#2f6fdb", "#e2622b", "#c9c1b2", "#ffffff"
im = Image.new("RGB", (W, H), PAPER); d = ImageDraw.Draw(im)
s = lambda *v: [x * S for x in v]
cx, cy, rx, ry = 520, 289, 330, 190
d.ellipse(s(cx - rx - 26, cy - ry - 26, cx + rx + 26, cy + ry + 26), fill=GREY)
d.ellipse(s(cx - rx + 26, cy - ry + 26, cx + rx - 26, cy + ry - 26), fill=PAPER)
for k in range(48):  # belt marks
    a = 2 * math.pi * k / 48; c, n = math.cos(a), math.sin(a)
    d.line(s(cx + (rx - 20) * c, cy + (ry - 20) * n, cx + (rx + 20) * c, cy + (ry + 20) * n), fill=PAPER, width=3 * S)
d.rounded_rectangle(s(cx + rx, cy - 26, 1130, cy + 26), 10 * S, fill=GREY)  # exit belt
def page(x, y, ang, mark):
    p = Image.new("RGBA", (120 * S, 150 * S), (0, 0, 0, 0)); q = ImageDraw.Draw(p)
    q.rounded_rectangle(s(14, 10, 106, 138), 7 * S, fill=WHITE, outline=INK, width=4 * S)
    for i, w in enumerate((60, 66, 50, 62)):
        q.line(s(28, 34 + i * 18, 28 + w, 34 + i * 18), fill=GREY, width=6 * S)
    q.ellipse(s(76, 106, 98, 128), fill=mark)
    p = p.rotate(ang, expand=True, resample=Image.BICUBIC)
    im.paste(p, (int(x * S - p.width / 2), int(y * S - p.height / 2)), p)
page(cx - 215, cy - 150, 18, ORANGE); page(cx + 60, cy - 192, -4, ORANGE)
page(cx - 260, cy + 128, -20, ORANGE); page(cx + 265, cy - 118, -28, ORANGE)
page(970, cy - 48, 5, BLUE)
# crab
bx, by = cx, cy + 45
for side in (-1, 1):
    for i in range(3):
        x0 = bx + side * (62 + i * 6); y0 = by + 14 + i * 16
        d.line(s(x0, y0, x0 + side * 46, y0 + 4 + i * 8, x0 + side * 60, y0 + 34 + i * 8), fill=ORANGE, width=11 * S, joint="curve")
    d.line(s(bx + side * 70, by - 14, bx + side * 112, by - 58), fill=ORANGE, width=15 * S)
    d.line(s(bx + side * 26, by - 40, bx + side * 28, by - 78), fill=ORANGE, width=9 * S)
d.ellipse(s(bx - 92, by - 52, bx + 92, by + 62), fill=ORANGE)
for side in (-1, 1):
    ex, ey = bx + side * 28, by - 84
    d.ellipse(s(ex - 17, ey - 17, ex + 17, ey + 17), fill=WHITE, outline=INK, width=3 * S)
    d.ellipse(s(ex - 1, ey - 8, ex + 13, ey + 6), fill=INK)
d.arc(s(bx - 26, by - 8, bx + 26, by + 28), 20, 160, fill=INK, width=5 * S)
d.pieslice(s(bx - 152, by - 108, bx - 88, by - 44), -40, 260, fill=ORANGE)  # left claw
d.ellipse(s(bx + 88, by - 100, bx + 140, by - 48), fill=ORANGE)  # right claw holds the glass
d.line(s(bx + 116, by - 72, bx + 150, by - 118), fill=INK, width=13 * S)
d.ellipse(s(bx + 132, by - 196, bx + 218, by - 110), fill="#dbe7fb", outline=INK, width=10 * S)
# book
d.rounded_rectangle(s(1098, 158, 1278, 420), 12 * S, fill=INK)
d.rectangle(s(1112, 392, 1270, 410), fill=WHITE)
d.rounded_rectangle(s(1092, 150, 1270, 396), 12 * S, fill=BLUE)
d.rectangle(s(1092, 150, 1116, 396), fill="#2456ad")
d.rounded_rectangle(s(1142, 196, 1244, 212), 6 * S, fill=PAPER); d.rounded_rectangle(s(1142, 226, 1214, 238), 5 * S, fill="#9dbcf0")
im = im.resize((1376, 578), Image.LANCZOS)
here = os.path.dirname(os.path.abspath(__file__)); tmp = os.path.join(here, "devto-cover.jpg")
im.save(tmp, quality=92)
name = "devto-cover.%s.jpg" % hashlib.sha256(open(tmp, "rb").read()).hexdigest()[:8]
os.replace(tmp, os.path.join(here, name)); print(name)
