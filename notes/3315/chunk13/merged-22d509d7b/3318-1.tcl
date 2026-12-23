proc q {} {puts called; return 1}
proc p {x} {return [expr {int($x || [q])}]}
puts [p 1]
