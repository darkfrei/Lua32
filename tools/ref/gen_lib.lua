-- reference data for the builtins math.*, string.* and table.*: run with lua32ref
--   lua32ref "$(cat tools/ref/gen_lib.lua)" > tests/data/lib.txt
-- one case per line: name <tab> arguments <tab> results (tokens separated by spaces)
-- tokens: n (nil), bt bf (booleans), i123 (integer), f1a2b3c4d (float: 8 hex digits of the f32
--   bits), s616263 (string: hex of the bytes, "s" is the empty string), {tok,tok,...} (a table
--   with the array part 1..n), Ca Cd Ce (comparators: a<b, a>b, one that raises an error)
-- results: the results of the call, or the single token E when the call raised an error; when
--   the first argument is a table, the table after the call is appended as the last token
math.randomseed(20241220)
local pack, unpack, fmt = string.pack, string.unpack, string.format
local function F(bits) return (unpack('<f', pack('<i4', bits))) end
local function B(f) return (unpack('<i4', pack('<f', f))) end
local function hex(s) return (s:gsub('.', function(c) return fmt('%02x', c:byte()) end)) end

local cmp_a = function(a, b) return a < b end
local cmp_d = function(a, b) return a > b end
local cmp_e = function(a, b) error('x') end
local ctok = { [cmp_a] = 'Ca', [cmp_d] = 'Cd', [cmp_e] = 'Ce' }
local NIL = {} -- a nil inside an argument list or a table
local function real(v) if v == NIL then return nil end return v end

local function enc(v)
  if v == nil or v == NIL then return 'n' end
  if v == true then return 'bt' elseif v == false then return 'bf' end
  if ctok[v] then return ctok[v] end
  local t = math.type(v)
  if t == 'integer' then return 'i' .. v end
  if t == 'float' then return 'f' .. fmt('%08x', B(v)) end
  if type(v) == 'string' then return 's' .. hex(v) end
  local items = {}
  for i = 1, #v do items[i] = enc(v[i]) end
  return '{' .. table.concat(items, ',') .. '}'
end

local function copy(v)
  if type(v) ~= 'table' then return v end
  local r = {}
  for i = 1, v.n or #v do r[i] = v[i] end
  r.n = v.n
  return r
end

-- encode a table argument that may contain NIL (holes): the array 1..n with n kept in .n
local function enc_arg(v)
  if type(v) == 'table' then
    local items = {}
    for i = 1, v.n or #v do items[i] = enc(v[i]) end
    return '{' .. table.concat(items, ',') .. '}'
  end
  return enc(v)
end

