-- reference data for the integer and float arithmetic helpers: run with lua32ref
--   lua32ref "$(cat tools/ref/gen_arith.lua)" > tests/data/arith.txt
-- lines: op <tab> args <tab> result. floats are 8 hex digits (bits), nan is the word nan,
-- an error (division by zero) is the letter E, a missing integer is the letter n, booleans are 0 and 1
--   idiv a b | imod a b | shl a n | shr a n          (integers)
--   fdiv a b | fmod a b                              (floats: a // b and a % b)
--   eq_if i f | lt_if i f | le_if i f | lt_fi f i | le_fi f i
--   f2i f                                            (integer value of a float, exact)
math.randomseed(20241218)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local function hx(f) if f ~= f then return 'nan' end return fmt('%08x', B(f)) end
local out = {}
local function line(...) out[#out + 1] = table.concat({ ... }, '\t') end
local function ri() return math.random(0) end
local ints = { 0, 1, -1, 2, -2, 3, -3, 5, -5, 7, -7, 10, -10, 31, 32, 33, -31, -32, -33, 64, -64, 100, 255, 65535, 65536,
  1 << 24, (1 << 24) + 1, -(1 << 24), -(1 << 24) - 1, math.maxinteger, math.maxinteger - 1, math.mininteger,
  math.mininteger + 1, 1 << 30, -(1 << 30), 2147483520, 2147483584, -2147483520 }
local function ranint() if math.random(3) == 1 then return ints[math.random(#ints)] end
  if math.random(2) == 1 then return math.random(-100, 100) end return ri() end
local function try(f, ...) local ok, v = pcall(f, ...) if ok then return tostring(v) end return 'E' end

for _, a in ipairs(ints) do
  for _, b in ipairs(ints) do
    line('idiv', a, b, try(function() return a // b end))
    line('imod', a, b, try(function() return a % b end))
  end
end
for _ = 1, 600 do
  local a, b = ranint(), ranint()
  line('idiv', a, b, try(function() return a // b end))
  line('imod', a, b, try(function() return a % b end))
end
for _, a in ipairs(ints) do
  for _, n in ipairs { -33, -32, -31, -17, -2, -1, 0, 1, 2, 3, 16, 31, 32, 33, math.maxinteger, math.mininteger, math.mininteger + 1 } do line('shl', a, n, a << n); line('shr', a, n, a >> n) end
end
for _ = 1, 300 do
  local a, n = ri(), math.random(-34, 34)
  line('shl', a, n, a << n); line('shr', a, n, a >> n)
end

-- floats for // and %
local specials = { 0.0, -0.0, 1.0, -1.0, 0.5, -2.0, 3.0, -3.0, 5.5, -7.0, 0.1, -0.1, 1 / 0, -1 / 0, 0 / 0,
  3.4028235e38, -1e-45, 16777216.0, 1e10, -123456.789 }
for _, a in ipairs(specials) do
  for _, b in ipairs(specials) do
    line('fdiv', hx(a), hx(b), hx(a // b))
    line('fmod', hx(a), hx(b), hx(a % b))
  end
end
local function ranf()
  local k = math.random(4)
  if k == 1 then return F(ri()) end
  if k == 2 then return (math.random(-1000000, 1000000)) / (1 << math.random(0, 10)) end
  if k == 3 then return F((math.random(110, 150) << 23) | (ri() & 0x7fffff) | ((ri() & 1) << 31)) end
  return specials[math.random(#specials)]
end
for _ = 1, 1000 do
  local a, b = ranf(), ranf()
  line('fdiv', hx(a), hx(b), hx(a // b))
  line('fmod', hx(a), hx(b), hx(a % b))
end

-- int and float comparisons
local fl = { 0.0, -0.0, 1 / 0, -1 / 0, 0 / 0, 2147483648.0, -2147483648.0, 2147483520.0, -2147483520.0, 4294967296.0,
  16777216.0, -16777216.0, 16777218.0, 0.5, -0.5, 1.5, 2.5, 3.4028235e38, -3.4028235e38, 1e-45 }
local function cmp(i, f)
  line('eq_if', i, hx(f), i == f and 1 or 0)
  line('lt_if', i, hx(f), i < f and 1 or 0)
  line('le_if', i, hx(f), i <= f and 1 or 0)
  line('lt_fi', hx(f), i, f < i and 1 or 0)
  line('le_fi', hx(f), i, f <= i and 1 or 0)
end
for k, i in ipairs(ints) do if k % 2 == 1 then for _, f in ipairs(fl) do cmp(i, f) end end end
for _ = 1, 120 do
  local i = ranint()
  local f = i + 0.0 -- rounded to the nearest float
  local b = B(f)
  for d = -2, 2 do cmp(i, F(b + d)) end
  cmp(i, f + 0.5); cmp(i, f - 0.5)
end
for _ = 1, 60 do cmp(ri(), F(ri())) end
-- integer values near 2^24 and 2^31, where the int does not fit the float
for i = (1 << 24) - 2, (1 << 24) + 6 do for _, f in ipairs { 16777216.0, 16777218.0, 16777220.0 } do cmp(i, f); cmp(-i, -f) end end
for i = 2147483647 - 66, 2147483647, 6 do for _, f in ipairs { 2147483520.0, 2147483584.0, 2147483648.0 } do cmp(i, f) end end
for i = -2147483647 - 1, -2147483647 + 66, 6 do for _, f in ipairs { -2147483520.0, -2147483584.0, -2147483648.0 } do cmp(i, f) end end

-- float to integer
for _ = 1, 300 do
  local f = ranf()
  line('f2i', hx(f), tostring(math.tointeger(f) or 'n'))
end
for _ = 1, 300 do
  local f = math.random(-1000, 1000) / (1 << math.random(0, 2))
  line('f2i', hx(f), tostring(math.tointeger(f) or 'n'))
end
for _, f in ipairs(fl) do line('f2i', hx(f), tostring(math.tointeger(f) or 'n')) end
for _, f in ipairs { 2147483520.0, 2147483647.0, -2147483648.0, -2147483904.0, 1e9, -1e9, 8388607.5, 8388608.0 } do
  line('f2i', hx(f), tostring(math.tointeger(f) or 'n'))
end
io.write(table.concat(out, '\n'), '\n')
