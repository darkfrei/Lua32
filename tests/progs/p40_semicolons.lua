;;; local a = 1; local b = 2;
print(a + b);
;
local t = {1; 2; 3}
print(#t);
do ; end
if true then ; end
while false do ; end
local function f() ; return 1; end
print(f());
for i = 1, 2 do ; end
repeat ; until true
print("ok")
