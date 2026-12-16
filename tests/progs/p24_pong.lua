local W, H = 80, 24
local ball = {x = 40, y = 12, dx = 1, dy = 1}
local p1 = {y = 10, h = 5, score = 0}
local p2 = {y = 10, h = 5, score = 0}
local function clamp(v, lo, hi) if v < lo then return lo elseif v > hi then return hi end return v end
local function reset(dir)
  ball.x, ball.y = W // 2, H // 2
  ball.dx, ball.dy = dir, 1
end
local function ai(p)
  local c = p.y + p.h // 2
  if ball.y < c then p.y = p.y - 1 elseif ball.y > c then p.y = p.y + 1 end
  p.y = clamp(p.y, 0, H - p.h)
end
local function step()
  ai(p1)
  if ball.x > W // 2 and ball.dx > 0 then ai(p2) end
  ball.x = ball.x + ball.dx
  ball.y = ball.y + ball.dy
  if ball.y <= 0 or ball.y >= H - 1 then ball.dy = -ball.dy end
  if ball.x <= 1 then
    if ball.y >= p1.y and ball.y < p1.y + p1.h then ball.dx = 1
    else p2.score = p2.score + 1 reset(1) end
  elseif ball.x >= W - 2 then
    if ball.y >= p2.y and ball.y < p2.y + p2.h then ball.dx = -1
    else p1.score = p1.score + 1 reset(-1) end
  end
end
for t = 1, 5000 do
  step()
  if t % 1000 == 0 then print(t, ball.x, ball.y, p1.y, p2.y, p1.score, p2.score) end
end
print(p1.score + p2.score)
