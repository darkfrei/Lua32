print("loading util")
local util = {}
function util.double(x) return x * 2 end
function util.join(t, sep) return table.concat(t, sep) end
util.version = "1.0"
return util
