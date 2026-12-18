set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
lappend out [lappend l d e] [lindex $l $i]
