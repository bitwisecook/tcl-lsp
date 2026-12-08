proc mb {x} {incr x}
proc c {} {mb foo; return 0}
puts [c]
