local ok = assert(true, "never")
print(ok)
local v1, v2 = assert(5, "msg")
print(v1, v2)
local function check(x) assert(x > 0, "x must be positive") return x end
print(check(3))
local function safe_div(a, b) if b == 0 then return nil, "division by zero" end return a / b end
print(safe_div(6, 3))
print(safe_div(1, 0))
local r, e = safe_div(1, 0)
print(r == nil, e)
