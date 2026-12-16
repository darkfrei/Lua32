local text = "alpha,beta,,gamma"
local fields, start = {}, 1
for i = 1, #text + 1 do
  if i > #text or text:sub(i, i) == "," then
    fields[#fields + 1] = text:sub(start, i - 1)
    start = i + 1
  end
end
print(#fields, table.concat(fields, "|"))
local function split(s, sep)
  local out, from = {}, 1
  while true do
    local a, b = s:find(sep, from, true)
    if not a then out[#out + 1] = s:sub(from) break end
    out[#out + 1] = s:sub(from, a - 1)
    from = b + 1
  end
  return out
end
print(table.concat(split("a--b--c", "--"), "+"), #split("", ","), #split("x", ","))
local function trim(s)
  local i, j = 1, #s
  while i <= j and s:byte(i) == 32 do i = i + 1 end
  while j >= i and s:byte(j) == 32 do j = j - 1 end
  return s:sub(i, j)
end
print("[" .. trim("   hi there  ") .. "]", "[" .. trim("   ") .. "]")
local function count(s, ch) local n = 0 for i = 1, #s do if s:sub(i, i) == ch then n = n + 1 end end return n end
print(count("mississippi", "s"), count("mississippi", "z"))
local function is_palin(s) for i = 1, #s // 2 do if s:sub(i, i) ~= s:sub(#s - i + 1, #s - i + 1) then return false end end return true end
print(is_palin("racecar"), is_palin("abca"), is_palin(""))
local num = 0
for i = 1, #"12345" do num = num * 10 + ("12345"):byte(i) - 48 end
print(num)
