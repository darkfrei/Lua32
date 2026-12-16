local x = 1
do
  local x = 2
  print(x)
  do local x = 3 print(x) end
  print(x)
end
print(x)
local function f() local x = 10 return x + 1 end
print(f(), x)
local y = x
local x = y + 100
print(x, y)
for i = 1, 2 do local i = i * 10 print(i) end
local a, b, c = 1, 2
print(a, b, c)
local d, e = (function() return 5, 6 end)()
print(d, e)
