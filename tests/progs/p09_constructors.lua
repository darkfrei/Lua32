local t = {1, 2, 3, x = 10, y = 20, [100] = "h", ["key with space"] = true}
print(#t, t[1], t[3], t.x, t.y, t[100], t["key with space"])
local function mr() return 7, 8, 9 end
local a = {mr()}
local b = {mr(), mr()}
local c = {mr(), 1}
local d = {[1] = "a", "b"}
print(#a, #b, #c, d[1])
local n = {{1, 2}, {3, 4, {5, 6}}}
print(n[1][2], n[2][3][1], #n, #n[2])
local e = {}
print(#e)
local f = {x = 1; y = 2; 3; 4}
print(f.x, f.y, f[1], f[2])
local k = "dyn"
local g = {[k] = 1, [k .. "2"] = 2, [1 + 1] = "two"}
print(g.dyn, g.dyn2, g[2])
local big = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60}
print(#big, big[50], big[51], big[60])
local trail = {1, 2, 3,}
print(#trail)
