print("main start")
local util = require("util")
local shapes = require("shapes")
local util2 = require("util")
print(util == util2, util.version, util.double(21))
print(shapes.area(shapes.rect(3, 4)), util.join({1, 2, 3}, "+"))
print("main end")
return "done"
