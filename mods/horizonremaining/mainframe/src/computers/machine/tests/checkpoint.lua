-- Test fixture: a turtle that records its intent before a move, so a restart never repeats it.
local root = "/checkpoint-demo/"
local function read(name)
  local file = fs.open(root .. name, "r")
  if not file then return nil end
  local value = file.readAll()
  file.close()
  return value
end

local function commit(name, value)
  local file = assert(fs.open(root .. "pending-write", "w"))
  file.write(value)
  file.close()
  fs.move(root .. "pending-write", root .. name)
end

if read("finished") then
  print("Checkpoint complete")
  return
end
if read("moving") then
  print("Move outcome unknown. Inspect turtle.")
  return
end

local deadline = tonumber(read("deadline"))
if not deadline then
  deadline = os.epoch("utc") + (tonumber((...)) or 30000)
  if not read("event") then commit("event", "checkpoint_move") end
  commit("deadline", string.format("%.0f", deadline))
end
assert(read("event") == "checkpoint_move", "Missing checkpoint event")
print("Waiting at checkpoint")
sleep(math.max(0, deadline - os.epoch("utc")) / 1000)

-- Record intent before submitting the world call. A restarted program can never
-- repeat an ambiguous call. The operator can reconcile it against the world.
os.queueEvent("checkpoint_move")
os.pullEvent("checkpoint_move")
commit("moving", "forward")
local ok, reason = turtle.forward()
commit("finished", ok and "moved" or "failed: " .. tostring(reason))
print("Checkpoint complete")
