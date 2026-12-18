proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
append acc [set i 1] {*}[lindex $l ${i}]
}
p
