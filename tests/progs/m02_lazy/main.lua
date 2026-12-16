local g = require("good")
print(g.value, g.name)
local use_broken = false
if use_broken then local b = require("broken") print(b) end
print("lazy ok")
