do
  local i = 1
  ::top::
  if i <= 3 then i = i + 1; goto top end
  print("goto", i)
end
for i = 1, 3 do
  if i == 2 then goto continue end
  print("loop", i)
  ::continue::
end
print("\65\066\x43\z
       D", "\u{48}i")
