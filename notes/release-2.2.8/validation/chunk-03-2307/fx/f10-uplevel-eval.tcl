proc p {} { set a 1; uplevel 0 {set zz 5} }
puts [p]
proc q {} { set a 1; eval {set a 2} }
puts [q]
proc r {} { set a 1; eval {incr a}; eval {incr a 10} }
puts [r]
