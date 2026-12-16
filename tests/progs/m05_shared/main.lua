counter = 10
require("g1")
print(counter, bump())
bump()
print(counter, other_total)
local g = require("g2")
print(g, shared_name)
print(type(print), type(undefined_here), undefined_here)
local function show() return counter end
counter = counter * 2
print(show(), square(counter))
