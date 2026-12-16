proc p {} { set s a; append s b c }
puts [p]
proc q {} { set l {}; lappend l 1 2; lappend l 3 }
puts [q]
