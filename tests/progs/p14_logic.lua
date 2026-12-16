print(1 and 2, nil and 2, false and 2, 1 or 2, nil or 2, false or false)
print(nil and nil, nil or nil, false and nil, 0 or 5, "" or 5)
print(not nil, not false, not 0, not "", not not nil)
local function side(tag, v) io_log = (io_log or "") .. tag return v end
local r = side("a", false) and side("b", true)
local r2 = side("c", true) or side("d", true)
print(r, r2, io_log)
local x = nil
local y = x and x.field
print(y)
local t = {}
local v = t.a or t.b or "default"
print(v)
local z = (1 < 2) and "yes" or "no"
print(z)
local w = (1 > 2) and "yes" or "no"
print(w)
print(1 == 1 and 2 == 2, 1 == 1 and 2 == 3, 1 == 2 or 3 == 3, not (1 == 2) and true)
local cond = 5 > 3 and 2 < 1
print(cond)
local m = nil or false
print(m)
local function f(a, b) return a and b or "else" end
print(f(1, 2), f(nil, 2), f(1, nil), f(false, true))
