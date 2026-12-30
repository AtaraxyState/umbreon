#!/usr/bin/env python3
"""The colours our code takes from pictures, set against those of the real Noctalia: taken.py PROGRAM PICTURE.png..."""
import json, subprocess, sys, tempfile, os
from concurrent.futures import ThreadPoolExecutor
from PIL import Image

NAMES = """primary on_primary primary_container on_primary_container secondary on_secondary secondary_container on_secondary_container
tertiary on_tertiary error on_error surface on_surface on_surface_variant surface_container_low surface_container outline_variant hover on_hover""".split()
program, pictures = sys.argv[1], sys.argv[2:]


def real(a):
    file, scheme = a
    out = subprocess.run(["noctalia", "theme", file, "--scheme", scheme, "--both"], capture_output=True, text=True).stdout
    return a, json.loads(out)


def ours(file):
    with tempfile.NamedTemporaryFile(suffix=".ppm") as t:
        Image.open(file).convert("RGB").save(t.name)
        out = subprocess.run([program, t.name], capture_output=True, text=True)
    if out.returncode:
        sys.exit(out.stderr)
    return [l.split()[1:] for l in out.stdout.splitlines()]


with ThreadPoolExecutor(6) as pool:
    mine = dict(zip(pictures, pool.map(ours, pictures)))
    schemes = sorted({l[0] for l in mine[pictures[0]]})
    theirs = dict(pool.map(real, [(p, s) for p in pictures for s in schemes]))
same = bad = 0
for p in pictures:
    for scheme, mode, *colours in mine[p]:
        want = [theirs[p, scheme][mode][n].lstrip("#").lower() for n in NAMES]
        wrong = [f"{n} {a} != {b}" for n, a, b in zip(NAMES, colours, want) if a != b]
        same += len(NAMES) - len(wrong)
        bad += len(wrong)
        if wrong:
            print(os.path.basename(p), scheme, mode, len(wrong), "|", "; ".join(wrong[:3]))
print(f"{same} the same, {bad} not")
