# min 8.5
proc p {} { set d {}; dict set d a 1; dict set d b 2 }
puts [p]
proc q {} { set l {a b c}; lset l 1 X }
puts [q]
