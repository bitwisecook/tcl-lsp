set l {a b c}
set i 5
lappend out [set i 0] [lindex $l $i]
puts $out
