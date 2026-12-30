#!/usr/bin/env python3
"""tools/emoji.py NOCTALIA_SOURCE: the emoji list for the launcher, one per line: emoji, name, category (a digit), keywords."""
import json, sys
from pathlib import Path
order = "people animals food travel activity objects symbols flags nature".split()
out = []
for e in json.loads((Path(sys.argv[1]) / "assets/emoji.json").read_text()):
    c = e["emoji"].replace("\ufe0f", "")
    if len(c) == 1:  # the others need several characters joined into one drawing
        out.append(f"{c}\t{e['name']}\t{order.index(e['category'])}\t{' '.join(e['keywords'])}")
p = Path(__file__).resolve().parent.parent / "crates/umbreon-ui/assets/emoji.txt"
p.write_text("\n".join(out) + "\n")
print(len(out), "emoji,", p.stat().st_size, "bytes")
