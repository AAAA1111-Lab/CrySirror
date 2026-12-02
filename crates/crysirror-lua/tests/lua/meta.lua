local Vec = {}
Vec.__index = Vec
function Vec.new(x, y) return setmetatable({x = x, y = y}, Vec) end
Vec.__add = function(a, b) return Vec.new(a.x + b.x, a.y + b.y) end
Vec.__eq = function(a, b) return a.x == b.x and a.y == b.y end
Vec.__lt = function(a, b) return a.x < b.x end
Vec.__le = function(a, b) return a.x <= b.x end
Vec.__tostring = function(v) return "(" .. v.x .. "," .. v.y .. ")" end
Vec.__concat = function(a, b) return tostring(a) .. tostring(b) end
Vec.__call = function(self, k) return self[k] end
Vec.__unm = function(v) return Vec.new(-v.x, -v.y) end
function Vec:len2() return self.x * self.x + self.y * self.y end
local a, b = Vec.new(1, 2), Vec.new(3, 4)
print(tostring(a + b), a == Vec.new(1, 2), a < b, a <= b, a > b, (a .. b), a("y"), tostring(-a), b:len2())
-- cocos2d-x framework style class()
local function class(classname, super)
  local cls = {}
  if super then
    setmetatable(cls, {__index = super})
    cls.super = super
  else
    cls.ctor = function() end
  end
  cls.__cname = classname
  cls.__index = cls
  function cls.new(...)
    local instance = setmetatable({}, cls)
    instance.class = cls
    instance:ctor(...)
    return instance
  end
  return cls
end
local Animal = class("Animal")
function Animal:ctor(name) self.name = name end
function Animal:speak() return self.name .. " makes a sound" end
local Dog = class("Dog", Animal)
function Dog:ctor(name) Dog.super.ctor(self, name); self.kind = "dog" end
function Dog:speak() return Animal.speak(self) .. " (woof)" end
local d = Dog.new("rex")
print(d:speak(), d.kind, d.__cname, getmetatable(d) == Dog)
local log = {}
local proxy = setmetatable({}, {
  __index = function(t, k) return "default:" .. k end,
  __newindex = function(t, k, v) rawset(t, k, v * 2); log[#log + 1] = k end,
})
proxy.a = 5
print(proxy.a, proxy.b, rawget(proxy, "b"), log[1])
local ro = setmetatable({}, {__metatable = "locked"})
print(getmetatable(ro), pcall(setmetatable, ro, {}))
local chain = setmetatable({}, {__index = setmetatable({p = 1}, {__index = {q = 2}})})
print(chain.p, chain.q, chain.r)
print(getmetatable("abc").__index == string, ("%d"):format(7))
