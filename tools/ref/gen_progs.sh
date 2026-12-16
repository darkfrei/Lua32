#!/bin/sh
# regenerates the expected output of every test program with real Lua 5.4 in 32 bit mode.
#   tests/progs/NAME.lua            one file; the output goes to NAME.expected
#   tests/progs/NAME/main.lua       several files (require); the output goes to NAME.expected
# usage: tools/ref/gen_progs.sh   (REF=/path/to/lua32ref, built by tools/ref/build.sh)
REF=${REF:-/home/claude/ref/lua32ref}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT/tests/progs" || exit 1
for f in *.lua; do
  "$REF" "$(cat "$f")" > "${f%.lua}.expected"
done
for d in */; do
  d=${d%/}
  # package.path on the same first line, so line numbers stay the same
  (cd "$d" && "$REF" "package.path='./?.lua';$(cat main.lua)") > "$d.expected"
done
echo "done: $(ls ./*.expected | wc -l) expected files"
if grep -l '^error' ./*.expected; then echo "WARNING: the files above contain an error"; fi
