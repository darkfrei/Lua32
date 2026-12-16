local i = 0
while i < 5 do i = i + 1 if i == 3 then goto_skip = true end end
print(i, goto_skip)
local n = 0
repeat local k = n * 2 n = n + 1 until k >= 6
print(n)
local s = 0
while true do s = s + 1 if s > 100 then break end end
print(s)
local c = 0
repeat c = c + 1 if c == 5 then break end until false
print(c)
local out = {}
for a = 1, 3 do
  for b = 1, 3 do
    if b == 2 then break end
    out[#out + 1] = a * 10 + b
  end
end
print(table.concat(out, " "))
local w = 10
while w > 0 do w = w - 3 end
print(w)
do
  local j = 0
  repeat
    local done = j >= 3
    j = j + 1
  until done
  print(j)
end
local t = {}
local m = 1
while m <= 4 do t[m] = m * m m = m + 1 end
print(table.concat(t, ","))
