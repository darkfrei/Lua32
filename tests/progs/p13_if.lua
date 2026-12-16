local function cls(n)
  if n < 0 then return "neg"
  elseif n == 0 then return "zero"
  elseif n < 10 then return "small"
  elseif n < 100 then return "medium"
  else return "large" end
end
print(cls(-5), cls(0), cls(5), cls(50), cls(500))
local x = 5
if x > 3 then print("gt3") end
if x > 10 then print("gt10") else print("le10") end
if not (x == 5) then print("no") elseif x == 5 then print("yes") end
if nil then print("nil true") else print("nil false") end
if 0 then print("0 is true") end
if "" then print("empty string is true") end
if false then elseif true then print("elseif") end
local function sign(v) if v > 0 then return 1 end if v < 0 then return -1 end return 0 end
print(sign(5), sign(-5), sign(0))
