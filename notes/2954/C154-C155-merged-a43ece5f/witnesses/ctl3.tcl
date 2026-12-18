set l {a b c}
set i 0
lappend out [set i 5] [lindex $l $i]
puts $out
