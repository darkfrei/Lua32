local function apply(f, x) return f(x) end
local function double(x) return x * 2 end
local function compose(f, g, x) return f(g(x)) end
print(apply(double, 21), compose(double, double, 5))
local ops = {add = function(a, b) return a + b end, sub = function(a, b) return a - b end}
print(ops.add(5, 3), ops.sub(5, 3))
local fs = {}
for i = 1, 3 do fs[i] = double end
print(fs[1](1), fs[2](2), fs[3](3))
local function noargs() return "none" end
local function manyargs(a, b, c, d) return a, b, c, d end
print(noargs(), noargs(1, 2, 3), manyargs(1), manyargs(1, 2, 3, 4, 5))
local function defaults(a, b) a = a or 10 b = b or 20 return a + b end
print(defaults(), defaults(1), defaults(1, 2))
local function early(n) for i = 1, 10 do if i == n then return i * 100 end end return -1 end
print(early(3), early(11))
local f = function(x) return x + 1 end
print(f(1), (function(a) return a * 3 end)(4))
local function swap(a, b) return b, a end
print(swap(1, 2))
print(type(f), type(print), tostring(f) ~= nil)
local t = {fn = double}
print(t.fn(8), t["fn"](9))
local function chain(n) if n == 0 then return "done" end return chain(n - 1) end
print(chain(100))
