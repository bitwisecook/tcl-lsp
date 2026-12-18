set l {a b c}
set i 5
puts [expr {1 + [string length {[lindex $l $i]}]}]
