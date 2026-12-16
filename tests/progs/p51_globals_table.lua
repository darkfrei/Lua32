score = 5
_G.lives = 3
_G["bonus_" .. "x"] = 7
print(score, lives, bonus_x, _G.score, _G["lives"])
print(_G._G == _G, type(_G), type(print), _G.print == print)
_G.score = _G.score + 1
print(score)
function hello(n) return "hi " .. n end
print(_G.hello("you"), _G["hello"] == hello)
local mine = {score = true, lives = true, bonus_x = true, hello = true, wanted = true}
local names = {}
for k, v in pairs(_G) do
  if mine[k] then names[#names + 1] = k end
end
table.sort(names)
print(table.concat(names, " "))
wanted = nil
local n = 0
for k, v in pairs(_G) do
  if mine[k] then n = n + 1 end
end
print(n)
print(_G.nothing_here, nothing_here)
local env = _G
env.shared = "s"
print(shared)
