local world = {entities = {}, tick = 0}
local function spawn(x, y, vx, vy) world.entities[#world.entities + 1] = {x = x, y = y, vx = vx, vy = vy, alive = true} end
spawn(0, 0, 1, 2) spawn(10, 10, -1, 0) spawn(5, 5, 0, -1)
local function update()
  world.tick = world.tick + 1
  for _, e in ipairs(world.entities) do
    if e.alive then
      e.x = e.x + e.vx
      e.y = e.y + e.vy
      if e.x < 0 or e.x > 12 or e.y < 0 or e.y > 12 then e.alive = false end
    end
  end
end
for t = 1, 10 do update() end
for i, e in ipairs(world.entities) do print(i, e.x, e.y, e.alive) end
local alive = 0
for _, e in ipairs(world.entities) do if e.alive then alive = alive + 1 end end
print(world.tick, alive)
local score, lives, level = 0, 3, 1
local events = {"hit", "hit", "miss", "hit", "hit", "hit", "miss", "miss", "miss", "hit"}
for _, ev in ipairs(events) do
  if ev == "hit" then score = score + 10 * level if score % 50 == 0 then level = level + 1 end
  else lives = lives - 1 if lives == 0 then break end end
end
print(score, lives, level)
