local function fib(n) if n < 2 then return n end return fib(n - 1) + fib(n - 2) end
local function fact(n) if n <= 1 then return 1 end return n * fact(n - 1) end
local moves = 0
local function hanoi(n, from, to, via)
  if n == 0 then return end
  hanoi(n - 1, from, via, to)
  moves = moves + 1
  hanoi(n - 1, via, to, from)
end
local r = {}
for i = 0, 15 do r[#r + 1] = fib(i) end
print(table.concat(r, " "))
print(fact(5), fact(10), fact(12), fact(13), fact(20))
hanoi(10, "a", "c", "b")
print(moves)
local function sum(n) if n == 0 then return 0 end return n + sum(n - 1) end
print(sum(100), sum(150))
local function ack(m, n)
  if m == 0 then return n + 1 end
  if n == 0 then return ack(m - 1, 1) end
  return ack(m - 1, ack(m, n - 1))
end
print(ack(2, 3))
local function gcd(a, b) if b == 0 then return a end return gcd(b, a % b) end
print(gcd(48, 18), gcd(17, 5), gcd(100, 75))
local function pow(b, e) if e == 0 then return 1 end local h = pow(b, e // 2) if e % 2 == 0 then return h * h end return h * h * b end
print(pow(2, 10), pow(3, 13), pow(2, 31), pow(2, 32))
