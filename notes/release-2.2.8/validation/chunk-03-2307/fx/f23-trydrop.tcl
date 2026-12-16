# min 8.6
proc p {} { set r 0; try { set r 1; error x } trap {} {} { set r 2 } }
puts [p]
proc q {} { set r 0; try { set r 1 } on ok {v} { set r 3 } }
puts [q]
