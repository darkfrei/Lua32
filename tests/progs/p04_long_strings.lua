local s = [[
first line
second line]]
print(s, #s)
print([==[with ]] inside]==], [=[a]=] .. [[b]])
print([[no\nescape]], #[[
]])
--[[ a block
comment ]] print("after comment")
--[==[ another
]] still comment
]==] print("after level 2 comment")
-- line comment
print("end") -- trailing
