set a 5
set b [list $a]
puts [expr {$a + 1}]
puts [lindex $a 0]
puts [expr {$a + 1}]
puts [lindex $a 0]
