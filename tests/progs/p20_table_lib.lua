local t = {}
table.insert(t, "a")
table.insert(t, "b")
table.insert(t, 1, "c")
table.insert(t, 2, "d")
print(table.concat(t, ","), #t)
print(table.remove(t), table.remove(t, 1), table.concat(t, ","), #t)
print(table.remove({}), #t)
print(table.concat({}, ","), table.concat({1, 2, 3}), table.concat({1, 2, 3}, ", "), table.concat({"a", "b", "c"}, "-", 2, 3))
print(table.concat({1.5, 2, "x"}, " "))
print(table.unpack({1, 2, 3}))
print(table.unpack({1, 2, 3}, 2))
print(table.unpack({1, 2, 3}, 2, 3))
print((table.unpack({5, 6})))
local a, b = table.unpack({"x", "y", "z"})
print(a, b)
local q = {}
for i = 1, 10 do table.insert(q, i) end
while #q > 5 do table.remove(q, 1) end
print(table.concat(q, " "))
local r = {1, 2, 3, 4, 5}
table.remove(r, 3)
print(table.concat(r, ","), #r)
table.insert(r, #r + 1, 99)
print(table.concat(r, ","))
