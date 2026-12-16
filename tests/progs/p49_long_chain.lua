local s = ""
for i = 1, 30 do s = s .. string.char(96 + i % 26 + 1) end
print(s)
local x = 1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10 + 11 + 12 + 13 + 14 + 15 + 16 + 17 + 18 + 19 + 20
print(x)
local y = "a" .. "b" .. "c" .. "d" .. "e" .. "f" .. "g" .. "h" .. "i" .. "j" .. "k" .. "l" .. "m" .. "n" .. "o" .. "p" .. "q" .. "r" .. "s" .. "t"
print(y, #y)
local z = 1 .. 2 .. 3 .. 4 .. 5 .. 6 .. 7 .. 8 .. 9 .. 10 .. 11 .. 12 .. 13 .. 14 .. 15 .. 16 .. 17 .. 18 .. 19 .. 20 .. 21 .. 22 .. 23 .. 24 .. 25 .. 26 .. 27 .. 28
print(z)
local ok = true and true and true and true and true and true and true and true and true and "last"
print(ok)
local alt = nil or nil or nil or nil or nil or nil or nil or nil or nil or "end"
print(alt)
local a = {1}
local d = a[1] + a[1] * a[1] - a[1] // a[1] + a[1] % 2 ^ 2
print(d)
