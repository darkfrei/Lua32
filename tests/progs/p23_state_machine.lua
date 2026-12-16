local state = "idle"
local log = {}
local transitions = {
  idle = {start = "running", stop = "idle"},
  running = {pause = "paused", stop = "idle"},
  paused = {resume = "running", stop = "idle"},
}
local function fire(ev)
  local nxt = transitions[state][ev]
  if nxt == nil then
    log[#log + 1] = state .. "!" .. ev
  else
    log[#log + 1] = state .. ">" .. nxt
    state = nxt
  end
end
local events = {"start", "pause", "start", "resume", "stop", "resume", "start", "stop", "stop"}
for _, ev in ipairs(events) do fire(ev) end
print(table.concat(log, " "))
print(state)
local light = 0
local names = {[0] = "red", [1] = "green", [2] = "yellow"}
local dur = {[0] = 3, [1] = 2, [2] = 1}
local timer, ticks = 0, 0
local seq = {}
for tick = 1, 20 do
  timer = timer + 1
  if timer >= dur[light] then
    seq[#seq + 1] = names[light]
    light = (light + 1) % 3
    timer = 0
  end
  ticks = ticks + 1
end
print(table.concat(seq, ","), ticks)
