--- `:checkhealth nekomata`
local Nekomata = require("nekomata")

local Health = {}

function Health.check()
  vim.health.start("nekomata")
  local done, problem = false, nil
  Nekomata.check_engine(function(result)
    done, problem = true, result
  end)
  vim.wait(5000, function()
    return done
  end)
  if problem then
    vim.health.error(problem)
  elseif not done then
    vim.health.error("The engine doesn't answer: " .. vim.fn.exepath(Nekomata.engine()))
  else
    vim.health.ok("Engine: " .. vim.fn.exepath(Nekomata.engine()))
  end
  if vim.fn.has("nvim-0.12") == 0 then
    vim.health.info("Color swatches need Neovim 0.12 or newer.")
  end
end

return Health
