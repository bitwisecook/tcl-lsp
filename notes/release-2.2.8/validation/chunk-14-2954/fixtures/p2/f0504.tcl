proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
lappend out {[scan 0 %d i]} [lindex $l [expr {$i + 0}]]
}
p
