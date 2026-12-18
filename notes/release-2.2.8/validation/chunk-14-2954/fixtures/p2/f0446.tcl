proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
list [lindex $l [expr {$i + 0}]]x [scan 5 %d i]
}
p
