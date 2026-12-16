local function two() return 1, 2 end
local function none() end
local function three() return "a", "b", "c" end
print(two())
print(two(), 10)
print(10, two())
print((two()))
print(none())
print(none(), 5)
print(5, none())
local a, b, c, d = three()
print(a, b, c, d)
local t = {two(), two()}
print(#t, t[1], t[2], t[3])
local u = {two(), (two())}
print(#u)
print(three(), three())
local function pass() return two() end
print(pass())
local function ret() return three() end
print(ret())
print(type((none())), type(two()))
print(#{none()}, #{none(), none()})
print(math.max(two()), math.min(3, two()))
