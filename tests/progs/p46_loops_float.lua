local s = 0
for x = 0, 1, 0.25 do s = s + x end
print(s)
local c = 0
for x = 1, 0, -0.1 do c = c + 1 end
print(c)
for i = 10, 1, -4 do io = i end
local n = 0
for i = 1, 100000 do n = n + i end
print(n)
local acc = 0
for i = 1, 1000 do acc = acc + i % 7 * (i % 3) end
print(acc)
local f = 0.0
for i = 1, 10 do f = f + 0.1 end
print(f, f == 1.0, math.abs(f - 1.0) < 1e-6)
local keep = {}
for i = 3, 1, -1 do keep[#keep + 1] = i end
print(table.concat(keep, ""))
for i = 1, 3 do local j = i for k = j, 3 do n = n + k end end
print(n)
local total = 0
for a = 1, 5 do for b = a, 5 do for c = b, 5 do total = total + 1 end end end
print(total)
