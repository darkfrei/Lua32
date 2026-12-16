-- square: a square is two triangles that share the diagonal. left: both in one colour (no seam,
-- no gap); right: the same square in two colours, so the shared edge is visible.
-- A changes the colours, B stops and starts the turning.
local angle = 0.0
local turning = true
local colour = 4
local W = gfx.width
local R = 48.0

function init()
  print("square: two triangles")
  print("A colours, B stop/go")
end

-- the corner k of a square around (cx, cy)
local function cx_of(cx, a, k)
  return cx + math.cos(a + k * 1.5707963) * R
end

local function cy_of(cy, a, k)
  return cy + math.sin(a + k * 1.5707963) * R
end

local function square(cx, cy, c1, c2)
  local x0 = cx_of(cx, angle, 0)
  local y0 = cy_of(cy, angle, 0)
  local x1 = cx_of(cx, angle, 1)
  local y1 = cy_of(cy, angle, 1)
  local x2 = cx_of(cx, angle, 2)
  local y2 = cy_of(cy, angle, 2)
  local x3 = cx_of(cx, angle, 3)
  local y3 = cy_of(cy, angle, 3)
  gfx.tri(x0, y0, x1, y1, x2, y2, c1)   -- the diagonal is corner 0 to corner 2
  gfx.tri(x0, y0, x2, y2, x3, y3, c2)
end

function tick(dt)
  if btnp.a then colour = colour % 14 + 2 end
  if btnp.b then turning = not turning end
  if turning then angle = angle + dt * 0.8 end
  gfx.cls(2)
  square(W / 4, 100, colour, colour)
  square(W * 3 / 4, 100, colour, 1)
  square(W / 4, 230, 10, 10)
  square(W * 3 / 4, 230, 6, 9)
end
