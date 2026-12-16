local max, min = math.maxinteger, math.mininteger
print(max, min, max + 1, min - 1, max * 2, min * min, -min)
print(max // -1, min // -1, min % -1, max % 2)
print(2147483647 + 1, -2147483648 - 1, 65536 * 65536, 46341 * 46341)
local x = 1
for i = 1, 40 do x = x * 3 end
print(x)
local h = 5381
for c in ipairs({1, 2, 3}) do h = h * 33 + c end
print(h)
local f = 1
for i = 1, 15 do f = f * i end
print(f)
print(1 << 31, 1 << 30, (1 << 31) - 1, -(1 << 31), 5 // 0.0, -5 // 0.0)
print(2147483648, -2147483648, 4294967296, 2147483647.0)
print(math.abs(min), math.abs(max), min == -min)
print(0x7fffffff, 0x80000000, 0xffffffff, 0x100000000)
print(100000 * 100000, 100000 * 100000.0)
