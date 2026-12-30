#!/usr/bin/env python3
"""Sets a drawing (from `cargo run --example shots`) against a photograph of Noctalia.

  tools/compare.py DRAWING.pam PHOTO.png X Y OUT.png [ZOOM_X ZOOM_Y ZOOM_W ZOOM_H]

X, Y: the panel's corner in the photograph; the drawing has 20 px around the panel. OUT holds photograph, drawing and
differences, side by side, or one above the other and enlarged when a part is asked for.
"""
import sys
import numpy as np
from PIL import Image

drawing, photo, x, y, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
raw = open(drawing, "rb").read()
head, body = raw.split(b"ENDHDR\n", 1)
size = dict(l.split(b" ", 1) for l in head.splitlines()[1:] if b" " in l)
w, h = int(size[b"WIDTH"]), int(size[b"HEIGHT"])
d = np.frombuffer(body, np.uint8).reshape(h, w, 4).astype(float)
p = np.pad(np.asarray(Image.open(photo).convert("RGB")).astype(float), ((20, 20), (20, 20), (0, 0)), "edge")[y:y + h, x:x + w]
# The drawing has nothing behind it: put it on what the photograph shows at its corner.
d = d[..., :3] + p[0, 0] * (1 - d[..., 3:] / 255)
diff = np.abs(d - p).max(axis=2)
inside = diff[20:-20, 20:-20]
print(f"differences over 24: {(inside > 24).mean() * 100:.2f} % of the panel, mean {inside.mean():.2f}")
parts = [p, d, np.repeat(np.minimum(diff * 3, 255)[..., None], 3, axis=2)]
if len(sys.argv) > 6:
    a, b, c, e = map(int, sys.argv[6:10])
    parts = [q[b + 20:b + 20 + e, a + 20:a + 20 + c] for q in parts]
    img = Image.fromarray(np.vstack(parts).round().clip(0, 255).astype(np.uint8))
    k = max(1, 1500 // img.width)
    img = img.resize((img.width * k, img.height * k), Image.NEAREST)
else:
    img = Image.fromarray(np.hstack(parts).round().clip(0, 255).astype(np.uint8))
img.save(out)
