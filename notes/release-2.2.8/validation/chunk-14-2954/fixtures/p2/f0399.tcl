foreach _ {x} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
append acc {[lassign {0} i]} "[lindex $l [expr {$i + 0}]]"
}
