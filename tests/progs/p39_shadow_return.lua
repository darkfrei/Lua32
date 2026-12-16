local x = "outer"
local function f()
  local x = "inner"
  do local x = "block" end
  return x
end
print(f(), x)
local function find(t, v) for i, e in ipairs(t) do if e == v then return i end end end
print(find({"a", "b", "c"}, "b"), find({"a"}, "z"))
local function classify(n)
  while true do
    if n < 0 then return "neg" end
    if n == 0 then return "zero" end
    return "pos"
  end
end
print(classify(-1), classify(0), classify(1))
local function nested()
  for i = 1, 3 do
    for j = 1, 3 do
      if i * j == 4 then return i, j end
    end
  end
end
print(nested())
local function multi(n)
  if n == 1 then return 1 end
  if n == 2 then return 1, 2 end
  return 1, 2, 3
end
print(multi(1)) print(multi(2)) print(multi(3))
do return print("early return at end of block is fine") end