local out = {}
local function case(name, ...)
  local args = table.pack(...)
  local enc_args = {}
  for i = 1, args.n do enc_args[i] = enc_arg(args[i]) end
  local call = {}
  for i = 1, args.n do
    local a = copy(args[i])
    if type(a) == 'table' then
      for k = 1, a.n or #a do if a[k] == NIL then a[k] = nil end end
    end
    call[i] = real(a)
  end
  local f = load('return ' .. name)()
  local r = table.pack(pcall(f, table.unpack(call, 1, args.n)))
  local res = {}
  if not r[1] then
    res[1] = 'E'
  else
    for i = 2, r.n do res[#res + 1] = enc(r[i]) end
    if type(call[1]) == 'table' and not args[1].n then res[#res + 1] = enc(call[1]) end
  end
  out[#out + 1] = name .. '\t' .. table.concat(enc_args, ' ') .. '\t' .. table.concat(res, ' ')
end

local function T(...) local t = table.pack(...); for i = 1, t.n do if t[i] == nil then t[i] = NIL end end; return t end
local function fl() -- a random float
  local r = math.random(8)
  if r == 1 then return F(math.random(0, 0x7f7fffff)) end
  if r == 2 then return -F(math.random(0, 0x7f7fffff)) end
  if r <= 4 then return math.random() * 100 - 50 end
  if r <= 6 then return math.random(-1000, 1000) / 8 end
  return math.random() * 2 - 1
end
local inf, nan = 1 / 0, 0 / 0
local ints = { 0, 1, -1, 2, -2, 3, 7, -7, 10, 100, -100, 255, 256, 65535, 2147483647, -2147483647, math.mininteger, 1 << 30 }
local function int() if math.random(3) == 1 then return math.random(-1000, 1000) end return ints[math.random(#ints)] end
local fvals = { 0.0, -0.0, 0.5, -0.5, 1.5, -1.5, 2.5, 3.0, -3.0, 1e10, -1e10, 2^31, -2^31, 2^31 - 128, 1e30, inf, -inf, nan, 0.1, 16777216.0, 123456.75 }
local function num() if math.random(2) == 1 then return int() end return fvals[math.random(#fvals)] end

-- math
for _, n in ipairs { 'math.floor', 'math.ceil', 'math.abs', 'math.tointeger', 'math.type' } do
  for _, v in ipairs(ints) do case(n, v) end
  for _, v in ipairs(fvals) do case(n, v) end
  for _ = 1, 40 do case(n, fl()) end
  case(n, '3.7'); case(n, '10'); case(n, '0x10'); case(n, 'abc'); case(n, nil); case(n, {}); case(n, true); case(n)
end
for _, n in ipairs { 'math.sqrt', 'math.sin', 'math.cos', 'math.tan', 'math.exp' } do
  for _, v in ipairs(fvals) do case(n, v) end
  for _, v in ipairs { 1, 2, 3, 4, 9, 100, -1, 0, 10, 20, -20, 88, 89, -100, 1000000 } do case(n, v) end
  for _ = 1, 150 do case(n, fl()) end
  for _ = 1, 100 do case(n, math.random() * 20 - 10) end
  case(n, 'abc'); case(n, nil); case(n)
end
for _, v in ipairs(fvals) do case('math.log', v); case('math.log', v, 2); case('math.log', v, 10) end
for _, b in ipairs { 2, 10, 3, 0.5, 1, 0, -1, 2.0, 10.0, 7 } do
  for _, x in ipairs { 1, 2, 4, 8, 1024, 0.5, 0.25, 10, 100, 1000, 1e6, 3, 7, 0, -1 } do case('math.log', x, b) end
end
for _ = 1, 100 do case('math.log', math.random() * 1000) end
for _ = 1, 60 do case('math.log', math.random() * 1000, math.random() * 10 + 1.5) end
case('math.log'); case('math.log', 'x'); case('math.log', 2, 'x')
for _, a in ipairs { 0, 1, -1, 5, -5, 7, 2147483647, math.mininteger, 100 } do
  for _, b in ipairs { 0, 1, -1, 2, 3, -3, 7, -7, 2147483647, math.mininteger } do case('math.fmod', a, b) end
end
for _ = 1, 150 do case('math.fmod', num(), num()) end
case('math.fmod', 1); case('math.fmod'); case('math.fmod', 'a', 1); case('math.fmod', 5.5, 2); case('math.fmod', 1, 0.0); case('math.fmod', -6.0, 4)
for _ = 1, 80 do
  local n = math.random(1, 4)
  local a = {}
  for i = 1, n do a[i] = num() end
  case('math.min', table.unpack(a)); case('math.max', table.unpack(a))
end
case('math.min', 1, 1.0); case('math.min', 1.0, 1); case('math.max', 1, 1.0); case('math.max', 1.0, 1)
case('math.min', 3); case('math.max', 2.5); case('math.min', 1, '0'); case('math.min'); case('math.max'); case('math.min', 1, 'x'); case('math.max', 1, nil); case('math.min', 1, nan); case('math.max', nan, 1)

-- string
local strs = { '', 'a', 'abc', 'hello world', 'ABC xyz 123', 'a\0b', '\255\1\128', ('0123456789'):rep(5), 'Hello, World!' }
for _, s in ipairs(strs) do case('string.len', s); case('string.lower', s); case('string.upper', s) end
for _, v in ipairs { 12, -5, 1.5, 1e10, 0.1, 2147483647 } do case('string.len', v); case('string.upper', v) end
case('string.len'); case('string.len', nil); case('string.len', {}); case('string.lower', true); case('string.upper')
local ipos = { 0, 1, 2, 3, 4, 5, 10, 11, 12, 50, 100, -1, -2, -3, -5, -10, -11, -12, -50, -100, 2147483647, math.mininteger }
for _, s in ipairs { '', 'a', 'abc', 'hello world', 'a\0b\255' } do
  for _, i in ipairs(ipos) do
    case('string.sub', s, i)
    case('string.byte', s, i)
    for _, j in ipairs(ipos) do
      if math.random(3) == 1 then case('string.sub', s, i, j); case('string.byte', s, i, j) end
    end
  end
  case('string.byte', s)
end
case('string.sub', 'abc'); case('string.sub'); case('string.sub', 'abc', 'x'); case('string.sub', 'abc', 1.5); case('string.sub', 'abc', 2.0, '3'); case('string.sub', 12345, 2, 3)
case('string.sub', 'abc', 1, nil); case('string.sub', 'abc', nil, 1)
case('string.char'); case('string.char', 65); case('string.char', 72, 105, 33, 0, 255); case('string.char', 256); case('string.char', -1)
case('string.char', 65.0); case('string.char', 65.5); case('string.char', 'x'); case('string.char', '66'); case('string.char', 65, nil)
for _ = 1, 20 do local a = {} for i = 1, math.random(1, 8) do a[i] = math.random(0, 255) end case('string.char', table.unpack(a)) end
for _, s in ipairs { '', 'a', 'ab', 'xyz', 0 } do
  for _, n in ipairs { -1, 0, 1, 2, 3, 7 } do
    case('string.rep', s, n); case('string.rep', s, n, ','); case('string.rep', s, n, ''); case('string.rep', s, n, 'ab')
  end
end
case('string.rep', 'a'); case('string.rep'); case('string.rep', 'a', 'x'); case('string.rep', 'a', 2.0); case('string.rep', 'a', 2.5); case('string.rep', 'a', 3, nil)
local finds = { { 'hello world', 'o' }, { 'hello world', 'world' }, { 'hello world', 'xyz' }, { 'hello', '' }, { '', '' }, { '', 'a' }, { 'aaa', 'aa' }, { 'abc', 'abcd' }, { 'a.b', '.' }, { 'a%b', '%' }, { 'abcabc', 'c' }, { 'a\0b', '\0' } }
for _, p in ipairs(finds) do
  case('string.find', p[1], p[2], nil, true)
  for _, init in ipairs { 1, 2, 3, 4, 5, 7, 12, 13, 0, -1, -3, -5, -20, 100 } do case('string.find', p[1], p[2], init, true) end
end
case('string.find', 'abc', 'b', 1, 1); case('string.find', 'abc', 1, 1, true); case('string.find', 12345, 34, 1, true)
case('string.find', 'abc'); case('string.find', 'abc', 'b', 'x', true); case('string.find', 'abc', nil, 1, true)

-- format
local flagsets = { d = '-+0 ', i = '-+0 ', u = '-0', o = '-#0', x = '-#0', X = '-#0', c = '-', f = '-+#0 ', e = '-+#0 ', E = '-+#0 ', g = '-+#0 ', G = '-+#0 ', s = '-' }
local function spec(conv)
  local f = {}
  for c in flagsets[conv]:gmatch('.') do if math.random(3) == 1 then f[#f + 1] = c end end
  local s = '%' .. table.concat(f)
  if math.random(2) == 1 then s = s .. math.random(1, 99) end
  if conv ~= 'c' and math.random(5) <= 3 then s = s .. '.' .. math.random(0, 20) end
  return s .. conv
end
for _, conv in ipairs { 'd', 'i', 'u', 'o', 'x', 'X', 'c' } do
  for _ = 1, 25 do case('string.format', spec(conv), int()) end
  case('string.format', '%' .. conv, 65); case('string.format', '%' .. conv, 3.0); case('string.format', '%' .. conv, '65')
  case('string.format', '%' .. conv, 1.5); case('string.format', '%' .. conv, 'x'); case('string.format', '%' .. conv)
end
for _, conv in ipairs { 'f', 'e', 'E', 'g', 'G' } do
  for _ = 1, 30 do case('string.format', spec(conv), fl()) end
  for _ = 1, 10 do case('string.format', spec(conv), int()) end
  case('string.format', '%' .. conv, 1.5); case('string.format', '%' .. conv, '1.5'); case('string.format', '%' .. conv, 'x'); case('string.format', '%' .. conv)
end
for _ = 1, 20 do case('string.format', spec('s'), strs[math.random(#strs - 1)]) end
for _, v in ipairs { 1, -7, 1.5, 0.1, true, false, nil } do case('string.format', '%s', v); case('string.format', '%10s|', v); case('string.format', '%-10s|', v); case('string.format', '%.2s', v) end
for _, s in ipairs { 'a\0b' } do case('string.format', '%s', s); case('string.format', '%5s', s); case('string.format', '%.1s', s) end
case('string.format', '%s'); case('string.format', '%s %s', 'a'); case('string.format', '%s', {} and 1)
for _, f in ipairs { '', 'plain', '%%', '100%%', '%d%%', 'a%%b%%c', '%d-%d-%d', '[%5d][%-5d][%05d]', '%s=%d', '%c%c%c', '%x %X %o', '%5.1f|%-8.3e|%g', '%.0f', '%#x', '%+d % d', '%.3s|%5.1s|', 'x%sy', '%10.4s|' } do
  case('string.format', f, 1, 2, 3); case('string.format', f, 'ab', 7, 8); case('string.format', f, 65, 66, 67); case('string.format', f, 1.5, 2.5, 3.5)
end
for _, f in ipairs { '%', '%5', '%y', '%0s', '%#d', '%+s', '%-c', '%.3c', '%100d', '%.100f', '%F', '%1$d', '%-0d', '%5.2.3f', '%l d', '%ld', '%hd', '% s', '%#s', '%+u', '%#u', '%+x', '% x', '%.d', '%.f', '%5.d', '%5%', '%-%', '%d %d', 'abc%' } do
  case('string.format', f, 1, 2)
end
case('string.format'); case('string.format', 12); case('string.format', nil); case('string.format', '%d', 2^31); case('string.format', '%d', nan)
case('string.format', '%5.2f', 'x'); case('string.format', '%.99f', 1.5); case('string.format', '%99.99f', 1.5); case('string.format', '%99d', 1)

-- table
local function arr(n, gen) local t = {} for i = 1, n do t[i] = gen(i) end return t end
local iv = function() return math.random(-50, 50) end
for _, n in ipairs { 0, 1, 2, 3, 5, 9 } do
  for _, pos in ipairs { -1, 0, 1, 2, 3, 4, 6, 9, 10, 11, 100 } do
    case('table.insert', arr(n, iv), pos, 99)
  end
  case('table.insert', arr(n, iv), 77); case('table.insert', arr(n, iv), 'x'); case('table.insert', arr(n, iv), 1.5)
  case('table.insert', arr(n, iv)); case('table.insert', arr(n, iv), 1, 2, 3); case('table.insert', arr(n, iv), nil)
  case('table.remove', arr(n, iv))
  for _, pos in ipairs { -1, 0, 1, 2, 3, 4, 5, 6, 9, 10, 11, 100 } do case('table.remove', arr(n, iv), pos) end
  case('table.remove', arr(n, iv), nil); case('table.remove', arr(n, iv), 'x'); case('table.remove', arr(n, iv), 1.0); case('table.remove', arr(n, iv), '1')
end
case('table.insert', 5, 1); case('table.insert'); case('table.insert', nil, 1); case('table.remove', 'x'); case('table.remove')
local mixed = { 1, 'a', 2.5, 'bc', -3, 0.125 }
for _, sep in ipairs { false, '', ',', ', ', 'xyz', 5 } do
  for _, n in ipairs { 0, 1, 2, 4, 6 } do
    local t = {}
    for i = 1, n do t[i] = mixed[i] end
    if sep == false then case('table.concat', t) else case('table.concat', t, sep) end
    for _, ij in ipairs { { 1, 1 }, { 2, 3 }, { 1, 6 }, { 0, 2 }, { 3, 2 }, { 5, 5 }, { 2, nil }, { nil, 2 }, { -1, 1 } } do
      case('table.concat', copy(t), sep or '', ij[1], ij[2])
    end
  end
end
case('table.concat', { 1, {}, 3 }); case('table.concat', { 1, true }); case('table.concat', { 1, 2 }, nil); case('table.concat', { 1, 2 }, {}); case('table.concat', 5)
case('table.concat', { 'a', 'b' }, ',', 1, 3); case('table.concat', { 'a', 'b' }, ',', 'x'); case('table.concat', T('a', nil, 'c'), '-', 1, 3)
for _, n in ipairs { 0, 1, 3, 6 } do
  local t = arr(n, function(i) return i * 11 end)
  case('table.unpack', t)
  for _, ij in ipairs { { 1, 1 }, { 2, 4 }, { 0, 2 }, { 3, 2 }, { -1, 1 }, { 5, 8 }, { 2, nil }, { nil, 2 }, { nil, 0 }, { 1, 3 } } do case('table.unpack', copy(t), ij[1], ij[2]) end
end
case('table.unpack', T('a', nil, 'c'), 1, 3); case('table.unpack', 5); case('table.unpack'); case('table.unpack', { 1 }, 'x'); case('table.unpack', { 1, 2 }, 1.0, 2.0); case('table.unpack', { 1, 2 }, '1', '2')
local gens = {
  ints = function() return int() end,
  small = function() return math.random(-5, 5) end,
  strs = function() return strs[math.random(#strs)] .. string.char(math.random(97, 122)) end,
  floats = function() local v = fl(); if v ~= v then return 0.5 end; return v end,
}
for name, g in pairs(gens) do
  for _, n in ipairs { 0, 1, 2, 3, 4, 5, 8, 13, 31, 50 } do
    for _ = 1, 3 do
      local t = arr(n, g)
      case('table.sort', copy(t)); case('table.sort', copy(t), cmp_a); case('table.sort', copy(t), cmp_d); case('table.sort', copy(t), cmp_e)
    end
  end
end
do -- sorted, reversed, all equal
  local s = arr(20, function(i) return i end); local r = arr(20, function(i) return 21 - i end); local e = arr(20, function() return 4 end)
  case('table.sort', s); case('table.sort', r); case('table.sort', e); case('table.sort', copy(s), cmp_d); case('table.sort', copy(r), cmp_d)
end
case('table.sort', { 1, 'x', 2 }); case('table.sort', { {}, {} }); case('table.sort', { 3, 1, 2 }, 5); case('table.sort', 5); case('table.sort')
case('table.sort', { 3, 1, 2 }, nil); case('table.sort', { 2.5, 1, 3, -0.5 }); case('table.sort', { 'b', 'a', 'B', 'ab', '' })
print(table.concat(out, '\n'))
