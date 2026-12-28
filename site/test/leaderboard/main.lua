-- Runs the tests of the leaderboard library, and prints how each one went for
-- test/leaderboard.test.mjs.

local FILES = { "tests.sending", "tests.player", "tests.list", "tests.saving", "tests.picker" }

function _init()
  for _, file in ipairs(FILES) do
    local tests = require(file)
    local names = {}
    for name in pairs(tests) do table.insert(names, name) end
    table.sort(names)
    for _, name in ipairs(names) do
      local passed, problem = pcall(tests[name])
      print(passed and "pass\t" .. name or "fail\t" .. name .. "\t" .. tostring(problem):gsub("%s+", " "))
    end
  end
end
