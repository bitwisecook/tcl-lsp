proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
list "x [lindex $l 5]"[set i 1]
}
p
