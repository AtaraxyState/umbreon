#!/bin/sh
# Builds the program and puts together what goes to Windows: dist/umbreon/ and dist/umbreon.zip.
set -e
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-target}
cargo build --offline --release -p umbreon-wm --target x86_64-pc-windows-msvc
out=dist/umbreon
new=dist/.new
rm -rf $new
mkdir -p $new/sounds
cp "$target/x86_64-pc-windows-msvc/release/umbreon.exe" $new/
cp sounds/*.wav $new/sounds/
cp crates/umbreon-config/tests/windows.toml $new/
# The user's own, as they are today on Linux.
cp ~/.config/umbriel/*.toml $new/
# Noctalia's settings, as far as Umbreon has them.
python3 tools/prefs.py >$new/noctalia.toml || rm -f $new/noctalia.toml
python3 tools/choices.py $new/wallpapers || rm -rf $new/wallpapers
crlf() { sed 's/\r$//; s/$/\r/'; }
crlf <tools/GUIDE.txt >$new/GUIDE.txt
printf '@start "" "%%~dp0umbreon.exe" --install\r\n' >$new/Install.bat
{
  cat THIRD-PARTY.md
  for f in licences/*.txt; do
    printf '\n\n======== %s ========\n\n' "$(basename "$f" .txt)"
    cat "$f"
  done
} | crlf >$new/LICENCES.txt
rm -rf $out dist/umbreon.zip
mv $new $out
(cd dist && python3 -m zipfile -c umbreon.zip umbreon)
ls -l $out dist/umbreon.zip
