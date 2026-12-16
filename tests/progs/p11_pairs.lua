local t = {10, 20, 30, nil, 50}
local n = 0
for i, v in ipairs({10, 20, 30}) do n = n + i * v end
print(n)
for i, v in ipairs({1, 2, nil, 4}) do print(i, v) end
local h = {a = 1, b = 2, c = 3, d = 4}
local keys = {}
for k, v in pairs(h) do keys[#keys + 1] = k end
table.sort(keys)
print(table.concat(keys, ","))
local sum = 0
for k, v in pairs(h) do sum = sum + v end
print(sum)
local mixed = {1, 2, 3, x = "a", y = "b"}
local cnt, ksum = 0, 0
for k, v in pairs(mixed) do cnt = cnt + 1 if type(k) == "number" then ksum = ksum + k end end
print(cnt, ksum)
for k in pairs({7, 8, 9}) do io = k end
for _, v in ipairs({}) do print("never") end
local idx = {}
for i in ipairs({"a", "b", "c"}) do idx[#idx + 1] = i end
print(#idx)
local copy = {}
for k, v in pairs({5, 6, 7}) do copy[k] = v * 2 end
print(copy[1], copy[2], copy[3])
local rem = {a = 1, b = 2, c = 3}
for k, v in pairs(rem) do rem[k] = nil end
local left = 0
for k in pairs(rem) do left = left + 1 end
print(left)
