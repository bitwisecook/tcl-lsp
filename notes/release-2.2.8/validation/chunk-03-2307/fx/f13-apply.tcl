# min 8.5
puts [apply {{x} { set r $x; set r 9 }} 1]
puts [apply {{x} { set r 0; if {$x} { set r 1 } else { incr r 2 } }} 0]
puts [apply {{} { set a 1; set b 2; set a 3 }}]
