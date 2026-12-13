-- The portable standard library a luajit game gets on both Lua VMs
-- (ADR 0012). Each entry is { label, passed }; every one should pass on
-- nekomata-jit and on lua55 alike. A required module, so saving this
-- file also exercises live reload of modules.

local function missing(name)
  return _G[name] == nil
end

local function cannot_require(name)
  return not pcall(require, name)
end

return {
  { "bit.band(0xF0, 0x3C) == 0x30", bit.band(0xF0, 0x3C) == 0x30 },
  { "bit.lshift(1, 4) == 16", bit.lshift(1, 4) == 16 },
  { "bit.bxor(5, 3) == 6", bit.bxor(5, 3) == 6 },
  { "require('bit') == bit", require("bit") == bit },
  { "table.unpack", select(2, table.unpack({ 1, 2 })) == 2 },
  { "no unpack, no setfenv", missing("unpack") and missing("setfenv") },
  { "no jit, no ffi", missing("jit") and missing("ffi") },
  { "require('ffi') fails", cannot_require("ffi") },
  { "require('table.new') fails", cannot_require("table.new") },
}
