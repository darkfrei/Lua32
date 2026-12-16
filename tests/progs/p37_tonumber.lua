print(tonumber("10"), tonumber("10.5"), tonumber("-3"), tonumber("0x10"), tonumber("1e3"), tonumber("  7  "))
print(tonumber(nil), tonumber({}), tonumber(true), tonumber(12), tonumber(1.5))
print(tonumber("2147483647"), tonumber("2147483648"), tonumber("-2147483648"), tonumber("-2147483649"))
print(tonumber("0xffffffff"), tonumber("0x7fffffff"), tonumber("1e"), tonumber("e1"), tonumber("--1"))
print(tostring(1), tostring(-1.5), tostring(1e20), tostring(2^31), tostring(true), tostring(false), tostring(nil))
print(tostring("a") == "a", tostring(12) == "12", tostring(0.1) == "0.1")
print(type(tostring(print)), type(tostring({})) == "string")
print(10 == tonumber("10"), "10" == tostring(10), 10 .. "" == "10")
local n = 0
for _, s in ipairs({"1", "2", "3", "x", "4"}) do local v = tonumber(s) if v then n = n + v end end
print(n)
print(assert(1 == 1), assert("v", "msg"), assert(10))
