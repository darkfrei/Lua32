local N = 200
local sieve = {}
for i = 2, N do sieve[i] = true end
for i = 2, N do
  if sieve[i] then for j = i * i, N, i do sieve[j] = false end end
end
local primes = {}
for i = 2, N do if sieve[i] then primes[#primes + 1] = i end end
print(#primes, primes[1], primes[#primes])
print(table.concat(primes, " ", 1, 15))
local function is_prime(n)
  if n < 2 then return false end
  for i = 2, n // 2 do if n % i == 0 then return false end if i * i > n then break end end
  return true
end
local c = 0
for i = 1, 500 do if is_prime(i) then c = c + 1 end end
print(c)
local function factor(n)
  local f = {}
  local d = 2
  while n > 1 do
    while n % d == 0 do f[#f + 1] = d n = n // d end
    d = d + 1
  end
  return f
end
print(table.concat(factor(360), "*"), table.concat(factor(97), "*"), table.concat(factor(1001), "*"))
