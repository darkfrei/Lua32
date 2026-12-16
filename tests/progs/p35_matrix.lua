local function zero(i, j) return 0 end
local function mat(n, f) local m = {} for i = 1, n do m[i] = {} for j = 1, n do m[i][j] = f(i, j) end end return m end
local function mul(a, b, n)
  local c = mat(n, zero)
  for i = 1, n do for j = 1, n do
    local s = 0
    for k = 1, n do s = s + a[i][k] * b[k][j] end
    c[i][j] = s
  end end
  return c
end
local function ident(i, j) if i == j then return 1 end return 0 end
local function seq(i, j) return (i - 1) * 3 + j end
local a = mat(3, seq)
local id = mat(3, ident)
local p = mul(a, id, 3)
local q = mul(a, a, 3)
for i = 1, 3 do print(table.concat(q[i], " ")) end
print(p[2][2] == a[2][2], q[3][3])
local tr = 0
for i = 1, 3 do tr = tr + q[i][i] end
print(tr)
