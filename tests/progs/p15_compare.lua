print(1 < 2, 2 < 1, 1 <= 1, 1 >= 2, 1 > 0, 1 ~= 1, 1 == 1.0)
print(1 == 2, "a" == "a", "a" ~= "b", nil == false, 0 == false, "1" == 1)
print(1.5 < 2, 2 < 1.5, 3 <= 3.0, -1 < -0.5, 2^31 > 2147483647)
print("a" < "b", "abc" < "abd", "" < "a", "b" > "a", "abc" <= "abc", "Z" < "a")
print(16777217 == 16777216.0, 16777216 == 16777216.0, 16777217 < 16777218.0)
print(math.maxinteger < math.huge, math.mininteger > -math.huge)
print(math.maxinteger + 1 == math.mininteger, math.maxinteger + 1 < 0)
local t1, t2 = {}, {}
print(t1 == t1, t1 == t2, t1 ~= t2)
print(print == print, type == type, print == type)
local a, b = 10, 20
print(a < b, a > b, a <= b and b >= a, not (a < b))
print(0.1 + 0.2 == 0.3, 0.5 + 0.25 == 0.75)
