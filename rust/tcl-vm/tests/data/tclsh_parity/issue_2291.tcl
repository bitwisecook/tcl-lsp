# #2291: tclvm: `return` pushes a backslash-escaped word as raw source text (`return 101` yields `101`, not `A`)
proc p {} {return \101}
puts [p]
