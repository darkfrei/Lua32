-- reference data for parse (tonumber with one argument): run with lua32ref
--   lua32ref "$(cat tools/ref/gen_tonumber.lua)" > tests/data/tonumber.txt
-- lines: input with \xHH for bytes outside 0x21..0x7e except the space <tab> n
--        or  i <tab> integer   or  f <tab> bits of the f32 as 8 hex digits
math.randomseed(20241217)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local function esc(s)
  return (s:gsub('[%c\\\127-\255]', function(c) return fmt('\\x%02x', c:byte()) end))
end
local out = {}
local function add(s)
  local v = tonumber(s)
  local r
  if v == nil then r = 'n'
  elseif math.type(v) == 'integer' then r = 'i\t' .. v
  else r = 'f\t' .. fmt('%08x', B(v)) end
  out[#out + 1] = esc(s) .. '\t' .. r
end
local function rint(n) return math.random(0, n) end
local function digits(n, first)
  local t = {}
  for i = 1, n do t[i] = tostring(rint(9)) end
  if first then t[1] = tostring(math.random(1, 9)) end
  return table.concat(t)
end

-- decimal integers
for _ = 1, 300 do add(tostring(math.random(0))) end
for _ = 1, 200 do add(digits(rint(12) + 1)) end
for _, s in ipairs { '0', '00', '007', '-0', '+0', '+5', '-5', '2147483647', '2147483648', '-2147483647', '-2147483648',
  '-2147483649', '+2147483647', '+2147483648', '4294967295', '4294967296', '99999999999999999999', '-99999999999999999999',
  '000000000000000000000000000000001', '2147483647.0', '1e0', '10e-1' } do add(s) end
-- spaces
local sp = { ' ', '\t', '\n', '\v', '\f', '\r', '  ', ' \t ' }
for _ = 1, 200 do
  local a, b = sp[math.random(#sp)], sp[math.random(#sp)]
  local core = ({ '12', '-7', '0x1F', '1.5', '2e3', '-0x10', '.5', 'x', '1 2', '', '0x', '1e', '5.' })[math.random(13)]
  add(a .. core .. b)
end
for _, s in ipairs { '', ' ', '\t\n', '1 ', ' 1', ' 1 ', '1\0', '\0001', '1 \0', '1\0 ', '- 1', '-  1', '+ 1', '1 2', '1\n2' } do add(s) end
-- hex integers (wrap around)
for _ = 1, 200 do add('0x' .. digits(rint(12) + 1):gsub('%d', function(d) return fmt('%x', math.random(0, 15)) end)) end
for _, s in ipairs { '0x0', '0xff', '0XFF', '0xFf', '0xffffffff', '0x100000000', '0x7fffffff', '0x80000000', '0x123456789abcdef',
  '-0x10', '+0x10', '-0x80000000', '-0xffffffff', '0x00000000000000000000001', '0xfffffffffffffffffffffffffffffffff',
  '0x', '0x ', '0xg', '0x-1', '-0x', '0x1 ', ' 0x1', '0X0', '00x1' } do add(s) end
-- decimal floats, hand made
for _, s in ipairs { '0.0', '-0.0', '.5', '5.', '-.5', '+.5', '.', '-.', '1e5', '1E5', '1e+5', '1e-5', '1.5e3', '.5e1', '5.e1',
  '1e', '1e+', '1e-', 'e5', '.e5', '1.e', '1..2', '1.2.3', '1e5.5', '1e5e5', '1e 5', '1 e5', '--1', '+-1', '-+1', '1e--5',
  '3.4028235e38', '3.4028236e38', '3.40282357e38', '3.4028235677973366e38', '3.4028234663852886e38', '3.5e38', '1e39', '1e38',
  '1e400', '1e-400', '1e-45', '1e-46', '7e-46', '7.006492321624085e-46', '7.0064923216240861e-46', '7.01e-46', '1.4e-45', '1.5e-45',
  '2.1e-45', '1.1754944e-38', '1.1754943e-38', '1.17549435e-38', '1.1754942e-38', '1e-38', '1e-40', '16777216', '16777217.0',
  '16777217', '16777218.0', '0.1', '0.2', '0.3', '1.0000001', '1.00000006', '1.00000005960464477539', '1.0000000596046448',
  '1.0000000596046447', '1.00000005960464478', '123456789012345678901234567890', '0.00000000000000000000000000000001',
  '1' .. string.rep('0', 40), '0.' .. string.rep('0', 40) .. '1', '1e1000000000', '1e-1000000000', '0e1000000000',
  '0.0e-1000000000', '9' .. string.rep('9', 400), '1.5' .. string.rep('0', 300) .. '1', '  1.5  ', '1,5', '1_0', '\217\161\217\162\217\163',
  'inf', 'nan', '-inf', 'infinity', 'NaN', 'INF', '0xinf', '1e5n', 'n', 'abc', '1a', 'a1', '0b11', '1f', '1.5f', '1.5F', '1d5' } do add(s) end
-- random decimal floats
for _ = 1, 1000 do
  local ni, nf = rint(10), rint(10)
  local s = (rint(1) == 1 and '-' or '') .. digits(ni) .. (rint(3) > 0 and ('.' .. digits(nf)) or '')
  if rint(2) > 0 then s = s .. (rint(1) == 1 and 'e' or 'E') .. ({ '', '-', '+' })[rint(2) + 1] .. rint(60) end
  add(s)
end
-- many digits
for _ = 1, 500 do
  local n = math.random(17, 60)
  local s = digits(n, true)
  local p = math.random(1, n)
  s = s:sub(1, p) .. '.' .. s:sub(p + 1)
  if rint(2) == 0 then s = s .. 'e' .. math.random(-60, 40) end
  add(s)
end
-- floats written with enough digits and the like
for _ = 1, 400 do
  local f = F(math.random(0))
  if f == f and f ~= math.huge and f ~= -math.huge then
    add(fmt('%.7g', f)); add(fmt('%.9g', f)); add(fmt('%.20g', f))
  end
end
-- exact decimal expansion of the middle between a float and the next one, and a hair below and above
local function mulsmall(d, k)
  local c = 0
  for i = 1, #d do local t = d[i] * k + c; d[i] = t % 10; c = t // 10 end
  while c > 0 do d[#d + 1] = c % 10; c = c // 10 end
end
local function dec1(d)
  local i = 1
  while d[i] == 0 do d[i] = 9; i = i + 1 end
  d[i] = d[i] - 1
end
local function text(d, k)
  local t = {}
  for i = #d, 1, -1 do t[#t + 1] = d[i] end
  local s = table.concat(t)
  if k > 0 then
    if #s <= k then s = string.rep('0', k - #s + 1) .. s end
    return s:sub(1, #s - k), s:sub(#s - k + 1)
  end
  return s, ''
end
local function mid(m, e, mode)
  local v, d = 2 * m + 1, {}
  while v > 0 do d[#d + 1] = v % 10; v = v // 10 end
  local k = 0
  if e - 1 >= 0 then for _ = 1, e - 1 do mulsmall(d, 2) end
  else k = 1 - e; for _ = 1, k do mulsmall(d, 5) end end
  if mode == 'below' then dec1(d) end
  local ip, fp = text(d, k)
  if mode == 'below' then fp = fp .. '999999999999'
  elseif mode == 'above' then fp = fp .. '000000000001' end
  if mode == 'below' and k == 0 then fp = '999999999999' end
  if mode == 'above' and k == 0 then fp = '000000000001' end
  return ip .. (fp ~= '' and ('.' .. fp) or '')
end
for _ = 1, 160 do
  local ex = math.random(1, 253)
  local m = (1 << 23) | (math.random(0) & 0x7fffff)
  local e = ex - 150
  for _, mode in ipairs { 'tie', 'below', 'above' } do add(mid(m, e, mode)) end
end
-- denormal middles
for _ = 1, 60 do
  local m = math.random(1, (1 << 23) - 1)
  for _, mode in ipairs { 'tie', 'below', 'above' } do add(mid(m, -149, mode)) end
end
add(mid((1 << 24) - 1, 104, 'tie')); add(mid((1 << 24) - 1, 104, 'below')); add(mid((1 << 24) - 1, 104, 'above'))
-- hex floats
for _, s in ipairs { '0x1p0', '0x1p4', '0x1.8p3', '0x.8', '0x8.', '0x.8p1', '0X1P-2', '0x1p', '0x1p+', '0x1p-', '0x1.p1', '0x.p1',
  '0xp1', '0x1.8', '0xA.8p0', '-0x1p1', '+0x1p1', '0x1p128', '0x1p127', '0x1.fffffep127', '0x1.ffffffp127', '0x1.fffffe8p127',
  '0x1p-126', '0x1p-149', '0x1p-150', '0x1.8p-150', '0x1.0000001p-150', '0x0.00000000001p-100', '0x1p-1000', '0x1p1000',
  '0x1p100000000000', '0x0p100000000000', '0x1.1p', '0x1p1.5', '0x1.2.3p1', '0x1 p1', '0x1p 1', '0x10000000000000000000000.8p0',
  '0x.00000000000000000000001p100', '0x123456789abcdef123.456p-20', '0x1.00000000000001p0', '0x1.000001p0', '0x1.0000008p0',
  '0x1.0000018p0', '0x1.0000008000001p0' } do add(s) end
for _ = 1, 400 do
  local hexd = function(n) local t = {} for i = 1, n do t[i] = fmt('%x', math.random(0, 15)) end return table.concat(t) end
  local s = (rint(1) == 1 and '-' or '') .. '0x' .. hexd(rint(8)) .. '.' .. hexd(rint(8) + 1)
  s = s .. 'p' .. ({ '', '-', '+' })[rint(2) + 1] .. rint(160)
  add(s)
end
io.write(table.concat(out, '\n'), '\n')
