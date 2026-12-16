print("a" .. "b", 1 .. 2, 1.5 .. "x", "n" .. 10 .. "m", 2^3 .. "")
print(10 .. "", -5 .. "", 0.1 .. "", 1e20 .. "", (1/3) .. "")
local s = ""
for i = 1, 10 do s = s .. i end
print(s, #s)
local parts = {}
for i = 1, 5 do parts[#parts + 1] = "p" .. i end
print(table.concat(parts, "-"))
local a, b, c = "x", "y", "z"
print(a .. b .. c, a .. (b .. c), (a .. b) .. c)
print("count: " .. #parts .. " items")
local big = ("ab"):rep(50) .. "!"
print(#big)
print(1 .. 2 == "12", "1" .. "2" == "12")
