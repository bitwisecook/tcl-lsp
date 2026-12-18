proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
lassign {5} i
lappend out "[lindex $l end]"
}
p
