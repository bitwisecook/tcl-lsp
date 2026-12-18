proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
set i 5
puts {*}[lindex $l [expr {$i + 0}]]
incr i
}
p
