-- reference data for fmt_spec_int and fmt_spec_float (string.format pieces): run with lua32ref
--   lua32ref "$(cat tools/ref/gen_format.lua)" > tests/data/format.txt
-- lines: I <tab> spec <tab> integer <tab> result
--        F <tab> spec <tab> bits of the f32 as 8 hex digits <tab> result
-- the result has \xHH for bytes outside 0x21..0x7e except the space (so trailing spaces and a
-- zero byte from %c are kept). only specs that lua accepts are listed (flags per conversion as
-- in lstrlib.c: d i "-+0 ", u "-0", o x X "-#0", c "-", f e E g G "-+#0 ").
math.randomseed(20241219)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local function esc(s)
  return (s:gsub('[%c\\\127-\255]', function(c) return fmt('\\x%02x', c:byte()) end))
end
local out = {}
local flagsets = { d = '-+0 ', i = '-+0 ', u = '-0', o = '-#0', x = '-#0', X = '-#0', c = '-',
  f = '-+#0 ', e = '-+#0 ', E = '-+#0 ', g = '-+#0 ', G = '-+#0 ' }
local widths = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15, 20, 30, 50, 99 }
local function spec(conv)
  local f = {}
  for c in flagsets[conv]:gmatch('.') do if math.random(3) == 1 then f[#f + 1] = c end end
  local s = '%' .. table.concat(f)
  if math.random(2) == 1 then s = s .. widths[math.random(#widths)] end
  if conv ~= 'c' and math.random(5) <= 3 then
    local p = math.random(4) == 1 and math.random(0, 99) or math.random(0, 9)
    s = s .. '.' .. p
  end
  return s .. conv
end
local function addi(s, v)
  assert(math.type(v) == 'integer')
  local ok, r = pcall(fmt, s, v)
  if ok then out[#out + 1] = 'I\t' .. s .. '\t' .. v .. '\t' .. esc(r) end
end
local function addf(s, v)
  local ok, r = pcall(fmt, s, v)
  if ok then out[#out + 1] = 'F\t' .. s .. '\t' .. fmt('%08x', B(v)) .. '\t' .. esc(r) end
end

local ivals = { 0, 1, -1, 5, -5, 7, 8, 9, 10, 42, -42, 100, 255, 256, 4095, 65535, 123456789, -123456789, 2147483647,
  math.mininteger, -2147483647, 1 << 30 }
local function ival() if math.random(3) == 1 then return math.random(0) end return ivals[math.random(#ivals)] end
for _, conv in ipairs { 'd', 'i', 'u', 'o', 'x', 'X' } do
  for _ = 1, 480 do addi(spec(conv), ival()) end
  -- plain forms
  for _, v in ipairs(ivals) do addi('%' .. conv, v) end
end
for _ = 1, 150 do addi(spec('c'), math.random(0, 255)) end
for _, v in ipairs { 0, 1, 65, 97, 126, 127, 128, 255, 256, 300, -1 } do addi('%c', v); addi('%5c', v); addi('%-5c', v) end
-- precision and zero value corner cases
for _, s in ipairs { '%.0d', '%.0x', '%#.0x', '%#.0o', '%#o', '%#x', '%#X', '%#5o', '%#05x', '%+.0d', '% .0d', '%05d', '%-05d',
  '%+05d', '% 05d', '%5.3d', '%-5.3d', '%05.3d', '%.10d', '%#.10o', '%#.10x', '%0.0d', '%08.3x', '%#08x' } do
  for _, v in ipairs { 0, 1, -1, 8, 255, -255 } do addi(s, v) end
end

local fvals = { 0.0, -0.0, 1.0, -1.0, 0.5, 1.5, 2.5, 3.5, -0.5, -1.5, -2.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875, 1.005, 2.675,
  0.045, 0.0005, 0.00005, 9.5, 99.5, 999.5, 0.95, 9.95, 99.95, 0.995, 9.995, 1e5, 1e6, 1e7, 1e15, 1e20, 1e-4, 1e-5, 1e-6,
  123456.789, 0.1, 0.2, 1 / 3, 2 / 3, 100.0, 1234567.5, 1234568.5, 3.14159265, 2.718281828, 1.17549435e-38, 1e-45,
  3.4028235e38, -3.4028235e38, 16777216.0, 4294967296.0, 1e10, 123456789.0, 0.000123456, 99999.5, 999999.5, 9999999.5,
  F(0x7f800000), F(0xff800000 - (1 << 32)), F(0x7fc00000), F(0xffc00000 - (1 << 32)), F(0x7fa00001) }
local function fval()
  local k = math.random(6)
  if k <= 2 then return fvals[math.random(#fvals)] end
  if k == 3 then return math.random(-100000, 100000) / (1 << math.random(0, 8)) end
  if k == 4 then return F((math.random(80, 175) << 23) | (math.random(0) & 0x7fffff) | ((math.random(0) & 1) << 31)) end
  if k == 5 then return F(math.random(0)) end
  return math.random(-1000, 1000) / 10 ^ math.random(0, 5)
end
for _, conv in ipairs { 'f', 'e', 'E', 'g', 'G' } do
  for _ = 1, 700 do addf(spec(conv), fval()) end
  for _, v in ipairs(fvals) do addf('%' .. conv, v) end
end
-- halfway cases and small precisions
for _, conv in ipairs { 'f', 'e', 'g' } do
  for p = 0, 3 do
    for _, v in ipairs { 0.5, 1.5, 2.5, 3.5, 0.25, 0.75, 0.125, 0.375, 0.625, 2.675, 1.005, 9.5, 0.05, 0.15, 0.35, 5e-5, 0.0625,
      1234567.5, 8388607.5, -0.5, -2.5, 99.5, 0.995 } do
      addf('%.' .. p .. conv, v); addf('%#.' .. p .. conv, v)
    end
  end
end
for _ = 1, 200 do
  local v = math.random(0, 100000) / (1 << math.random(1, 6))
  addf('%.' .. math.random(0, 3) .. 'f', v)
end
-- long: big values with many digits, tiny values
for _, v in ipairs { 3.4028235e38, 1e30, 123456789012.0, 1e-45, 1.17549435e-38, 5e-39 } do
  for _, s in ipairs { '%.99f', '%99.50f', '%.99e', '%.99g', '%#.99g', '%-99.5f', '%099.10f', '%f', '%.30f', '%.60e' } do addf(s, v); addf(s, -v) end
end
io.write(table.concat(out, '\n'), '\n')
