set l {a b c}
for {set i 0} {$i < 5} {incr i} {}
set x {[lindex $l $i]}
puts $x
