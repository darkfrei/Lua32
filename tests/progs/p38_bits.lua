print(5 & 3, 5 | 3, 5 ~ 3, ~5, ~0, ~-1)
print(1 << 0, 1 << 1, 1 << 10, 1 << 30, 1 << 31, 1 << 32, 1 << 100)
print(256 >> 4, 255 >> 1, -1 >> 1, -1 >> 31, -1 >> 32, 1 >> -1, 1 << -1)
print(0xF0 & 0x3C, 0xF0 | 0x0F, 0xFF ~ 0x0F, 0xFFFF0000 & 0xFF00FF00)
print(3.0 & 1, 2.0 | 1, 8 >> 1.0)
local flags = 0
flags = flags | 1
flags = flags | 4
print(flags, flags & 4 ~= 0, flags & 2 ~= 0)
flags = flags & ~1
print(flags)
local function popcount(n) local c = 0 while n ~= 0 do c = c + (n & 1) n = n >> 1 end return c end
print(popcount(0), popcount(255), popcount(0x12345678), popcount(-1))
local x = 0x12345678
print((x >> 24) & 0xff, (x >> 16) & 0xff, (x >> 8) & 0xff, x & 0xff)
print(1 << 4 | 1, 1 | 1 << 4, 6 & 3 << 1)
