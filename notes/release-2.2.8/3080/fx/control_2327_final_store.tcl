proc p {a} {set r [expr {$a + 1}]; set r}
puts [p 4]
proc q {} {for {} {0} {} {}; set v 7}
puts [q]
