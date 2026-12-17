proc foo {} {return F} ;# D ::foo ::bar
rename foo bar
puts [join [list T1 [catch {bar} v] $v [catch {namespace origin bar} o] $o] |]
puts [join [list T2 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]
