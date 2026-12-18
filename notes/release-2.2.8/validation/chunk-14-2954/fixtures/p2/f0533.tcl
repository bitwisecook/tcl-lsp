if {1} {
set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 2} {incr i} {}
list k "x [string index $s [expr {$i + 0}]]" [set i]
}
