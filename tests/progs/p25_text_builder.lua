local sb = {}
local function add(s) sb[#sb + 1] = s end
add("<ul>")
for i = 1, 3 do add("  <li>item " .. i .. "</li>") end
add("</ul>")
print(table.concat(sb, "\n"))
local function pad(s, n) return s .. string.rep(" ", n - #s) end
local rows = {{"name", "qty"}, {"apple", 3}, {"kiwi", 12}}
for _, r in ipairs(rows) do print(pad(r[1], 8) .. "|" .. r[2]) end
local function title(s) return s:sub(1, 1):upper() .. s:sub(2):lower() end
print(title("hELLO"), title("w"))
local function repeat_str(s, n, sep) local t = {} for i = 1, n do t[i] = s end return table.concat(t, sep) end
print(repeat_str("ab", 3, "-"))
local function join(t, sep) local r = "" for i, v in ipairs(t) do if i > 1 then r = r .. sep end r = r .. tostring(v) end return r end
print(join({1, 2.5, "x", true}, ", "))
local text = "the quick brown fox"
local count = 0
for i = 1, #text do if text:sub(i, i) == " " then count = count + 1 end end
print(count + 1)
local rev = {}
for i = #text, 1, -1 do rev[#rev + 1] = text:sub(i, i) end
print(table.concat(rev))
local caesar = {}
for i = 1, #text do
  local c = text:byte(i)
  if c >= 97 and c <= 122 then c = (c - 97 + 3) % 26 + 97 end
  caesar[i] = string.char(c)
end
print(table.concat(caesar))
