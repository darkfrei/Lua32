-- one of every statement and expression form
local t = {1, 2, x = 3, [4] = "four", f = function(self, a) return a end}
local a, b = 1, 2
a, b = b, a
local function f(n, m) return n + (m or 0), n end
function g(n) return n * 2 end
function t.h(n) return n end
function t:m(n) return self.x + n end
if a == 2 then print("if") elseif a == 1 then print("elseif") else print("else") end
while a < 4 do a = a + 1 end
repeat a = a - 1 until a <= 2
for i = 1, 3 do b = b + i end
for i = 3, 1, -1 do b = b + i end
for k, v in pairs({10, 20}) do b = b + v end
for i, v in ipairs({5, 6}) do b = b + v end
do local scoped = 1 b = b + scoped end
for i = 1, 5 do if i == 3 then break end b = b + 1 end
print(a, b, f(1, 2), g(4), t.h(7), t:m(1), t:f(9), t[4])
print(not true, -a, #"abc", ~7, a .. b, a + b, a - b, a * b, a / b, a // b, a % b, a ^ b)
print(a & b, a | b, a ~ b, a << b, a >> b, a == b, a ~= b, a < b, a <= b, a > b, a >= b, a and b, a or b)
print(nil, true, false, 1, 1.5, 0x10, 1e1, "s", 'q', [[long]])
return a, b
