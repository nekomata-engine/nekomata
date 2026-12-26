if vim.fn.has("nvim-0.11") == 0 then
  vim.notify_once("The Nekomata plug-in needs Neovim 0.11 or newer.", vim.log.levels.WARN)
  return
end

vim.lsp.enable("nekomata")

for _, name in ipairs({ "init", "dev", "run", "check", "tools", "export", "refresh" }) do
  vim.api.nvim_create_user_command("Nekomata" .. name:gsub("^%l", string.upper), function(opts)
    require("nekomata").command(name, opts.fargs)
  end, { nargs = "*", complete = "file", desc = "nekomata " .. name })
end
