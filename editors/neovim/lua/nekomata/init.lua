--- Finds the engine and the open file's project, and runs nekomata's commands
--- in Neovim's terminal. Everything else is the language server's
--- (`lsp/nekomata.lua`).
local Nekomata = {}

local INSTALL_URL = "https://github.com/nekomata-engine/nekomata#install"

---@class nekomata.Settings
---@field path? string the engine to use, instead of the `nekomata` on the PATH
---@field checkOnSave? boolean `false` turns the check on save off

---@return nekomata.Settings
function Nekomata.settings()
  return vim.g.nekomata or {}
end

---@return string
function Nekomata.engine()
  local path = Nekomata.settings().path
  return path and vim.fs.normalize(path) or "nekomata"
end

--- What to tell the user when there is no engine to run, nil when there is one.
---@return string?
function Nekomata.missing_engine()
  local engine = Nekomata.engine()
  if vim.fn.executable(engine) == 1 then
    return nil
  end
  if Nekomata.settings().path then
    return ("There is no nekomata engine at %s, the path in vim.g.nekomata. Install it: %s"):format(engine, INSTALL_URL)
  end
  return ("The nekomata engine isn't on your PATH. Install it: %s\n"):format(INSTALL_URL)
    .. "If it's somewhere else, set its path in vim.g.nekomata."
end

--- Calls `on_result` with what is wrong with the engine, or nil when it runs
--- and has the `lsp` command.
---@param on_result fun(problem: string?)
function Nekomata.check_engine(on_result)
  local missing = Nekomata.missing_engine()
  if missing then
    return on_result(missing)
  end
  local engine = Nekomata.engine()
  local started, err = pcall(vim.system, { engine, "lsp", "--help" }, {}, vim.schedule_wrap(function(help)
    if help.code == 0 then
      return on_result(nil)
    end
    on_result(("The nekomata engine at %s is too old for this plug-in: it has no `lsp` command. "):format(
      vim.fn.exepath(engine)
    ) .. "Install a newer one: " .. INSTALL_URL)
  end))
  if not started then
    on_result(("Couldn't run nekomata at %s: %s\nInstall it: %s"):format(engine, err, INSTALL_URL))
  end
end

--- The project that `path`, a file or a folder, belongs to: the nearest folder
--- with both `main.lua` and `meta/nekomata.lua`, as in `nekomata lsp`.
---@param path string
---@return string?
function Nekomata.project_root(path)
  local dir = path
  repeat
    if vim.uv.fs_stat(dir .. "/main.lua") and vim.uv.fs_stat(dir .. "/meta/nekomata.lua") then
      return dir
    end
    local parent = vim.fs.dirname(dir)
    local at_top = parent == dir or parent == "."
    dir = parent
  until at_top
  return nil
end

--- The project of the open file or, in a buffer that is no file, of the current
--- directory.
---@return string?
local function current_project()
  local name = vim.api.nvim_buf_get_name(0)
  local is_file = vim.bo.buftype == "" and name ~= ""
  return Nekomata.project_root(is_file and name or vim.fn.getcwd())
end

--- The terminals started here: job by buffer.
---@type table<integer, integer>
local terminals = {}

--- Runs the engine in a terminal below, and leaves the cursor where it was.
---@param args string[]
---@param cwd string
local function run_in_terminal(args, cwd)
  for buf, job in pairs(terminals) do
    if vim.fn.jobwait({ job }, 0)[1] ~= -1 then -- it ended
      terminals[buf] = nil
      if vim.api.nvim_buf_is_valid(buf) then
        vim.api.nvim_buf_delete(buf, { force = true })
      end
    end
  end
  local window = vim.api.nvim_get_current_win()
  vim.cmd("botright new")
  local job = vim.fn.jobstart(vim.list_extend({ Nekomata.engine() }, args), { term = true, cwd = cwd })
  terminals[vim.api.nvim_get_current_buf()] = job
  vim.cmd("normal! G") -- so the window follows the output
  vim.api.nvim_set_current_win(window)
end

--- Runs `nekomata <name> <args>` on the open file's project. `init` runs in the
--- current directory, as it makes a new project. A Lua file in `args` needs no
--- project: it's a single-file game.
---@param name string
---@param args string[]
function Nekomata.command(name, args)
  local missing = Nekomata.missing_engine()
  if missing then
    return vim.notify(missing, vim.log.levels.ERROR)
  end
  local takes_file = false
  args = vim.tbl_map(function(arg)
    if not arg:match("%.lua$") then
      return arg
    end
    takes_file = true
    return vim.fn.fnamemodify(arg, ":p") -- the command may run in another folder
  end, args)
  local cwd = name ~= "init" and current_project() or nil
  if not cwd and not takes_file and name ~= "init" then
    local hint = (name == "run" or name == "check")
        and (" For a single-file game, use :Nekomata%s %%."):format(name:gsub("^%l", string.upper))
      or ""
    return vim.notify("This file isn't in a nekomata project." .. hint, vim.log.levels.ERROR)
  end
  run_in_terminal(vim.list_extend({ name }, args), cwd or vim.fn.getcwd())
end

return Nekomata
