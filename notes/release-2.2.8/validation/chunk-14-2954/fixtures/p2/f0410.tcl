proc p {} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
puts "[foreach i {0} {}]" {[lindex $l end]}
}
p
