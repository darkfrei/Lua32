local grid = {}
for y = 1, 4 do
  grid[y] = {}
  for x = 1, 4 do grid[y][x] = (y - 1) * 4 + x end
end
print(grid[2][3], grid[4][4], #grid, #grid[1])
local sum = 0
for y = 1, 4 do for x = 1, 4 do sum = sum + grid[y][x] end end
print(sum)
local tree = {value = 1, children = {{value = 2, children = {}}, {value = 3, children = {{value = 4, children = {}}}}}}
local function total(n) local s = n.value for _, c in ipairs(n.children) do s = s + total(c) end return s end
print(total(tree))
local function depth(n) local d = 0 for _, c in ipairs(n.children) do local cd = depth(c) if cd > d then d = cd end end return d + 1 end
print(depth(tree))
local t = {a = {b = {c = {d = "deep"}}}}
print(t.a.b.c.d, t["a"]["b"].c["d"])
t.a.b.c.d = "changed"
t.a.x = 5
print(t.a.b.c.d, t.a.x)
local matrix = {{1, 2}, {3, 4}}
local tr = {{matrix[1][1], matrix[2][1]}, {matrix[1][2], matrix[2][2]}}
print(tr[1][1], tr[1][2], tr[2][1], tr[2][2])
local same = {}
local ref = same
ref.k = 1
print(same.k, same == ref)
