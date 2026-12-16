local vec = {}
function vec.new(x, y) return {x = x, y = y} end
function vec.add(a, b) return vec.new(a.x + b.x, a.y + b.y) end
function vec.scale(a, k) return vec.new(a.x * k, a.y * k) end
function vec.dot(a, b) return a.x * b.x + a.y * b.y end
function vec.len2(a) return vec.dot(a, a) end
function vec.str(a) return "(" .. a.x .. ", " .. a.y .. ")" end
local p, q = vec.new(1, 2), vec.new(3, 4)
print(vec.str(vec.add(p, q)), vec.str(vec.scale(p, 3)), vec.dot(p, q), vec.len2(q))
local Animal = {sound = "..."}
function Animal.speak(self) return self.name .. " says " .. self.sound end
local function make(name, sound) return {name = name, sound = sound, speak = Animal.speak} end
local dog, cat = make("Rex", "woof"), make("Tom", "meow")
print(dog:speak(), cat:speak(), Animal.speak({name = "?", sound = Animal.sound}))
local counter = {n = 0}
function counter:inc() self.n = self.n + 1 return self end
counter:inc():inc():inc()
print(counter.n)
