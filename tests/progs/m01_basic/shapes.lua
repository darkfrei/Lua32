print("loading shapes")
local util = require("util")
local shapes = {}
function shapes.rect(w, h) return {w = w, h = h} end
function shapes.area(r) return util.double(r.w * r.h) // 2 end
return shapes
