print(type(nil), type(false), type(0), type(""), type({}), type(print), type(type))
print(tostring(nil), tostring(12), tostring(-0.5))
print(#tostring(12345), tostring(12) .. tostring(34))
local t = {}
t[1] = "a" t[2] = "b" t[4] = "d"
local n = 0
for k, v in pairs(t) do n = n + 1 end
print(n, t[3], t[4])
t[1.0] = "float key"
print(t[1], #"x")
t[2^31] = "big"
print(t[2^31], t[2147483648])
local k = {}
t[k] = "table key"
t[true] = "bool key"
print(t[k], t[true], t[false])
t.x = nil
print(t.x)
local u = {10, 20, 30}
u[#u + 1] = 40
u[#u + 1] = 50
print(#u, u[5])
