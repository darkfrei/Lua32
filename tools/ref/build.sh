#!/bin/sh
# builds lua32ref: real lua 5.4 in its 32 bit mode (LUA_32BITS), the reference for tests/data.
# usage: tools/ref/build.sh <lua-5.4 source dir> <output binary>
# the source comes with the crate lua-src (cargo fetch in any project that uses mlua) or lua.org
set -e
SRC=$1; OUT=$2
W=$(mktemp -d)
cp "$SRC"/*.c "$SRC"/*.h "$W"/
sed -i 's/^#define LUA_32BITS\t0/#define LUA_32BITS\t1/' "$W/luaconf.h"
grep -qE '^#define LUA_32BITS[[:space:]]+1' "$W/luaconf.h"
rm -f "$W/lua.c" "$W/luac.c" "$W/onelua.c"
gcc -O2 -w -I"$W" -o "$OUT" "$(dirname "$0")/main.c" "$W"/*.c -lm
rm -rf "$W"
