local Stack = {}
function Stack.new() return {items = {}, n = 0} end
function Stack.push(s, v) s.n = s.n + 1 s.items[s.n] = v end
function Stack.pop(s) local v = s.items[s.n] s.items[s.n] = nil s.n = s.n - 1 return v end
function Stack.peek(s) return s.items[s.n] end
local s = Stack.new()
for i = 1, 5 do Stack.push(s, i * i) end
print(Stack.pop(s), Stack.pop(s), Stack.peek(s), s.n)
local Queue = {}
function Queue.new() return {first = 1, last = 0, items = {}} end
function Queue.push(q, v) q.last = q.last + 1 q.items[q.last] = v end
function Queue.pop(q) local v = q.items[q.first] q.items[q.first] = nil q.first = q.first + 1 return v end
function Queue.size(q) return q.last - q.first + 1 end
local q = Queue.new()
for i = 1, 5 do Queue.push(q, "e" .. i) end
print(Queue.pop(q), Queue.pop(q), Queue.size(q))
Queue.push(q, "late")
local out = {}
while Queue.size(q) > 0 do out[#out + 1] = Queue.pop(q) end
print(table.concat(out, " "))
local function balanced(str)
  local st, n = {}, 0
  for i = 1, #str do
    local c = str:sub(i, i)
    if c == "(" or c == "[" then n = n + 1 st[n] = c
    elseif c == ")" or c == "]" then
      if n == 0 then return false end
      local o = st[n] n = n - 1
      if (c == ")" and o ~= "(") or (c == "]" and o ~= "[") then return false end
    end
  end
  return n == 0
end
print(balanced("([])()"), balanced("([)]"), balanced("(("), balanced(""))
