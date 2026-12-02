local function counter()
  local n = 0
  return function() n = n + 1; return n end, function() return n end
end
local inc, get = counter()
inc(); inc()
print(get())
local fs = {}
for i = 1, 3 do fs[i] = function() return i end end
print(fs[1](), fs[2](), fs[3]())
local gs = {}
local j = 1
while j <= 3 do local k = j; gs[j] = function() return k * 10 end; j = j + 1 end
print(gs[1](), gs[3]())
local function sum(...)
  local s = 0
  for _, v in ipairs({...}) do s = s + v end
  return s, select("#", ...)
end
print(sum(1, 2, 3))
local function pass(...) return ... end
print(pass(1, nil, 3))
print((pass(1, 2)))
local function fib(n) if n < 2 then return n end return fib(n - 1) + fib(n - 2) end
print(fib(20))
local t = {pass(1, 2), pass(3, 4)}
print(#t, t[1], t[2], t[3])
local function tail(n) if n == 0 then return "done" end return tail(n - 1) end
print(tail(10000))
local x, y, z = 1, 2
x, y = y, x
print(x, y, z)
local obj = {v = 5}
function obj:get(d) return self.v + (d or 0) end
print(obj:get(), obj:get(2), obj.get(obj, 3))
local up = 0
local function outer() local function inner() up = up + 1 end inner(); inner() end
outer(); print(up)
print(unpack({1, 2, 3}))
