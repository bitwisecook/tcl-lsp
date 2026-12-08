proc a {x} { puts [expr {1+$x}] }
proc b {} { list [expr {1/0}] }
proc d {} { puts [expr {1/0}] }
