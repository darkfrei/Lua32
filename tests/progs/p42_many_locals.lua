local a1, a2, a3, a4, a5, a6, a7, a8, a9, a10 = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10
local b1, b2, b3, b4, b5 = a1 + a2, a3 * a4, a5 - a6, a7 / a8, a9 // a10
print(a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10)
print(b1, b2, b3, b4, b5)
local function many(p1, p2, p3, p4, p5, p6, p7, p8)
  local l1, l2, l3, l4 = p1 + p2, p3 + p4, p5 + p6, p7 + p8
  return l1 * l2 + l3 * l4, l1, l2, l3, l4
end
print(many(1, 2, 3, 4, 5, 6, 7, 8))
local t = {a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, b1, b2, b3, b4, b5}
print(#t, t[1], t[10], t[15])
print(((((((1 + 2) * 3) - 4) * 5) + 6) * 7) - 8)
print(a1 + (a2 + (a3 + (a4 + (a5 + (a6 + (a7 + (a8 + (a9 + a10)))))))))
