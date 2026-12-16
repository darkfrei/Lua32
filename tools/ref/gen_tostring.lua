-- reference data for fmt_int and fmt_float: run with lua32ref (lua 5.4 in 32 bit mode)
--   lua32ref "$(cat tools/ref/gen_tostring.lua)" > tests/data/tostring.txt
-- lines: F <tab> bits of the f32 as 8 hex digits <tab> tostring(f)
--        I <tab> integer <tab> tostring(i)
math.randomseed(20241216)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local out = {}
local function addf(f)
  if f == f then out[#out + 1] = 'F\t' .. fmt('%08x', B(f)) .. '\t' .. tostring(f) end
end
local function addi(i) out[#out + 1] = 'I\t' .. i .. '\t' .. tostring(i) end

-- random bit patterns (also inf now and then), nan is left out: its sign is not defined
for _ = 1, 9000 do addf(F(math.random(0))) end
-- magnitudes that people use
for _ = 1, 3000 do
  local e, m, s = math.random(100, 160), math.random(0) & 0x7fffff, (math.random(0) & 1) << 31
  addf(F(s | (e << 23) | m))
end
-- powers of ten and the floats next to them
for k = -45, 38 do
  local b = B(tonumber('1e' .. k))
  for d = -2, 2 do addf(F(b + d)) end
end
-- exact ties at 7 digits: a.b with 8 significant digits, the last one 5
for _ = 1, 1500 do
  local j = math.random(0, 7)
  local ndig = 8 - j
  local ilo = 1
  for _ = 2, ndig do ilo = ilo * 10 end
  local ihi = ilo * 10 - 1
  local lim = (1 << (24 - j)) - 1
  if ihi > lim then ihi = lim end
  if ilo <= ihi then
    local ip = math.random(ilo, ihi)
    if j == 0 then
      ip = ip // 10 * 10 + 5
      if ip < (1 << 24) and ip >= 10000000 then addf(ip + 0.0); addf(-(ip + 0.0)) end
    else
      local r = math.random(0, (1 << (j - 1)) - 1) * 2 + 1
      addf(ip + r / (1 << j))
    end
  end
end
-- integer values, big and small
for _ = 1, 1500 do addf(math.random(0, 16777216) + 0.0) end
for _ = 1, 1500 do addf((math.random(0, 16777216) + 0.0) * 2.0 ^ math.random(1, 40)) end
for _ = 1, 400 do addf((math.random(0, 16777216) + 0.0) / 2.0 ^ math.random(1, 40)) end
-- denormals and the smallest normals
for _ = 1, 1200 do addf(F((math.random(0) & 0x7fffff) | ((math.random(0) & 1) << 31))) end
for _, b in ipairs { 1, 2, 3, 0x7fffff, 0x800000, 0x800001, 0x7f7fffff, 0x7f800000, 0xff800000 - (1 << 32), 0x80000000 - (1 << 32), 0, 0xff7fffff - (1 << 32) } do
  addf(F(b))
end
-- single values
for _, f in ipairs { 0.1, 1 / 3, 2 / 3, 1.0, -1.0, 100.0, 1e5, 1e6, 1e7, 1e-4, 1e-5, 1e15, 1e16, 1e20, 123456.7, 1234567.0,
  1234567.5, 1234568.5, 9999999.0, 9999999.5, 99999994.0, 16777215.0, 16777216.0, 16777218.0, 2147483520.0,
  2147483648.0, -2147483648.0, 4294967296.0, 3.4028235e38, 1.17549435e-38, 0.5, 0.25, 0.125, 5e-324, 3.14159265,
  2.718281828, 1e-45, 1.4e-45, 0.0, -0.0 } do addf(f) end
-- integers
for _ = 1, 1000 do addi(math.random(0)) end
for _ = 1, 300 do addi(math.random(-1000, 1000)) end
for k = 0, 30 do addi(1 << k); addi(-(1 << k)); addi((1 << k) - 1) end
for _, i in ipairs { 0, 1, -1, math.maxinteger, math.mininteger, math.mininteger + 1, 1000000000, 999999999, 2147483646 } do addi(i) end
io.write(table.concat(out, '\n'), '\n')
