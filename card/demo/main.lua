-- demo cartridge: shows what the keys, the encoder and the joystick do, and blinks the LED.
local names = { "up", "down", "left", "right", "a", "b", "start", "select", "stick", "enc" }
local clock = 0
local led_off = true
local presses = 0
local dot_x, dot_y = 20, 15   -- a dot on a grid of 40 x 30 cells, moved by the joystick
local shown_x, shown_y = dot_x, dot_y

function init()
  mode.PC13 = "out"           -- the LED of the BlackPill, on when the pin is low
  print("Lua32 demo")
  print("arrows, Z, X, Enter, Shift")
  print("stick: drag the circle")
  print("encoder: mouse wheel")
end

local function blink(dt)
  clock = clock + dt
  if clock >= 0.5 then
    clock = clock - 0.5
    led_off = not led_off
    gpio.PC13 = led_off and 1 or 0
  end
end

local function keys()
  for i, name in ipairs(names) do
    if btnp[name] then
      presses = presses + 1
      print(name, "pressed", presses)
    end
  end
end

local function dot()
  dot_x = math.max(0, math.min(39, dot_x + stick.x * 20 * 0.02))
  dot_y = math.max(0, math.min(29, dot_y + stick.y * 20 * 0.02))
  local cx, cy = math.floor(dot_x), math.floor(dot_y)
  if cx ~= shown_x or cy ~= shown_y then
    shown_x, shown_y = cx, cy
    print("dot", cx, cy)
  end
end

function tick(dt)
  blink(dt)
  keys()
  dot()
  if enc.delta ~= 0 then
    print("encoder", enc.count, "(" .. enc.delta .. ")")
  end
end
