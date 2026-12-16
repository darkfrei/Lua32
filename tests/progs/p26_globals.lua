counter = 0
function inc() counter = counter + 1 return counter end
function is_even(n) if n == 0 then return true end return is_odd(n - 1) end
function is_odd(n) if n == 0 then return false end return is_even(n - 1) end
print(inc(), inc(), inc(), counter)
print(is_even(10), is_odd(7), is_even(7), is_odd(10))
config = {debug = false, level = 3}
function config.bump() config.level = config.level + 1 end
config.bump() config.bump()
print(config.level, config.debug)
undefined_global = undefined_global
print(undefined_global)
local x = 5
function use_x() return x * 2 end
x = 7
print(use_x())
name = "global"
local function shadow() local name = "local" return name end
print(shadow(), name)
total = 0
for i = 1, 10 do total = total + i end
print(total)
function setmsg(m) msg = m end
setmsg("hi")
print(msg)
