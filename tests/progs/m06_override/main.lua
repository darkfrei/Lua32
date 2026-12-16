local real = print
require("quiet")
print("hidden?")
print("still hidden")
real("visible", calls)
print = real
print("back", calls)
print(type(print), type(tostring))
tostring = nil
print(tostring)
require("later")
print(seen)
