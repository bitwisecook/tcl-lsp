proc p {a} {if {$a} {return 1}; return 2}
interp alias {} q {} p
puts [catch {q maybe} m]; puts $m
puts [p 0]
