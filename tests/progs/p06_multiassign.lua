local a, b, c = 1, 2, 3
a, b = b, a
print(a, b, c)
a, b, c = c, a, b
print(a, b, c)
local t = {1, 2, 3}
local i = 1
i, t[i] = i + 1, 20
print(i, t[1], t[2])
t[1], t[2], t[3] = t[3], t[1], t[2]
print(t[1], t[2], t[3])
local x, y, z = 1
print(x, y, z)
x, y = 1, 2, 3
print(x, y)
g1, g2 = 10, 20
g1, g2 = g2, g1
print(g1, g2)
local q = {}
q.a, q.b = 1, 2
q.a, q.b = q.b, q.a
print(q.a, q.b)
