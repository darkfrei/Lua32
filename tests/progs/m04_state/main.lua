local c = require("counter")
local a = require("a")
print(c.n, a.read())
c.inc()
print(a.read(), require("counter").n)
local list = {}
for i = 1, 3 do list[i] = require("counter").inc() end
print(table.concat(list, ","))
