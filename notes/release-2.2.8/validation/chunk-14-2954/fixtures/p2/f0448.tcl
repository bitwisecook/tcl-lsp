foreach _ {x} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
lappend out [lindex $l [expr {$i + 0}]]x[scan 0 %d i]
}
