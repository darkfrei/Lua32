print(#"", #"abc", #{}, #{1}, #{1, 2, 3}, #{n = 1}, #{1, 2, nil})
local t = {}
for i = 1, 10 do t[#t + 1] = i end
print(#t)
t[#t] = nil
print(#t)
t[#t + 1] = "x"
print(#t, t[#t])
local s = {}
for i = 1, 5 do s[i] = i end
for i = 5, 1, -1 do s[i] = nil end
print(#s)
local str = "hello"
print(#str, #str + 1, #(str .. str))
local nested = {{1, 2, 3}, {4, 5}}
print(#nested, #nested[1], #nested[2])
local big = {}
for i = 1, 1000 do big[i] = i end
print(#big)
for i = 1, 500 do big[#big] = nil end
print(#big)
