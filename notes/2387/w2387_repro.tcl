set l {a b c}
for {set i 0} {$i < 5} {incr i} {}
puts "<[lindex $l $i]>"
set r [lindex $l $i]
