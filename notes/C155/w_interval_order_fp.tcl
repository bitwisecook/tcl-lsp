set l {a b c}
for {set i 0} {$i < 5} {incr i} {}
puts "[set i 0] [lindex $l $i]"
puts [set i 0][lindex $l $i]
