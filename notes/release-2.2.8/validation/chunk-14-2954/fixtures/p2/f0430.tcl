catch {
set l {a b c}
set s abc
set out {}
set acc {}
set i 1
append acc {[lindex $l [expr {$i + 0}]]}[lassign {0} i]
}
