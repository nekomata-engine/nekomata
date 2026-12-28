-- Runs the tests of a community library, and prints how each one went for
-- test/library.mjs, which puts this file beside them and writes test_files.lua.

function _init()
  for _, file in ipairs(require("test_files")) do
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
