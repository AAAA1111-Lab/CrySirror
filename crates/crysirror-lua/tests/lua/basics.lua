print(1, 2.5, 10/4, 7 % 3, -7 % 3, 2^10, 1e15, 1e16, 0.1, 100)
print(3 == 3.0, "10" + 5, "3" * "4", 10 .. 20, math.floor(3.7), math.max(1, 9, 4), math.huge, -math.huge)
print(#"hello", ("x"):rep(3), string.upper("abc"), ("hello"):sub(2, 4), ("hello"):sub(-3))
print(string.byte("A"), string.char(72, 105), string.format("%5.2f|%d|%s|%q|%x|%5s|%-5s|", 3.14159, 42, "hi", "a\nb", 255, "r", "l"))
print(string.find("hello world", "o w"), string.find("hello", "l+"), string.match("key=val", "(%w+)=(%w+)"))
print(string.gsub("hello world", "o", "0"), string.gsub("abc", "%w", "%0%0"), (string.gsub("x y z", "%s", "_")))
local t = {}
for w in string.gmatch("one two three", "%a+") do t[#t + 1] = w end
print(table.concat(t, ","), #t)
local a = {5, 2, 8, 1}
table.sort(a)
print(table.concat(a, " "))
table.sort(a, function(x, y) return x > y end)
print(table.concat(a, " "))
table.insert(a, 1, 0); table.insert(a, 9); print(table.concat(a, " "), table.remove(a), table.remove(a, 1), #a)
print(tostring(nil), tostring(true), tonumber("0x10"), tonumber("  12  "), tonumber("z", 36), tonumber("abc"))
print(select("#", 1, nil, 3), select(2, "a", "b", "c"))
print(type(print), type(nil), type({}), type("s"), type(2))
local keys = {}
for k in pairs({x = 1, y = 2, z = 3}) do keys[#keys + 1] = k end
table.sort(keys); print(table.concat(keys))
for i, v in ipairs({10, 20, nil, 40}) do io_write = (io_write or "") .. i .. "=" .. v .. ";" end
print(io_write)
print(math.abs(-3), math.ceil(2.1), math.sqrt(16), math.fmod(7, 3), math.modf(3.5))
print(1 < 2, "a" < "b", not nil, nil == false)
