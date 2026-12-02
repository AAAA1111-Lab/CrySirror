-- Call errors name what the called register was loaded from.
local function try(f)
  local ok, e = pcall(f)
  print(ok, (tostring(e):gsub("^[^:]*:%d+: ", "")))
end
local t = {}
try(function() undefined_global_fn() end)
try(function() t.missing() end)
try(function() t:absent(1, 2) end)
try(function() t.inner = {} t.inner.deep() end)
try(function() local s = "x" s:nomethod() end)
try(function() return #undefined_global_fn() end)
