set l {a b c}
for {set i 0} {$i < 5} {incr i} {}
puts [lindex $l $i][set i 0]
