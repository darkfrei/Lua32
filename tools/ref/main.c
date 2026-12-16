/* tiny runner: runs the lua text given as the first argument */
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include <stdio.h>
int main(int argc, char **argv) {
  lua_State *L = luaL_newstate();
  luaL_openlibs(L);
  if (argc > 1 && luaL_dostring(L, argv[1])) { printf("error: %s\n", lua_tostring(L, -1)); return 1; }
  lua_close(L);
  return 0;
}
