-- The rule that finds a scene's limit: the most load at which the game
-- still averages 60 frames per second. It is given frame times, and says
-- which load to run next and when it is done. It knows nothing of the
-- scenes or the drawing.
--
-- 1. A step holds one load for 3 seconds. The first second is ignored. The
--    step passes when the frames of the other two average at most 16.75 ms,
--    unless the engine dropped part of the load at any time in it.
-- 2. The load grows by half after each step that passes.
-- 3. A step that fails is tried once more. If it passes then, the search
--    goes on.
-- 4. After the first real failure, the load goes back to the last one that
--    passed and grows by 5% of it per step, until a step fails again. If it
--    gets to the load that failed and passes there, the machine was only busy
--    with something else then: back to 2, or the climb could take many
--    minutes.
-- 5. The limit is the last load that passed.
--
-- A search is a plain table. What others read of it:
--   load      the load to run now
--   outcome   nil while it searches, then how it ended:
--             "slow"   `limit` is the last load that passed
--             "under"  even the starting load failed; `limit` is that load
--             "cap"    the load reached the cap and passed; `limit` is the cap
--   limit     the load of the result
--   limit_ms  the average frame time at `limit`

local Limit = {}

local STEP_SECONDS = 3
local IGNORED_SECONDS = 1
local MAX_MS = 16.75
local FAST_GROWTH = 1.5 -- times the load, until a failure
local SLOW_GROWTH = 0.05 -- of the last load that passed, after a failure

local function start_step(search, load)
  search.load = load
  search.seconds = 0
  search.measured_seconds = 0
  search.measured_frames = 0
  search.dropped = false
end

local function grow_to(search, load)
  search.retrying = false
  start_step(search, search.cap and math.min(load, search.cap) or load)
end

local function finish(search, outcome)
  search.outcome = outcome
end

local function pass(search, ms)
  local load = search.load
  search.limit = load
  search.limit_ms = ms
  if search.growth and load >= search.failed_load then search.growth = nil end
  if search.cap and load >= search.cap then
    finish(search, "cap")
  elseif search.growth then
    grow_to(search, load + search.growth)
  else
    grow_to(search, math.max(load + 1, math.floor(load * FAST_GROWTH)))
  end
end

local function fail(search, ms)
  if not search.retrying then
    search.retrying = true
    start_step(search, search.load)
  elseif not search.limit then
    search.limit = search.load
    search.limit_ms = ms
    finish(search, "under")
  elseif search.growth then
    finish(search, "slow")
  else
    search.failed_load = search.load
    search.growth = math.max(1, math.floor(search.limit * SLOW_GROWTH))
    grow_to(search, search.limit + search.growth)
  end
end

-- A search that starts at `start_load` and never goes over `cap`, when
-- there is one. Loads are whole numbers.
function Limit.new(start_load, cap)
  local search = {}
  search.cap = cap
  grow_to(search, start_load)
  return search
end

-- Counts a frame that took `dt` seconds at the search's load. `dropped` says
-- that the engine doesn't hold the whole load.
function Limit.frame(search, dt, dropped)
  if search.outcome then return end
  if dropped then search.dropped = true end
  if search.seconds >= IGNORED_SECONDS then
    search.measured_seconds = search.measured_seconds + dt
    search.measured_frames = search.measured_frames + 1
  end
  search.seconds = search.seconds + dt
  if search.seconds < STEP_SECONDS then return end
  local ms = search.measured_seconds * 1000 / search.measured_frames
  if ms <= MAX_MS and not search.dropped then
    pass(search, ms)
  else
    fail(search, ms)
  end
end

return Limit
