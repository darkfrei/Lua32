local function desc(a, b) return a > b end
local function by_len(a, b) if #a ~= #b then return #a < #b end return a < b end
local t = {5, 2, 8, 1, 9, 3, 7, 4, 6, 0}
table.sort(t)
print(table.concat(t, " "))
table.sort(t, desc)
print(table.concat(t, " "))
local w = {"banana", "kiwi", "apple", "fig", "cherry", "date"}
table.sort(w)
print(table.concat(w, " "))
table.sort(w, by_len)
print(table.concat(w, " "))
local f = {3.5, 1.25, 2, -1, 10.75}
table.sort(f)
print(table.concat(f, " "))
local people = {{name = "Al", age = 30}, {name = "Bo", age = 25}, {name = "Cy", age = 30}, {name = "Di", age = 20}}
local function cmp(a, b) if a.age ~= b.age then return a.age < b.age end return a.name < b.name end
table.sort(people, cmp)
for i, p in ipairs(people) do print(i, p.name, p.age) end
local e = {}
table.sort(e)
local one = {1}
table.sort(one)
print(#e, one[1])
local big = {}
for i = 1, 200 do big[i] = (i * 37) % 101 end
table.sort(big)
local ok = true
for i = 2, #big do if big[i - 1] > big[i] then ok = false end end
print(ok, big[1], big[200])
