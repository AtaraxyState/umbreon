#!/usr/bin/env python3
"""Copies the wallpapers in use and the favourites of Noctalia on this computer to a folder, and writes beside them what the
wallpaper panel should know at the start: the theme and the favourites. The installer puts the user's Pictures for %IMAGES%.

  tools/choices.py FOLDER
"""
import shutil, sys, tomllib
from pathlib import Path

out = Path(sys.argv[1])
state = Path.home() / ".local/state/noctalia/settings.toml"
if not state.exists():
    sys.exit("no Noctalia settings here: no wallpapers in the package")
s = tomllib.loads(state.read_text())
theme, wall = s.get("theme", {}), s.get("wallpaper", {})
lines = [f"{key} {value}" for key, value in [
    ("mode", theme.get("mode")), ("source", theme.get("source")), ("builtin", theme.get("builtin")),
    ("wallpaper", theme.get("wallpaper_scheme")), ("community", theme.get("community_palette"))] if value]
stars = wall.get("favorite", [])
used = [s["path"] for s in stars] + [m.get("path") for m in [wall.get("default", {}), wall.get("last", {}), *wall.get("monitors", {}).values()]]
out.mkdir(parents=True, exist_ok=True)
there = set()
for p in dict.fromkeys(p for p in used if p):
    p = Path(p).expanduser()
    if p.is_file() and p.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp", ".bmp"):
        shutil.copyfile(p, out / p.name)
        there.add(p.name)
for f in stars:
    name, source = Path(f["path"]).name, f.get("palette_source", "")
    if name in there:
        palette = f.get({"community": "community_palette", "builtin": "builtin_palette", "wallpaper": "wallpaper_scheme"}.get(source, ""), "")
        lines.append(f"star %IMAGES%\\{name}\t{f.get('theme_mode', '')}\t{source}\t{palette}")
(out / "choices.txt").write_text("\n".join(lines) + "\n")
print(len(there), "wallpapers,", len(stars), "favourites")
