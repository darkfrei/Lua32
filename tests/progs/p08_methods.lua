local obj = {n = 5}
function obj.get(self) return self.n end
function obj:add(k) self.n = self.n + k return self end
print(obj:get(), obj.get(obj))
obj:add(3):add(4)
print(obj.n)
local Account = {balance = 0}
function Account.deposit(self, v) self.balance = self.balance + v end
function Account:show() print("balance", self.balance) end
Account:deposit(50)
Account:deposit(25)
Account:show()
local s = "Hello"
print(s:upper(), s:lower(), s:len(), s:sub(2, 3), s:rep(2), s:byte(1))
print(("abc"):upper(), (("x"):rep(3)):len())
local lib = {inner = {}}
function lib.inner.f(a) return a * 2 end
function lib.inner:g(a) return a + self.k end
lib.inner.k = 7
print(lib.inner.f(4), lib.inner:g(1))
