local c = require("counter")
c.inc() c.inc()
return {read = function() return c.n end}
