#!/usr/bin/env python3
"""Makes the fonts and the icon list in crates/umbreon-ui from Noto Sans and Noctalia's icon font.

  tools/fonts.py NOCTALIA_SOURCE [NOTO_FOLDER]

Text: no hinting, no layout tables, kerning flattened into a sorted `kern` table. Icons: those named in Noctalia's shell.
"""
import json, re, struct, sys
from pathlib import Path
from fontTools import subset
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0

noctalia, noto = Path(sys.argv[1]), Path(sys.argv[2] if len(sys.argv) > 2 else "/usr/share/fonts/noto")
ui = Path(__file__).resolve().parent.parent / "crates/umbreon-ui"
RANGES = [(0x20, 0x7E), (0xA0, 0x17F), (0x192, 0x192), (0x218, 0x21B), (0x2C6, 0x2DD), (0x384, 0x3CE), (0x400, 0x45F), (0x490, 0x491),
          (0x1E80, 0x1E85), (0x1EF2, 0x1EF3), (0x2010, 0x2027), (0x2030, 0x203A), (0x2044, 0x2044), (0x2070, 0x208E), (0x20AC, 0x20AC),
          (0x2113, 0x2126), (0x2153, 0x215E), (0x2190, 0x2195), (0x2202, 0x2265), (0xFFFD, 0xFFFD)]
KERNED = [*range(0x21, 0x7F), *range(0xC0, 0x100), 0x152, 0x153, 0x2013, 0x2014, 0x2018, 0x2019, 0x201C, 0x201D, 0x2026]


def cut(path, codes):
    o = subset.Options()
    o.hinting, o.notdef_outline, o.glyph_names, o.layout_features, o.name_IDs = False, True, False, [], [1, 2]
    f = subset.load_font(str(path), o)
    s = subset.Subsetter(o)
    s.populate(unicodes=codes)
    s.subset(f)
    for t in ("GSUB", "GPOS", "GDEF", "FFTM", "gasp", "DSIG", "STAT", "meta"):
        if t in f:
            del f[t]
    f["post"].formatType = 3.0
    return f


def kerning(path):
    """Pairs of the default Latin `kern` feature."""
    f = TTFont(path)
    cmap, gpos = f.getBestCmap(), f["GPOS"].table
    wanted = {i for r in gpos.ScriptList.ScriptRecord if r.ScriptTag in ("latn", "DFLT") for i in r.Script.DefaultLangSys.FeatureIndex}
    lookups = sorted({l for i in wanted if gpos.FeatureList.FeatureRecord[i].FeatureTag == "kern" for l in gpos.FeatureList.FeatureRecord[i].Feature.LookupListIndex})
    tables = []
    for l in lookups:
        for s in gpos.LookupList.Lookup[l].SubTable:
            s = getattr(s, "ExtSubTable", s)
            if s.LookupType == 2:
                tables.append(s)
    out = {}
    names = {c: cmap[c] for c in KERNED if c in cmap}
    for a, ga in names.items():
        for b, gb in names.items():
            for s in tables:
                if ga not in s.Coverage.glyphs:
                    continue
                if s.Format == 1:
                    p = next((p for p in s.PairSet[s.Coverage.glyphs.index(ga)].PairValueRecord if p.SecondGlyph == gb), None)
                    if p is None:
                        continue
                    v = p.Value1
                else:
                    v = s.Class1Record[s.ClassDef1.classDefs.get(ga, 0)].Class2Record[s.ClassDef2.classDefs.get(gb, 0)].Value1
                if v is not None and getattr(v, "XAdvance", 0):
                    out[a, b] = v.XAdvance
                break
    return out


for weight in ("Regular", "Medium", "Bold"):
    src = noto / f"NotoSans-{weight}.ttf"
    f, cmap = cut(src, [c for a, b in RANGES for c in range(a, b + 1)]), None
    cmap = f.getBestCmap()
    k = KernTable_format_0()
    k.version, k.coverage, k.format = 0, 1, 0
    k.kernTable = {(cmap[a], cmap[b]): v for (a, b), v in kerning(src).items() if a in cmap and b in cmap}
    f["kern"] = newTable("kern")
    f["kern"].version, f["kern"].kernTables = 0, [k]
    f.save(ui / f"assets/noto-{weight.lower()}.ttf")
    print(weight, (ui / f"assets/noto-{weight.lower()}.ttf").stat().st_size, "bytes,", len(k.kernTable), "pairs")

f = cut(noto / "NotoSansMono-Regular.ttf", [*range(0x20, 0x7F), *range(0xA0, 0x180), 0x2013, 0x2014, 0x2019, 0x2022, 0x2026, 0x2033, 0x20AC, *range(0x2190, 0x2194)])
f.save(ui / "assets/noto-mono.ttf")
print("Mono", (ui / "assets/noto-mono.ttf").stat().st_size, "bytes")
f = cut(noto / "NotoSansMono-Bold.ttf", [*range(0x20, 0x7F)])
f.save(ui / "assets/noto-mono-bold.ttf")
print("Mono bold", (ui / "assets/noto-mono-bold.ttf").stat().st_size, "bytes")

names = json.loads((noctalia / "lib/assets/fonts/tabler.json").read_text())
aliases = dict(re.findall(r'\{"([a-z0-9-]+)", "([a-z0-9-]+)"\}', (noctalia / "lib/render/text/glyph_registry.cpp").read_text()))
used = set(aliases)
for folder in ("src/shell", "src/launcher", "src/system", "src/notification", "src/capture", "lib/ui"):
    for p in [*(noctalia / folder).rglob("*.cpp"), *(noctalia / folder).rglob("*.h")]:
        if any(x in p.parts for x in ("settings", "setup_wizard", "greeter", "test")):
            continue
        used |= {n for n in re.findall(r'"([a-z0-9]+(?:-[a-z0-9]+)*)"', p.read_text()) if n in names}
used |= set("folder-open pencil brand-openai robot movie disc books server music device-tv album download list-details keyboard mouse volume wifi-0 wifi-1 wifi-2 wifi network-off network "
            "layout-grid calculator mood-smile app-window category sparkles battery-0 battery-1 battery-2 battery-3 battery-4 battery-charging "
            "adjustments-horizontal paint layout-bottombar rocket message-circle stack-2 map-pin link crop-3-2 box menu-2 cube grip-horizontal battery-exclamation ethernet ethernet-off wifi wifi-0 wifi-1 wifi-2 wifi-3 wifi-exclamation microphone microphone-mute access-point shield-check shield-lock router cloud history screenshot".split()) & (set(names) | set(aliases))
code = {n: int(names[aliases.get(n, n)]["codepoint"][2:], 16) for n in used if aliases.get(n, n) in names}
f = cut(noctalia / "lib/assets/fonts/noctalia-tabler.ttf", sorted(set(code.values())))
f.save(ui / "assets/icons.ttf")
lines = [f"pub const {n.upper().replace('-', '_') if not n[0].isdigit() else '_' + n.upper().replace('-', '_')}: char = '\\u{{{c:x}}}';" for n, c in sorted(code.items())]
(ui / "src/icons.rs").write_text("//! Icon names, as in Noctalia. Made by tools/fonts.py.\n#![allow(dead_code)]\n" + "\n".join(lines) + "\n")
print("icons", (ui / "assets/icons.ttf").stat().st_size, "bytes,", len(code), "names")
