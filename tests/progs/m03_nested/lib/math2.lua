local M = {}
function M.square(x) return x * x end
function M.cube(x) return x * M.square(x) end
print("math2 loaded")
return M
