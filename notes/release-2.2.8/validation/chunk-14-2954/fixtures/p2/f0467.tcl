catch {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
format %s%s k [set i 5] {[lindex $l ${i}]}
}
