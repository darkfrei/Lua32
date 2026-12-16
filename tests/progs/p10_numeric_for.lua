for i = 1, 3 do io = i end
local function run(a, b, c)
  local s = ""
  if c then
    for i = a, b, c do s = s .. i .. " " end
  else
    for i = a, b do s = s .. i .. " " end
  end
  print(s)
end
run(1, 5)
run(5, 1)
run(5, 1, -1)
run(1, 10, 3)
run(10, 1, -3)
run(1, 0)
run(3, 3)
run(1.0, 3)
run(1, 3.5)
run(0.5, 2.5, 0.5)
run(1, 2, 0.25)
run(3, 1, -0.5)
run(-3, -1)
run(2147483646, 2147483647)
run(-2147483647, -2147483648, -1)
run(1, math.huge, 1000000000)
run(1, 3, 100)
local n = 0
for i = 1, 3 do for j = 1, 3 do n = n + i * j end end
print(n)
for i = 3, 1 do print("never") end
local lim = 3
for i = 1, lim do lim = 10 end
print(lim)
for i = 1, 3 do local x = i * 2 if x == 4 then break end print(x) end
