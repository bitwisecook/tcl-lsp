proc p {} { set n 0; incr n; incr n 5 }
puts [p]
proc q {x} { incr x }
puts [q 4]
