local state = {n = 0}
function state.inc() state.n = state.n + 1 return state.n end
return state
