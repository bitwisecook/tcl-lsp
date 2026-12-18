proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 1
append acc {[set l {a b c d e f g}]} [lindex $l [expr {$i + 0}]]x
}
p
