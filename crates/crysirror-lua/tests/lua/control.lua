for i = 10, 1, -3 do io_out = (io_out or "") .. i .. " " end print(io_out)
for x = 0, 1, 0.25 do io_f = (io_f or "") .. x .. " " end print(io_f)
local n = 0
repeat local m = n; n = n + 1 until m >= 3
print(n)
local s = ""
for i = 1, 3 do
  for j = 1, 3 do
    if j == 2 then break end
    s = s .. i .. j .. ","
  end
end
print(s)
local t = {n = 0}
local i = 0
while true do i = i + 1; if i > 5 then break end; if i % 2 == 0 then t.n = t.n + i end end
print(t.n)
local big = {}
for k = 1, 120 do big[k] = k end
print(#big, big[50], big[51], big[120])
local function many() return 1, 2, 3 end
local tt = {many(), many()}
print(#tt)
local long = [[
line1
line2]]
print(long, #long, "\65\066", '\'')
local a, b = 0, 0
for k, v in next, {1, 2, 3} do a = a + k; b = b + v end
print(a, b)
print(2^53 == 2^53 + 1, 1/0 > 0, -(0/0) ~= -(0/0))
