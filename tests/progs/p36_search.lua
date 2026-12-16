local function bsearch(t, v)
  local lo, hi = 1, #t
  while lo <= hi do
    local mid = (lo + hi) // 2
    if t[mid] == v then return mid elseif t[mid] < v then lo = mid + 1 else hi = mid - 1 end
  end
  return nil
end
local t = {}
for i = 1, 100 do t[i] = i * 3 end
print(bsearch(t, 3), bsearch(t, 300), bsearch(t, 150), bsearch(t, 151), bsearch(t, 0))
local function bubble(a)
  local n = #a
  for i = 1, n - 1 do for j = 1, n - i do if a[j] > a[j + 1] then a[j], a[j + 1] = a[j + 1], a[j] end end end
  return a
end
print(table.concat(bubble({5, 3, 9, 1, 7, 2}), " "))
local function insertion(a)
  for i = 2, #a do
    local v, j = a[i], i - 1
    while j >= 1 and a[j] > v do a[j + 1] = a[j] j = j - 1 end
    a[j + 1] = v
  end
  return a
end
print(table.concat(insertion({9, 8, 7, 1, 2, 3, 5}), " "))
local function quick(a, lo, hi)
  if lo < hi then
    local p, i = a[hi], lo - 1
    for j = lo, hi - 1 do if a[j] <= p then i = i + 1 a[i], a[j] = a[j], a[i] end end
    a[i + 1], a[hi] = a[hi], a[i + 1]
    quick(a, lo, i) quick(a, i + 2, hi)
  end
  return a
end
local d = {4, 1, 3, 9, 7, 8, 2, 6, 5}
print(table.concat(quick(d, 1, #d), " "))
local function maxi(a) local m, mi = a[1], 1 for i = 2, #a do if a[i] > m then m, mi = a[i], i end end return m, mi end
print(maxi({3, 9, 2, 9, 5}))
