"""The user's Noctalia settings, as far as Umbreon has them too: noctalia.toml for Windows.

    python3 tools/prefs.py [~/.config/noctalia/settings.toml …] > noctalia.toml

What a file of Linux cannot mean on Windows (folders, commands, plugins) is left out, and so is what is on a bar but not in
Umbreon. The theme is not in it: `choices.py` takes that.
"""
import json
import os
import re
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TABLE = open(os.path.join(ROOT, "crates/umbreon-ui/src/prefs.rs"), encoding="utf-8").read()
ENTRY = re.compile(r'^ +\w+ (Here|Elsewhere) "([\w.-]+)", "[^"]*", "(?:[^"\\]|\\.)*", (.*);$', re.M)
KNOWN = {path: kind for kept, path, kind in ENTRY.findall(TABLE) if kept == "Here"}
WIDGETS = set(re.findall(r'^    \("([\w-]+)", icons::', TABLE.split("pub const WIDGETS")[1].split("];")[0], re.M))


def flat(table, before=""):
    for key, value in table.items():
        if isinstance(value, dict):
            yield from flat(value, f"{before}{key}.")
        else:
            yield before + key, value


def text(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, list):
        return "[" + ", ".join(text(v) for v in value) + "]"
    return json.dumps(value, ensure_ascii=False)


def main():
    state = os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state")
    files = sys.argv[1:] or [os.path.expanduser("~/.config/noctalia/config.toml"), os.path.join(state, "noctalia/settings.toml")]
    kept, left = {}, []
    for f in files:
        if not os.path.exists(f):
            continue
        with open(f, "rb") as f:
            for path, value in flat(tomllib.load(f)):
                kind = KNOWN.get(path)
                if not kind or "Kind::Folder" in kind:
                    left.append(path)
                    continue
                if "Kind::Lane" in kind:
                    left += [f"{path}: {w}" for w in value if w not in WIDGETS]
                    value = [w for w in value if w in WIDGETS]
                kept[path] = value
    tables = {}
    for path, value in kept.items():
        table, key = path.rsplit(".", 1)
        tables.setdefault(table, []).append(f"{key} = {text(value)}")
    print("# Les réglages de Noctalia sous Linux, ceux qu'Umbreon a aussi.")
    for table in sorted(tables):
        print(f"\n[{table}]")
        print("\n".join(tables[table]))
    print(f"{len(kept)} réglages repris, {len(left)} laissés", file=sys.stderr)


main()
