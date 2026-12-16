-- settings of the console: this file is the card root, an ordinary Lua file that returns a table.
-- a missing file or a missing field keeps the default; a broken file shows its error on the screen.
return {
  rotation   = 0,        -- 0, 90, 180, 270
  brightness = 0.8,      -- backlight 0..1
  volume     = 0.5,
  autostart  = nil,      -- name of a cartridge folder to start without the menu
  stick_dead = 0.08,     -- dead zone of the joystick, 0..0.9
  enc_dir    = 1,        -- 1 or -1
  serial     = true,     -- console on USART1 (keeps PA9 and PA10 busy)
  heap_kb    = 48,       -- heap of the machine
  steps      = 200000,   -- instructions one tick may use
  rate       = 50,       -- ticks per second
}
