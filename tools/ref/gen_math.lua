-- reference data for the float functions: run with lua32ref (the c library of this machine
-- gives the results, they may differ from another libm in the last bit)
--   lua32ref "$(cat tools/ref/gen_math.lua)" > tests/data/math.txt
-- lines: name <tab> argument bits <tab> (second argument bits <tab>) result bits, 8 hex digits,
-- nan is the word nan. names: floor ceil trunc sqrt sin cos tan exp ln (one argument),
-- fmod pow (two arguments; pow is a ^ b)
math.randomseed(20241220)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local function hx(f) if f ~= f then return 'nan' end return fmt('%08x', B(f)) end
local out = {}
local function ri() return math.random(0) end
local function one(name, fn, x) out[#out + 1] = name .. '\t' .. hx(x) .. '\t' .. hx(fn(x)) end
local function two(name, fn, x, y) out[#out + 1] = name .. '\t' .. hx(x) .. '\t' .. hx(y) .. '\t' .. hx(fn(x, y)) end
local INF, NAN = 1 / 0, 0 / 0
local specials = { 0.0, -0.0, INF, -INF, NAN, 1.0, -1.0, 0.5, -0.5, 1e-45, -1e-45, 1.17549435e-38, 3.4028235e38, -3.4028235e38,
  2.0, 3.0, 10.0, 1.5707964, 3.1415927, 6.2831855, 100.0, 1e10, 1e30, 88.72283, 88.72284, -87.3, -103.9, -104.0, 16777216.0 }

local fns = {
  floor = function(x) return math.floor(x) + 0.0 end,
  ceil = function(x) return math.ceil(x) + 0.0 end,
  trunc = function(x) if x >= 0 then return math.floor(x) + 0.0 end return math.ceil(x) + 0.0 end,
  sqrt = math.sqrt, sin = math.sin, cos = math.cos, tan = math.tan, exp = math.exp, ln = math.log,
}
-- uniform in [a, b]
local function uni(a, b) return a + (b - a) * math.random() end
local function bitsf(elo, ehi) -- random float with a binary exponent in [elo, ehi]
  return F(((math.random(elo + 127, ehi + 127)) << 23) | (ri() & 0x7fffff) | ((ri() & 1) << 31))
end
local function posf(elo, ehi) return F(((math.random(elo + 127, ehi + 127)) << 23) | (ri() & 0x7fffff)) end

for _, n in ipairs { 'floor', 'ceil', 'trunc' } do
  for _, x in ipairs(specials) do one(n, fns[n], x) end
  for _ = 1, 150 do one(n, fns[n], bitsf(-30, 31)) end
  for _ = 1, 150 do one(n, fns[n], math.random(-2000, 2000) / (1 << math.random(0, 4))) end
  for _ = 1, 20 do one(n, fns[n], F(ri() & 0x7fffff)) end
end
for _, x in ipairs(specials) do one('sqrt', fns.sqrt, x) end
for _ = 1, 600 do one('sqrt', fns.sqrt, posf(-126, 127)) end
for _ = 1, 100 do one('sqrt', fns.sqrt, F(ri() & 0x7fffff)) end
for _ = 1, 300 do one('sqrt', fns.sqrt, uni(0, 100)) end
for i = 0, 100 do one('sqrt', fns.sqrt, i + 0.0); one('sqrt', fns.sqrt, i * i + 0.0) end
for _ = 1, 100 do one('sqrt', fns.sqrt, -posf(-126, 127)) end

for _, n in ipairs { 'sin', 'cos', 'tan' } do
  local fn = fns[n]
  for _, x in ipairs(specials) do one(n, fn, x); one(n, fn, -x) end
  for _ = 1, 700 do one(n, fn, uni(-10, 10)) end
  for _ = 1, 350 do one(n, fn, uni(-1000, 1000)) end
  for _ = 1, 350 do one(n, fn, bitsf(-30, 127)) end
  for _ = 1, 120 do one(n, fn, bitsf(-126, -12)) end
  -- near multiples of pi/2
  for _ = 1, 150 do
    local k = math.random(1, 2000000)
    local x = k * 1.5707963267948966
    local b = B(x)
    for d = -1, 1 do one(n, fn, F(b + d)) end
  end
end
for _ = 1, 1400 do one('exp', fns.exp, uni(-20, 20)) end
for _ = 1, 400 do one('exp', fns.exp, uni(-104, 89)) end
for _ = 1, 300 do one('exp', fns.exp, bitsf(-40, 7)) end
for _, x in ipairs(specials) do one('exp', fns.exp, x); one('exp', fns.exp, -x) end
for x = -104, 89 do one('exp', fns.exp, x + 0.0) end
for _ = 1, 700 do one('ln', fns.ln, posf(-126, 127)) end
for _ = 1, 400 do one('ln', fns.ln, uni(0.01, 20)) end
for _ = 1, 300 do one('ln', fns.ln, 1 + uni(-0.01, 0.01)) end
for _ = 1, 100 do one('ln', fns.ln, F(ri() & 0x7fffff)) end
for _, x in ipairs(specials) do one('ln', fns.ln, x); one('ln', fns.ln, -x) end
for i = 0, 50 do one('ln', fns.ln, i + 0.0) end

local function fm(a, b) return math.fmod(a, b) end
for _, x in ipairs(specials) do for _, y in ipairs(specials) do two('fmod', fm, x, y) end end
for _ = 1, 400 do two('fmod', fm, bitsf(-20, 40), bitsf(-20, 40)) end
for _ = 1, 300 do two('fmod', fm, uni(-100, 100), uni(-10, 10)) end
for _ = 1, 150 do two('fmod', fm, F(ri()), F(ri() & 0x7fffff)) end
for _ = 1, 150 do two('fmod', fm, bitsf(0, 120), bitsf(-126, 0)) end

local function pw(a, b) return a ^ b end
for _, x in ipairs(specials) do for _, y in ipairs(specials) do two('pow', pw, x, y) end end
for _, x in ipairs { 0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 2.0, -2.0, 3.0, INF, -INF, NAN } do
  for _, y in ipairs { 0.0, -0.0, 1.0, -1.0, 3.0, -3.0, 2.0, -2.0, 0.5, -0.5, 4.0, 16777216.0, 16777217.0, 1e30, INF, -INF, NAN } do two('pow', pw, x, y) end
end
for _ = 1, 700 do two('pow', pw, uni(0.01, 100), uni(-10, 10)) end
for _ = 1, 300 do two('pow', pw, posf(-30, 30), uni(-5, 5)) end
for _ = 1, 400 do two('pow', pw, uni(-20, 20), math.random(-12, 12) + 0.0) end
for _ = 1, 300 do two('pow', pw, math.random(1, 100) + 0.0, math.random(0, 20) + 0.0) end
for _ = 1, 200 do two('pow', pw, uni(0.5, 1.5), bitsf(0, 20)) end
for _ = 1, 150 do two('pow', pw, posf(-60, 60), uni(-60, 60)) end
for _ = 1, 100 do two('pow', pw, uni(0, 1), uni(0, 200)) end
for _ = 1, 100 do two('pow', pw, uni(-3, 3), 0.5 + math.random(-5, 5)) end
for _, x in ipairs { 2.0, 10.0, 3.0, 0.1, 7.0, 5.0 } do for y = -150, 150, 3 do two('pow', pw, x, y + 0.0) end end
io.write(table.concat(out, '\n'), '\n')
