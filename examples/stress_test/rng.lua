-- Random numbers that are the same on every platform and Lua VM, which
-- `math.random` isn't: the "minimal standard" generator, seed = seed *
-- 16807 mod (2^31 - 1). A generator is a plain table, `{ seed = ... }`.

local Rng = {}

local SEED = 612
local MULTIPLIER = 16807
local MODULUS = 2147483647

-- A generator at the project's fixed seed.
function Rng.new()
  return { seed = SEED }
end

-- The next whole number from `lo` to `hi`, both included.
function Rng.int(rng, lo, hi)
  rng.seed = rng.seed * MULTIPLIER % MODULUS
  return lo + rng.seed % (hi - lo + 1)
end

return Rng
