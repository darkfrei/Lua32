-- shapes: points, lines and a filled triangle (gfx). the stick or the arrows move the triangle,
-- A changes its colour, B turns the other way, the encoder changes its size, Start centres it.
local W = gfx.width
local H = gfx.height
local cx = W / 2
local cy = H / 2
local angle = 0.0
local spin = 1.0
local size = 40.0
local colour = 4
local seed = 7
local star_x = {}
local star_y = {}
local N = 48

local function rnd(n)
  seed = (seed * 75 + 74) % 65537
  return seed % n
end

function init()
  for i = 1, N do
    star_x[i] = rnd(W)
    star_y[i] = rnd(H)
  end
  print("shapes: gfx demo")
  print("stick/arrows move, A colour,")
  print("B reverse, wheel size")
end

local function move(dt)
  local dx = stick.x
  local dy = stick.y
  if btn.left then dx = -1 end
  if btn.right then dx = 1 end
  if btn.up then dy = -1 end
  if btn.down then dy = 1 end
  cx = math.max(0, math.min(W - 1, cx + dx * 90 * dt))
  cy = math.max(0, math.min(H - 1, cy + dy * 90 * dt))
  if btnp.a then colour = colour % 15 + 1 end
  if btnp.b then spin = -spin end
  if btnp.start then cx = W / 2 cy = H / 2 end
  size = math.max(6, math.min(120, size + enc.delta * 4))
  angle = angle + spin * dt * 1.5
end

local function corner(k)
  local a = angle + k * 2.0943951   -- one third of a turn
  return cx + math.cos(a) * size, cy + math.sin(a) * size
end

local function draw_stars()
  for i = 1, N do
    gfx.pset(star_x[i], star_y[i], 1 + i % 3 * 2)   -- white, grey and orange dots
  end
end

local function draw_frame()
  gfx.line(0, 0, W - 1, 0, 3)
  gfx.line(W - 1, 0, W - 1, H - 1, 3)
  gfx.line(W - 1, H - 1, 0, H - 1, 3)
  gfx.line(0, H - 1, 0, 0, 3)
  for i = 0, 8 do
    gfx.line(0, H - 1, i * (W - 1) / 8, H / 2, 9 + i % 2)   -- a fan of lines
  end
end

function tick(dt)
  move(dt)
  gfx.cls(0)
  draw_stars()
  draw_frame()
  local x0, y0 = corner(0)
  local x1, y1 = corner(1)
  local x2, y2 = corner(2)
  gfx.tri(x0, y0, x1, y1, x2, y2, colour)
  gfx.line(x0, y0, x1, y1, 1)
  gfx.line(x1, y1, x2, y2, 1)
  gfx.line(x2, y2, x0, y0, 1)
  gfx.pset(cx, cy, 1)
end
