--- The config of the `nekomata` language server, which `vim.lsp.enable` finds
--- here. The server does the rest (ADR 0042).
local Nekomata = require("nekomata")
local settings = Nekomata.settings()

---@type vim.lsp.Config
return {
  -- A function, because Neovim skips a server whose command it can't find
  -- without a word, before `root_dir` could say that the engine is missing.
  cmd = function(dispatchers)
    return vim.lsp.rpc.start({ Nekomata.engine(), "lsp" }, dispatchers)
  end,
  filetypes = { "lua" },
  init_options = { checkOnSave = settings.checkOnSave ~= false },
  -- Not `root_markers`, which can't ask for two files at once. No server starts
  -- for a buffer until `on_dir` is called.
  root_dir = function(bufnr, on_dir)
    local root = Nekomata.project_root(vim.api.nvim_buf_get_name(bufnr))
    if not root then
      return
    end
    Nekomata.check_engine(function(problem)
      if problem then
        vim.notify_once(problem, vim.log.levels.ERROR)
      elseif vim.api.nvim_buf_is_valid(bufnr) then
        on_dir(root)
      end
    end)
  end,
}
