print("tab\there", "nl\\n", 'single \'quoted\'', "dq \"x\"")
print("\65\066\x41\x7a", "\u{48}\u{49}\u{20AC}", #"\u{20AC}", #"\u{10FFFF}")
print("a\z
       b", "line1\
line2")
print(#"\0abc", ("\0abc"):byte(1, 4))
print("\a\b\f\v" == "\7\8\12\11", "\r" == "\13", "\\" == "\92")
print('mixed "quotes"', "mixed 'quotes'")
print(#"", "" == "", "abc" < "abd", "Z" < "a", "a" < "ab", "" < "a")
