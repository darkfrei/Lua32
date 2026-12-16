local function steps(n) local c = 0 while n ~= 1 do if n % 2 == 0 then n = n // 2 else n = 3 * n + 1 end c = c + 1 end return c end
print(steps(1), steps(6), steps(27), steps(97))
local best, bi = 0, 0
for i = 1, 300 do local s = steps(i) if s > best then best, bi = s, i end end
print(best, bi)
local function digits(n) local s = 0 while n > 0 do s = s + n % 10 n = n // 10 end return s end
print(digits(12345), digits(999), digits(0))
local function bin(n) if n == 0 then return "0" end local s = "" while n > 0 do s = (n % 2) .. s n = n // 2 end return s end
print(bin(10), bin(255), bin(1024), bin(0))
local function isqrt(n) local x = n local y = (x + 1) // 2 while y < x do x = y y = (x + n // x) // 2 end return x end
print(isqrt(16), isqrt(17), isqrt(1000000), isqrt(2147395600))
